//! Parametric leaf: a polar outline with lobes, hooked teeth and a basal
//! notch, kept as a polyline so every tooth stays sharp; a branching system
//! of tapered veins; and optional turned-over lobes or a side-on view, the
//! way Morris drew them. Unit frame: base at the origin, tip at (0, 1).
//!
//! Each leaf is an individual: its lobes differ in length and angle, its
//! sinuses in depth, and its teeth in size, so no two leaves match.

use crate::curve::{rotate, simplify, tapered_outline};
use crate::rng::{key, Rng};
use kurbo::{Affine, BezPath, Point, Rect, Shape, Vec2};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LeafModel {
    /// 1 = simple ovate leaf; 3 or 5 = lobed.
    pub lobes: u32,
    /// How deep the sinuses cut, 0 = entire margin, 1 = to the centre.
    pub lobe_depth: f64,
    /// Angular width of each sinus cut, radians.
    pub sinus_width: f64,
    /// Tooth depth as a fraction of radius.
    pub serration: f64,
    /// Teeth around the whole outline.
    pub serration_freq: f64,
    /// Share of each tooth taken by its short, steep edge (0.5 = symmetric).
    /// Teeth hook toward the tip of their lobe.
    pub tooth_sharp: f64,
    /// Basal notch depth where the petiole joins.
    pub notch: f64,
    /// Extra radius at each lobe apex, giving pointed tips.
    pub lobe_point: f64,
    /// Growth of the base radius toward the tip (0 = round, >0 = egg-shaped).
    pub tip_bias: f64,
    /// Width scale relative to length.
    pub aspect: f64,
    /// Midrib width at the base as a fraction of leaf length.
    pub vein_width: f64,
    /// Secondary veinlets per primary vein (or per side of the midrib on a
    /// simple leaf).
    pub veinlets: u32,
    /// How much lobes differ from one another in length, angle and sinus
    /// depth (0 = perfectly symmetric).
    pub asymmetry: f64,
    /// How much teeth differ in size, 0..1.
    pub tooth_jitter: f64,
    /// This leaf's own draw of lobe and tooth variation; set by `jittered`.
    #[serde(skip)]
    pub individual: Individual,
}

/// Per-leaf variation, drawn once per leaf.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Individual {
    /// Length scale per lobe, tip lobe first, anticlockwise.
    pub lobe_scale: Vec<f64>,
    /// Angular shift per lobe, radians.
    pub lobe_shift: Vec<f64>,
    /// Depth scale per sinus; sinus k lies between lobe k and lobe k+1.
    pub sinus_scale: Vec<f64>,
    pub tooth_seed: u64,
}

impl Default for LeafModel {
    fn default() -> Self {
        LeafModel::grape()
    }
}

/// A turned-over lobe: the part of `lobe` beyond a crease is reflected
/// across it, so it lies on the blade showing its underside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fold {
    /// Which lobe, 0 = the tip lobe, then anticlockwise.
    pub lobe: usize,
    /// Crease position along the lobe axis, 0 = leaf centre, 1 = lobe tip.
    pub at: f64,
    /// Tilt of the crease away from square to the lobe axis, radians.
    pub tilt: f64,
}

/// How a leaf is seen.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum View {
    /// Face on, optionally with turned lobes.
    #[default]
    Flat,
    Folded(Vec<Fold>),
    /// Side on: folded along the midrib so only one half shows.
    Profile,
}

impl LeafModel {
    pub fn grape() -> Self {
        LeafModel {
            lobes: 5,
            lobe_depth: 0.34,
            sinus_width: 0.17,
            serration: 0.085,
            serration_freq: 38.0,
            tooth_sharp: 0.24,
            notch: 0.3,
            lobe_point: 0.1,
            tip_bias: 0.3,
            aspect: 0.92,
            vein_width: 0.024,
            veinlets: 3,
            asymmetry: 0.22,
            tooth_jitter: 0.5,
            individual: Individual::default(),
        }
    }

    /// A rose leaflet: simple, ovate, finely toothed.
    pub fn ovate() -> Self {
        LeafModel {
            lobes: 1,
            lobe_depth: 0.0,
            sinus_width: 0.3,
            serration: 0.055,
            serration_freq: 26.0,
            tooth_sharp: 0.28,
            notch: 0.04,
            lobe_point: 0.14,
            tip_bias: 0.12,
            aspect: 0.58,
            vein_width: 0.03,
            veinlets: 4,
            asymmetry: 0.1,
            tooth_jitter: 0.35,
            individual: Individual::default(),
        }
    }

