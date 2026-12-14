//! Small curve helpers shared by the growth code: arc-length sampling of
//! cubics and polylines, tangents, smoothing, and tapered outlines.

use kurbo::{BezPath, CubicBez, ParamCurve, ParamCurveArclen, ParamCurveDeriv, Point, Vec2};

/// A point on a curve with its unit tangent.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub pos: Point,
    pub tangent: Vec2,
    /// Arc length from the start of the curve.
    pub s: f64,
}

/// Sample a cubic at roughly uniform arc-length spacing.
pub fn sample_cubic(c: &CubicBez, spacing: f64) -> Vec<Sample> {
    let len = c.arclen(0.1);
    let n = ((len / spacing).ceil() as usize).max(2);
    let d = c.deriv();
    (0..=n)
        .map(|i| {
            let target = len * i as f64 / n as f64;
            let t = c.inv_arclen(target, 0.1);
            let tan = d.eval(t).to_vec2();
            let tan = if tan.hypot() > 1e-12 { tan.normalize() } else { Vec2::new(1.0, 0.0) };
            Sample { pos: c.eval(t), tangent: tan, s: target }
        })
        .collect()
}

/// Tangents for a polyline by central differences.
pub fn polyline_samples(pts: &[Point]) -> Vec<Sample> {
    let n = pts.len();
    let mut out = Vec::with_capacity(n);
    let mut s = 0.0;
    for i in 0..n {
        if i > 0 {
            s += (pts[i] - pts[i - 1]).hypot();
        }
        let a = if i == 0 { pts[0] } else { pts[i - 1] };
        let b = if i + 1 == n { pts[n - 1] } else { pts[i + 1] };
        let t = b - a;
        let t = if t.hypot() > 1e-12 { t.normalize() } else { Vec2::new(1.0, 0.0) };
        out.push(Sample { pos: pts[i], tangent: t, s });
    }
    out
}

/// Catmull-Rom → cubic Bézier through every point of a polyline.
pub fn smooth_polyline(pts: &[Point]) -> BezPath {
    if pts.is_empty() {
        return BezPath::new();
    }
    smooth_range(pts, 0, pts.len() - 1)
}

/// The part of `smooth_polyline(pts)` between points `a` and `b`, curve for
/// curve, so a piece can be redrawn exactly over the whole.
pub fn smooth_range(pts: &[Point], a: usize, b: usize) -> BezPath {
    let mut path = BezPath::new();
    let n = pts.len();
    if n == 0 || a >= n {
        return path;
    }
    let b = b.min(n - 1);
    path.move_to(pts[a]);
    for i in a..b {
        let p0 = if i == 0 { pts[0] } else { pts[i - 1] };
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = if i + 2 < n { pts[i + 2] } else { pts[n - 1] };
        let c1 = p1 + (p2 - p0) * (1.0 / 6.0);
        let c2 = p2 - (p3 - p1) * (1.0 / 6.0);
        path.curve_to(c1, c2, p2);
    }
    path
}

/// Resample a polyline at even arc-length `step`, with tangents averaged
/// over a few neighbours so corners in a coarse input do not jump.
pub fn resample(pts: &[Point], step: f64) -> Vec<Sample> {
    let src = polyline_samples(pts);
    let total = src.last().map(|s| s.s).unwrap_or(0.0);
    if src.len() < 2 || total <= 0.0 || step <= 0.0 {
        return src;
    }
    let n = ((total / step).ceil() as usize).max(1);
    let mut out: Vec<Point> = Vec::with_capacity(n + 1);
    let mut j = 0;
    for i in 0..=n {
        let s = total * i as f64 / n as f64;
        while j + 2 < src.len() && src[j + 1].s < s {
            j += 1;
        }
        let (a, b) = (&src[j], &src[j + 1]);
        let t = if b.s > a.s { ((s - a.s) / (b.s - a.s)).clamp(0.0, 1.0) } else { 0.0 };
        out.push(a.pos.lerp(b.pos, t));
    }
    let k = 2;
    (0..out.len())
        .map(|i| {
            let d = out[(i + k).min(out.len() - 1)] - out[i.saturating_sub(k)];
            let tangent = if d.hypot() > 1e-12 { d.normalize() } else { Vec2::new(1.0, 0.0) };
            Sample { pos: out[i], tangent, s: total * i as f64 / n as f64 }
        })
        .collect()
}

