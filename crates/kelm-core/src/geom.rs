//! Ring geometry: the border band between an outer rectangle and the inner
//! content rectangle, decomposed into four side strips and four corner squares.
//!
//! Travel around the ring is clockwise in screen coordinates (y down):
//! Top runs left→right, Right runs top→bottom, Bottom runs right→left,
//! Left runs bottom→top. Side `i` runs from corner `i` to corner `i+1`.

use kurbo::{Point, Rect, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Margins {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl Margins {
    pub fn uniform(m: f64) -> Self {
        Margins { top: m, right: m, bottom: m, left: m }
    }

    /// Book-like proportion for the web: equal top and sides, heavier bottom.
    pub fn book(unit: f64) -> Self {
        Margins { top: unit, right: unit, bottom: unit * 1.4, left: unit }
    }

    pub fn of(&self, side: Side) -> f64 {
        match side {
            Side::Top => self.top,
            Side::Right => self.right,
            Side::Bottom => self.bottom,
            Side::Left => self.left,
        }
    }

    pub fn min(&self) -> f64 {
        self.top.min(self.right).min(self.bottom).min(self.left)
    }

    pub fn mean(&self) -> f64 {
        (self.top + self.right + self.bottom + self.left) / 4.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Side {
    Top = 0,
    Right = 1,
    Bottom = 2,
    Left = 3,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::Top, Side::Right, Side::Bottom, Side::Left];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn next(self) -> Side {
        Side::ALL[(self.index() + 1) % 4]
    }

    /// Unit tangent of clockwise travel along this side.
    pub fn tangent(self) -> Vec2 {
        match self {
            Side::Top => Vec2::new(1.0, 0.0),
            Side::Right => Vec2::new(0.0, 1.0),
            Side::Bottom => Vec2::new(-1.0, 0.0),
            Side::Left => Vec2::new(0.0, -1.0),
        }
    }

    /// Unit normal pointing away from the content, toward the outer edge.
    pub fn outward(self) -> Vec2 {
        match self {
            Side::Top => Vec2::new(0.0, -1.0),
            Side::Right => Vec2::new(1.0, 0.0),
            Side::Bottom => Vec2::new(0.0, 1.0),
            Side::Left => Vec2::new(-1.0, 0.0),
        }
    }
}

/// Corners in clockwise order. Corner `i` is where side `i` begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Corner {
    TopLeft = 0,
    TopRight = 1,
    BottomRight = 2,
    BottomLeft = 3,
}

impl Corner {
    pub const ALL: [Corner; 4] =
        [Corner::TopLeft, Corner::TopRight, Corner::BottomRight, Corner::BottomLeft];

    pub fn index(self) -> usize {
        self as usize
    }

    /// The side that ends at this corner.
    pub fn side_before(self) -> Side {
        Side::ALL[(self.index() + 3) % 4]
    }

    /// The side that starts at this corner.
    pub fn side_after(self) -> Side {
        Side::ALL[self.index()]
    }
}

/// Signed distance to an axis-aligned rectangle: negative inside.
pub fn rect_sdf(r: &Rect, p: Point) -> f64 {
    let c = r.center();
    let half = Vec2::new(r.width() / 2.0, r.height() / 2.0);
    let d = Vec2::new((p.x - c.x).abs() - half.x, (p.y - c.y).abs() - half.y);
    let outside = Vec2::new(d.x.max(0.0), d.y.max(0.0)).hypot();
    let inside = d.x.max(d.y).min(0.0);
    outside + inside
}

/// A local coordinate frame along one side of the ring.
///
/// `s` runs along the side from 0 to `length`; `t` runs across the strip,
/// with -1 at the inner edge, 0 on the midline and +1 at the outer edge.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub side: Side,
    pub origin: Point,
    pub u: Vec2,
    pub n: Vec2,
    pub length: f64,
    pub half_width: f64,
}

impl Frame {
    pub fn to_world(&self, s: f64, t: f64) -> Point {
        self.origin + self.u * s + self.n * (t * self.half_width)
    }

    pub fn to_local(&self, p: Point) -> (f64, f64) {
        let d = p - self.origin;
        (d.dot(self.u), d.dot(self.n) / self.half_width)
    }

    pub fn width(&self) -> f64 {
        self.half_width * 2.0
    }
}

/// The border band.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub outer: Rect,
    pub inner: Rect,
}

impl Ring {
    pub fn new(width: f64, height: f64, m: Margins) -> Ring {
        let outer = Rect::new(0.0, 0.0, width, height);
        let inner = Rect::new(m.left, m.top, width - m.right, height - m.bottom);
        Ring { outer, inner }
    }

    pub fn margins(&self) -> Margins {
        Margins {
            top: self.inner.y0 - self.outer.y0,
            right: self.outer.x1 - self.inner.x1,
            bottom: self.outer.y1 - self.inner.y1,
            left: self.inner.x0 - self.outer.x0,
        }
    }