    /// A sibling of this leaf: same species, different individual.
    pub fn jittered(&self, rng: &mut Rng, amount: f64) -> LeafModel {
        let j = |rng: &mut Rng, v: f64| v * (1.0 + rng.jitter(amount));
        let k = self.lobes.max(1) as usize;
        let a = self.asymmetry;
        let mut m = LeafModel {
            lobe_depth: j(rng, self.lobe_depth).clamp(0.0, 0.9),
            sinus_width: j(rng, self.sinus_width).clamp(0.08, 1.2),
            serration: j(rng, self.serration),
            notch: j(rng, self.notch).clamp(0.0, 0.95),
            lobe_point: j(rng, self.lobe_point),
            tip_bias: j(rng, self.tip_bias),
            aspect: j(rng, self.aspect).max(0.2),
            ..self.clone()
        };
        m.individual = Individual {
            lobe_scale: (0..k).map(|i| 1.0 + rng.jitter(if i == 0 { a * 0.5 } else { a })).collect(),
            lobe_shift: (0..k).map(|i| rng.jitter(if i == 0 { a * 0.3 } else { a * 0.6 })).collect(),
            sinus_scale: (0..k).map(|_| (1.0 + rng.jitter(a * 1.6)).max(0.25)).collect(),
            tooth_seed: rng.next_u64(),
        };
        m
    }

    fn wrap(x: f64, period: f64) -> f64 {
        let r = x.rem_euclid(period);
        if r > period / 2.0 { r - period } else { r }
    }

    fn period(&self) -> f64 {
        2.0 * PI / self.lobes.max(1) as f64
    }

    /// Angle of lobe `k`'s apex before its individual shift.
    fn apex_angle(&self, k: usize) -> f64 {
        PI / 2.0 + self.period() * k as f64
    }

    /// Angle of lobe `k`'s apex on this individual.
    pub fn lobe_angle(&self, k: usize) -> f64 {
        self.apex_angle(k) + self.individual.lobe_shift.get(k).copied().unwrap_or(0.0)
    }

    /// Blend per-lobe values smoothly around the outline. `offset` moves the
    /// centres from the lobe apexes (0) to the sinuses (half a period).
    fn blend(&self, phi: f64, vals: &[f64], default: f64, offset: f64) -> f64 {
        if vals.is_empty() {
            return default;
        }
        let sigma = self.period() * 0.4;
        let (mut num, mut den) = (0.0, 0.0);
        for (k, v) in vals.iter().enumerate() {
            let d = Self::wrap(phi - self.apex_angle(k) - offset, 2.0 * PI);
            let w = (-(d / sigma).powi(2)).exp() + 1e-12;
            num += w * v;
            den += w;
        }
        num / den
    }

