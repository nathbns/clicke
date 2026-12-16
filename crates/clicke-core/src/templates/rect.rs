//! A rectangle with `CGRect`'s arithmetic, for the templates' geometry: fractions of an image
//! (0…1 from its top left) or canvas points.

/// `x`, `y` (top left), width and height. Always standardized (positive size) once made by
/// [`Rect::new`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    /// The whole image, in fractions of it.
    pub const UNIT: Rect = Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 };
    pub const ZERO: Rect = Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };

    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Rect {
        let (x, w) = if w < 0.0 { (x + w, -w) } else { (x, w) };
        let (y, h) = if h < 0.0 { (y + h, -h) } else { (y, h) };
        Rect { x, y, w, h }
    }

    /// `[x, y, w, h]`.
    pub fn from_array(r: [f64; 4]) -> Rect { Rect::new(r[0], r[1], r[2], r[3]) }

    pub fn to_array(self) -> [f64; 4] { [self.x, self.y, self.w, self.h] }

    pub fn min_x(&self) -> f64 { self.x }
    pub fn min_y(&self) -> f64 { self.y }
    pub fn max_x(&self) -> f64 { self.x + self.w }
    pub fn max_y(&self) -> f64 { self.y + self.h }
    pub fn mid_x(&self) -> f64 { self.x + self.w / 2.0 }
    pub fn mid_y(&self) -> f64 { self.y + self.h / 2.0 }
    pub fn area(&self) -> f64 { self.w * self.h }

    /// The shared part; `None` when they don't overlap (`CGRect.null`). Rects that only touch
    /// share an empty rect, as `CGRect.intersection` has it.
    pub fn intersection(&self, other: &Rect) -> Option<Rect> {
        let x0 = self.min_x().max(other.min_x());
        let y0 = self.min_y().max(other.min_y());
        let x1 = self.max_x().min(other.max_x());
        let y1 = self.max_y().min(other.max_y());
        (x1 >= x0 && y1 >= y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
    }

    /// `intersection`, or an empty rect at the origin when they don't overlap (what a null
    /// `CGRect` measures).
    pub fn clipped(&self, other: &Rect) -> Rect { self.intersection(other).unwrap_or(Rect::ZERO) }

    /// Whether they share some area (`CGRect.intersects`: touching edges don't count).
    pub fn intersects(&self, other: &Rect) -> bool {
        self.intersection(other).is_some_and(|r| r.w > 0.0 && r.h > 0.0)
    }

    /// The smallest rect holding both.
    pub fn union(&self, other: &Rect) -> Rect {
        let x0 = self.min_x().min(other.min_x());
        let y0 = self.min_y().min(other.min_y());
        let x1 = self.max_x().max(other.max_x());
        let y1 = self.max_y().max(other.max_y());
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    /// `CGRect.insetBy(dx:dy:)` (negative values grow it).
    pub fn inset(&self, dx: f64, dy: f64) -> Rect { Rect::new(self.x + dx, self.y + dy, self.w - 2.0 * dx, self.h - 2.0 * dy) }

    pub fn offset(&self, dx: f64, dy: f64) -> Rect { Rect { x: self.x + dx, y: self.y + dy, ..*self } }

    /// `CGRect.contains(CGRect)`: `other` entirely inside (edges included).
    pub fn contains(&self, other: &Rect) -> bool {
        other.min_x() >= self.min_x() && other.min_y() >= self.min_y() && other.max_x() <= self.max_x() && other.max_y() <= self.max_y()
    }

    /// `CGRect.contains(CGPoint)`: the max edges are outside.
    pub fn contains_point(&self, x: f64, y: f64) -> bool { x >= self.min_x() && x < self.max_x() && y >= self.min_y() && y < self.max_y() }

    /// The rect of a part (`self`, 0…1) of `frame` (points).
    pub fn within(&self, frame: &Rect) -> Rect {
        Rect::new(frame.x + self.x * frame.w, frame.y + self.y * frame.h, self.w * frame.w, self.h * frame.h)
    }

    /// The rect (pixels) as fractions of an image of `size` pixels.
    pub fn unit_in(&self, size: [f64; 2]) -> Rect {
        let (w, h) = (size[0].max(1e-9), size[1].max(1e-9));
        Rect::new(self.x / w, self.y / h, self.w / w, self.h / h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn behaves_like_cgrect() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        let b = Rect::new(10.0, 0.0, 5.0, 5.0);
        assert!(!a.intersects(&b), "touching edges don't count");
        assert_eq!(a.intersection(&b), Some(Rect::new(10.0, 0.0, 0.0, 5.0)));
        assert_eq!(a.intersection(&Rect::new(20.0, 0.0, 1.0, 1.0)), None);
        assert_eq!(a.union(&b), Rect::new(0.0, 0.0, 15.0, 10.0));
        assert_eq!(a.inset(-1.0, 2.0), Rect::new(-1.0, 2.0, 12.0, 6.0));
        assert!(a.contains(&Rect::new(0.0, 0.0, 10.0, 10.0)));
        assert!(!a.contains_point(10.0, 5.0));
        assert_eq!(Rect::new(5.0, 5.0, -2.0, -2.0), Rect::new(3.0, 3.0, 2.0, 2.0));
        assert_eq!(Rect::new(0.5, 0.5, 0.5, 0.5).within(&Rect::new(10.0, 20.0, 100.0, 200.0)), Rect::new(60.0, 120.0, 50.0, 100.0));
    }
}