    /// Strip thickness on a side.
    pub fn width_of(&self, side: Side) -> f64 {
        self.margins().of(side)
    }

    /// A ring shrunk by `outer_inset` at the outer edge and `inner_inset` at
    /// the inner edge (both measured into the band).
    pub fn inset(&self, outer_inset: f64, inner_inset: f64) -> Ring {
        Ring {
            outer: self.outer.inset(-outer_inset),
            inner: self.inner.inset(inner_inset),
        }
    }

    /// Signed distance to the band: negative inside the band, positive in the
    /// content area or beyond the outer edge.
    pub fn sdf(&self, p: Point) -> f64 {
        rect_sdf(&self.outer, p).max(-rect_sdf(&self.inner, p))
    }

    pub fn contains(&self, p: Point, inset: f64) -> bool {
        self.sdf(p) <= -inset
    }

    /// The side strip, excluding corner squares.
    pub fn strip(&self, side: Side) -> Rect {
        let (o, i) = (&self.outer, &self.inner);
        match side {
            Side::Top => Rect::new(i.x0, o.y0, i.x1, i.y0),
            Side::Right => Rect::new(i.x1, i.y0, o.x1, i.y1),
            Side::Bottom => Rect::new(i.x0, i.y1, i.x1, o.y1),
            Side::Left => Rect::new(o.x0, i.y0, i.x0, i.y1),
        }
    }

    pub fn corner(&self, c: Corner) -> Rect {
        let (o, i) = (&self.outer, &self.inner);
        match c {
            Corner::TopLeft => Rect::new(o.x0, o.y0, i.x0, i.y0),
            Corner::TopRight => Rect::new(i.x1, o.y0, o.x1, i.y0),
            Corner::BottomRight => Rect::new(i.x1, i.y1, o.x1, o.y1),
            Corner::BottomLeft => Rect::new(o.x0, i.y1, i.x0, o.y1),
        }
    }

    /// Local frame for a side, origin on the midline at the start of the strip.
    pub fn frame(&self, side: Side) -> Frame {
        let strip = self.strip(side);
        let u = side.tangent();
        let n = side.outward();
        let (length, half_width) = match side {
            Side::Top | Side::Bottom => (strip.width(), strip.height() / 2.0),
            Side::Right | Side::Left => (strip.height(), strip.width() / 2.0),
        };
        let c = strip.center();
        let origin = c - u * (length / 2.0);
        Frame { side, origin, u, n, length, half_width }
    }

    /// Area of the band.
    pub fn area(&self) -> f64 {
        self.outer.area() - self.inner.area()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring() -> Ring {
        Ring::new(800.0, 600.0, Margins { top: 60.0, right: 70.0, bottom: 90.0, left: 50.0 })
    }

    #[test]
    fn margins_round_trip() {
        let r = ring();
        let m = r.margins();
        assert_eq!(m.top, 60.0);
        assert_eq!(m.right, 70.0);
        assert_eq!(m.bottom, 90.0);
        assert_eq!(m.left, 50.0);
    }

    #[test]
    fn sdf_signs() {
        let r = ring();
        assert!(r.sdf(Point::new(400.0, 300.0)) > 0.0, "content is outside band");
        assert!(r.sdf(Point::new(400.0, 30.0)) < 0.0, "top strip is inside band");
        assert!(r.sdf(Point::new(-5.0, 30.0)) > 0.0, "beyond outer is outside band");
        assert!(r.sdf(Point::new(20.0, 20.0)) < 0.0, "corner square is inside band");
    }

    #[test]
    fn frames_travel_clockwise_and_meet_at_corners() {
        let r = ring();
        for side in Side::ALL {
            let f = r.frame(side);
            let end = f.to_world(f.length, 0.0);
            let g = r.frame(side.next());
            let start = g.to_world(0.0, 0.0);
            // End of one side and start of the next differ only by the corner square.
            let corner = r.corner(Corner::ALL[side.next().index()]);
            assert!(corner.inflate(1e-6, 1e-6).contains(end) || rect_sdf(&corner, end) < 1e-6);
            assert!(rect_sdf(&corner, start) < 1e-6);
            // Outward normal really points out of the content.
            let outward_pt = f.to_world(f.length / 2.0, 1.0);
            assert!((rect_sdf(&r.outer, outward_pt)).abs() < 1e-6, "t=+1 is on the outer edge");
            let inward_pt = f.to_world(f.length / 2.0, -1.0);
            assert!((rect_sdf(&r.inner, inward_pt)).abs() < 1e-6, "t=-1 is on the inner edge");
        }
    }

    #[test]
    fn local_round_trip() {
        let r = ring();
        for side in Side::ALL {
            let f = r.frame(side);
            let p = f.to_world(12.3, -0.4);
            let (s, t) = f.to_local(p);
            assert!((s - 12.3).abs() < 1e-9);
            assert!((t + 0.4).abs() < 1e-9);
        }
    }
}
