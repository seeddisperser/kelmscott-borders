//! Foliage placement: leaves along branches and the main stem, terminal
//! motifs in the scrolls, thorns, and a gap-filling pass, all respecting
//! occupancy so parts shrink or vanish where there is no room.

use crate::curve::{polyline_samples, rotate, sample_cubic, tapered_outline, Sample};
use crate::geom::Ring;
use crate::occupancy::Occupancy;
use crate::plant::flower::FlowerGlyph;
use crate::plant::leaf::{compound_glyph, Fold, LeafGlyph};
use crate::plant::species::{LeafForm, Species};
use crate::plant::tendril::tendril;
use crate::rng::Rng;
use crate::scene::{Layer, Paint, Scene, Stroke};
use crate::scroll::{Branch, Pocket};
use crate::stem::Stem;
use crate::style::Style;
use kurbo::{BezPath, Circle, Point, Shape, Vec2};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Number of procedural leaf variants fitted per (seed, species).
const LEAF_BANK: usize = 12;
/// Fit accuracy in the unit frame; leaves are tens of pixels long.
const LEAF_ACCURACY: f64 = 0.01;

/// One placeable leaf variant.
struct Variant {
    glyph: LeafGlyph,
    aspect: f64,
    authored: bool,
}

struct Bank {
    leaves: Vec<Variant>,
    authored: Vec<usize>,
    procedural: Vec<usize>,
    flower: Option<FlowerGlyph>,
    bud: Option<LeafGlyph>,
}

thread_local! {
    /// Banks are pure functions of (seed, species); resizes reuse them.
    static BANK_CACHE: RefCell<Vec<(String, Rc<Bank>)>> = RefCell::new(Vec::new());
}

fn build_bank(seed: u64, species: &Species) -> Bank {
    let mut leaves = Vec::with_capacity(LEAF_BANK + species.leaf_glyphs.len());
    for i in 0..LEAF_BANK {
        let mut rng = Rng::keyed(seed, &[0x6261_6e6b, i as u64]);
        let model = species.leaf.jittered(&mut rng, species.leaf_shape_jitter);
        let fold = rng
            .chance(species.fold_chance)
            .then(|| Fold { height: rng.range(0.7, 0.84), angle: rng.jitter(0.5) });
        let glyph = match species.leaf_form {
            LeafForm::Simple => model.glyph(LEAF_ACCURACY, fold),
            LeafForm::Compound { leaflets, spread_deg } => compound_glyph(&model, leaflets, spread_deg, LEAF_ACCURACY, &mut rng),
        };
        leaves.push(Variant { glyph, aspect: model.aspect, authored: false });
    }
    for g in &species.leaf_glyphs {
        if let Ok(glyph) = g.leaf_glyph() {
            let aspect = (glyph.bbox.width() / glyph.bbox.height().max(1e-6)).clamp(0.3, 2.0);
            leaves.push(Variant { glyph, aspect, authored: true });
        }
    }
    let mut frng = Rng::keyed(seed, &[0x666c_6f77]);
    let flower = species.flower.as_ref().map(|f| f.glyph(&mut frng));
    let bud = species.flower.as_ref().map(|f| f.bud(&mut frng));
    let authored = (0..leaves.len()).filter(|&i| leaves[i].authored).collect();
    let procedural = (0..leaves.len()).filter(|&i| !leaves[i].authored).collect();
    Bank { leaves, authored, procedural, flower, bud }
}

fn bank_for(seed: u64, species: &Species) -> Rc<Bank> {
    let key = format!("{seed}|{species:?}");
    BANK_CACHE.with(|c| {
        if let Some((_, bank)) = c.borrow().iter().find(|(k, _)| *k == key) {
            return bank.clone();
        }
        let bank = Rc::new(build_bank(seed, species));
        let mut cache = c.borrow_mut();
        if cache.len() >= 6 {
            cache.remove(0);
        }
        cache.push((key, bank.clone()));
        bank
    })
}

