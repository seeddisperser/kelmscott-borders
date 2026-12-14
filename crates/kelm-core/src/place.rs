//! Foliage placement: leaves along branches and the main stem, terminal
//! motifs in the scrolls, thorns, and a gap-filling pass, all respecting
//! occupancy so parts shrink or vanish where there is no room.

use crate::curve::{polyline_samples, resample, rotate, sample_cubic, simplify, smooth_polyline, smooth_range, tapered_outline, Sample};
use crate::geom::Ring;
use crate::occupancy::Occupancy;
use crate::plant::flower::FlowerGlyph;
use crate::plant::leaf::{compound_glyph, Fold, LeafGlyph, View};
use crate::plant::species::{LeafForm, Species};
use crate::plant::tendril::tendril;
use crate::rng::Rng;
use crate::scene::{Anim, Layer, Paint, Scene, Stroke};
use crate::scroll::{Branch, Pocket};
use crate::stem::Stem;
use crate::style::Style;
use kurbo::{BezPath, Circle, Point, Shape, Vec2};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Number of procedural leaf variants fitted per (seed, species).
const LEAF_BANK: usize = 24;
/// Fit accuracy in the unit frame; leaves are tens of pixels long.
const LEAF_ACCURACY: f64 = 0.01;

/// Growth time per pixel of main stem. Everything else grows at one unit per
/// pixel; the stem runs ahead so the border fills in its wake.
pub const STEM_PACE: f64 = 0.3;
/// How long a leaf takes to open, per pixel of its length.
const OPEN_PACE: f64 = 0.9;

/// Arc lengths along a polyline, starting at 0.
fn cumulative(pts: &[Point]) -> Vec<f64> {
    let mut out = Vec::with_capacity(pts.len());
    let mut s = 0.0;
    for (i, p) in pts.iter().enumerate() {
        if i > 0 {
            s += (*p - pts[i - 1]).hypot();
        }
        out.push(s);
    }
    out
}

/// One placeable leaf variant.
struct Variant {
    glyph: LeafGlyph,
    aspect: f64,
    authored: bool,
    /// A narrow-frame leaf, used only in small mode.
    frame: bool,
}

struct Bank {
    leaves: Vec<Variant>,
    authored: Vec<usize>,
    frame: Vec<usize>,
    procedural: Vec<usize>,
    flower: Option<FlowerGlyph>,
    bud: Option<LeafGlyph>,
    /// Authored flowers in the unit frame, each with whether it is face on.
    flower_glyphs: Vec<(LeafGlyph, bool)>,
}

thread_local! {
    /// Banks are pure functions of (seed, species); resizes reuse them.
    static BANK_CACHE: RefCell<Vec<(String, Rc<Bank>)>> = RefCell::new(Vec::new());
}

/// Procedural leaf variant `i` of the bank for (seed, species), in the unit
/// frame, with its aspect. Each is an individual; some are seen side on and
/// some have lobes turned over.
pub fn bank_leaf(seed: u64, species: &Species, i: usize) -> (LeafGlyph, f64) {
    let mut rng = Rng::keyed(seed, &[0x6261_6e6b, i as u64]);
    let model = species.leaf.jittered(&mut rng, species.leaf_shape_jitter);
    match species.leaf_form {
        LeafForm::Simple => {
            let view = if rng.chance(species.profile_chance) {
                View::Profile
            } else if rng.chance(species.fold_chance) {
                let k = model.lobes.max(1) as usize;
                let mut folds: Vec<Fold> = Vec::new();
                for _ in 0..if rng.chance(0.35) { 2 } else { 1 } {
                    // The tip and the upper side lobes turn most readily.
                    let lobe = [0, 1, k.saturating_sub(1)][rng.below(3)] % k;
                    if folds.iter().all(|f| f.lobe != lobe) {
                        folds.push(Fold { lobe, at: rng.range(0.58, 0.78), tilt: rng.jitter(0.5) });
                    }
                }
                View::Folded(folds)
            } else {
                View::Flat
            };
            let aspect = if view == View::Profile { model.aspect * 0.6 } else { model.aspect };
            (model.glyph(LEAF_ACCURACY, &view), aspect)
        }
        LeafForm::Compound { leaflets, spread_deg } => {
            let g = compound_glyph(&model, leaflets, spread_deg, LEAF_ACCURACY, species.fold_chance * 0.5, &mut rng);
            (g, model.aspect)
        }
    }
}