    /// A stable value in [-1, 1) for one tooth.
    fn tooth_noise(&self, lobe: i64, side: u64, j: i64) -> f64 {
        let h = key(self.individual.tooth_seed, &[lobe as u64, side, j as u64]);
        ((h >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
    }

    /// Raw polar radius before normalisation.
    fn radius(&self, phi: f64) -> f64 {
        let ind = &self.individual;
        let k = self.lobes.max(1) as f64;
        let period = self.period();
        // Lobe features are laid out on a warped angle so each lobe can lean.
        let q = phi - self.blend(phi, &ind.lobe_shift, 0.0, 0.0);
        let base = 0.5 * (1.0 + self.tip_bias * phi.sin()) * self.blend(phi, &ind.lobe_scale, 1.0, 0.0);

        let rel = Self::wrap(q - PI / 2.0 - period / 2.0, period);
        let sinus = if self.lobes > 1 { (-(rel / self.sinus_width).powi(2)).exp() } else { 0.0 };
        let depth = self.lobe_depth * self.blend(phi, &ind.sinus_scale, 1.0, period / 2.0);
        let dphi = Self::wrap(phi + PI / 2.0, 2.0 * PI);
        let notch_w = self.sinus_width * 1.3;
        let notch_bump = (-(dphi / notch_w).powi(2)).exp();
        let cut = (depth * sinus).min(0.95).max(self.notch * notch_bump);
        let rel_lobe = Self::wrap(q - PI / 2.0, period);
        let apex = (-(rel_lobe / (self.sinus_width * 1.1)).powi(2)).exp();
        let point = 1.0 + self.lobe_point * apex * (1.0 - notch_bump);

        // Teeth counted out from each lobe apex, so a tooth sits on every
        // tip and each hooks toward its own lobe tip.
        let teeth_per_half = (self.serration_freq / (2.0 * k)).max(1.0);
        let x = rel_lobe.abs() / (period / 2.0) * teeth_per_half;
        let j = x.floor();
        let t = x - j;
        let gradual = (1.0 - self.tooth_sharp).clamp(0.05, 0.95);
        let saw = if t < gradual { 1.0 - t / gradual } else { (t - gradual) / (1.0 - gradual) };
        let lobe_idx = ((q - PI / 2.0) / period).round() as i64;
        let side = (rel_lobe >= 0.0) as u64;
        let amp = self.serration * (1.0 + self.tooth_jitter * self.tooth_noise(lobe_idx.rem_euclid(k as i64), side, j as i64)).max(0.15);
        let mask = 1.0 - sinus.max(notch_bump);
        let teeth = 1.0 + amp * (saw - 0.5) * 2.0 * mask;
        base * (1.0 - cut) * point * teeth
    }

    fn raw_point(&self, phi: f64) -> Point {
        let r = self.radius(phi);
        Point::new(r * phi.cos() * self.aspect, r * phi.sin())
    }

    fn outline_fn(&self) -> LeafOutline<'_> {
        // Normalise on the un-notched egg so the notch depth does not change
        // the leaf's overall size; the notch bottom is the base point.
        let base = self.raw_point(-PI / 2.0);
        let uncut = LeafModel { notch: 0.0, lobe_depth: 0.0, serration: 0.0, lobe_point: 0.0, ..self.clone() };
        let height = (uncut.raw_point(PI / 2.0).y - uncut.raw_point(-PI / 2.0).y).max(1e-6);
        LeafOutline { model: self, offset: Vec2::new(0.0, -base.y), scale: 1.0 / height }
    }

    /// The exact outline as a dense polyline, starting at the base.
    pub fn raw_outline(&self, samples: usize) -> Vec<Point> {
        let f = self.outline_fn();
        (0..samples).map(|i| f.pt(-PI / 2.0 + 2.0 * PI * i as f64 / samples as f64)).collect()
    }

    /// Vein centrelines with (points, base width, tip width). Veinlets have
    /// a zero tip width and are drawn as plain strokes.
    fn vein_lines(&self, outline_fn: &LeafOutline) -> Vec<(Vec<Point>, f64, f64)> {
        let vw = self.vein_width;
        let mut veins: Vec<(Vec<Point>, f64, f64)> = Vec::new();
        let curve = |a: Point, b: Point, bow: f64, n: usize| -> Vec<Point> {
            let d = b - a;
            let side = Vec2::new(-d.y, d.x) * bow;
            (0..=n)
                .map(|i| {
                    let u = i as f64 / n as f64;
                    a + d * u + side * (4.0 * u * (1.0 - u))
                })
                .collect()
        };
        let veinlets_on = |veins: &mut Vec<(Vec<Point>, f64, f64)>, along: &[Point], count: u32, len: f64, w: f64, start: f64| {
            let n = along.len();
            for i in 0..count {
                let u = start + (1.0 - start - 0.12) * i as f64 / count.max(1) as f64;
                let idx = ((n - 1) as f64 * u).round() as usize;
                let p = along[idx.min(n - 1)];
                let t = (along[(idx + 1).min(n - 1)] - along[idx.saturating_sub(1)]).normalize();
                for side in [1.0, -1.0] {
                    let dir = Vec2::new(t.x * 0.72 - side * t.y * 0.69, t.y * 0.72 + side * t.x * 0.69);
                    let l = len * (1.0 - 0.45 * u);
                    veins.push((curve(p, p + dir * l, 0.08 * side, 2), w, 0.0));
                }
            }
        };

        // Midrib runs to the (possibly leaning) tip.
        let tip = outline_fn.pt(self.lobe_angle(0));
        let rib = curve(Point::new(0.0, 0.03), Point::new(tip.x * 0.92, tip.y * 0.92), 0.01, 4);
        if self.lobes > 1 {
            let k = self.lobes as usize;
            let junction = Point::new(0.0, 0.15);
            veins.push((rib.clone(), vw * 1.6, vw * 0.35));
            for i in 1..k {
                let target = outline_fn.pt(self.lobe_angle(i));
                let end = junction + (target - junction) * 0.86;
                let bow = if end.x < 0.0 { -0.06 } else { 0.06 };
                let line = curve(junction, end, bow, 3);
                veinlets_on(&mut veins, &line, self.veinlets, 0.16 * self.aspect.max(0.7), vw * 0.6, 0.3);
                veins.push((line, vw * 1.15, vw * 0.3));
            }
            let upper: Vec<Point> = rib.iter().filter(|p| p.y > 0.3).cloned().collect();
            if upper.len() > 2 {
                veinlets_on(&mut veins, &upper, self.veinlets, 0.14 * self.aspect.max(0.7), vw * 0.6, 0.2);
            }
        } else {
            veins.push((rib.clone(), vw * 1.5, vw * 0.3));
            veinlets_on(&mut veins, &rib, self.veinlets, 0.36 * self.aspect, vw * 0.7, 0.14);
        }
        veins
    }

    /// Turn lobe `fold.lobe` over at its crease. Updates the blade outline
    /// and veins in place and returns the turned part, or None when the
    /// crease does not cleanly cross the lobe.
    fn turn_lobe(&self, poly: &mut Vec<Point>, lines: &mut Vec<(Vec<Point>, f64, f64)>, fold: &Fold, f: &LeafOutline) -> Option<Underside> {
        let k = self.lobes.max(1) as usize;
        let lobe = fold.lobe % k;
        let tip = f.pt(self.lobe_angle(lobe));
        let centre = if k > 1 { Point::new(0.0, 0.15) } else { Point::new(0.0, 0.05) };
        let axis = tip - centre;
        if axis.hypot() < 1e-6 {
            return None;
        }
        let a = axis.normalize();
        let p0 = centre + axis * fold.at;
        let n = rotate(a, fold.tilt);
        let half_sector = if k > 1 { self.period() * 0.5 } else { PI };
        let side = |p: Point| (p - p0).dot(n);
        let beyond = |p: Point| {
            let v = p - centre;
            side(p) > 0.0 && v.hypot() > 1e-9 && v.normalize().dot(a).clamp(-1.0, 1.0).acos() < half_sector
        };

        let count = poly.len();
        let ai = (0..count).min_by(|&i, &j| (poly[i] - tip).hypot2().partial_cmp(&(poly[j] - tip).hypot2()).unwrap())?;
        if !beyond(poly[ai]) {
            return None;
        }
        let (mut i0, mut i1, mut steps) = (ai, ai, 0);
        while beyond(poly[(i0 + count - 1) % count]) && steps < count {
            i0 = (i0 + count - 1) % count;
            steps += 1;
        }
        while beyond(poly[(i1 + 1) % count]) && steps < count {
            i1 = (i1 + 1) % count;
            steps += 1;
        }
        if steps + 3 >= count {
            return None;
        }
        let keep = |p: Point| !beyond(p);
        let ca = crossing(poly[(i0 + count - 1) % count], poly[i0], &keep);
        let cb = crossing(poly[i1], poly[(i1 + 1) % count], &keep);
        // A run cut off by the lobe's sector rather than the crease would
        // tear the leaf; leave that lobe flat.
        if side(ca).abs() > 0.02 || side(cb).abs() > 0.02 {
            return None;
        }

        let mut run = Vec::new();
        let mut i = i0;
        loop {
            run.push(poly[i]);
            if i == i1 {
                break;
            }
            i = (i + 1) % count;
        }
        let mut front = vec![cb];
        let mut i = (i1 + 1) % count;
        while i != i0 {
            front.push(poly[i]);
            i = (i + 1) % count;
        }
        front.push(ca);

        // Reflect across the crease, then foreshorten toward it: the lobe
        // curls over rather than lying flat. The crease edge becomes a
        // rounded roll standing a little proud of the cut.
        let mirror = |p: Point| {
            let m = p - n * (2.0 * side(p));
            m - n * (side(m) * (1.0 - CURL_DEPTH))
        };
        let mut flap = vec![mirror(ca)];
        flap.extend(run.iter().map(|p| mirror(*p)));
        flap.push(mirror(cb));
        let crease = (cb - ca).hypot();
        for q in 1..8 {
            let t = q as f64 / 8.0;
            flap.push(cb + (ca - cb) * t + n * (0.14 * crease * (PI * t).sin()));
        }
        let far = run.iter().cloned().max_by(|a, b| side(*a).partial_cmp(&side(*b)).unwrap()).unwrap_or(tip);
        let flap_tip = mirror(far);

        *lines = lines
            .iter()
            .filter_map(|(l, w0, w1)| {
                let kept = clip_polyline(l, keep);
                (kept.len() >= 2).then(|| (kept, *w0, *w1))
            })
            .collect();
        *poly = front;

        let hatch = ribs(ca, cb, flap_tip, n, crease, 0.024);
        Some(Underside { fill: polygon_path(&simplify_closed(&flap, 0.004)), hatch })
    }

    /// Build the unit-frame glyph. `accuracy` is the outline tolerance.
    pub fn glyph(&self, accuracy: f64, view: &View) -> LeafGlyph {
        let f = self.outline_fn();
        let mut lines = self.vein_lines(&f);
        let mut poly = self.raw_outline(960);
        let mut undersides = Vec::new();

        match view {
            View::Flat => {}
            View::Folded(folds) => {
                for fold in folds {
                    if let Some(u) = self.turn_lobe(&mut poly, &mut lines, fold, &f) {
                        undersides.push(u);
                    }
                }
            }
            View::Profile => {
                // Folded nearly shut along the midrib and seen side on: the
                // near half opens toward us, the far half shows only as a
                // sliver of teeth beyond the midrib, and the whole leaf bows.
                let fold = |p: Point| {
                    let x = if p.x >= 0.0 { p.x * 1.3 } else { p.x * 0.2 };
                    Point::new(x - 0.07 * (PI * p.y.clamp(0.0, 1.0)).sin(), p.y)
                };
                poly = poly.into_iter().map(fold).collect();
                lines = lines
                    .iter()
                    .filter_map(|(l, w0, w1)| {
                        let kept = clip_polyline(l, |p| p.x >= -0.01);
                        (kept.len() >= 2).then(|| (kept.into_iter().map(fold).collect(), *w0, *w1))
                    })
                    .collect();
            }
        }

        let outline = polygon_path(&simplify_closed(&poly, accuracy * 0.6));
        let mut veins = Vec::new();
        let mut detail = BezPath::new();
        let mut line_width: f64 = 0.0;
        for (pts, w0, w1) in &lines {
            if *w1 > 0.0 {
                veins.push(tapered_outline(pts, |u| w0 + (w1 - w0) * u));
            } else {
                detail.move_to(pts[0]);
                for p in &pts[1..] {
                    detail.line_to(*p);
                }
                line_width = line_width.max(*w0 * 0.8);
            }
        }
        let bbox = outline.bounding_box();
        LeafGlyph { outline, veins, lines: detail, line_width, underside: undersides, bbox }
    }
}

/// How far a turned lobe reaches back over the blade, as a fraction of a
/// flat fold; less than 1 reads as a curl seen in perspective.
const CURL_DEPTH: f64 = 0.6;

/// Ribs on the back of a turned lobe: tapered ink lines fanning from the
/// rolled crease toward the lobe's tip.
fn ribs(ca: Point, cb: Point, tip: Point, n: Vec2, crease: f64, width: f64) -> BezPath {
    let mut out = BezPath::new();
    let count = ((crease / 0.07) as usize).clamp(2, 5);
    for i in 0..count {
        let f = (i as f64 + 0.5) / count as f64;
        let start = ca + (cb - ca) * f + n * (0.08 * crease * (PI * f).sin());
        let reach = 0.72 - 0.25 * (2.0 * f - 1.0).abs();
        let end = start + (tip - start) * reach;
        let pts: Vec<Point> = (0..=3).map(|q| start.lerp(end, q as f64 / 3.0)).collect();
        out.extend(tapered_outline(&pts, |u| width * (1.0 - 0.85 * u)).elements().iter().cloned());
    }
    out
}

/// A closed polygon as straight segments.
fn polygon_path(pts: &[Point]) -> BezPath {
    let mut p = BezPath::new();
    if let Some((first, rest)) = pts.split_first() {
        p.move_to(*first);
        for q in rest {
            p.line_to(*q);
        }
        p.close_path();
    }
    p
}

fn simplify_closed(pts: &[Point], tol: f64) -> Vec<Point> {
    if pts.len() < 4 {
        return pts.to_vec();
    }
    let mut ring = pts.to_vec();
    ring.push(pts[0]);
    let mut out = simplify(&ring, tol);
    out.pop();
    out
}

/// Keep the leading run of an open polyline satisfying `keep`.
fn clip_polyline(pts: &[Point], keep: impl Fn(Point) -> bool) -> Vec<Point> {
    let mut out = Vec::new();
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if keep(a) {
            out.push(a);
            if !keep(b) {
                out.push(crossing(a, b, &keep));
                break;
            }
        } else if keep(b) {
            out.push(crossing(a, b, &keep));
        }
    }
    if let Some(last) = pts.last() {
        if keep(*last) && out.last() != Some(last) {
            out.push(*last);
        }
    }
    out
}

