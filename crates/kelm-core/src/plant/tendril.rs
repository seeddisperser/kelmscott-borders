//! Tendrils: thin curling strokes that fill small voids.

use crate::curve::rotate;
use kurbo::{Point, Vec2};
use std::f64::consts::PI;

/// A polyline that leaves `attach` along `dir`, bends for `lead`, then
/// curls `turns` times with sense `sign` into a coil of `radius`. A `bend`
/// against the coil's sense gives an S; with it, a C.
pub fn tendril(attach: Point, dir: Vec2, lead: f64, radius: f64, turns: f64, sign: f64, bend: f64) -> Vec<Point> {
    let mut pts = Vec::new();
    let n_lead = 6;
    let mut p = attach;
    let mut d = dir;
    pts.push(p);
    for i in 0..n_lead {
        let step = lead / n_lead as f64;
        d = rotate(d, bend * (i as f64 + 1.0) / n_lead as f64 * 0.5);
        p += d * step;
        pts.push(p);
    }
    // Coil centre sits to the `sign` side of the current heading.
    let centre = p + rotate(d, sign * PI / 2.0) * radius;
    let theta0 = (p - centre).atan2();
    let steps = ((turns * 12.0) as usize).max(6);
    for i in 1..=steps {
        let u = i as f64 / steps as f64;
        let th = theta0 + sign * turns * 2.0 * PI * u;
        let r = radius * (1.0 - 0.7 * u);
        pts.push(centre + Vec2::new(th.cos(), th.sin()) * r);
    }
    pts
}
