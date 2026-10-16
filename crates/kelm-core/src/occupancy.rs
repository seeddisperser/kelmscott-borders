//! Coarse occupancy for placement: every drawn thing registers a few discs;
//! `free_radius` answers "how much clear room is there around this point".
//! A uniform grid hash keeps queries cheap for a few thousand discs.

use kurbo::{Point, Rect};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
pub struct Disc {
    pub center: Point,
    pub radius: f64,
}

#[derive(Clone, Debug)]
pub struct Occupancy {
    cell: f64,
    discs: Vec<Disc>,
    grid: HashMap<(i32, i32), Vec<usize>>,
    max_radius: f64,
}

impl Occupancy {
    pub fn new(cell: f64) -> Self {
        Occupancy { cell: cell.max(1e-6), discs: Vec::new(), grid: HashMap::new(), max_radius: 0.0 }
    }

    fn key(&self, p: Point) -> (i32, i32) {
        ((p.x / self.cell).floor() as i32, (p.y / self.cell).floor() as i32)
    }

    pub fn add(&mut self, center: Point, radius: f64) {
        let idx = self.discs.len();
        self.discs.push(Disc { center, radius });
        self.max_radius = self.max_radius.max(radius);
        let r = Rect::new(center.x - radius, center.y - radius, center.x + radius, center.y + radius);
        let (x0, y0) = self.key(Point::new(r.x0, r.y0));
        let (x1, y1) = self.key(Point::new(r.x1, r.y1));
        for gx in x0..=x1 {
            for gy in y0..=y1 {
                self.grid.entry((gx, gy)).or_default().push(idx);
            }
        }
    }

    /// Register a polyline as a chain of discs of the given radius.
    pub fn add_polyline(&mut self, pts: &[Point], radius: f64) {
        for p in pts {
            self.add(*p, radius);
        }
    }

    /// Distance from `p` to the nearest disc edge, capped at `cap`.
    /// Negative when `p` is inside a disc.
    pub fn free_radius(&self, p: Point, cap: f64) -> f64 {
        let reach = cap + self.max_radius;
        let (x0, y0) = self.key(Point::new(p.x - reach, p.y - reach));
        let (x1, y1) = self.key(Point::new(p.x + reach, p.y + reach));
        let mut best = cap;
        for gx in x0..=x1 {
            for gy in y0..=y1 {
                if let Some(ids) = self.grid.get(&(gx, gy)) {
                    for &i in ids {
                        let d = &self.discs[i];
                        let dist = (d.center - p).hypot() - d.radius;
                        if dist < best {
                            best = dist;
                        }
                    }
                }
            }
        }
        best
    }

    pub fn len(&self) -> usize {
        self.discs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.discs.is_empty()
    }

    pub fn discs(&self) -> &[Disc] {
        &self.discs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_radius_measures_gap() {
        let mut o = Occupancy::new(10.0);
        o.add(Point::new(0.0, 0.0), 5.0);
        assert!((o.free_radius(Point::new(20.0, 0.0), 100.0) - 15.0).abs() < 1e-9);
        assert_eq!(o.free_radius(Point::new(500.0, 0.0), 100.0), 100.0);
        assert!(o.free_radius(Point::new(1.0, 0.0), 100.0) < 0.0);
    }
}