/// Bisect for the boundary between a kept and a dropped point.
fn crossing(a: Point, b: Point, keep: &impl Fn(Point) -> bool) -> Point {
    let (mut lo, mut hi) = if keep(a) { (a, b) } else { (b, a) };
    for _ in 0..12 {
        let m = lo.midpoint(hi);
        if keep(m) { lo = m } else { hi = m }
    }
    lo.midpoint(hi)
}

struct LeafOutline<'a> {
    model: &'a LeafModel,
    offset: Vec2,
    scale: f64,
}

impl LeafOutline<'_> {
    fn pt(&self, phi: f64) -> Point {
        let p = self.model.raw_point(phi) + self.offset;
        Point::new(p.x * self.scale, p.y * self.scale)
    }
}

/// Map every point of a path through `f`.
fn map_path(p: &BezPath, f: &impl Fn(Point) -> Point) -> BezPath {
    use kurbo::PathEl::*;
    BezPath::from_vec(
        p.elements()
            .iter()
            .map(|e| match *e {
                MoveTo(a) => MoveTo(f(a)),
                LineTo(a) => LineTo(f(a)),
                QuadTo(a, b) => QuadTo(f(a), f(b)),
                CurveTo(a, b, c) => CurveTo(f(a), f(b), f(c)),
                ClosePath => ClosePath,
            })
            .collect(),
    )
}

