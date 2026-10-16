//! Parametric leaf: a polar outline with lobes, sawtooth teeth and a basal
//! notch, fitted to a compact Bézier path; a branching system of tapered
//! veins; and an optional fold that turns the tip over to show its ink
//! underside, the way Morris drew them. Unit frame: base at the origin,
//! tip at (0, 1).

use crate::curve::{smooth_polyline, tapered_outline};
use crate::rng::Rng;
use kurbo::{fit_to_bezpath, Affine, BezPath, CurveFitSample, ParamCurveFit, PathEl, Point, Rect, Shape, Vec2};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::ops::Range;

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
    pub serration_freq: f64,
    /// Sawtooth asymmetry: 0.5 symmetric, smaller leans teeth toward the tip.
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
}

impl Default for LeafModel {
    fn default() -> Self {
        LeafModel::grape()
    }
}

/// A fold line: the part of the leaf beyond it is turned over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fold {
    /// Height of the fold line on the leaf axis, 0..1.
    pub height: f64,
    /// Tilt of the fold line from horizontal, radians.
    pub angle: f64,
}

impl LeafModel {
    pub fn grape() -> Self {
        LeafModel {
            lobes: 5,
            lobe_depth: 0.26,
            sinus_width: 0.2,
            serration: 0.05,
            serration_freq: 14.0,
            tooth_sharp: 0.35,
            notch: 0.3,
            lobe_point: 0.08,
            tip_bias: 0.3,
            aspect: 0.9,
            vein_width: 0.028,
            veinlets: 3,
        }
    }

    /// A rose leaflet: simple, ovate, finely toothed.
    pub fn ovate() -> Self {
        LeafModel {
            lobes: 1,
            lobe_depth: 0.0,
            sinus_width: 0.3,
            serration: 0.045,
            serration_freq: 14.0,
            tooth_sharp: 0.35,
            notch: 0.04,
            lobe_point: 0.14,
            tip_bias: 0.12,
            aspect: 0.58,
            vein_width: 0.032,
            veinlets: 4,
        }
    }

    /// A sibling of this leaf: same species, slightly different individual.
    pub fn jittered(&self, rng: &mut Rng, amount: f64) -> LeafModel {
        let j = |rng: &mut Rng, v: f64| v * (1.0 + rng.jitter(amount));
        LeafModel {
            lobes: self.lobes,
            lobe_depth: j(rng, self.lobe_depth).clamp(0.0, 0.9),
            sinus_width: j(rng, self.sinus_width).clamp(0.08, 1.2),
            serration: j(rng, self.serration),
            serration_freq: self.serration_freq,
            tooth_sharp: self.tooth_sharp,
            notch: j(rng, self.notch).clamp(0.0, 0.95),
            lobe_point: j(rng, self.lobe_point),
            tip_bias: j(rng, self.tip_bias),
            aspect: j(rng, self.aspect).max(0.2),
            vein_width: self.vein_width,
            veinlets: self.veinlets,
        }
    }

    fn wrap(x: f64, period: f64) -> f64 {
        let r = x.rem_euclid(period);
        if r > period / 2.0 { r - period } else { r }
    }

