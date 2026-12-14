//! The main scroll: one continuous stem that travels clockwise around the
//! ring as a chain of alternating S-curves, turning each corner with a
//! quarter arc. Every side gets an integer number of half-waves so the
//! corners always line up, and the total is kept even so the loop closes.

use crate::geom::{Corner, Ring, Side};
use crate::rng::Rng;
use crate::style::Style;
use kurbo::{BezPath, CubicBez, ParamCurve, Point};

/// One S-curve between two nodes on a side.
#[derive(Clone, Debug)]
pub struct HalfWave {
    pub side: Side,
    pub index: usize,
    /// Local coordinates of the start and end nodes.
    pub s0: f64,
    pub s1: f64,
    pub t0: f64,
    pub t1: f64,
    pub cubic: CubicBez,
}

impl HalfWave {
    /// The pocket is on the concave side of the wave. It lies toward the
    /// outer edge when the wave starts near the inner edge, and vice versa.
    /// Returns +1 for the outer pocket, -1 for the inner pocket.
    pub fn pocket_sign(&self) -> f64 {
        if self.t0 < 0.0 {
            1.0
        } else {
            -1.0
        }
    }
}

#[derive(Clone, Debug)]
pub struct CornerTurn {
    pub corner: Corner,
    pub cubic: CubicBez,
    /// +1 when the turn hugs the outer edge, -1 when it hugs the inner edge.
    pub sign: f64,
}

#[derive(Clone, Debug)]
pub struct Stem {
    pub path: BezPath,
    pub waves: Vec<HalfWave>,
    pub turns: Vec<CornerTurn>,
    pub counts: [usize; 4],
}

/// Integer half-wave count per side, total forced even.
pub fn half_wave_counts(ring: &Ring, style: &Style) -> [usize; 4] {
    let mut counts = [1usize; 4];
    let mut frac = [0f64; 4];
    for side in Side::ALL {
        let f = ring.frame(side);
        let ideal = f.length / (style.wave_length * f.width()).max(1e-9);
        let n = ideal.round().max(1.0);
        counts[side.index()] = n as usize;
        frac[side.index()] = ideal - n;
    }
    if counts.iter().sum::<usize>() % 2 == 1 {
        // Adjust the side whose ideal sits closest to a rounding boundary.
        let mut best = 0;
        let mut best_cost = f64::MAX;
        for i in 0..4 {
            let cost = 0.5 - frac[i].abs();
            if cost < best_cost {
                best_cost = cost;
                best = i;
            }
        }
        if frac[best] > 0.0 || counts[best] == 1 {
            counts[best] += 1;
        } else {
            counts[best] -= 1;
        }
    }
    counts
}

/// Cubic handle length that approximates a quarter circle across a chord.
const QUARTER_ARC_HANDLE: f64 = 0.39;

