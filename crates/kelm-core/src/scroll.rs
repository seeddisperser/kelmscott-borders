//! Scrolls: for every pocket of the main stem's wave (and every corner), find
//! the largest clear circle, then grow a tapered branch off the stem that
//! curls into it. The spiral's centre is left free for a terminal motif.

use crate::curve::{polyline_samples, rotate, sample_cubic};
use crate::geom::{Corner, Ring, Side};
use crate::plant::species::Species;
use crate::rng::Rng;
use crate::stem::Stem;
use crate::style::Style;
use kurbo::{Point, Vec2};
use std::f64::consts::PI;

#[derive(Clone, Debug)]
pub struct Pocket {
    pub center: Point,
    pub radius: f64,
    /// Stable key for this pocket's random stream.
    pub key: [u64; 3],
}

#[derive(Clone, Debug)]
pub struct Branch {
    pub pts: Vec<Point>,
    pub width0: f64,
    pub width1: f64,
    /// Spiral centre and the radius of its innermost coil.
    pub center: Point,
    pub inner_radius: f64,
    pub key: [u64; 3],
}

impl Branch {
    pub fn tip(&self) -> Point {
        *self.pts.last().unwrap()
    }

    pub fn tip_tangent(&self) -> Vec2 {
        let n = self.pts.len();
        let d = self.pts[n - 1] - self.pts[n - 2];
        if d.hypot() > 1e-12 { d.normalize() } else { Vec2::new(1.0, 0.0) }
    }
}

/// Distance from `p` to a polyline.
pub fn dist_to_polyline(pts: &[Point], p: Point) -> f64 {
    let mut best = f64::MAX;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let ab = b - a;
        let len2 = ab.hypot2();
        let t = if len2 > 1e-18 { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
        let q = a + ab * t;
        best = best.min((p - q).hypot());
    }
    best
}

/// Largest circle near `guess` that touches neither the stem nor the ring
/// edges. Coarse-to-fine grid search: robust, cheap, good enough for art.
pub fn largest_circle(stem_pts: &[Point], ring: &Ring, guess: Point, search: f64, clearance: f64) -> (Point, f64) {
    // Only stem segments near the search window can bound the circle.
    let reach = search * 2.5;
    let mut local: Vec<Point> = Vec::new();
    let mut runs: Vec<Vec<Point>> = Vec::new();
    for w in stem_pts.windows(2) {
        let near = (w[0] - guess).hypot() < reach || (w[1] - guess).hypot() < reach;
        if near {
            if local.is_empty() {
                local.push(w[0]);
            }
            local.push(w[1]);
        } else if !local.is_empty() {
            runs.push(std::mem::take(&mut local));
        }
    }
    if !local.is_empty() {
        runs.push(local);
    }
    let radius_at = |c: Point| -> f64 {
        let mut to_stem = f64::MAX;
        for run in &runs {
            to_stem = to_stem.min(dist_to_polyline(run, c));
        }
        if runs.is_empty() {
            to_stem = dist_to_polyline(stem_pts, c);
        }
        let to_edge = -ring.sdf(c);
        (to_stem - clearance).min(to_edge)
    };
    let mut best = guess;
    let mut best_r = radius_at(guess);
    let mut step = search / 5.0;
    for _ in 0..3 {
        let centre = best;
        for i in -5..=5 {
            for j in -5..=5 {
                let c = centre + Vec2::new(i as f64 * step, j as f64 * step);
                let r = radius_at(c);
                if r > best_r {
                    best_r = r;
                    best = c;
                }
            }
        }
        step /= 5.0;
    }
    (best, best_r)
}

/// Flatten the whole stem into one polyline for distance queries.
pub fn flatten_stem(stem: &Stem, spacing: f64) -> Vec<Point> {
    let mut pts = Vec::new();
    for seg in stem.segments() {
        for s in sample_cubic(&seg, spacing) {
            pts.push(s.pos);
        }
    }
    pts
}

/// Find every pocket: one per interior wave node and one per corner.
pub fn pockets(stem: &Stem, stem_pts: &[Point], ring: &Ring, style: &Style) -> Vec<Pocket> {
    let w_ref = ring.margins().mean();
    let clearance = style.stem_width * w_ref * 0.5;
    let mut found: Vec<Pocket> = Vec::new();

    for side in Side::ALL {
        let f = ring.frame(side);
        let n = stem.counts[side.index()];
        let len = f.length / n as f64;
        for j in 1..n {
            let wave = stem.waves.iter().find(|w| w.side == side && w.index == j).unwrap();
            let open = -wave.t0.signum();
            let guess = f.to_world(j as f64 * len, open * 0.35);
            let (c, r) = largest_circle(stem_pts, ring, guess, 0.5 * len, clearance);
            found.push(Pocket { center: c, radius: r, key: [side.index() as u64, j as u64, 0x706f_636b] });
        }
    }

    for corner in Corner::ALL {
        let turn = &stem.turns[corner.index()];
        let sq = ring.corner(corner);
        let (o, i) = (&ring.outer, &ring.inner);
        let (outer_pt, inner_pt) = match corner {
            Corner::TopLeft => (Point::new(o.x0, o.y0), Point::new(i.x0, i.y0)),
            Corner::TopRight => (Point::new(o.x1, o.y0), Point::new(i.x1, i.y0)),
            Corner::BottomRight => (Point::new(o.x1, o.y1), Point::new(i.x1, i.y1)),
            Corner::BottomLeft => (Point::new(o.x0, o.y1), Point::new(i.x0, i.y1)),
        };
        // If the turn hugs the outer edge the pocket is by the inner corner.
        let guess = if turn.sign > 0.0 {
            inner_pt + (outer_pt - inner_pt) * 0.35
        } else {
            outer_pt + (inner_pt - outer_pt) * 0.35
        };
        let search = 0.6 * sq.width().max(sq.height());
        let (c, r) = largest_circle(stem_pts, ring, guess, search, clearance);
        found.push(Pocket { center: c, radius: r, key: [4, corner.index() as u64, 0x706f_636b] });
    }

    // Drop tiny pockets and near-duplicates (keep the larger).
    let min_r = 0.12 * w_ref;
    found.retain(|p| p.radius > min_r);
    found.sort_by(|a, b| b.radius.partial_cmp(&a.radius).unwrap());
    let mut kept: Vec<Pocket> = Vec::new();
    for p in found {
        let dup = kept.iter().any(|k| (k.center - p.center).hypot() < 0.6 * (k.radius + p.radius));
        if !dup {
            kept.push(p);
        }
    }
    kept
}

