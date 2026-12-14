//! Grape clusters: overlapping berries packed in a teardrop, each with a
//! woodcut shading crescent, capped by bracts and hung from a stalk.

use crate::rng::Rng;
use kurbo::{Arc, BezPath, Circle, Point, Shape, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FruitModel {
    pub rows: u32,
    /// Berries in the top row; the second row is one wider, then it tapers.
    pub top_width: u32,
    /// Row pitch as a multiple of berry radius.
    pub row_pitch: f64,
    /// Berry pitch within a row as a multiple of berry radius.
    pub berry_pitch: f64,
    /// Positional jitter as a fraction of berry radius.
    pub jitter: f64,
    /// Shading crescent width as a fraction of berry radius (0 = none).
    pub shade: f64,
    /// Berries shrink toward the bottom by this fraction.
    pub taper: f64,
    /// Chance an edge berry is missing, for a looser, hand-cut cluster.
    pub drop_chance: f64,
    /// Small pointed bracts capping the cluster.
    pub bracts: bool,
}

impl Default for FruitModel {
    fn default() -> Self {
        // Kelmscott grapes are plain paper discs with clear ink between them.
        FruitModel {
            rows: 6,
            top_width: 3,
            row_pitch: 1.95,
            berry_pitch: 2.25,
            jitter: 0.26,
            shade: 0.0,
            taper: 0.12,
            drop_chance: 0.3,
            bracts: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Cluster {
    /// Back to front drawing order.
    pub berries: Vec<Circle>,
    /// Ink shading crescents, one per berry, same order.
    pub shades: Vec<BezPath>,
    pub stalk: BezPath,
    /// Small bracts at the top of the cluster, paper filled.
    pub bracts: BezPath,
    pub center: Point,
    pub radius: f64,
}

impl FruitModel {
    /// Lay out a cluster of overall length `len`, centred on `center`,
    /// hanging away from `attach`.
    pub fn cluster(&self, attach: Point, center: Point, len: f64, rng: &mut Rng) -> Cluster {
        let d = center - attach;
        let d = if d.hypot() > 1e-9 { d.normalize() } else { Vec2::new(0.0, 1.0) };
        let n = Vec2::new(-d.y, d.x);
        let rows = self.rows.max(1) as usize;
        let rb = len / (self.row_pitch * (rows as f64 - 1.0) + 2.0);
        let top = center - d * (len / 2.0);

        let peak = self.top_width + 1;
        let widths: Vec<usize> = (0..rows)
            .map(|i| {
                if i == 0 {
                    self.top_width as usize
                } else {
                    let u = (i - 1) as f64 / (rows as f64 - 1.0).max(1.0);
                    ((peak as f64) * (1.0 - u.powf(1.4)) + rng.jitter(0.6)).round().max(1.0) as usize
                }
            })
            .collect();

        // Light comes from the attach side: shade the far edge of each berry.
        let light = -d;
        let mut berries = Vec::new();
        let mut shades = Vec::new();
        for (i, &wi) in widths.iter().enumerate().rev() {
            let u = i as f64 / (rows as f64 - 1.0).max(1.0);
            let y = rb + i as f64 * self.row_pitch * rb;
            let r = rb * (1.0 - self.taper * u) * rng.range(0.92, 1.0);
            for j in 0..wi {
                let edge = j == 0 || j + 1 == wi;
                if i > 0 && wi > 1 && edge && rng.chance(self.drop_chance) {
                    continue;
                }
                let x = (j as f64 - (wi as f64 - 1.0) / 2.0) * self.berry_pitch * rb;
                let jitter = Vec2::new(rng.jitter(self.jitter * rb), rng.jitter(self.jitter * rb));
                let c = top + d * y + n * x + jitter;
                berries.push(Circle::new(c, r));
                if self.shade > 0.0 {
                    // Crescent: arc on the shadow side, offset inward.
                    let a0 = (-light).atan2();
                    shades.push(Arc::new(c, Vec2::new(r * 0.76, r * 0.76), a0 - 0.95, 1.9, 0.0).to_path(0.01));
                } else {
                    shades.push(BezPath::new());
                }
            }
        }

        let mut stalk = BezPath::new();
        stalk.move_to(attach);
        let mid = attach.midpoint(top) + n * ((top - attach).hypot() * 0.2 * rng.jitter(1.0));
        stalk.quad_to(mid, top + d * (rb * 0.6));

        // Bracts: two or three small pointed leaves hugging the top.
        let mut bracts = BezPath::new();
        for k in 0..if self.bracts { 3 } else { 0 } {
            let ang = (k as f64 - 1.0) * 0.9 + rng.jitter(0.2);
            let dir = Vec2::new(d.x * ang.cos() - d.y * ang.sin(), d.x * ang.sin() + d.y * ang.cos());
            let side = Vec2::new(-dir.y, dir.x);
            let base = top + d * (rb * 0.3);
            let l = rb * rng.range(1.6, 2.2);
            bracts.move_to(base);
            bracts.quad_to(base + dir * (l * 0.5) + side * (rb * 0.55), base + dir * l);
            bracts.quad_to(base + dir * (l * 0.5) - side * (rb * 0.55), base);
            bracts.close_path();
        }

        Cluster { berries, shades, stalk, bracts, center, radius: len * 0.5 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cluster_hangs_away_from_attach() {
        let c = FruitModel::default().cluster(Point::new(0.0, 0.0), Point::new(0.0, 40.0), 40.0, &mut Rng::new(1));
        assert!(c.berries.len() > 10);
        assert!(c.berries.iter().all(|b| b.center.y > 10.0 && b.center.y < 70.0));
        assert_eq!(c.berries.len(), c.shades.len());
    }
}