fn build_bank(seed: u64, species: &Species) -> Bank {
    let mut leaves = Vec::with_capacity(LEAF_BANK + species.leaf_glyphs.len());
    for i in 0..LEAF_BANK {
        let (glyph, aspect) = bank_leaf(seed, species, i);
        leaves.push(Variant { glyph, aspect, authored: false, frame: false });
    }
    for g in &species.leaf_glyphs {
        if let Ok(glyph) = g.leaf_glyph() {
            let aspect = (glyph.bbox.width() / glyph.bbox.height().max(1e-6)).clamp(0.3, 2.0);
            leaves.push(Variant { glyph, aspect, authored: true, frame: false });
        }
    }
    for g in &species.frame_glyphs {
        if let Ok(glyph) = g.leaf_glyph() {
            let aspect = (glyph.bbox.width() / glyph.bbox.height().max(1e-6)).clamp(0.1, 2.0);
            leaves.push(Variant { glyph, aspect, authored: true, frame: true });
        }
    }
    let mut frng = Rng::keyed(seed, &[0x666c_6f77]);
    let flower = species.flower.as_ref().map(|f| f.glyph(&mut frng));
    let bud = species.flower.as_ref().map(|f| f.bud(&mut frng));
    let authored = (0..leaves.len()).filter(|&i| leaves[i].authored && !leaves[i].frame).collect();
    let frame = (0..leaves.len()).filter(|&i| leaves[i].frame).collect();
    let procedural = (0..leaves.len()).filter(|&i| !leaves[i].authored).collect();
    let flower_glyphs = species
        .flower_glyphs
        .iter()
        .filter_map(|g| g.leaf_glyph().ok().map(|lg| (lg, g.kind != "side")))
        .collect();
    Bank { leaves, authored, frame, procedural, flower, bud, flower_glyphs }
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
    pub twiners: usize,
    pub vines: usize,
    /// Fraction of gap-fill candidates considered (1 = every one).
    pub fill_scale: f64,
    /// How far inside the band a leaf tip must stay, as a fraction of its
    /// length; the wave tier lets tips touch the rules.
    pub tip_slack: f64,
    /// Small mode: leaves are drawn from the frame set (or stretched to the
    /// species' frame aspect) and curled by `leaf_bend`, signed.
    pub small: bool,
    pub leaf_bend: f64,
    /// The main stem, flattened.
    stem_pts: Vec<Point>,
    /// Points on the stem and branches that gap-filled parts may attach to,
    /// bucketed in a grid for nearest-point queries.
    attach: Vec<Point>,
    /// When the plant reaches each attach point, in growth units.
    attach_time: Vec<f64>,
    attach_grid: HashMap<(i32, i32), Vec<usize>>,
    attach_cell: f64,
    bank: Rc<Bank>,
}

impl<'a> Grower<'a> {
    pub fn new(scene: &'a mut Scene, ring: Ring, style: &'a Style, species: &'a Species, seed: u64) -> Self {
        let w = ring.margins().mean();
        Self::with_width(scene, ring, style, species, seed, w)
    }