pub struct Grower<'a> {
    pub scene: &'a mut Scene,
    pub occ: Occupancy,
    pub ring: Ring,
    pub style: &'a Style,
    pub species: &'a Species,
    pub seed: u64,
    pub w: f64,
    pub leaves: usize,
    pub clusters: usize,
    pub tendrils: usize,
    pub flowers: usize,
    /// Points on the stem and branches that gap-filled parts may attach to,
    /// bucketed in a grid for nearest-point queries.
    attach: Vec<Point>,
    attach_grid: HashMap<(i32, i32), Vec<usize>>,
    attach_cell: f64,
    bank: Rc<Bank>,
}

impl<'a> Grower<'a> {
    pub fn new(scene: &'a mut Scene, ring: Ring, style: &'a Style, species: &'a Species, seed: u64) -> Self {
        let w = ring.margins().mean();
        let bank = bank_for(seed, species);
        Grower {
            scene,
            occ: Occupancy::new(w / 6.0),
            ring,
            style,
            species,
            seed,
            w,
            leaves: 0,
            clusters: 0,
            tendrils: 0,
            flowers: 0,
            attach: Vec::new(),
            attach_grid: HashMap::new(),
            attach_cell: w / 4.0,
            bank,
        }
    }

    fn halo(&self) -> f64 {
        self.style.halo * self.w
    }

    fn add_attach(&mut self, pts: &[Point]) {
        for p in pts {
            let idx = self.attach.len();
            self.attach.push(*p);
            let key = ((p.x / self.attach_cell).floor() as i32, (p.y / self.attach_cell).floor() as i32);
            self.attach_grid.entry(key).or_default().push(idx);
        }
    }