/// Grow a branch from the stem into a pocket.
pub fn curl_into(stem_pts: &[Point], pocket: &Pocket, species: &Species, rng: &mut Rng) -> Option<Vec<Point>> {
    let samples = polyline_samples(stem_pts);
    // Closest stem sample to the pocket centre.
    let (ci, _) = samples
        .iter()
        .enumerate()
        .map(|(i, s)| (i, (s.pos - pocket.center).hypot()))
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())?;
    // Depart a little before or after the closest approach.
    let back = pocket.radius * rng.range(0.6, 1.1);
    let dir = if rng.chance(0.5) { -1.0 } else { 1.0 };
    let mut ai = ci;
    let mut travelled = 0.0;
    while travelled < back {
        let next = (ai as i64 + dir as i64).rem_euclid(samples.len() as i64) as usize;
        travelled += (samples[next].pos - samples[ai].pos).hypot();
        ai = next;
    }
    let anchor = samples[ai].pos;
    let mut a_dir = samples[ai].tangent * dir;
    // Lean the departure toward the pocket.
    let to_c = (pocket.center - anchor).normalize();
    let lean = a_dir.cross(to_c).signum() * (25f64).to_radians();
    a_dir = rotate(a_dir, lean);

    let mut r0 = pocket.radius * species.spiral_fill;
    let d = anchor - pocket.center;
    let l = d.hypot();
    if l <= r0 * 1.05 {
        r0 = l * 0.8;
    }
    if r0 < 1e-6 {
        return None;
    }
    // Tangent points from the anchor to the entry circle.
    let alpha = (r0 / l).acos();
    let beta = d.atan2();
    let cands = [beta + alpha, beta - alpha].map(|th| pocket.center + Vec2::new(th.cos(), th.sin()) * r0);
    let (t_pt, _) = cands
        .iter()
        .map(|t| (*t, (*t - anchor).normalize().dot(a_dir)))
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap())?;
    let entry_dir = (t_pt - anchor).normalize();
    let omega = (t_pt - pocket.center).cross(entry_dir).signum();

    // Hermite lead-in from the anchor to the tangent point.
    let mut pts = Vec::new();
    let m = (t_pt - anchor).hypot() * 0.9;
    let (p0, p1) = (anchor, t_pt);
    let (m0, m1) = (a_dir * m, entry_dir * m);
    for i in 0..=5 {
        let t = i as f64 / 5.0;
        let (t2, t3) = (t * t, t * t * t);
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        pts.push(Point::new(
            h00 * p0.x + h10 * m0.x + h01 * p1.x + h11 * m1.x,
            h00 * p0.y + h10 * m0.y + h01 * p1.y + h11 * m1.y,
        ));
    }

    // Spiral inward.
    let turns = species.spiral_turns * (1.0 + rng.jitter(species.spiral_turns_jitter));
    let theta0 = (t_pt - pocket.center).atan2();
    let r_end = r0 * 0.28;
    let n = ((turns * 14.0) as usize).max(6);
    for i in 1..=n {
        let u = i as f64 / n as f64;
        let th = theta0 + omega * turns * 2.0 * PI * u;
        let r = r_end + (r0 - r_end) * (1.0 - u);
        pts.push(pocket.center + Vec2::new(th.cos(), th.sin()) * r);
    }
    Some(pts)
}

/// Grow a spiral into every pocket except those on sides in `braid`; those
/// pockets are returned (second list) for the caller to fill another way.
pub fn grow(
    stem: &Stem,
    stem_pts: &[Point],
    ring: &Ring,
    style: &Style,
    species: &Species,
    seed: u64,
    braid: [bool; 4],
) -> (Vec<Pocket>, Vec<Branch>, Vec<Pocket>) {
    let w_ref = ring.margins().mean();
    let sw = style.stem_width * w_ref;
    let pockets = pockets(stem, stem_pts, ring, style);
    let mut branches = Vec::with_capacity(pockets.len());
    let mut braided = Vec::new();
    for p in &pockets {
        if p.key[0] < 4 && braid[p.key[0] as usize] {
            braided.push(p.clone());
            continue;
        }
        let mut rng = Rng::keyed(seed, &p.key);
        if let Some(pts) = curl_into(stem_pts, p, species, &mut rng) {
            branches.push(Branch {
                pts,
                width0: sw * species.branch_width[0],
                width1: sw * species.branch_width[1],
                center: p.center,
                inner_radius: p.radius * species.spiral_fill * 0.28,
                key: p.key,
            });
        }
    }
    (pockets, branches, braided)
}