    /// Raw polar radius before normalisation.
    fn radius(&self, phi: f64) -> f64 {
        let base = 0.5 * (1.0 + self.tip_bias * phi.sin());
        let k = self.lobes.max(1) as f64;
        let period = 2.0 * PI / k;
        let rel = Self::wrap(phi - PI / 2.0 - period / 2.0, period);
        let sinus = if self.lobes > 1 { (-(rel / self.sinus_width).powi(2)).exp() } else { 0.0 };
        let dphi = Self::wrap(phi + PI / 2.0, 2.0 * PI);
        let notch_w = self.sinus_width * 1.3;
        let notch_bump = (-(dphi / notch_w).powi(2)).exp();
        let cut = (self.lobe_depth * sinus).max(self.notch * notch_bump);
        let rel_lobe = Self::wrap(phi - PI / 2.0, period);
        let apex = (-(rel_lobe / (self.sinus_width * 1.1)).powi(2)).exp();
        let point = 1.0 + self.lobe_point * apex * (1.0 - notch_bump);
        // Sawtooth teeth, suppressed inside sinuses and the notch.
        let t = (self.serration_freq * phi / (2.0 * PI)).rem_euclid(1.0);
        let s = self.tooth_sharp.clamp(0.05, 0.95);
        let saw = if t < s { t / s } else { (1.0 - t) / (1.0 - s) };
        let mask = 1.0 - sinus.max(notch_bump);
        let teeth = 1.0 + self.serration * (saw - 0.5) * 2.0 * mask;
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

    /// The exact outline as a dense polyline.
    pub fn raw_outline(&self, samples: usize) -> Vec<Point> {
        let f = self.outline_fn();
        (0..samples).map(|i| f.pt(LeafOutline::phi(i as f64 / samples as f64))).collect()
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

        // Midrib.
        let rib = curve(Point::new(0.0, 0.03), Point::new(0.0, 0.92), 0.01, 4);
        if self.lobes > 1 {
            let k = self.lobes as usize;
            let junction = Point::new(0.0, 0.15);
            veins.push((rib.clone(), vw * 1.6, vw * 0.35));
            for i in 1..k {
                let phi = PI / 2.0 + 2.0 * PI * i as f64 / k as f64;
                let target = outline_fn.pt(phi);
                let end = junction + (target - junction) * 0.84;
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

    /// Build the unit-frame glyph, optionally folded.
    pub fn glyph(&self, accuracy: f64, fold: Option<Fold>) -> LeafGlyph {
        let outline_fn = self.outline_fn();
        let lines = self.vein_lines(&outline_fn);

        let (outline, front_lines, underside) = match fold {
            None => {
                let mut outline = fit_to_bezpath(&outline_fn, accuracy);
                outline.close_path();
                (outline, lines, None)
            }
            Some(f) => {
                let pts = self.raw_outline(240);
                let p0 = Point::new(0.0, f.height);
                let (s, c) = f.angle.sin_cos();
                let n = Vec2::new(-s, c);
                let side = |p: Point| (p - p0).dot(n);
                let mirror = |p: Point| p - n * (2.0 * side(p));
                let front = clip_polygon(&pts, |p| side(p) <= 0.0);
                let flap = clip_polygon(&pts, |p| side(p) >= 0.0);
                // Rotate and shrink the turned part about the crease centre so
                // its edge no longer coincides with the cut: it reads as a curl.
                let crease: Vec<Point> = flap.iter().filter(|p| side(**p).abs() < 1e-3).cloned().collect();
                let pivot = if crease.is_empty() {
                    p0
                } else {
                    let sum = crease.iter().fold(Vec2::ZERO, |a, p| a + p.to_vec2());
                    (sum / crease.len() as f64).to_point()
                };
                let curl = Affine::translate(pivot.to_vec2()) * Affine::rotate(f.angle.signum() * 0.22) * Affine::scale(0.9) * Affine::translate(-pivot.to_vec2());
                let back: Vec<Point> = flap.into_iter().map(|p| curl * mirror(p)).collect();
                let clipped: Vec<(Vec<Point>, f64, f64)> = lines
                    .iter()
                    .filter_map(|(l, w0, w1)| {
                        let kept = clip_polyline(l, |p| side(p) <= 0.0);
                        (kept.len() >= 2).then(|| (kept, *w0, *w1))
                    })
                    .collect();
                // The turned part shows its own midrib in paper.
                let rib = lines.first().map(|(l, _, _)| l.clone()).unwrap_or_default();
                let back_rib: Vec<Point> = clip_polyline(&rib, |p| side(p) >= 0.0).into_iter().map(|p| curl * mirror(p)).collect();
                let rib_path = if back_rib.len() >= 2 {
                    tapered_outline(&back_rib, |u| self.vein_width * (0.9 - 0.5 * u))
                } else {
                    BezPath::new()
                };
                let mut front_path = smooth_polyline(&decimate(&front, 56));
                front_path.close_path();
                let mut back_path = smooth_polyline(&decimate(&back, 40));
                back_path.close_path();
                (front_path, clipped, Some(Underside { fill: back_path, rib: rib_path }))
            }
        };

        let mut veins = Vec::new();
        let mut lines = BezPath::new();
        let mut line_width: f64 = 0.0;
        for (pts, w0, w1) in &front_lines {
            if *w1 > 0.0 {
                veins.push(tapered_outline(pts, |u| w0 + (w1 - w0) * u));
            } else {
                lines.move_to(pts[0]);
                for p in &pts[1..] {
                    lines.line_to(*p);
                }
                line_width = line_width.max(*w0 * 0.8);
            }
        }
        let bbox = outline.bounding_box();
        LeafGlyph { outline, veins, lines, line_width, underside, bbox }
    }
}

/// Keep points of a closed polygon satisfying `keep`, inserting crossings.
fn clip_polygon(pts: &[Point], keep: impl Fn(Point) -> bool) -> Vec<Point> {
    let mut out = Vec::new();
    let n = pts.len();
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        let (ka, kb) = (keep(a), keep(b));
        if ka {
            out.push(a);
        }
        if ka != kb {
            out.push(crossing(a, b, &keep));
        }
    }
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

/// Evenly thin a polyline to at most `max` points.
fn decimate(pts: &[Point], max: usize) -> Vec<Point> {
    if pts.len() <= max {
        return pts.to_vec();
    }
    let step = pts.len() as f64 / max as f64;
    (0..max).map(|i| pts[(i as f64 * step) as usize]).collect()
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

    fn phi(t: f64) -> f64 {
        -PI / 2.0 + 2.0 * PI * t
    }

    fn deriv(&self, t: f64) -> Vec2 {
        let h = 1e-5;
        let a = self.pt(Self::phi((t - h).max(0.0)));
        let b = self.pt(Self::phi((t + h).min(1.0)));
        (b - a) / ((t + h).min(1.0) - (t - h).max(0.0))
    }
}

impl ParamCurveFit for LeafOutline<'_> {
    fn sample_pt_tangent(&self, t: f64, _sign: f64) -> CurveFitSample {
        let d = self.deriv(t);
        let tangent = if d.hypot() > 1e-12 { d.normalize() } else { Vec2::new(1.0, 0.0) };
        CurveFitSample { p: self.pt(Self::phi(t)), tangent }
    }

    fn sample_pt_deriv(&self, t: f64) -> (Point, Vec2) {
        (self.pt(Self::phi(t)), self.deriv(t))
    }

    fn break_cusp(&self, _range: Range<f64>) -> Option<f64> {
        None
    }
}

/// The turned-over part of a folded leaf.
#[derive(Clone, Debug)]
pub struct Underside {
    /// Drawn in ink with a thin paper edge.
    pub fill: BezPath,
    /// Its midrib, in paper.
    pub rib: BezPath,
}

/// A leaf ready to be placed. In the unit frame until `placed` is called.
#[derive(Clone, Debug)]
pub struct LeafGlyph {
    /// Paper fill with an ink halo. May hold several closed subpaths.
    pub outline: BezPath,
    /// Ink-filled tapered vein polygons.
    pub veins: Vec<BezPath>,
    /// Ink-stroked detail lines (used by authored glyphs).
    pub lines: BezPath,
    pub line_width: f64,
    pub underside: Option<Underside>,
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
            underside: self.underside.as_ref().map(|u| Underside { fill: a * u.fill.clone(), rib: a * u.rib.clone() }),
        }
    }

    /// Transform to the world: base at `base`, axis along `dir`, length `len`.
    /// `mirror` flips the leaf across its axis; `shear` twists it.
    pub fn placed(&self, base: Point, dir: Vec2, len: f64, mirror: bool, shear: f64) -> LeafGlyph {
        let angle = dir.atan2() - PI / 2.0;
        let sx = if mirror { -len } else { len };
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
        self.bbox = self.outline.bounding_box();
    }
}

/// Pinnately compound leaf: `count` leaflets on a rachis, like a rose.
pub fn compound_glyph(leaflet: &LeafModel, count: u32, spread_deg: f64, accuracy: f64, rng: &mut Rng) -> LeafGlyph {
    let count = count.max(1) | 1; // odd: one terminal leaflet
    let pairs = (count - 1) / 2;
    let leaflet_len = 0.46;
    let rachis: Vec<Point> = (0..=6)
        .map(|i| {
            let u = i as f64 / 6.0;
            Point::new(0.03 * (u * PI).sin(), u * (1.0 - leaflet_len * 0.85))
        })
        .collect();
    let mut glyph = LeafGlyph {
        outline: tapered_outline(&rachis, |u| 0.05 - 0.025 * u),
        veins: Vec::new(),
        lines: BezPath::new(),
        line_width: 0.0,
        underside: None,
        bbox: Rect::ZERO,
    };
    let top = *rachis.last().unwrap();
    // Leaflets are scaled down by `leaflet_len`; fit them at matching accuracy.
    let accuracy = accuracy / leaflet_len;
    let terminal = leaflet.jittered(rng, 0.1).glyph(accuracy, None);
    glyph.append(&terminal.placed(top, Vec2::new(0.0, 1.0), leaflet_len, false, 0.0));
    for i in 0..pairs {
        let u = 1.0 - (i as f64 + 1.0) / (pairs as f64 + 1.0);
        let idx = ((rachis.len() - 1) as f64 * u).round() as usize;
        let p = rachis[idx];
        for side in [1.0, -1.0] {
            let ang = PI / 2.0 - side * spread_deg.to_radians() * (1.0 + rng.jitter(0.12));
            let dir = Vec2::new(ang.cos(), ang.sin());
            let l = leaflet_len * (0.95 - 0.1 * i as f64) * (1.0 + rng.jitter(0.08));
            let g = leaflet.jittered(rng, 0.1).glyph(accuracy, None);
            glyph.append(&g.placed(p, dir, l, side < 0.0, 0.0));
        }
    }
    glyph.bbox = glyph.outline.bounding_box();
    glyph
}

#[allow(dead_code)]
fn is_close(p: &BezPath) -> bool {
    matches!(p.elements().last(), Some(PathEl::ClosePath))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::ParamCurve;

    #[test]
    fn grape_glyph_is_unit_height_with_base_at_origin() {
        let g = LeafModel::grape().glyph(0.01, None);
        let near_origin = g.outline.segments().any(|s| s.eval(0.0).to_vec2().hypot() < 0.03);
        assert!(near_origin, "outline should pass through the base point");
        assert!((g.bbox.y1 - 1.0).abs() < 0.15, "tip near y=1: {:?}", g.bbox);
        assert!(g.bbox.x0 < -0.2 && g.bbox.x1 > 0.2, "has width: {:?}", g.bbox);
        assert!(g.outline.elements().len() < 64, "compact fit: {}", g.outline.elements().len());
        assert!(g.veins.len() >= 5, "midrib and primaries: {}", g.veins.len());
        assert!(!g.lines.elements().is_empty(), "has veinlets");
    }

    #[test]
    fn folded_leaf_has_underside_below_fold() {
        let g = LeafModel::grape().glyph(0.01, Some(Fold { height: 0.65, angle: 0.2 }));
        let u = g.underside.expect("underside");
        let bb = u.fill.bounding_box();
        assert!(bb.y1 < 0.66 + 0.45, "turned part lies near the fold: {bb:?}");
        assert!(g.bbox.y1 < 0.66 + 0.25, "front is cut at the fold: {:?}", g.bbox);
    }

    #[test]
    fn compound_leaf_has_all_leaflets() {
        let mut rng = Rng::new(3);
        let g = compound_glyph(&LeafModel::ovate(), 5, 50.0, 0.01, &mut rng);
        let subpaths = g.outline.elements().iter().filter(|e| matches!(e, PathEl::MoveTo(_))).count();
        assert_eq!(subpaths, 6, "rachis + 5 leaflets");
        assert!(g.bbox.x0 < -0.25 && g.bbox.x1 > 0.25);
    }

    #[test]
    fn placed_leaf_points_along_dir() {
        let g = LeafModel::grape().glyph(0.01, None);
        let p = g.placed(Point::new(100.0, 100.0), Vec2::new(1.0, 0.0), 40.0, false, 0.0);
        assert!(p.bbox.x1 > 130.0 && p.bbox.x1 < 150.0, "{:?}", p.bbox);
        assert!((p.bbox.center().y - 100.0).abs() < 6.0, "{:?}", p.bbox);
        let m = g.placed(Point::new(100.0, 100.0), Vec2::new(1.0, 0.0), 40.0, true, 0.0);
        assert!((m.bbox.x1 - p.bbox.x1).abs() < 1e-6, "mirroring keeps the axis");
    }
}