    fn nearest_attach(&self, p: Point) -> Point {
        let cell = self.attach_cell;
        let (cx, cy) = ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32);
        let mut best = self.attach[0];
        let mut best_d = f64::MAX;
        let mut ring = 0;
        let mut found_at: Option<i32> = None;
        while ring < 64 {
            for gx in cx - ring..=cx + ring {
                for gy in cy - ring..=cy + ring {
                    if (gx - cx).abs() != ring && (gy - cy).abs() != ring {
                        continue;
                    }
                    if let Some(ids) = self.attach_grid.get(&(gx, gy)) {
                        for &i in ids {
                            let d = (self.attach[i] - p).hypot2();
                            if d < best_d {
                                best_d = d;
                                best = self.attach[i];
                            }
                        }
                    }
                }
            }
            if found_at.is_none() && best_d < f64::MAX {
                found_at = Some(ring);
            }
            if let Some(f) = found_at {
                if ring > f {
                    break;
                }
            }
            ring += 1;
        }
        best
    }

    /// Register the stem (drawn by the caller) and put thorns on it.
    pub fn register_stem(&mut self, stem_pts: &[Point]) {
        let r = self.style.stem_width * self.w * 0.6;
        self.occ.add_polyline(stem_pts, r);
        self.add_attach(stem_pts);
        let sw = self.style.stem_width * self.w;
        self.thorns_along(stem_pts, |_| sw, &[0x7468_6f72, 0]);
    }

    /// Curved thorns alternating along a polyline, drawn under the stem body.
    fn thorns_along(&mut self, pts: &[Point], width_at: impl Fn(f64) -> f64, key: &[u64]) {
        let Some(t) = &self.species.thorns else { return };
        let (spacing, len, wid) = (t.spacing * self.w, t.length * self.w, t.width * self.w);
        let samples = polyline_samples(pts);
        let total = samples.last().map(|s| s.s).unwrap_or(0.0).max(1e-9);
        let mut rng = Rng::keyed(self.seed, key);
        let mut next = spacing * rng.range(0.3, 0.9);
        let mut side = 1.0;
        for s in &samples {
            if s.s < next {
                continue;
            }
            next += spacing * rng.range(0.8, 1.2);
            let normal = Vec2::new(-s.tangent.y, s.tangent.x) * side;
            let half = width_at(s.s / total) * 0.5;
            let root = s.pos + normal * (half * 0.6);
            // Barb sweeps back against the direction of travel.
            let l = len * rng.range(0.8, 1.15);
            let tip = root + normal * l - s.tangent * (l * 0.7);
            let a = root + s.tangent * (wid * 0.5);
            let b = root - s.tangent * (wid * 0.5);
            let mut p = BezPath::new();
            p.move_to(a);
            p.quad_to(a + normal * (l * 0.55) - s.tangent * (l * 0.1), tip);
            p.quad_to(b + normal * (l * 0.45) - s.tangent * (l * 0.35), b);
            p.close_path();
            self.scene.push(Layer::Branch, p, Some(Paint::Paper), Some(Stroke { paint: Paint::Ink, width: self.halo() * 2.0 }));
            side = -side;
        }
    }

    /// Thin connecting stalk, drawn under the foliage.
    fn draw_stalk(&mut self, from: Point, to: Point, rng: &mut Rng) {
        let d = to - from;
        if d.hypot() < 0.04 * self.w {
            return;
        }
        let n = Vec2::new(-d.y, d.x) * (0.18 * rng.jitter(1.0));
        let mut p = BezPath::new();
        p.move_to(from);
        p.quad_to(from.midpoint(to) + n, to);
        let sw = self.species.stalk_width * self.w;
        self.scene.stroke(Layer::Branch, p.clone(), Paint::Ink, sw + 2.0 * self.halo());
        self.scene.stroke(Layer::Branch, p, Paint::Paper, sw);
    }

    /// Draw a tapered branch, its thorns, and register it.
    pub fn draw_branch(&mut self, b: &Branch) {
        let (w0, w1) = (b.width0, b.width1);
        self.thorns_along(&b.pts, |u| w0 + (w1 - w0) * u, &[0x7468_6f72, 1, b.key[0], b.key[1]]);
        let body = tapered_outline(&b.pts, |u| w0 + (w1 - w0) * u);
        self.scene.push(Layer::Branch, body, Some(Paint::Paper), Some(Stroke { paint: Paint::Ink, width: self.halo() * 2.0 }));
        let core = self.style.stem_core;
        let line = tapered_outline(&b.pts, |u| (w0 + (w1 - w0) * u) * core);
        self.scene.fill(Layer::Branch, line, Paint::Ink);
        for (i, p) in b.pts.iter().enumerate() {
            let u = i as f64 / (b.pts.len() - 1).max(1) as f64;
            self.occ.add(*p, (w0 + (w1 - w0) * u) * 0.6);
        }
        self.add_attach(&b.pts);
    }

    fn pick_variant(&self, rng: &mut Rng) -> usize {
        let bank = &self.bank;
        if !bank.authored.is_empty() && rng.chance(self.species.glyph_mix) {
            return bank.authored[rng.below(bank.authored.len())];
        }
        bank.procedural[rng.below(bank.procedural.len())]
    }

    /// Draw a placed leaf glyph with halo, veins and any turned-over part.
    fn paint_leaf(&mut self, glyph: LeafGlyph) {
        let halo = self.halo();
        self.scene.push(Layer::Foliage, glyph.outline, Some(Paint::Paper), Some(Stroke { paint: Paint::Ink, width: halo * 2.0 }));
        if !glyph.veins.is_empty() {
            let mut veins = BezPath::new();
            for v in &glyph.veins {
                veins.extend(v.elements().iter().cloned());
            }
            self.scene.fill(Layer::Foliage, veins, Paint::Ink);
        }
        if !glyph.lines.elements().is_empty() {
            self.scene.stroke(Layer::Foliage, glyph.lines, Paint::Ink, glyph.line_width.max(0.6));
        }
        if let Some(u) = glyph.underside {
            // The turned tip lies over the blade: paper again, separated by
            // its own halo, with its midrib showing through.
            self.scene.push(Layer::Foliage, u.fill, Some(Paint::Ink), Some(Stroke { paint: Paint::Paper, width: halo * 1.2 }));
            self.scene.fill(Layer::Foliage, u.rib, Paint::Paper);
        }
    }

    /// Try to grow a leaf from `base` along `dir`, up to `max_len` long.
    /// Returns the length used, or None if there was no room.
    pub fn try_leaf(&mut self, base: Point, dir: Vec2, max_len: f64, rng: &mut Rng) -> Option<f64> {
        let min_len = self.species.leaf_min * self.species.leaf_size * self.w;
        // Leaves may overlap (the halo separates them); only a base that is
        // already buried, or a badly crowded probe, shrinks or cancels a leaf.
        let probe = base + dir * (0.5 * max_len);
        let free = self.occ.free_radius(probe, max_len);
        if free < -0.15 * max_len {
            return None;
        }
        let mut len = max_len.min((free * 4.0).max(0.65 * max_len));
        if len < min_len {
            return None;
        }
        for _ in 0..5 {
            if self.ring.sdf(base + dir * len) <= -0.12 * len {
                break;
            }
            len *= 0.8;
        }
        if len < min_len || self.ring.sdf(base + dir * len) > -0.1 * len {
            return None;
        }

        let idx = self.pick_variant(rng);
        let mirror = rng.chance(self.species.mirror_chance);
        let twist = rng.jitter(self.species.twist);
        let bank = self.bank.clone();
        let variant = &bank.leaves[idx];
        let glyph = variant.glyph.placed(base, dir, len, mirror, twist);
        self.paint_leaf(glyph);
        for (c, r) in LeafGlyph::discs(base, dir, len, variant.aspect) {
            self.occ.add(c, r);
        }
        self.leaves += 1;
        Some(len)
    }

    /// A flower of diameter `size` centred on `center`, stalked to `attach`.
    pub fn draw_flower(&mut self, attach: Point, center: Point, size: f64, rng: &mut Rng) -> bool {
        let bank = self.bank.clone();
        let Some(flower) = &bank.flower else { return false };
        self.draw_stalk(attach, center, rng);
        let g = flower.placed(center, size * 0.5, rng.range(0.0, 6.283));
        let halo = self.halo();
        for p in g.petals {
            self.scene.push(Layer::Bloom, p, Some(Paint::Paper), Some(Stroke { paint: Paint::Ink, width: halo * 2.0 }));
        }
        self.scene.fill(Layer::Bloom, g.lines, Paint::Ink);
        self.scene.push(Layer::Bloom, g.center, Some(Paint::Paper), Some(Stroke { paint: Paint::Ink, width: halo * 1.6 }));
        self.scene.fill(Layer::Bloom, g.dots, Paint::Ink);
        self.occ.add(center, size * 0.48);
        self.flowers += 1;
        true
    }

    /// A bud from `base` along `dir`.
    pub fn draw_bud(&mut self, base: Point, dir: Vec2, len: f64) -> bool {
        let bank = self.bank.clone();
        let Some(bud) = &bank.bud else { return false };
        let g = bud.placed(base, dir, len, false, 0.0);
        self.paint_leaf(g);
        self.occ.add(base + dir * (len * 0.5), len * 0.3);
        true
    }

    /// A grape cluster of length `len` centred on `center`, stalked to `attach`.
    pub fn draw_cluster(&mut self, attach: Point, center: Point, len: f64, rng: &mut Rng) -> bool {
        let Some(fruit) = &self.species.fruit else { return false };
        let cluster = fruit.cluster(attach, center, len, rng);
        let halo = self.halo();
        let sw = self.species.stalk_width * self.w;
        self.scene.stroke(Layer::Branch, cluster.stalk.clone(), Paint::Ink, sw + 2.0 * halo);
        self.scene.stroke(Layer::Branch, cluster.stalk, Paint::Paper, sw);
        self.scene.push(Layer::Foliage, cluster.bracts, Some(Paint::Paper), Some(Stroke { paint: Paint::Ink, width: halo * 2.0 }));
        let rb = cluster.berries.first().map(|b| b.radius).unwrap_or(1.0);
        for (b, shade) in cluster.berries.iter().zip(cluster.shades.iter()) {
            let path = b.to_path(0.05);
            self.scene.push(Layer::Foliage, path, Some(Paint::Paper), Some(Stroke { paint: Paint::Ink, width: halo * 2.0 }));
            if !shade.elements().is_empty() {
                let shade_w = (fruit.shade * rb).max(0.5);
                self.scene.stroke(Layer::Foliage, shade.clone(), Paint::Ink, shade_w);
            }
        }
        self.occ.add(cluster.center, cluster.radius * 0.9);
        self.clusters += 1;
        true
    }

    /// A tendril from `attach` heading `dir`, coiling near `lead` away.
    pub fn draw_tendril(&mut self, attach: Point, dir: Vec2, lead: f64, radius: f64, rng: &mut Rng) {
        let sign = if rng.chance(0.5) { 1.0 } else { -1.0 };
        let turns = rng.range(0.9, 1.4);
        let pts = tendril(attach, dir, lead, radius, turns, sign);
        let path = crate::curve::smooth_polyline(&pts);
        let tw = self.species.tendril_width * self.w;
        self.scene.stroke(Layer::Foliage, path.clone(), Paint::Ink, tw + 2.0 * self.halo());
        self.scene.stroke(Layer::Foliage, path, Paint::Paper, tw);
        for p in pts.iter().skip(4) {
            self.occ.add(*p, tw);
        }
        self.tendrils += 1;
    }

    /// Leaves at intervals along a sampled curve, alternating sides.
    pub fn leaves_along(&mut self, samples: &[Sample], spacing: f64, size: f64, skip_start: f64, key: &[u64]) {
        let mut next = skip_start;
        let mut side = 1.0;
        let mut k = 0u64;
        for s in samples {
            if s.s < next {
                continue;
            }
            next += spacing;
            let mut rng = Rng::keyed(self.seed, &[key, &[k]].concat());
            k += 1;
            let angle = (self.species.leaf_angle_deg + rng.jitter(self.species.leaf_angle_jitter_deg)).to_radians();
            let dir = rotate(s.tangent, side * angle);
            let len = size * rng.range(0.8, 1.05);
            self.try_leaf(s.pos, dir, len, &mut rng);
            side = -side;
        }
    }

    pub fn grow_branches(&mut self, branches: &[Branch]) {
        let leaf = self.species.leaf_size * self.w;
        for b in branches {
            self.draw_branch(b);
        }
        for b in branches {
            let samples = polyline_samples(&b.pts);
            let key = [b.key[0], b.key[1], 0x6c66];
            self.leaves_along(&samples, self.species.leaf_spacing * leaf, leaf * 0.8, leaf * 0.6, &key);
            // The scroll ends in fruit, a flower, or a leaf.
            let mut rng = Rng::keyed(self.seed, &[b.key[0], b.key[1], 0x7469_70]);
            let pocket_d = b.inner_radius * 2.4 / 0.28;
            let done = if rng.chance(self.species.fruit_at_scroll) {
                let len = (self.species.fruit_size * self.w).min(pocket_d * 0.55);
                self.draw_cluster(b.tip(), b.center, len, &mut rng)
            } else if rng.chance(self.species.flower_at_scroll) {
                let size = (self.species.flower_size * self.w).min(pocket_d * 0.7);
                self.draw_flower(b.tip(), b.center, size, &mut rng)
            } else {
                false
            };
            if !done {
                let dir = rotate(b.tip_tangent(), rng.jitter(0.3));
                self.try_leaf(b.tip(), dir, leaf * 1.0, &mut rng);
            }
        }
    }

    pub fn grow_stem_leaves(&mut self, stem: &Stem) {
        let leaf = self.species.leaf_size * self.w;
        for (i, seg) in stem.segments().iter().enumerate() {
            let samples = sample_cubic(seg, leaf * 0.25);
            let key = [9, i as u64, 0x736c];
            self.leaves_along(&samples, self.species.stem_leaf_spacing * leaf, leaf * 0.7, leaf * 0.4, &key);
        }
    }

    /// Fill remaining voids: leaves first, then fruit or flowers, then
    /// tendrils or buds. Every filler is stalked to the nearest stem point.
    pub fn fill_gaps(&mut self) {
        let w = self.w;
        let cell = w / 6.0;
        let bounds = self.ring.outer;
        let mut candidates = Vec::new();
        let mut rng = Rng::keyed(self.seed, &[0x6669_6c6c]);
        let nx = (bounds.width() / cell).ceil() as i32;
        let ny = (bounds.height() / cell).ceil() as i32;
        for gx in 0..nx {
            for gy in 0..ny {
                let p = Point::new(
                    bounds.x0 + (gx as f64 + rng.f64()) * cell,
                    bounds.y0 + (gy as f64 + rng.f64()) * cell,
                );
                if self.ring.contains(p, 0.03 * w) {
                    candidates.push(p);
                }
            }
        }
        for i in (1..candidates.len()).rev() {
            let j = rng.below(i + 1);
            candidates.swap(i, j);
        }

        let leaf = self.species.leaf_size * w;
        let thresholds = [0.22 * w, 0.14 * w, 0.095 * w];
        let caps = [0.32 * w, 0.24 * w, 0.2 * w];
        for pass in 0..3 {
            for (i, &p) in candidates.iter().enumerate() {
                let free = self.occ.free_radius(p, caps[pass]);
                if free < thresholds[pass] {
                    continue;
                }
                let mut r = Rng::keyed(self.seed, &[0x6669_6c6c, pass as u64, i as u64]);
                let a = self.nearest_attach(p);
                let d = p - a;
                let dist = d.hypot();
                let dir = if dist > 1e-9 { d.normalize() } else { Vec2::new(0.0, -1.0) };
                match pass {
                    0 => {
                        let len = (leaf * 0.95).min(2.2 * free);
                        let base = p - dir * (len * 0.5);
                        let dir = rotate(dir, r.jitter(0.4));
                        if self.try_leaf(base, dir, len, &mut r).is_some() {
                            self.draw_stalk(a, base, &mut r);
                        }
                    }
                    1 => {
                        if self.species.fruit.is_some() {
                            let len = (self.species.fruit_size * w).min(1.9 * free);
                            if len > 0.16 * w {
                                self.draw_cluster(a, p, len, &mut r);
                            }
                        } else if self.species.flower.is_some() && free > 0.18 * w {
                            let size = (self.species.flower_size * w * r.range(0.7, 1.0)).min(2.0 * free);
                            if size > 0.22 * w {
                                self.draw_flower(a, p, size, &mut r);
                            }
                        }
                    }
                    _ => {
                        if self.species.tendrils {
                            let radius = (self.species.tendril_radius * w).min(free * 0.85);
                            let lead = (dist - radius).max(0.05 * w);
                            self.draw_tendril(a, dir, lead, radius, &mut r);
                        } else if self.species.flower.is_some() && r.chance(self.species.bud_chance) {
                            let len = (0.3 * w).min(free * 1.6);
                            let base = p - dir * (len * 0.5);
                            if self.draw_bud(base, rotate(dir, r.jitter(0.3)), len) {
                                self.draw_stalk(a, base, &mut r);
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn debug_pockets(&mut self, pockets: &[Pocket]) {
        for p in pockets {
            let c = Circle::new(p.center, p.radius).to_path(0.1);
            self.scene.stroke(Layer::Debug, c, Paint::Paper, 0.6);
        }
        for d in self.occ.discs() {
            let c = Circle::new(d.center, d.radius).to_path(0.1);
            self.scene.stroke(Layer::Debug, c, Paint::Paper, 0.3);
        }
    }
}