/// A turned-over part of a leaf.
#[derive(Clone, Debug)]
pub struct Underside {
    /// Paper, drawn over the blade with its own halo.
    pub fill: BezPath,
    /// Ink hatching across it.
    pub hatch: BezPath,
}

/// A leaf ready to be placed. In the unit frame until `placed` is called.
#[derive(Clone, Debug)]
pub struct LeafGlyph {
    /// Paper fill with an ink halo. May hold several closed subpaths.
    pub outline: BezPath,
    /// Ink-filled tapered vein polygons.
    pub veins: Vec<BezPath>,
    /// Ink-stroked detail lines.
    pub lines: BezPath,
    pub line_width: f64,
    pub underside: Vec<Underside>,
    pub bbox: Rect,
}

impl LeafGlyph {
    pub fn transformed(&self, a: Affine) -> LeafGlyph {
        let outline = a * self.outline.clone();
        LeafGlyph {
            bbox: outline.bounding_box(),
            outline,
            veins: self.veins.iter().map(|v| a * v.clone()).collect(),
            lines: a * self.lines.clone(),
            line_width: self.line_width * a.as_coeffs()[0].hypot(a.as_coeffs()[1]),
            underside: self.underside.iter().map(|u| Underside { fill: a * u.fill.clone(), hatch: a * u.hatch.clone() }).collect(),
        }
    }

