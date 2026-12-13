//! Plain geometry in screen points: +x is right, +y is down, the origin is the top-left corner.
//!
//! All three types are `Copy`: small values that are copied, never shared or mutated in place.

/// How close two numbers must be to count as equal (layout maths is floating point).
pub const EPS: f64 = 1e-6;

/// A point on screen.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Point { x, y }
    }

    /// Straight-line distance to `other`.
    pub fn distance(self, other: Point) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

/// A width and a height.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

impl Size {
    pub const fn new(width: f64, height: f64) -> Self {
        Size { width, height }
    }
}

/// An axis-aligned rectangle: its top-left corner and its size.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Rect { x, y, width, height }
    }

    /// The rectangle from the origin with this size (a whole screen).
    pub const fn from_size(s: Size) -> Self {
        Rect::new(0.0, 0.0, s.width, s.height)
    }

    pub fn max_x(&self) -> f64 {
        self.x + self.width
    }
    pub fn max_y(&self) -> f64 {
        self.y + self.height
    }
    pub fn mid_x(&self) -> f64 {
        self.x + self.width / 2.0
    }
    pub fn mid_y(&self) -> f64 {
        self.y + self.height / 2.0
    }

    /// True when it has no area.
    pub fn is_empty(&self) -> bool {
        self.width <= EPS || self.height <= EPS
    }

    /// True when the two overlap by more than a hair. Rectangles that only share an edge (two
    /// neighbouring keys) do not intersect.
    pub fn intersects(&self, o: &Rect) -> bool {
        let w = self.max_x().min(o.max_x()) - self.x.max(o.x);
        let h = self.max_y().min(o.max_y()) - self.y.max(o.y);
        w > EPS && h > EPS
    }

    /// True when `p` is inside (the top and left edges count, the bottom and right don't, so a
    /// point on a shared edge belongs to exactly one of two neighbouring keys).
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x < self.max_x() && p.y >= self.y && p.y < self.max_y()
    }

    /// True when `o` lies entirely inside this rectangle.
    pub fn contains_rect(&self, o: &Rect) -> bool {
        o.x >= self.x - EPS && o.y >= self.y - EPS && o.max_x() <= self.max_x() + EPS && o.max_y() <= self.max_y() + EPS
    }

    /// Shrunk by `dx` on the left and right and `dy` on the top and bottom (negative grows it).
    pub fn inset(&self, dx: f64, dy: f64) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.width - 2.0 * dx, self.height - 2.0 * dy)
    }

    /// The smallest rectangle holding both.
    pub fn union(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Rect::new(x, y, self.max_x().max(o.max_x()) - x, self.max_y().max(o.max_y()) - y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_touch_but_do_not_intersect() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        let b = Rect::new(10.0, 0.0, 10.0, 10.0);
        assert!(!a.intersects(&b));
        assert!(a.intersects(&Rect::new(9.0, 9.0, 5.0, 5.0)));
        // A point on the shared edge belongs to the right-hand one only.
        assert!(!a.contains(Point::new(10.0, 5.0)) && b.contains(Point::new(10.0, 5.0)));
        assert_eq!(a.union(&b), Rect::new(0.0, 0.0, 20.0, 10.0));
    }
}