pub fn build(ring: &Ring, style: &Style, seed: u64) -> Stem {
    let counts = half_wave_counts(ring, style);
    let mut waves: Vec<HalfWave> = Vec::new();
    let mut side_first_last: Vec<(Point, Point)> = Vec::with_capacity(4);

    // Sign of t at the start of the current side. Top starts at the outer edge.
    let mut sigma = 1.0;

    for side in Side::ALL {
        let f = ring.frame(side);
        let n = counts[side.index()];
        let len = f.length / n as f64;

        // Node amplitudes are keyed by node so shared endpoints agree.
        let node_t = |k: usize, sigma_k: f64| -> f64 {
            let mut r = Rng::keyed(seed, &[side.index() as u64, k as u64, 0x6e6f_6465]);
            sigma_k * style.amplitude * (1.0 + r.jitter(style.wave_jitter))
        };

        let mut first = Point::ZERO;
        let mut last = Point::ZERO;
        for j in 0..n {
            let mut r = Rng::keyed(seed, &[side.index() as u64, j as u64, 0x7761_7665]);
            let s0 = j as f64 * len;
            let s1 = (j + 1) as f64 * len;
            let t0 = node_t(j, sigma);
            let t1 = node_t(j + 1, -sigma);
            let p0 = f.to_world(s0, t0);
            let p3 = f.to_world(s1, t1);
            let k = 0.5 * (1.0 + r.jitter(style.wave_jitter));
            let p1 = p0 + f.u * (k * len);
            let p2 = p3 - f.u * (k * len);
            let cubic = CubicBez::new(p0, p1, p2, p3);
            if j == 0 {
                first = p0;
            }
            last = p3;
            waves.push(HalfWave { side, index: j, s0, s1, t0, t1, cubic });
            sigma = -sigma;
        }
        side_first_last.push((first, last));
    }

    // Corner turns: from the end of side i-1 to the start of side i.
    let mut turns = Vec::with_capacity(4);
    for corner in Corner::ALL {
        let before = corner.side_before();
        let after = corner.side_after();
        let p0 = side_first_last[before.index()].1;
        let p3 = side_first_last[after.index()].0;
        let chord = (p3 - p0).hypot();
        let h = QUARTER_ARC_HANDLE * chord;
        let p1 = p0 + before.tangent() * h;
        let p2 = p3 - after.tangent() * h;
        // The turn hugs the outer edge if the end node of `before` was outward.
        let last_wave = waves.iter().rev().find(|w| w.side == before).unwrap();
        let sign = if last_wave.t1 > 0.0 { 1.0 } else { -1.0 };
        turns.push(CornerTurn { corner, cubic: CubicBez::new(p0, p1, p2, p3), sign });
    }

    // Assemble one closed path: side 0, corner 1, side 1, corner 2, ..., corner 0.
    let mut path = BezPath::new();
    path.move_to(side_first_last[0].0);
    for side in Side::ALL {
        for w in waves.iter().filter(|w| w.side == side) {
            path.curve_to(w.cubic.p1, w.cubic.p2, w.cubic.p3);
        }
        let next_corner = Corner::ALL[side.next().index()];
        let t = &turns[next_corner.index()];
        path.curve_to(t.cubic.p1, t.cubic.p2, t.cubic.p3);
    }
    path.close_path();

    Stem { path, waves, turns, counts }
}

impl Stem {
    /// Every cubic in travel order: waves and turns interleaved.
    pub fn segments(&self) -> Vec<CubicBez> {
        let mut out = Vec::with_capacity(self.waves.len() + 4);
        for side in Side::ALL {
            out.extend(self.waves.iter().filter(|w| w.side == side).map(|w| w.cubic));
            let next_corner = Corner::ALL[side.next().index()];
            out.push(self.turns[next_corner.index()].cubic);
        }
        out
    }

    /// Max tangent-direction mismatch (radians) at any joint.
    pub fn worst_joint_angle(&self) -> f64 {
        let segs = self.segments();
        let mut worst = 0.0f64;
        for i in 0..segs.len() {
            let a = segs[i];
            let b = segs[(i + 1) % segs.len()];
            let ta = a.p3 - a.p2;
            let tb = b.p1 - b.p0;
            let ang = ta.atan2() - tb.atan2();
            let ang = (ang + std::f64::consts::PI).rem_euclid(2.0 * std::f64::consts::PI)
                - std::f64::consts::PI;
            worst = worst.max(ang.abs());
        }
        worst
    }

