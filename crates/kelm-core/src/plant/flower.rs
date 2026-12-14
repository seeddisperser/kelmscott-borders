//! Flowers: a flat five-petal dog rose seen face-on, and a bud in profile.

use crate::curve::tapered_outline;
use crate::plant::leaf::{Individual, LeafGlyph, LeafModel, View};
use crate::rng::Rng;
use kurbo::{Affine, BezPath, Circle, Point, Shape, Vec2};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FlowerModel {
    pub petals: u32,
    /// Petal half-width as a fraction of petal length.
    pub petal_width: f64,
    /// Depth of the notch at each petal tip.
    pub petal_notch: f64,
    /// Central disc radius as a fraction of flower radius.
    pub center_radius: f64,
    pub stamens: u32,
    /// Radial ink lines per petal.
    pub petal_lines: u32,
    /// Rotation between petal and its lines, degrees, for a slight spin.
    pub twist_deg: f64,
}

impl Default for FlowerModel {
    fn default() -> Self {
        FlowerModel::rose()
    }
}

impl FlowerModel {
    pub fn rose() -> Self {
        FlowerModel { petals: 5, petal_width: 0.5, petal_notch: 0.14, center_radius: 0.3, stamens: 12, petal_lines: 3, twist_deg: 7.0 }
    }

    fn petal_path(&self) -> BezPath {
        let w = self.petal_width;
        let n = self.petal_notch;
        let mut p = BezPath::new();
        p.move_to(Point::new(0.0, 0.05));
        p.curve_to(Point::new(0.75 * w, 0.02), Point::new(1.05 * w, 0.55), Point::new(0.6 * w, 0.9));
        p.curve_to(Point::new(0.4 * w, 1.05), Point::new(0.12 * w, 1.0), Point::new(0.0, 1.0 - n));
        p.curve_to(Point::new(-0.12 * w, 1.0), Point::new(-0.4 * w, 1.05), Point::new(-0.6 * w, 0.9));
        p.curve_to(Point::new(-1.05 * w, 0.55), Point::new(-0.75 * w, 0.02), Point::new(0.0, 0.05));
        p.close_path();
        p
    }

    /// Unit-frame flower: centre at the origin, radius 1.
    pub fn glyph(&self, rng: &mut Rng) -> FlowerGlyph {
        let petal = self.petal_path();
        let k = self.petals.max(3) as usize;
        let mut petals = Vec::with_capacity(k);
        let mut lines = BezPath::new();
        let base_r = self.center_radius * 0.45;
        let spin = rng.range(0.0, 2.0 * PI);
        for i in 0..k {
            let ang = spin + 2.0 * PI * i as f64 / k as f64 + rng.jitter(0.06);
            let len = (1.0 - base_r) * (1.0 + rng.jitter(0.05));
            let a = Affine::rotate(ang - PI / 2.0) * Affine::translate((0.0, base_r)) * Affine::scale(len);
            petals.push(a * petal.clone());
            let twist = self.twist_deg.to_radians();
            for j in 0..self.petal_lines {
                let f = (j as f64 + 0.5) / self.petal_lines as f64 - 0.5;
                let la = ang + f * 0.55 + twist * 0.3;
                let s = base_r + 0.18;
                let e = base_r + len * (0.62 - 0.12 * f.abs() * 2.0);
                let pts: Vec<Point> = (0..=4)
                    .map(|q| {
                        let u = q as f64 / 4.0;
                        let r = s + (e - s) * u;
                        let bow = 0.03 * (u * PI).sin() * f.signum();
                        Point::new(r * la.cos() - bow * la.sin(), r * la.sin() + bow * la.cos())
                    })
                    .collect();
                lines.extend(tapered_outline(&pts, |u| 0.028 * (1.0 - 0.6 * u)).elements().iter().cloned());
            }
        }
        let center = Circle::new(Point::ZERO, self.center_radius).to_path(0.01);
        let mut dots = BezPath::new();
        for i in 0..self.stamens {
            let ang = 2.0 * PI * i as f64 / self.stamens as f64 + rng.jitter(0.1);
            let r = self.center_radius * rng.range(0.55, 0.72);
            dots.extend(Circle::new(Point::new(r * ang.cos(), r * ang.sin()), self.center_radius * 0.11).to_path(0.02).elements().iter().cloned());
        }
        dots.extend(Circle::new(Point::ZERO, self.center_radius * 0.16).to_path(0.02).elements().iter().cloned());
        FlowerGlyph { petals, lines, center, dots }
    }

    /// A closed bud in profile: pointed ovoid with sepals, base at origin.
    pub fn bud(&self, rng: &mut Rng) -> LeafGlyph {
        let body = LeafModel {
            lobes: 1,
            lobe_depth: 0.0,
            sinus_width: 0.4,
            serration: 0.0,
            serration_freq: 1.0,
            tooth_sharp: 0.5,
            notch: 0.0,
            lobe_point: 0.25,
            tip_bias: -0.15,
            aspect: 0.55,
            vein_width: 0.03,
            veinlets: 0,
            asymmetry: 0.0,
            tooth_jitter: 0.0,
            individual: Individual::default(),
        };
        let mut g = body.glyph(0.01, &View::Flat);
        g.veins.clear();
        // Two petal seams and three sepals.
        for side in [-1.0, 1.0] {
            let pts: Vec<Point> = (0..=5)
                .map(|i| {
                    let u = i as f64 / 5.0;
                    Point::new(side * 0.16 * (u * PI).sin() * (1.0 + rng.jitter(0.2)), 0.12 + 0.78 * u)
                })
                .collect();
            g.veins.push(tapered_outline(&pts, |u| 0.03 * (1.0 - 0.5 * u)));
        }
        for ang in [-0.55f64, 0.0, 0.55] {
            let dir = Vec2::new(ang.sin(), ang.cos());
            let pts: Vec<Point> = (0..=3).map(|i| Point::ZERO + dir * (0.45 * i as f64 / 3.0)).collect();
            g.outline.extend(tapered_outline(&pts, |u| 0.11 * (1.0 - u * u)).elements().iter().cloned());
        }
        g.bbox = g.outline.bounding_box();
        g
    }
}

#[derive(Clone, Debug)]
pub struct FlowerGlyph {
    /// Back to front.
    pub petals: Vec<BezPath>,
    /// Ink-filled tapered lines on the petals, one path.
    pub lines: BezPath,
    pub center: BezPath,
    /// Stamen dots, one path.
    pub dots: BezPath,
}

impl FlowerGlyph {
    pub fn placed(&self, center: Point, radius: f64, angle: f64) -> FlowerGlyph {
        let a = Affine::translate(center.to_vec2()) * Affine::rotate(angle) * Affine::scale(radius);
        FlowerGlyph {
            petals: self.petals.iter().map(|p| a * p.clone()).collect(),
            lines: a * self.lines.clone(),
            center: a * self.center.clone(),
            dots: a * self.dots.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rose_glyph_spans_unit_radius() {
        let g = FlowerModel::rose().glyph(&mut Rng::new(1));
        let mut bb = g.petals[0].bounding_box();
        for p in &g.petals {
            bb = bb.union(p.bounding_box());
        }
        assert!(bb.x1 > 0.85 && bb.x0 < -0.85 && bb.y1 > 0.85 && bb.y0 < -0.85, "{bb:?}");
        assert_eq!(g.petals.len(), 5);
    }
}