    /// A grower whose reference width is given rather than taken from the
    /// ring's margins, for regions that are not bands (see `panel`).
    pub fn with_width(scene: &'a mut Scene, ring: Ring, style: &'a Style, species: &'a Species, seed: u64, w: f64) -> Self {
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
            twiners: 0,
            vines: 0,
            fill_scale: 1.0,
            tip_slack: 0.12,
            small: false,
            leaf_bend: 0.0,
            stem_pts: Vec::new(),
            attach: Vec::new(),
            attach_time: Vec::new(),
            attach_grid: HashMap::new(),
            attach_cell: w / 4.0,
            bank,
        }
    }

    fn halo(&self) -> f64 {
        self.style.halo * self.w
    }

    /// Register attach points along a polyline the plant reaches at `t0`
    /// and travels at `pace` time units per pixel.
    fn add_attach(&mut self, pts: &[Point], t0: f64, pace: f64) {
        let times = cumulative(pts).into_iter().map(|s| t0 + pace * s).collect();
        self.add_attach_times(pts, times);
    }

    fn add_attach_times(&mut self, pts: &[Point], times: Vec<f64>) {
        for (p, t) in pts.iter().zip(times) {
            let idx = self.attach.len();
            self.attach.push(*p);
            self.attach_time.push(t);
            let key = ((p.x / self.attach_cell).floor() as i32, (p.y / self.attach_cell).floor() as i32);
            self.attach_grid.entry(key).or_default().push(idx);
        }
    }

    fn nearest_attach(&self, p: Point) -> Point {
        self.attach[self.nearest_attach_idx(p)]
    }

    /// When the plant reaches `p`: the time at the nearest attach point plus
    /// the distance from it.
    fn time_at(&self, p: Point) -> f64 {
        if self.attach.is_empty() {
            return 0.0;
        }
        let i = self.nearest_attach_idx(p);
        self.attach_time[i] + (p - self.attach[i]).hypot()
    }

    fn nearest_attach_idx(&self, p: Point) -> usize {
        let cell = self.attach_cell;
        let (cx, cy) = ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32);
        let mut best = 0;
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
                                best = i;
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
        // The stem grows both ways from its start and from halfway round, so
        // a point's time is set by its distance to the nearer origin.
        let along = cumulative(stem_pts);
        let total = *along.last().unwrap_or(&0.0);
        let stem_time = move |s: f64| STEM_PACE * s.min(total - s).min((s - total / 2.0).abs()).max(0.0);
        self.add_attach_times(stem_pts, along.iter().map(|s| stem_time(*s)).collect());
        self.stem_pts = stem_pts.to_vec();
        let sw = self.style.stem_width * self.w;
        self.thorns_along(stem_pts, |_| sw, stem_time, &[0x7468_6f72, 0]);
    }

    /// Curved thorns alternating along a polyline, drawn under the stem body.
    fn thorns_along(&mut self, pts: &[Point], width_at: impl Fn(f64) -> f64, time_at: impl Fn(f64) -> f64, key: &[u64]) {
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
            self.scene.set_anim(Anim::Grow { t0: time_at(s.s), dur: 2.0 * l, origin: root });
            self.scene.push(Layer::Branch, p, Some(Paint::Paper), Some(Stroke { paint: Paint::Ink, width: self.halo() * 2.0 }));
            side = -side;
        }
        self.scene.set_anim(Anim::Still);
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
        self.scene.set_anim(Anim::Draw { t0: self.time_at(from), dur: d.hypot() });
        self.scene.stroke(Layer::Branch, p.clone(), Paint::Ink, sw + 2.0 * self.halo());
        self.scene.stroke(Layer::Branch, p, Paint::Paper, sw);
        self.scene.set_anim(Anim::Still);
    }

    /// Draw a tapered branch, its thorns, and register it.
    pub fn draw_branch(&mut self, b: &Branch) {
        let (w0, w1) = (b.width0, b.width1);
        // The branch leaves the stem when the stem reaches its root, and
        // unfurls into its spiral.
        let t_root = self.time_at(b.pts[0]);
        let length = *cumulative(&b.pts).last().unwrap_or(&0.0);
        self.thorns_along(&b.pts, |u| w0 + (w1 - w0) * u, |s| t_root + s, &[0x7468_6f72, 1, b.key[0], b.key[1]]);
        self.scene.set_reveal(smooth_polyline(&b.pts), w0 + 4.0 * self.halo() + 2.0, t_root, length);
        let body = tapered_outline(&b.pts, |u| w0 + (w1 - w0) * u);
        self.scene.push(Layer::Branch, body, Some(Paint::Paper), Some(Stroke { paint: Paint::Ink, width: self.halo() * 2.0 }));
        let core = self.style.stem_core;
        let line = tapered_outline(&b.pts, |u| (w0 + (w1 - w0) * u) * core);
        self.scene.fill(Layer::Branch, line, Paint::Ink);
        self.scene.set_anim(Anim::Still);
        for (i, p) in b.pts.iter().enumerate() {
            let u = i as f64 / (b.pts.len() - 1).max(1) as f64;
            self.occ.add(*p, (w0 + (w1 - w0) * u) * 0.6);
        }
        self.add_attach(&b.pts, t_root, 1.0);
    }

    fn pick_variant(&self, rng: &mut Rng) -> usize {
        let bank = &self.bank;
        if !bank.authored.is_empty() && rng.chance(self.species.glyph_mix) {
            return bank.authored[rng.below(bank.authored.len())];
        }
        bank.procedural[rng.below(bank.procedural.len())]
    }

    /// Draw a placed leaf glyph with halo, veins and any turned-over part,
    /// opening from `base` over `len` worth of growth.
    fn paint_leaf(&mut self, glyph: LeafGlyph, base: Point, len: f64) {
        let halo = self.halo();
        self.scene.set_anim(Anim::Grow { t0: self.time_at(base), dur: OPEN_PACE * len, origin: base });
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
        for u in glyph.underside {
            // A turned lobe lies over the blade: paper with its own halo,
            // hatched to show it is the back of the leaf.
            self.scene.push(Layer::Foliage, u.fill, Some(Paint::Paper), Some(Stroke { paint: Paint::Ink, width: halo * 1.6 }));
            if !u.hatch.elements().is_empty() {
                self.scene.fill(Layer::Foliage, u.hatch, Paint::Ink);
            }
        }
        self.scene.set_anim(Anim::Still);
    }

    /// Register a second strand (see `stem::twins`) so leaves and fillers
    /// treat it as stem: they stay clear of it and may be stalked to it.
    pub fn register_twin(&mut self, pts: &[Point]) {
        let sw = self.style.stem_width * self.w;
        self.occ.add_polyline(pts, sw * 0.6);
        self.add_attach(pts, 0.0, STEM_PACE);
        self.thorns_along(pts, |_| sw, |s| STEM_PACE * s * 0.5, &[0x7468_6f72, 1]);
    }

    /// Leaf scale at `p` from the width of the nearest side's band relative
    /// to the mean width, softened so uneven borders stay coherent.
    fn local_scale(&self, p: Point) -> f64 {
        let o = self.ring.outer;
        let m = self.ring.margins();
        let d = [
            (p.y - o.y0, m.top),
            (o.y1 - p.y, m.bottom),
            (p.x - o.x0, m.left),
            (o.x1 - p.x, m.right),
        ];
        let local = d.iter().cloned().fold((f64::MAX, m.mean()), |best, c| if c.0 < best.0 { c } else { best }).1;
        (local / m.mean().max(1e-9)).powf(0.8).clamp(0.55, 1.5)
    }

    /// Try to grow a leaf from `base` along `dir`, up to `max_len` long.
    /// Returns the length used, or None if there was no room.
    pub fn try_leaf(&mut self, base: Point, dir: Vec2, max_len: f64, rng: &mut Rng) -> Option<f64> {
        // On a border of uneven width, leaves follow their band: smaller
        // where it narrows, larger where it widens.
        let max_len = if self.small { max_len } else { max_len * self.local_scale(base) };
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
        let slack = self.tip_slack;
        for _ in 0..5 {
            if self.ring.sdf(base + dir * len) <= -slack * len {
                break;
            }
            len *= 0.8;
        }
        if len < min_len || self.ring.sdf(base + dir * len) > -(slack * 0.8) * len {
            return None;
        }

        let bank = self.bank.clone();
        let (idx, mirror, twist, squash) = if self.small {
            // Frame leaves: long and narrow, sweeping along the wave. The
            // curl is given in world terms, so mirroring must not flip it.
            let idx = if !bank.frame.is_empty() {
                bank.frame[rng.below(bank.frame.len())]
            } else {
                self.pick_variant(rng)
            };
            let mirror = rng.chance(0.5);
            let aspect = bank.leaves[idx].aspect.max(1e-3);
            let squash = (self.species.frame_aspect / aspect).clamp(0.3, 1.0) * (1.0 - 0.15 * rng.f64());
            (idx, mirror, rng.jitter(self.species.twist * 0.5), squash)
        } else {
            let idx = self.pick_variant(rng);
            let mirror = rng.chance(self.species.mirror_chance);
            let twist = rng.jitter(self.species.twist);
            (idx, mirror, twist, 1.0 - self.species.foreshorten * rng.f64())
        };
        let variant = &bank.leaves[idx];
        let curled;
        let source = if self.small && self.leaf_bend.abs() > 1e-4 {
            curled = variant.glyph.bent(if mirror { -self.leaf_bend } else { self.leaf_bend });
            &curled
        } else {
            &variant.glyph
        };
        let glyph = source.placed_squashed(base, dir, len, mirror, twist, squash);
        self.paint_leaf(glyph, base, len);
        for (c, r) in LeafGlyph::discs(base, dir, len, variant.aspect) {
            self.occ.add(c, r);
        }
        self.leaves += 1;
        Some(len)
    }

    /// A flower of diameter `size` centred on `center`, stalked to `attach`.
    pub fn draw_flower(&mut self, attach: Point, center: Point, size: f64, rng: &mut Rng) -> bool {
        let bank = self.bank.clone();
        if !bank.flower_glyphs.is_empty() {
            let (g, face) = &bank.flower_glyphs[rng.below(bank.flower_glyphs.len())];
            // Open away from the stalk; at a scroll's end the stalk is too
            // close to tell, so open away from the page instead.
            let to = center - attach;
            let out = center - self.ring.inner.center();
            let up = if to.hypot() > 0.3 * size {
                to.normalize()
            } else if out.hypot() > 1e-9 {
                out.normalize()
            } else {
                Vec2::new(0.0, -1.0)
            };
            let mirror = rng.chance(0.5);
            let placed = if *face {
                // Centre on the pocket, any rotation; unit length is the radius.
                self.draw_stalk(attach, center, rng);
                let ang = rng.range(0.0, std::f64::consts::TAU);
                g.placed(center, Vec2::new(ang.cos(), ang.sin()), size * 0.5, mirror, 0.0)
            } else {
                // Side on: stalk to its base, opening away from the stem.
                let base = center - up * (size * 0.45);
                self.draw_stalk(attach, base, rng);
                g.placed(base, rotate(up, rng.jitter(0.25)), size * 0.9, mirror, 0.0)
            };
            let halo = self.halo();
            self.scene.set_anim(Anim::Grow { t0: self.time_at(center), dur: OPEN_PACE * size, origin: center });
            self.scene.push(Layer::Bloom, placed.outline, Some(Paint::Paper), Some(Stroke { paint: Paint::Ink, width: halo * 2.0 }));
            if !placed.veins.is_empty() {
                let mut v = BezPath::new();
                for p in &placed.veins {
                    v.extend(p.elements().iter().cloned());
                }
                self.scene.fill(Layer::Bloom, v, Paint::Ink);
            }
            self.scene.set_anim(Anim::Still);
            self.occ.add(center, size * 0.48);
            self.flowers += 1;
            return true;
        }
        let Some(flower) = &bank.flower else { return false };
        self.draw_stalk(attach, center, rng);
        let g = flower.placed(center, size * 0.5, rng.range(0.0, 6.283));
        let halo = self.halo();
        self.scene.set_anim(Anim::Grow { t0: self.time_at(center), dur: OPEN_PACE * size, origin: center });
        for p in g.petals {
            self.scene.push(Layer::Bloom, p, Some(Paint::Paper), Some(Stroke { paint: Paint::Ink, width: halo * 2.0 }));
        }
        self.scene.fill(Layer::Bloom, g.lines, Paint::Ink);
        self.scene.push(Layer::Bloom, g.center, Some(Paint::Paper), Some(Stroke { paint: Paint::Ink, width: halo * 1.6 }));
        self.scene.fill(Layer::Bloom, g.dots, Paint::Ink);
        self.scene.set_anim(Anim::Still);
        self.occ.add(center, size * 0.48);
        self.flowers += 1;
        true
    }

    /// A bud from `base` along `dir`.
    pub fn draw_bud(&mut self, base: Point, dir: Vec2, len: f64) -> bool {
        let bank = self.bank.clone();
        let Some(bud) = &bank.bud else { return false };
        let g = bud.placed(base, dir, len, false, 0.0);
        self.paint_leaf(g, base, len);
        self.occ.add(base + dir * (len * 0.5), len * 0.3);
        true
    }

    /// A grape cluster of length `len` centred on `center`, stalked to `attach`.
    pub fn draw_cluster(&mut self, attach: Point, center: Point, len: f64, rng: &mut Rng) -> bool {
        let Some(fruit) = &self.species.fruit else { return false };
        let cluster = fruit.cluster(attach, center, len, rng);
        let halo = self.halo();
        let sw = self.species.stalk_width * self.w;
        // The stalk draws out, then the bunch swells from its top.
        let t_attach = self.time_at(attach);
        let hang = (center - attach).hypot().max(1e-9);
        let top = center + (attach - center) * (0.5 * len / hang);
        let stalk_len = (top - attach).hypot();
        self.scene.set_anim(Anim::Draw { t0: t_attach, dur: stalk_len });
        self.scene.stroke(Layer::Branch, cluster.stalk.clone(), Paint::Ink, sw + 2.0 * halo);
        self.scene.stroke(Layer::Branch, cluster.stalk, Paint::Paper, sw);
        self.scene.set_anim(Anim::Grow { t0: t_attach + stalk_len, dur: OPEN_PACE * len, origin: top });
        self.scene.push(Layer::Foliage, cluster.bracts, Some(Paint::Paper), Some(Stroke { paint: Paint::Ink, width: halo * 2.0 }));
        let rb = cluster.berries.first().map(|b| b.radius).unwrap_or(1.0);
        if fruit.shade > 0.0 {
            // Shaded berries overlap: each needs its own halo, back to front.
            for (b, shade) in cluster.berries.iter().zip(cluster.shades.iter()) {
                self.scene.push(Layer::Foliage, b.to_path(0.05), Some(Paint::Paper), Some(Stroke { paint: Paint::Ink, width: halo * 2.0 }));
                self.scene.stroke(Layer::Foliage, shade.clone(), Paint::Ink, (fruit.shade * rb).max(0.5));
            }
        } else {
            // Plain berries can share one path; any that touch merge, as in a cut block.
            let mut all = BezPath::new();
            for b in &cluster.berries {
                all.extend(b.to_path(0.05).elements().iter().cloned());
            }
            self.scene.push(Layer::Foliage, all, Some(Paint::Paper), Some(Stroke { paint: Paint::Ink, width: halo * 2.0 }));
        }
        self.scene.set_anim(Anim::Still);
        self.occ.add(cluster.center, cluster.radius * 0.9);
        self.clusters += 1;
        true
    }

    /// A tendril from `attach` heading `dir`, coiling near `lead` away. It
    /// runs behind the foliage, so it seems to spring from under the leaves.
    pub fn draw_tendril(&mut self, attach: Point, dir: Vec2, lead: f64, radius: f64, rng: &mut Rng) {
        let sign = if rng.chance(0.5) { 1.0 } else { -1.0 };
        let turns = rng.range(1.0, 2.0);
        // About one in three is an S, bending against its own curl.
        let bend = if rng.chance(0.35) { -sign * 0.9 } else { sign * 0.6 };
        let pts = tendril(attach, dir, lead, radius, turns, sign, bend);
        let path = self.line_path(&pts);
        let tw = self.species.tendril_width * self.w;
        let length = *cumulative(&pts).last().unwrap_or(&0.0);
        self.scene.set_anim(Anim::Draw { t0: self.time_at(attach), dur: length });
        self.scene.stroke(Layer::Under, path.clone(), Paint::Ink, tw + 2.0 * self.halo());
        self.scene.stroke(Layer::Under, path, Paint::Paper, tw);
        self.scene.set_anim(Anim::Still);
        for p in pts.iter().skip(4) {
            self.occ.add(*p, tw);
        }
        self.tendrils += 1;
    }

    /// A smooth path through a dense polyline, thinned to what shows.
    fn line_path(&self, pts: &[Point]) -> BezPath {
        smooth_polyline(&simplify(pts, 0.006 * self.w))
    }

    /// Thin stems that leave the nearest stem and wander through the open
    /// ground, steering toward the most room, passing behind or in front of
    /// whatever they cross, until they run out of space and curl up. This is
    /// the lattice of fine stems that fills a Kelmscott ground.
    pub fn grow_vines(&mut self) {
        let density = self.species.vines;
        if density <= 0.0 || self.species.twine_width <= 0.0 || self.attach.is_empty() {
            return;
        }
        let w = self.w;
        let tw = self.species.twine_width * w;
        let halo = self.halo();
        let body = 0.5 * tw + halo;
        let step = 0.09 * w;
        let candidates = self.candidates(0x7669_6e65);
        for (i, &p) in candidates.iter().enumerate() {
            if self.occ.free_radius(p, 0.3 * w) < 0.05 * w {
                continue;
            }
            let mut rng = Rng::keyed(self.seed, &[0x7669_6e65, i as u64]);
            if !rng.chance(density) {
                continue;
            }
            let start = self.nearest_attach(p);
            let d = p - start;
            if d.hypot() < 1e-6 {
                continue;
            }
            let mut heading = d.normalize();
            let mut pos = start;
            let mut pts = vec![pos];
            let mut turn = 0.0;
            let mut travelled = 0.0;
            let max_len = w * rng.range(2.0, 4.0);
            // Vines pass behind leaves and fruit and show in the gaps between
            // them; only one that stays buried for a while gives up.
            let mut buried = 0;
            while travelled < max_len {
                // Look ahead along three headings and lean toward the most room.
                let mut best = (f64::MIN, 0.0);
                for k in -1i32..=1 {
                    let a = k as f64 * 0.42;
                    let probe = pos + rotate(heading, turn + a) * (2.5 * step);
                    let room = self.occ.free_radius(probe, 0.2 * w).min(-self.ring.sdf(probe)) - 0.02 * w * k.abs() as f64;
                    if room > best.0 {
                        best = (room, a);
                    }
                }
                turn = 0.7 * turn + 0.3 * (best.1 + rng.jitter(0.5));
                turn = turn.clamp(-0.5, 0.5);
                heading = rotate(heading, turn);
                let next = pos + heading * step;
                travelled += step;
                if self.ring.sdf(next) > -body {
                    break;
                }
                if self.occ.free_radius(next, 0.1 * w) < -0.05 * w {
                    buried += 1;
                    if buried > 5 {
                        break;
                    }
                } else {
                    buried = 0;
                }
                pos = next;
                pts.push(pos);
            }
            if travelled < 0.6 * w {
                continue;
            }
            while buried > 0 && pts.len() > 2 {
                pts.pop();
                buried -= 1;
            }
            pos = *pts.last().unwrap();
            // Finish in a curl where there is room, else a short hook.
            let sign = if turn >= 0.0 { 1.0 } else { -1.0 };
            let free = self.occ.free_radius(pos + heading * (0.1 * w), 0.2 * w);
            let radius = (free * 0.75).clamp(0.035 * w, self.species.tendril_radius.max(0.08) * w);
            let tail = tendril(pos, heading, 0.08 * w, radius, rng.range(0.9, 1.7), sign, sign * 0.5);
            pts.extend(tail.into_iter().skip(1));

            let layer = if rng.chance(0.45) { Layer::Over } else { Layer::Under };
            let path = self.line_path(&pts);
            let t0 = self.time_at(start);
            let length = *cumulative(&pts).last().unwrap_or(&0.0);
            self.scene.set_anim(Anim::Draw { t0, dur: length });
            self.scene.stroke(layer, path.clone(), Paint::Ink, tw + 2.0 * halo);
            self.scene.stroke(layer, path, Paint::Paper, tw);
            self.scene.set_anim(Anim::Still);
            for q in pts.iter().skip(2) {
                self.occ.add(*q, body + 0.04 * w);
            }
            self.add_attach(&pts, t0, 1.0);
            self.vines += 1;
        }
    }

    /// Thin stems winding round scroll branches and stretches of the main
    /// stem, each ending in a curl wherever there is room.
    pub fn grow_twiners(&mut self, stem: &Stem, branches: &[Branch]) {
        if self.species.twine_chance <= 0.0 || self.species.twine_width <= 0.0 {
            return;
        }
        self.grow_twiners_on(branches);
        let pitch = self.species.twine_pitch * self.w;
        let sw = self.style.stem_width * self.w;
        for (i, seg) in stem.segments().iter().enumerate() {
            let mut rng = Rng::keyed(self.seed, &[0x7477_696e, 9, i as u64]);
            if !rng.chance(self.species.twine_chance * 0.5) {
                continue;
            }
            let pts: Vec<Point> = sample_cubic(seg, self.w / 10.0).iter().map(|s| s.pos).collect();
            let total = polyline_samples(&pts).last().map(|s| s.s).unwrap_or(0.0);
            let s0 = total * rng.range(0.0, 0.3);
            self.twine(&pts, |_| 0.5 * sw, s0, total, pitch, &mut rng);
        }
    }

    /// Twiners on scroll branches only.
    pub fn grow_twiners_on(&mut self, branches: &[Branch]) {
        if self.species.twine_chance <= 0.0 || self.species.twine_width <= 0.0 {
            return;
        }
        let pitch = self.species.twine_pitch * self.w;
        for b in branches {
            let mut rng = Rng::keyed(self.seed, &[0x7477_696e, b.key[0], b.key[1], b.key[2]]);
            if !rng.chance(self.species.twine_chance) {
                continue;
            }
            let total = polyline_samples(&b.pts).last().map(|s| s.s).unwrap_or(0.0);
            let (w0, w1) = (b.width0, b.width1);
            self.twine(&b.pts, |u| 0.5 * (w0 + (w1 - w0) * u), 0.0, total * rng.range(0.45, 0.7), pitch, &mut rng);
        }
    }

    /// Wind a thin stem round `host` from arc length `s0` to near `s1`:
    /// a sine about the host's centreline whose rising crossings pass in
    /// front and falling ones behind, as a helix seen from the side. Then
    /// it breaks away and curls into the clearest space nearby.
    fn twine(&mut self, host: &[Point], half_width: impl Fn(f64) -> f64, s0: f64, s1: f64, pitch: f64, rng: &mut Rng) -> bool {
        let tw = self.species.twine_width * self.w;
        let halo = self.halo();
        let pitch = pitch * rng.range(0.85, 1.15);
        let samples = resample(host, pitch / 16.0);
        let Some(total) = samples.last().map(|s| s.s) else { return false };
        // End beside the host, at a peak of the wind.
        let span = s1.min(total) - s0;
        let winds = ((span / pitch - 0.25) * 2.0).floor() / 2.0;
        if winds < 0.5 {
            return false;
        }
        let end = s0 + (winds + 0.25) * pitch;
        let hand = if rng.chance(0.5) { 1.0 } else { -1.0 };
        let mut pts = Vec::new();
        let mut offs = Vec::new();
        for smp in samples.iter().filter(|s| s.s >= s0 && s.s <= end + 1e-6) {
            let amp = half_width(smp.s / total) + 0.5 * tw + 1.6 * halo;
            let ramp = ((smp.s - s0) / (pitch * 0.25)).min(1.0);
            let o = hand * ramp * (2.0 * std::f64::consts::PI * (smp.s - s0) / pitch).sin();
            let normal = Vec2::new(-smp.tangent.y, smp.tangent.x);
            pts.push(smp.pos + normal * (o * amp));
            offs.push(o);
        }
        if pts.len() < 8 {
            return false;
        }
        let wound = pts.len();

        // Break away on the side the wind ended, curling away from the host.
        let last = pts[wound - 1];
        let heading = (last - pts[wound - 3]).normalize();
        let host_end = samples.iter().filter(|s| s.s <= end + 1e-6).last().map(|s| s.pos).unwrap_or(last);
        let away = (last - host_end).normalize();
        let lean = if heading.cross(away) > 0.0 { 0.5 } else { -0.5 };
        let dir = rotate(heading, lean);
        let sign = if dir.cross(away) > 0.0 { 1.0 } else { -1.0 };
        let lead = self.w * rng.range(0.15, 0.3);
        let cap = self.species.tendril_radius.max(0.1) * self.w;
        let probe = last + dir * lead + away * (cap * 0.6);
        let free = self.occ.free_radius(probe, cap);
        let radius = (free * 0.8).min(cap);
        let tail = if radius > 0.04 * self.w {
            tendril(last, dir, lead, radius, rng.range(1.0, 1.8), sign, sign * 0.4)
        } else {
            tendril(last, dir, lead * 0.6, 0.04 * self.w, 0.6, sign, sign * 0.4)
        };
        pts.extend(tail.into_iter().skip(1));

        let path = smooth_polyline(&pts);
        // It winds on as the host reaches it.
        let t0 = self.time_at(pts[0]);
        let along = cumulative(&pts);
        self.scene.set_anim(Anim::Draw { t0, dur: *along.last().unwrap_or(&0.0) });
        self.scene.stroke(Layer::Under, path.clone(), Paint::Ink, tw + 2.0 * halo);
        self.scene.stroke(Layer::Under, path, Paint::Paper, tw);
        // Rising crossings come round in front of the host.
        for c in 1..wound - 1 {
            let rising = offs[c] <= 0.0 && offs[c + 1] > 0.0;
            if rising && offs[c + 1] - offs[c] > 0.0 && c >= 3 {
                let (a, b) = (c - 3, (c + 4).min(wound - 1));
                let piece = smooth_range(&pts, a, b);
                self.scene.set_anim(Anim::Draw { t0: t0 + along[a], dur: along[b] - along[a] });
                self.scene.stroke_butt(Layer::Over, piece.clone(), Paint::Ink, tw + 2.0 * halo);
                self.scene.stroke_butt(Layer::Over, piece, Paint::Paper, tw);
            }
        }
        self.scene.set_anim(Anim::Still);
        for p in pts.iter().skip(wound) {
            self.occ.add(*p, tw);
        }
        self.add_attach(&pts[wound..], t0 + along[wound], 1.0);
        self.twiners += 1;
        true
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

    /// The wave tier's foliage: in every bend of the stem one leaf grows
    /// from the stem into the bend and fills it, or, now and then, the
    /// species' accent (a bunch of fruit, a flower or a bud) hangs there
    /// instead. This is how Morris cut his narrow frames: no scrolls, a
    /// leaf a bend, alternating sides.
    pub fn grow_wave(&mut self, pockets: &[Pocket], stem_pts: &[Point], whole_border: bool) {
        let w = self.w;
        let samples = polyline_samples(stem_pts);
        let sp = self.species;
        let accent = sp.fruit.is_some() || sp.flower.is_some() || !sp.flower_glyphs.is_empty();
        let (slack0, small0) = (self.tip_slack, self.small);
        self.tip_slack = 0.01;
        self.small = true;
        for p in pockets {
            let mut rng = Rng::keyed(self.seed, &[p.key[0], p.key[1], 0x7761_7665]);
            // Leave the stem where it passes closest to the bend, a little
            // before or after, and point into the bend.
            let Some((ci, _)) = samples
                .iter()
                .enumerate()
                .map(|(i, s)| (i, (s.pos - p.center).hypot()))
                .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
            else {
                continue;
            };
            // The leaf grows from a little before the bend and lies along
            // the stem's travel, leaning into the bend just enough to fill
            // it: a long leaf in a narrow band runs nearly parallel.
            let step = w / 10.0;
            let back = ((0.2 + rng.range(0.0, 0.4)) * p.radius / step).round() as i64;
            let ai = (ci as i64 - back).rem_euclid(samples.len() as i64) as usize;
            let base = samples[ai].pos;
            let to_c = p.center - base;
            if to_c.hypot() < 1e-6 {
                continue;
            }
            let travel = samples[ai].tangent;
            let side = travel.cross(to_c).signum();
            let full = self.style.wave_tier_leaf * w;
            let len = full * rng.range(0.78, 1.0);
            // Lean across the band as far as the far edge allows, so the
            // leaf reaches from the stem to the opposite rule.
            let normal = rotate(travel, side * std::f64::consts::FRAC_PI_2);
            let mut avail = 0.0;
            while avail < 3.0 * w && self.ring.sdf(base + normal * (avail + 1.0)) <= 0.0 {
                avail += 1.0;
            }
            let angle = ((avail - 0.5) / len).clamp(0.15, 0.95).asin() * rng.range(0.85, 1.0);
            let dir = rotate(travel, side * angle);
            // The leaf curls the way the stem is turning, toward the bend.
            self.leaf_bend = -side * sp.frame_bend * rng.range(0.7, 1.1);

            if accent && rng.chance(self.style.wave_tier_accent) {
                let done = if sp.fruit.is_some() {
                    let len = (sp.fruit_size * w * 1.3).min(1.9 * p.radius);
                    len > 0.3 * w && self.draw_cluster(base, p.center, len, &mut rng)
                } else {
                    let size = (sp.flower_size * w * 1.2).min(1.8 * p.radius);
                    size > 0.3 * w && self.draw_flower(base, p.center, size, &mut rng)
                };
                if done {
                    continue;
                }
            }
            // A shorter companion springs from the other side of the stem a
            // little further on, so the frame reads as a run of overlapping
            // fronds rather than a leaf here and a leaf there.
            if self.style.wave_tier_pairs > 0.0 && rng.chance(self.style.wave_tier_pairs) {
                let ahead = (0.5 * len / step).round() as i64;
                let bi = (ai as i64 + ahead).rem_euclid(samples.len() as i64) as usize;
                let b_base = samples[bi].pos;
                let b_travel = samples[bi].tangent;
                let b_len = len * rng.range(0.6, 0.8);
                let b_normal = rotate(b_travel, -side * std::f64::consts::FRAC_PI_2);
                let mut b_avail = 0.0;
                while b_avail < 3.0 * w && self.ring.sdf(b_base + b_normal * (b_avail + 1.0)) <= 0.0 {
                    b_avail += 1.0;
                }
                let b_angle = ((b_avail - 0.5) / b_len).clamp(0.15, 0.95).asin() * rng.range(0.8, 1.0);
                self.leaf_bend = side * sp.frame_bend * rng.range(0.7, 1.1);
                self.try_leaf(b_base, rotate(b_travel, -side * b_angle), b_len, &mut rng);
                self.leaf_bend = -side * sp.frame_bend * rng.range(0.7, 1.1);
            }
            if self.try_leaf(base, dir, len, &mut rng).is_none() {
                // No room at full size: a bud or a small leaf in the bend.
                let len = (1.6 * p.radius).min(0.8 * w);
                let dir = rotate(travel, side * 0.7);
                if !(sp.flower.is_some() && rng.chance(sp.bud_chance.max(0.3)) && self.draw_bud(base, dir, len)) {
                    self.try_leaf(base, dir, len, &mut rng);
                }
            }
        }
        // A narrow frame holds a few small curls between its leaves, not
        // the lattice of a wide border.
        self.leaf_bend = 0.0;
        if whole_border {
            self.fill_scale = self.style.wave_tier_fill;
        } else {
            // Only some sides were framed this way: the rest of the border
            // keeps its own rules.
            self.tip_slack = slack0;
            self.small = small0;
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
        self.fill_gaps_passes(0..4);
    }

    /// Jittered grid points over the band in a shuffled order keyed by `key`.
    fn candidates(&self, key: u64) -> Vec<Point> {
        let w = self.w;
        let cell = w / 6.0;
        let bounds = self.ring.outer;
        let mut candidates = Vec::new();
        let mut rng = Rng::keyed(self.seed, &[key]);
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
        candidates
    }

    /// Run gap-fill passes: 0 leaves, 1 fruit or flowers, 2 and 3 tendrils
    /// or buds, from large voids to small.
    pub fn fill_gaps_passes(&mut self, passes: std::ops::Range<usize>) {
        let w = self.w;
        let candidates = self.candidates(0x6669_6c6c);
        let leaf = self.species.leaf_size * w;
        let small = self.species.tendril_min * w;
        let thresholds = [0.22 * w, 0.14 * w, 0.095 * w, small.min(0.095 * w)];
        let caps = [0.32 * w, 0.24 * w, 0.2 * w, 0.14 * w];
        for pass in passes {
            for (i, &p) in candidates.iter().enumerate() {
                let free = self.occ.free_radius(p, caps[pass]);
                if free < thresholds[pass] {
                    continue;
                }
                let mut r = Rng::keyed(self.seed, &[0x6669_6c6c, pass as u64, i as u64]);
                if self.fill_scale < 1.0 && !r.chance(self.fill_scale) {
                    continue;
                }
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
                        } else if (self.species.flower.is_some() || !self.species.flower_glyphs.is_empty())
                            && free > 0.18 * w
                            && r.chance(self.species.gap_flower_chance)
                        {
                            let size = (self.species.flower_size * w * r.range(0.7, 1.0)).min(2.0 * free);
                            if size > 0.22 * w {
                                self.draw_flower(a, p, size, &mut r);
                            }
                        }
                    }
                    _ => {
                        if self.species.tendrils {
                            let radius = (self.species.tendril_radius * w).min(free * 0.85);
                            if pass == 3 && radius < 0.035 * w {
                                continue;
                            }
                            let lead = (dist - radius).max(0.05 * w);
                            self.draw_tendril(a, dir, lead, radius, &mut r);
                        } else if pass == 2 && self.species.flower.is_some() && r.chance(self.species.bud_chance) {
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