    /// Max positional gap at any joint.
    pub fn worst_joint_gap(&self) -> f64 {
        let segs = self.segments();
        let mut worst = 0.0f64;
        for i in 0..segs.len() {
            let a = segs[i];
            let b = segs[(i + 1) % segs.len()];
            worst = worst.max((a.eval(1.0) - b.eval(0.0)).hypot());
        }
        worst
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Margins;
    use kurbo::ParamCurve;

    fn sizes() -> Vec<(f64, f64, Margins)> {
        vec![
            (320.0, 568.0, Margins::book(28.0)),
            (768.0, 1024.0, Margins::book(56.0)),
            (1440.0, 900.0, Margins::book(72.0)),
            (2560.0, 1440.0, Margins::book(110.0)),
            (600.0, 600.0, Margins::uniform(40.0)),
            (1200.0, 300.0, Margins { top: 30.0, right: 80.0, bottom: 45.0, left: 20.0 }),
        ]
    }

    #[test]
    fn total_half_waves_is_even_and_positive() {
        let style = Style::default();
        for (w, h, m) in sizes() {
            let ring = Ring::new(w, h, m);
            let counts = half_wave_counts(&ring, &style);
            assert!(counts.iter().all(|&c| c >= 1));
            assert_eq!(counts.iter().sum::<usize>() % 2, 0, "{counts:?}");
        }
    }

    #[test]
    fn quarters_grow_from_two_origins() {
        let spec = crate::BorderSpec::default();
        let stem = build(&spec.foliage_ring(), &spec.style, spec.seed);
        let ([a, b, c, d], total) = quarters(&stem);
        let start = |p: &BezPath| match p.elements()[0] {
            kurbo::PathEl::MoveTo(q) => q,
            _ => panic!("no move"),
        };
        let end = |p: &BezPath| p.segments().last().unwrap().eval(1.0);
        let near = |p: Point, q: Point| (p - q).hypot() < 1e-6;
        assert!(near(start(&a), start(&d)), "first and last quarters start at the stem start");
        assert!(near(start(&b), start(&c)), "middle quarters start halfway round");
        assert!(near(end(&a), end(&b)) && near(end(&c), end(&d)), "and meet in pairs");
        assert!(total > 0.0);
    }

    #[test]
    fn stem_is_closed_and_smooth() {
        let style = Style::default();
        for (w, h, m) in sizes() {
            for seed in [1u64, 7, 99] {
                let ring = Ring::new(w, h, m);
                let stem = build(&ring, &style, seed);
                assert!(stem.worst_joint_gap() < 1e-9, "gap at joint");
                assert!(stem.worst_joint_angle() < 1e-6, "kink at joint: {}", stem.worst_joint_angle());
            }
        }
    }

    #[test]
    fn stem_stays_inside_ring() {
        let style = Style::default();
        for (w, h, m) in sizes() {
            let ring = Ring::new(w, h, m);
            let stem = build(&ring, &style, 3);
            for seg in stem.segments() {
                for i in 0..=32 {
                    let p = seg.eval(i as f64 / 32.0);
                    assert!(ring.sdf(p) <= 1e-6, "point {p:?} escaped ring {ring:?}");
                }
            }
        }
    }

    #[test]
    fn resize_changes_wave_counts_gradually() {
        // Widening one pixel at a time never jumps a side by more than one
        // half-wave, and the top count is monotone in width.
        let style = Style::default();
        let m = Margins::book(72.0);
        let mut prev = half_wave_counts(&Ring::new(1400.0, 900.0, m), &style);
        for w in 1401..1480 {
            let cur = half_wave_counts(&Ring::new(w as f64, 900.0, m), &style);
            for i in 0..4 {
                assert!((cur[i] as i64 - prev[i] as i64).abs() <= 1, "{prev:?} -> {cur:?}");
            }
            assert!(cur[0] >= prev[0], "top count should not shrink as width grows");
            prev = cur;
        }
    }
}

/// A second strand woven through the main stem along a narrow side: the
/// main wave mirrored across the band's centre line, so the two cross at
/// every node's mid-wave. Morris cut his narrow outer borders this way, as
/// a double S, in place of the spirals of the wide ones.
pub struct Twin {
    pub path: BezPath,
    /// Short pieces of the main stem to draw back over the twin at every
    /// second crossing, so the strands interlace rather than overlap.
    pub main_over: Vec<BezPath>,
}

/// Build the twin strands for every side marked in `braid`. The twin starts
/// and ends where it crosses the main stem (the middle of the first and
/// last half-wave), so it appears to split off and rejoin it.
pub fn twins(stem: &Stem, ring: &Ring, braid: [bool; 4]) -> Vec<Twin> {
    let mut out = Vec::new();
    for side in Side::ALL {
        if !braid[side.index()] {
            continue;
        }
        let f = ring.frame(side);
        let mirror = |p: Point| {
            let (s, t) = f.to_local(p);
            f.to_world(s, -t)
        };
        let waves: Vec<&HalfWave> = stem.waves.iter().filter(|w| w.side == side).collect();
        let n = waves.len();
        if n < 2 {
            continue;
        }
        let mut path = BezPath::new();
        let mut main_over = Vec::new();
        for (k, w) in waves.iter().enumerate() {
            let m = CubicBez::new(mirror(w.cubic.p0), mirror(w.cubic.p1), mirror(w.cubic.p2), mirror(w.cubic.p3));
            let (lo, hi) = (if k == 0 { 0.5 } else { 0.0 }, if k == n - 1 { 0.5 } else { 1.0 });
            let part = m.subsegment(lo..hi);
            if path.elements().is_empty() {
                path.move_to(part.p0);
            }
            path.curve_to(part.p1, part.p2, part.p3);
            // The crossing is at mid-wave; alternate which strand is on top.
            if k % 2 == 1 {
                let c = w.cubic.subsegment(0.4..0.6);
                let mut over = BezPath::new();
                over.move_to(c.p0);
                over.curve_to(c.p1, c.p2, c.p3);
                main_over.push(over);
            }
        }
        out.push(Twin { path, main_over });
    }
    out
}

/// The stem cut into quarters by length, each as an open path that starts at
/// one of the two growth origins: the stem's start (top-left) and the point
/// halfway round (bottom-right). The first and third run forward from their
/// origin, the second and fourth backward, so the four meet in pairs at a
/// quarter and three quarters of the way round. Returns them with the full
/// length.
pub fn quarters(stem: &Stem) -> ([BezPath; 4], f64) {
    use kurbo::{ParamCurve, ParamCurveArclen};
    let segs = stem.segments();
    let lens: Vec<f64> = segs.iter().map(|c| c.arclen(0.1)).collect();
    let total: f64 = lens.iter().sum();
    let cuts = [total / 4.0, total / 2.0, 3.0 * total / 4.0];
    let mut parts: [Vec<CubicBez>; 4] = Default::default();
    let mut s = 0.0;
    for (c, l) in segs.iter().zip(&lens) {
        // Split this segment at every cut that falls inside it.
        let (mut rest, mut rest_s) = (*c, s);
        for (k, &cut) in cuts.iter().enumerate() {
            if rest_s < cut && cut < s + l {
                let t = rest.inv_arclen(cut - rest_s, 0.1);
                parts[k].push(rest.subsegment(0.0..t));
                rest = rest.subsegment(t..1.0);
                rest_s = cut;
            }
        }
        let k = cuts.iter().filter(|&&cut| cut <= rest_s).count();
        parts[k].push(rest);
        s += l;
    }
    let path_of = |cs: &[CubicBez]| {
        let mut p = BezPath::new();
        if let Some(first) = cs.first() {
            p.move_to(first.p0);
            for c in cs {
                p.curve_to(c.p1, c.p2, c.p3);
            }
        }
        p
    };
    let reversed = |cs: &[CubicBez]| -> Vec<CubicBez> { cs.iter().rev().map(|c| CubicBez::new(c.p3, c.p2, c.p1, c.p0)).collect() };
    (
        [path_of(&parts[0]), path_of(&reversed(&parts[1])), path_of(&parts[2]), path_of(&reversed(&parts[3]))],
        total,
    )
}
