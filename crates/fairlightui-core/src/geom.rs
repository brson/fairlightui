//! Geometric primitives, in a scene's own pixels with a top-left origin.
//!
//! What layout, display lists and hit tests are in. A window's pixels have
//! types of their own, in [`crate::window`].

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A point in a scene's pixels.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const ZERO: Point = Point { x: 0.0, y: 0.0 };

    pub fn new(x: f32, y: f32) -> Self {
        Point { x, y }
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A width and height in a scene's pixels.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Size {
    pub w: f32,
    pub h: f32,
}

impl Size {
    pub const ZERO: Size = Size { w: 0.0, h: 0.0 };

    pub fn new(w: f32, h: f32) -> Self {
        Size { w, h }
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// An axis-aligned rectangle in a scene's pixels.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const ZERO: Rect = Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };

    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Rect { x, y, w, h }
    }

    pub fn from_size(size: Size) -> Self {
        Rect { x: 0.0, y: 0.0, w: size.w, h: size.h }
    }

    pub fn size(&self) -> Size {
        Size { w: self.w, h: self.h }
    }

    pub fn origin(&self) -> Point {
        Point { x: self.x, y: self.y }
    }

    pub fn max_x(&self) -> f32 {
        self.x + self.w
    }

    pub fn max_y(&self) -> f32 {
        self.y + self.h
    }

    pub fn center(&self) -> Point {
        Point { x: self.x + self.w / 2.0, y: self.y + self.h / 2.0 }
    }

    pub fn is_empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }

    pub fn translate(&self, dx: f32, dy: f32) -> Rect {
        Rect { x: self.x + dx, y: self.y + dy, ..*self }
    }

    /// Shrink on every side by `d`, clamping the result to a non-negative size.
    pub fn inset(&self, d: f32) -> Rect {
        Rect {
            x: self.x + d,
            y: self.y + d,
            w: (self.w - d * 2.0).max(0.0),
            h: (self.h - d * 2.0).max(0.0),
        }
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x < self.max_x() && p.y >= self.y && p.y < self.max_y()
    }

    /// The overlap of two rectangles, or an empty rectangle if they are disjoint.
    pub fn intersect(&self, other: &Rect) -> Rect {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let max_x = self.max_x().min(other.max_x());
        let max_y = self.max_y().min(other.max_y());
        Rect { x, y, w: (max_x - x).max(0.0), h: (max_y - y).max(0.0) }
    }

    /// The smallest rectangle containing both inputs, ignoring empty ones.
    pub fn union(&self, other: &Rect) -> Rect {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let max_x = self.max_x().max(other.max_x());
        let max_y = self.max_y().max(other.max_y());
        Rect { x, y, w: max_x - x, h: max_y - y }
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// Per-corner radii, ordered clockwise from the top left.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Corners {
    pub tl: f32,
    pub tr: f32,
    pub br: f32,
    pub bl: f32,
}

impl Corners {
    pub const ZERO: Corners = Corners { tl: 0.0, tr: 0.0, br: 0.0, bl: 0.0 };

    pub fn uniform(r: f32) -> Self {
        Corners { tl: r, tr: r, br: r, bl: r }
    }

    pub fn is_zero(&self) -> bool {
        self.tl == 0.0 && self.tr == 0.0 && self.br == 0.0 && self.bl == 0.0
    }

    /// Scale the radii down so that no pair along an edge exceeds that edge.
    ///
    /// This is the CSS overlapping-curves rule, and it is what turns a
    /// `uniform(w / 2)` radius on a square into a circle rather than an
    /// over-rounded shape.
    pub fn clamped_to(&self, size: Size) -> Corners {
        let mut f: f32 = 1.0;
        let pairs = [
            (self.tl + self.tr, size.w),
            (self.bl + self.br, size.w),
            (self.tl + self.bl, size.h),
            (self.tr + self.br, size.h),
        ];
        for (sum, extent) in pairs {
            if sum > extent && sum > 0.0 {
                f = f.min(extent / sum);
            }
        }
        Corners { tl: self.tl * f, tr: self.tr * f, br: self.br * f, bl: self.bl * f }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intersect_disjoint_is_empty() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        let b = Rect::new(20.0, 20.0, 10.0, 10.0);
        assert!(a.intersect(&b).is_empty());
    }

    #[test]
    fn intersect_overlap() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        let b = Rect::new(5.0, 5.0, 10.0, 10.0);
        assert_eq!(a.intersect(&b), Rect::new(5.0, 5.0, 5.0, 5.0));
    }

    #[test]
    fn contains_excludes_far_edge() {
        let r = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert!(r.contains(Point::new(0.0, 0.0)));
        assert!(r.contains(Point::new(9.9, 9.9)));
        assert!(!r.contains(Point::new(10.0, 5.0)));
    }

    #[test]
    fn corner_clamp_makes_a_circle_not_an_overshoot() {
        // A square with radius w/2 on every corner is exactly a circle: the
        // clamp must leave it alone.
        let c = Corners::uniform(50.0).clamped_to(Size::new(100.0, 100.0));
        assert_eq!(c, Corners::uniform(50.0));

        // Radii that would overlap get scaled down proportionally.
        let c = Corners::uniform(100.0).clamped_to(Size::new(100.0, 100.0));
        assert_eq!(c, Corners::uniform(50.0));
    }

    #[test]
    fn union_ignores_empty() {
        let a = Rect::ZERO;
        let b = Rect::new(5.0, 5.0, 2.0, 2.0);
        assert_eq!(a.union(&b), b);
        assert_eq!(b.union(&a), b);
    }
}