    /// Curl the leaf's axis into an arc, in the unit frame: a leaf whose
    /// axis runs (0,0) to (0,1) turns through `turn` radians over its
    /// length, toward +x when `turn` is positive. Morris's frame leaves
    /// sweep along the wave they grow from rather than standing stiff.
    pub fn bent(&self, turn: f64) -> LeafGlyph {
        if turn.abs() < 1e-4 {
            return self.clone();
        }
        let r = 1.0 / turn;
        let f = move |p: Point| {
            let a = turn * p.y;
            Point::new(r - (r - p.x) * a.cos(), (r - p.x) * a.sin())
        };
        let outline = map_path(&self.outline, &f);
        LeafGlyph {
            bbox: outline.bounding_box(),
            outline,
            veins: self.veins.iter().map(|v| map_path(v, &f)).collect(),
            lines: map_path(&self.lines, &f),
            line_width: self.line_width,
            underside: self.underside.iter().map(|u| Underside { fill: map_path(&u.fill, &f), hatch: map_path(&u.hatch, &f) }).collect(),
        }
    }

    /// Transform to the world: base at `base`, axis along `dir`, length `len`.
    /// `mirror` flips the leaf across its axis; `shear` twists it.
    pub fn placed(&self, base: Point, dir: Vec2, len: f64, mirror: bool, shear: f64) -> LeafGlyph {
        self.placed_squashed(base, dir, len, mirror, shear, 1.0)
    }