/// Ramer–Douglas–Peucker on an open polyline.
pub fn simplify(pts: &[Point], tol: f64) -> Vec<Point> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack = vec![(0, pts.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (pa, pb) = (pts[a], pts[b]);
        let ab = pb - pa;
        let len = ab.hypot();
        let mut best = (0.0, a);
        for i in a + 1..b {
            let d = if len > 1e-12 { (pts[i] - pa).cross(ab).abs() / len } else { (pts[i] - pa).hypot() };
            if d > best.0 {
                best = (d, i);
            }
        }
        if best.0 > tol {
            keep[best.1] = true;
            stack.push((a, best.1));
            stack.push((best.1, b));
        }
    }
    pts.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// Closed outline of a polyline stroked with a width that varies along it.
/// `width_at(u)` takes u in 0..=1 and returns the full width at that point.
pub fn tapered_outline(pts: &[Point], width_at: impl Fn(f64) -> f64) -> BezPath {
    let samples = polyline_samples(pts);
    let total = samples.last().map(|s| s.s).unwrap_or(0.0).max(1e-9);
    let mut left = Vec::with_capacity(samples.len());
    let mut right = Vec::with_capacity(samples.len());
    for smp in &samples {
        let u = smp.s / total;
        let half = width_at(u) / 2.0;
        let normal = Vec2::new(-smp.tangent.y, smp.tangent.x);
        left.push(smp.pos + normal * half);
        right.push(smp.pos - normal * half);
    }
    right.reverse();
    let mut ring = left;
    ring.extend(right);
    let mut path = smooth_polyline(&ring);
    path.close_path();
    path
}

/// Rotate a vector by `angle` radians.
pub fn rotate(v: Vec2, angle: f64) -> Vec2 {
    let (s, c) = angle.sin_cos();
    Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubic_samples_are_evenly_spaced() {
        let c = CubicBez::new(
            Point::new(0.0, 0.0),
            Point::new(30.0, 0.0),
            Point::new(70.0, 100.0),
            Point::new(100.0, 100.0),
        );
        let s = sample_cubic(&c, 10.0);
        let mut gaps = Vec::new();
        for w in s.windows(2) {
            gaps.push((w[1].pos - w[0].pos).hypot());
        }
        let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
        for g in gaps {
            assert!((g - mean).abs() < mean * 0.35, "gap {g} vs mean {mean}");
        }
    }

    #[test]
    fn smooth_range_matches_whole() {
        let pts: Vec<Point> = (0..8).map(|i| Point::new(i as f64 * 7.0, (i as f64 * 0.9).sin() * 9.0)).collect();
        let whole = smooth_polyline(&pts);
        let part = smooth_range(&pts, 2, 5);
        let w: Vec<_> = whole.elements().iter().skip(3).take(3).cloned().collect();
        let p: Vec<_> = part.elements().iter().skip(1).cloned().collect();
        assert_eq!(w, p);
    }

    #[test]
    fn resample_is_even() {
        let pts = vec![Point::new(0.0, 0.0), Point::new(100.0, 0.0), Point::new(100.0, 50.0)];
        let s = resample(&pts, 10.0);
        assert_eq!(s.len(), 16);
        assert!((s[5].pos - Point::new(50.0, 0.0)).hypot() < 1e-9);
    }

    #[test]
    fn tapered_outline_closes() {
        let pts: Vec<Point> = (0..10).map(|i| Point::new(i as f64 * 5.0, (i as f64).sin() * 3.0)).collect();
        let p = tapered_outline(&pts, |u| 4.0 * (1.0 - u) + 1.0);
        assert!(matches!(p.elements().last(), Some(kurbo::PathEl::ClosePath)));
    }
}