    /// As `placed`, with the width scaled by `squash` so the leaf reads as
    /// turned on its axis.
    pub fn placed_squashed(&self, base: Point, dir: Vec2, len: f64, mirror: bool, shear: f64, squash: f64) -> LeafGlyph {
        let angle = dir.atan2() - PI / 2.0;
        let sx = if mirror { -len } else { len } * squash;
        let a = Affine::translate(base.to_vec2()) * Affine::rotate(angle) * Affine::skew(shear, 0.0) * Affine::scale_non_uniform(sx, len);
        self.transformed(a)
    }

    /// Occupancy discs for a placed leaf of length `len` along `dir`.
    pub fn discs(base: Point, dir: Vec2, len: f64, aspect: f64) -> [(Point, f64); 2] {
        let r = 0.3 * len * aspect.max(0.6);
        [(base + dir * (0.38 * len), r), (base + dir * (0.72 * len), r * 0.9)]
    }

    /// Append another glyph's geometry (used to compose compound leaves).
    pub fn append(&mut self, other: &LeafGlyph) {
        self.outline.extend(other.outline.elements().iter().cloned());
        self.veins.extend(other.veins.iter().cloned());
        self.lines.extend(other.lines.elements().iter().cloned());
        self.line_width = self.line_width.max(other.line_width);
        self.underside.extend(other.underside.iter().cloned());
        self.bbox = self.outline.bounding_box();
    }
}

/// Pinnately compound leaf: `count` leaflets on a rachis, like a rose.
/// `fold_chance` turns the tip of some leaflets over.
pub fn compound_glyph(leaflet: &LeafModel, count: u32, spread_deg: f64, accuracy: f64, fold_chance: f64, rng: &mut Rng) -> LeafGlyph {
    let count = count.max(1) | 1; // odd: one terminal leaflet
    let pairs = (count - 1) / 2;
    let leaflet_len = 0.46;
    let bend = rng.jitter(0.06);
    let rachis: Vec<Point> = (0..=6)
        .map(|i| {
            let u = i as f64 / 6.0;
            Point::new((0.03 + bend) * (u * PI).sin(), u * (1.0 - leaflet_len * 0.85))
        })
        .collect();
    let mut glyph = LeafGlyph {
        outline: tapered_outline(&rachis, |u| 0.05 - 0.025 * u),
        veins: Vec::new(),
        lines: BezPath::new(),
        line_width: 0.0,
        underside: Vec::new(),
        bbox: Rect::ZERO,
    };
    let top = *rachis.last().unwrap();
    // Leaflets are scaled down by `leaflet_len`; fit them at matching accuracy.
    let accuracy = accuracy / leaflet_len;
    let view = |rng: &mut Rng| {
        if rng.chance(fold_chance) {
            View::Folded(vec![Fold { lobe: 0, at: rng.range(0.55, 0.75), tilt: rng.jitter(0.5) }])
        } else {
            View::Flat
        }
    };
    let v = view(rng);
    let terminal = leaflet.jittered(rng, 0.1).glyph(accuracy, &v);
    glyph.append(&terminal.placed(top, Vec2::new(bend * 2.0, 1.0).normalize(), leaflet_len, false, 0.0));
    for i in 0..pairs {
        let u = 1.0 - (i as f64 + 1.0) / (pairs as f64 + 1.0);
        let idx = ((rachis.len() - 1) as f64 * u).round() as usize;
        let p = rachis[idx];
        for side in [1.0, -1.0] {
            let ang = PI / 2.0 - side * spread_deg.to_radians() * (1.0 + rng.jitter(0.15));
            let dir = Vec2::new(ang.cos(), ang.sin());
            let l = leaflet_len * (0.95 - 0.1 * i as f64) * (1.0 + rng.jitter(0.1));
            let v = view(rng);
            let g = leaflet.jittered(rng, 0.1).glyph(accuracy, &v);
            glyph.append(&g.placed_squashed(p, dir, l, side < 0.0, rng.jitter(0.12), rng.range(0.75, 1.0)));
        }
    }
    glyph.bbox = glyph.outline.bounding_box();
    glyph
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{ParamCurve, PathEl};

    fn individual() -> LeafModel {
        LeafModel::grape().jittered(&mut Rng::new(5), 0.15)
    }

    #[test]
    fn grape_glyph_is_unit_height_with_base_at_origin() {
        let g = individual().glyph(0.01, &View::Flat);
        let near_origin = g.outline.segments().any(|s| s.eval(0.0).to_vec2().hypot() < 0.04);
        assert!(near_origin, "outline should pass through the base point");
        assert!((g.bbox.y1 - 1.0).abs() < 0.2, "tip near y=1: {:?}", g.bbox);
        assert!(g.bbox.x0 < -0.2 && g.bbox.x1 > 0.2, "has width: {:?}", g.bbox);
        let n = g.outline.elements().len();
        assert!(n > 80 && n < 400, "sharp teeth but compact: {n}");
        assert!(g.veins.len() >= 5, "midrib and primaries: {}", g.veins.len());
        assert!(!g.lines.elements().is_empty(), "has veinlets");
    }

    #[test]
    fn individuals_are_asymmetric() {
        let m = individual();
        let pts = m.raw_outline(720);
        // Compare the outline with its own mirror image across the axis.
        let mut diff = 0.0;
        for i in 1..360 {
            let (a, b) = (pts[i], pts[720 - i]);
            diff += (a.x + b.x).abs() + (a.y - b.y).abs();
        }
        assert!(diff / 360.0 > 0.01, "left and right halves differ: {}", diff / 360.0);
    }

    #[test]
    fn turned_lobe_lies_over_the_blade() {
        let m = individual();
        let flat = m.glyph(0.01, &View::Flat);
        let g = m.glyph(0.01, &View::Folded(vec![Fold { lobe: 0, at: 0.65, tilt: 0.2 }]));
        assert_eq!(g.underside.len(), 1);
        let u = &g.underside[0];
        assert!(!u.hatch.elements().is_empty(), "hatched underside");
        assert!(g.bbox.y1 < flat.bbox.y1 - 0.1, "tip is turned under: {:?} vs {:?}", g.bbox, flat.bbox);
        let ub = u.fill.bounding_box();
        assert!(ub.y1 < flat.bbox.y1, "flap lies back over the blade: {ub:?}");
    }

    #[test]
    fn side_lobes_turn_too() {
        let m = individual();
        let folds: Vec<Fold> = (1..5).map(|lobe| Fold { lobe, at: 0.7, tilt: 0.0 }).collect();
        let g = m.glyph(0.01, &View::Folded(folds));
        assert!(!g.underside.is_empty(), "at least one side lobe turns");
    }

    #[test]
    fn profile_is_half_a_leaf() {
        let m = individual();
        let g = m.glyph(0.01, &View::Profile);
        assert!(g.bbox.x0 > -0.2, "{:?}", g.bbox);
        assert!(g.bbox.x1 > 0.3, "{:?}", g.bbox);
    }

    #[test]
    fn compound_leaf_has_all_leaflets() {
        let mut rng = Rng::new(3);
        let g = compound_glyph(&LeafModel::ovate(), 5, 50.0, 0.01, 0.0, &mut rng);
        let subpaths = g.outline.elements().iter().filter(|e| matches!(e, PathEl::MoveTo(_))).count();
        assert_eq!(subpaths, 6, "rachis + 5 leaflets");
        assert!(g.bbox.x0 < -0.25 && g.bbox.x1 > 0.25);
    }

    #[test]
    fn placed_leaf_points_along_dir() {
        let g = LeafModel::grape().glyph(0.01, &View::Flat);
        let p = g.placed(Point::new(100.0, 100.0), Vec2::new(1.0, 0.0), 40.0, false, 0.0);
        assert!(p.bbox.x1 > 130.0 && p.bbox.x1 < 150.0, "{:?}", p.bbox);
        assert!((p.bbox.center().y - 100.0).abs() < 6.0, "{:?}", p.bbox);
        let m = g.placed(Point::new(100.0, 100.0), Vec2::new(1.0, 0.0), 40.0, true, 0.0);
        assert!((m.bbox.x1 - p.bbox.x1).abs() < 1e-6, "mirroring keeps the axis");
    }
}
