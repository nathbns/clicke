//! Points, rectangles and the math of the area selection (port of `SelectionGeometry.swift`).
//!
//! Coordinates are AppKit's (points, y up) unless a function says otherwise. Selections are
//! made of whole points: on a Retina display that's an even number of pixels, as with the
//! system's own selection.

/// A point, in whatever space the caller works in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    pub fn distance(self, other: Point) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

/// A width and a height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

impl Size {
    pub const fn new(width: f64, height: f64) -> Size {
        Size { width, height }
    }
}

/// A rectangle like `CGRect`: an origin (its minimum corner) and a size, never negative here.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect { x, y, width, height }
    }

    pub fn min_x(&self) -> f64 {
        self.x
    }
    pub fn min_y(&self) -> f64 {
        self.y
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
    pub fn size(&self) -> Size {
        Size::new(self.width, self.height)
    }

    /// Like `CGRect.contains`: the max edges are outside.
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.min_x() && p.x < self.max_x() && p.y >= self.min_y() && p.y < self.max_y()
    }

    /// The overlap, or `None` when the rectangles don't overlap (`CGRect.null`). Touching
    /// rectangles overlap on a line: an empty rectangle.
    pub fn intersection(&self, other: &Rect) -> Option<Rect> {
        let x = self.min_x().max(other.min_x());
        let y = self.min_y().max(other.min_y());
        let max_x = self.max_x().min(other.max_x());
        let max_y = self.max_y().min(other.max_y());
        (max_x >= x && max_y >= y).then(|| Rect::new(x, y, max_x - x, max_y - y))
    }

    /// No area (`CGRect.isEmpty`).
    pub fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    pub fn area(&self) -> f64 {
        self.width.max(0.0) * self.height.max(0.0)
    }

    pub fn offset(&self, dx: f64, dy: f64) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.width, self.height)
    }

    /// Shrunk by `dx` and `dy` on each side (grown when negative).
    pub fn inset(&self, dx: f64, dy: f64) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.width - 2.0 * dx, self.height - 2.0 * dy)
    }

    /// The smallest whole-point rectangle containing this one (`CGRect.integral`).
    pub fn integral(&self) -> Rect {
        let (x, y) = (self.min_x().floor(), self.min_y().floor());
        Rect::new(x, y, self.max_x().ceil() - x, self.max_y().ceil() - y)
    }

    /// Every edge rounded to whole points.
    pub fn rounded(&self) -> Rect {
        Rect::new(self.x.round(), self.y.round(), self.width.round(), self.height.round())
    }
}

/// One of the eight handles of an adjustable selection. The top edge is `max_y` (y up).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Handle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

impl Handle {
    pub const ALL: [Handle; 8] = [
        Handle::TopLeft,
        Handle::Top,
        Handle::TopRight,
        Handle::Right,
        Handle::BottomRight,
        Handle::Bottom,
        Handle::BottomLeft,
        Handle::Left,
    ];

    /// The edge this handle moves horizontally: `-1` the left edge, `1` the right edge, `0` none.
    pub fn horizontal_edge(self) -> i32 {
        match self {
            Handle::TopLeft | Handle::Left | Handle::BottomLeft => -1,
            Handle::TopRight | Handle::Right | Handle::BottomRight => 1,
            Handle::Top | Handle::Bottom => 0,
        }
    }

    /// The edge this handle moves vertically: `-1` the bottom edge, `1` the top edge, `0` none.
    pub fn vertical_edge(self) -> i32 {
        match self {
            Handle::BottomLeft | Handle::Bottom | Handle::BottomRight => -1,
            Handle::TopLeft | Handle::Top | Handle::TopRight => 1,
            Handle::Left | Handle::Right => 0,
        }
    }

    pub fn is_corner(self) -> bool {
        self.horizontal_edge() != 0 && self.vertical_edge() != 0
    }

    /// Where the handle sits on `rect`.
    pub fn position(self, rect: &Rect) -> Point {
        let x = match self.horizontal_edge() {
            -1 => rect.min_x(),
            1 => rect.max_x(),
            _ => rect.mid_x(),
        };
        let y = match self.vertical_edge() {
            -1 => rect.min_y(),
            1 => rect.max_y(),
            _ => rect.mid_y(),
        };
        Point::new(x, y)
    }
}

/// `point` rounded to whole points and kept inside `bounds`.
pub fn clamped(point: Point, bounds: &Rect) -> Point {
    Point::new(
        point.x.round().max(bounds.min_x()).min(bounds.max_x()),
        point.y.round().max(bounds.min_y()).min(bounds.max_y()),
    )
}

/// The rectangle dragged from `anchor` to `point`, inside `bounds`. `square` (Shift): width and
/// height are equal. `from_center` (Option): `anchor` is the center of the rectangle.
pub fn drawn_rect(anchor: Point, point: Point, square: bool, from_center: bool, bounds: &Rect) -> Rect {
    let anchor = clamped(anchor, bounds);
    let point = clamped(point, bounds);
    let dx = point.x - anchor.x;
    let dy = point.y - anchor.y;

    if from_center {
        let (mut half_width, mut half_height) = (dx.abs(), dy.abs());
        let max_half_width = (anchor.x - bounds.min_x()).min(bounds.max_x() - anchor.x);
        let max_half_height = (anchor.y - bounds.min_y()).min(bounds.max_y() - anchor.y);
        if square {
            let side = half_width.max(half_height).min(max_half_width).min(max_half_height);
            half_width = side;
            half_height = side;
        } else {
            half_width = half_width.min(max_half_width);
            half_height = half_height.min(max_half_height);
        }
        return Rect::new(anchor.x - half_width, anchor.y - half_height, half_width * 2.0, half_height * 2.0);
    }

    let (width, height) = (dx.abs(), dy.abs());
    if square {
        let direction_x = if dx < 0.0 { -1.0 } else { 1.0 };
        let direction_y = if dy < 0.0 { -1.0 } else { 1.0 };
        let room_x = if direction_x > 0.0 { bounds.max_x() - anchor.x } else { anchor.x - bounds.min_x() };
        let room_y = if direction_y > 0.0 { bounds.max_y() - anchor.y } else { anchor.y - bounds.min_y() };
        let side = width.max(height).min(room_x).min(room_y);
        return Rect::new(
            if direction_x > 0.0 { anchor.x } else { anchor.x - side },
            if direction_y > 0.0 { anchor.y } else { anchor.y - side },
            side,
            side,
        );
    }
    Rect::new(anchor.x.min(point.x), anchor.y.min(point.y), width, height)
}

/// The corner a drawing continues from when Space is released: the one opposite `point` (or
/// the center when drawing from the center).
pub fn anchor_opposite(rect: &Rect, point: Point, from_center: bool) -> Point {
    if from_center {
        return Point::new(rect.mid_x(), rect.mid_y());
    }
    Point::new(
        if point.x >= rect.mid_x() { rect.min_x() } else { rect.max_x() },
        if point.y >= rect.mid_y() { rect.min_y() } else { rect.max_y() },
    )
}

/// `rect` moved by `(dx, dy)`, kept inside `bounds` (its size doesn't change).
pub fn moved(rect: &Rect, dx: f64, dy: f64, bounds: &Rect) -> Rect {
    let mut moved = rect.offset(dx.round(), dy.round());
    moved.x = moved.x.max(bounds.min_x()).min((bounds.max_x() - moved.width).max(bounds.min_x()));
    moved.y = moved.y.max(bounds.min_y()).min((bounds.max_y() - moved.height).max(bounds.min_y()));
    moved
}

/// How one axis behaves while a handle is dragged.
#[derive(Clone, Copy)]
enum AxisMode {
    /// The handle doesn't move this axis.
    Fixed,
    /// The far edge stays (`anchor`), the near edge follows the pointer.
    FromEdge { anchor: f64, direction: f64 },
    /// Both edges move around `center`.
    Centered { center: f64 },
}

impl AxisMode {
    fn new(edge: i32, min: f64, max: f64, mid: f64, from_center: bool, keeps_center: bool) -> AxisMode {
        match edge {
            -1 if from_center => AxisMode::Centered { center: mid },
            -1 => AxisMode::FromEdge { anchor: max, direction: -1.0 },
            1 if from_center => AxisMode::Centered { center: mid },
            1 => AxisMode::FromEdge { anchor: min, direction: 1.0 },
            _ if keeps_center => AxisMode::Centered { center: mid },
            _ => AxisMode::Fixed,
        }
    }

    /// The size the pointer asks for on this axis.
    fn requested(self, edge: i32, pointer: f64, current: f64) -> f64 {
        match self {
            AxisMode::Fixed => current,
            AxisMode::FromEdge { anchor, direction } => ((pointer - anchor) * direction).max(0.0),
            AxisMode::Centered { center } if edge != 0 => ((pointer - center) * edge as f64 * 2.0).max(0.0),
            AxisMode::Centered { .. } => current,
        }
    }

    /// The largest size the bounds allow on this axis.
    fn room(self, lower: f64, upper: f64, current: f64) -> f64 {
        match self {
            AxisMode::Fixed => current,
            AxisMode::FromEdge { anchor, direction } => {
                if direction > 0.0 { upper - anchor } else { anchor - lower }
            }
            AxisMode::Centered { center } => 2.0 * (center - lower).min(upper - center),
        }
    }

    /// The minimum edge for `size`.
    fn start(self, size: f64, current_min: f64) -> f64 {
        match self {
            AxisMode::Fixed => current_min,
            AxisMode::FromEdge { anchor, direction } => {
                if direction > 0.0 { anchor } else { anchor - size }
            }
            AxisMode::Centered { center } => (center - size / 2.0).round(),
        }
    }
}

/// `rect` with `handle` dragged to `point`. `keeping_ratio` (Shift, or the bar's lock) keeps
/// the aspect ratio; `from_center` (Option) moves the opposite edge too.
pub fn resized(
    rect: &Rect,
    handle: Handle,
    point: Point,
    keeping_ratio: bool,
    from_center: bool,
    minimum: Size,
    bounds: &Rect,
) -> Rect {
    let point = clamped(point, bounds);
    let ratio = if rect.height > 0.0 { rect.width / rect.height } else { 1.0 };
    let minimum_width = minimum.width.min(bounds.width);
    let minimum_height = minimum.height.min(bounds.height);

    let cross_axis_follows_ratio = keeping_ratio && !handle.is_corner();
    let x_mode = AxisMode::new(handle.horizontal_edge(), rect.min_x(), rect.max_x(), rect.mid_x(), from_center, cross_axis_follows_ratio);
    let y_mode = AxisMode::new(handle.vertical_edge(), rect.min_y(), rect.max_y(), rect.mid_y(), from_center, cross_axis_follows_ratio);

    let mut width = x_mode.requested(handle.horizontal_edge(), point.x, rect.width);
    let mut height = y_mode.requested(handle.vertical_edge(), point.y, rect.height);
    let max_width = x_mode.room(bounds.min_x(), bounds.max_x(), rect.width);
    let max_height = y_mode.room(bounds.min_y(), bounds.max_y(), rect.height);

    if keeping_ratio && ratio > 0.0 {
        if handle.is_corner() {
            // The axis the pointer moved the most leads.
            if width / ratio >= height {
                height = width / ratio;
            } else {
                width = height * ratio;
            }
        } else if handle.horizontal_edge() != 0 {
            height = width / ratio;
        } else {
            width = height * ratio;
        }
        // Big enough, then small enough, keeping the ratio.
        let grow = (minimum_width / width.max(0.001)).max(minimum_height / height.max(0.001)).max(1.0);
        width *= grow;
        height *= grow;
        let shrink = (max_width / width.max(0.001)).min(max_height / height.max(0.001)).min(1.0);
        width *= shrink;
        height *= shrink;
    } else {
        width = width.max(minimum_width).min(max_width);
        height = height.max(minimum_height).min(max_height);
    }
    let (width, height) = (width.round(), height.round());
    let resized = Rect::new(x_mode.start(width, rect.min_x()), y_mode.start(height, rect.min_y()), width, height);
    // Rounding a centered span can push it half a point out: keep it in.
    moved(&resized, 0.0, 0.0, bounds)
}

/// The handle under `point`, if any: the corners and edge midpoints within `radius`, then
/// anywhere along an edge (easier to grab than the dots alone).
pub fn handle_at(point: Point, rect: &Rect, radius: f64) -> Option<Handle> {
    const ORDER: [Handle; 8] = [
        Handle::TopLeft,
        Handle::TopRight,
        Handle::BottomRight,
        Handle::BottomLeft,
        Handle::Top,
        Handle::Right,
        Handle::Bottom,
        Handle::Left,
    ];
    if let Some(handle) = ORDER.into_iter().find(|h| point.distance(h.position(rect)) <= radius) {
        return Some(handle);
    }
    let inside_x = point.x >= rect.min_x() - radius && point.x <= rect.max_x() + radius;
    let inside_y = point.y >= rect.min_y() - radius && point.y <= rect.max_y() + radius;
    if inside_y && (point.x - rect.min_x()).abs() <= radius / 2.0 {
        return Some(Handle::Left);
    }
    if inside_y && (point.x - rect.max_x()).abs() <= radius / 2.0 {
        return Some(Handle::Right);
    }
    if inside_x && (point.y - rect.max_y()).abs() <= radius / 2.0 {
        return Some(Handle::Top);
    }
    if inside_x && (point.y - rect.min_y()).abs() <= radius / 2.0 {
        return Some(Handle::Bottom);
    }
    None
}

/// `rect` after an arrow key: moved by `(dx, dy)`, or resized (the right and bottom edges follow
/// the arrows) when `resizing`.
pub fn nudged(rect: &Rect, dx: f64, dy: f64, resizing: bool, minimum: Size, bounds: &Rect) -> Rect {
    if !resizing {
        return moved(rect, dx, dy, bounds);
    }
    let mut resized = *rect;
    // Right edge: → widens, ← narrows.
    resized.width = (rect.width + dx).max(minimum.width.min(bounds.width)).min(bounds.max_x() - rect.min_x());
    // Bottom edge: ↓ (negative dy, y up) lowers it, so the selection grows.
    let bottom = (rect.min_y() + dy).max(bounds.min_y()).min(rect.max_y() - minimum.height.min(bounds.height));
    resized.y = bottom;
    resized.height = rect.max_y() - bottom;
    resized
}

/// `rect` with the size typed in the bar. Its top-left corner stays when there's room;
/// otherwise it moves so the selection stays on the display.
pub fn resized_to(rect: &Rect, size: Size, minimum: Size, bounds: &Rect) -> Rect {
    let width = size.width.round().max(minimum.width.min(bounds.width)).min(bounds.width);
    let height = size.height.round().max(minimum.height.min(bounds.height)).min(bounds.height);
    let x = rect.min_x().min(bounds.max_x() - width);
    let top = rect.max_y().max(bounds.min_y() + height);
    Rect::new(x.max(bounds.min_x()), top.min(bounds.max_y()) - height, width, height)
}

/// Whether `rect` is at least `minimum` (clamped to what `bounds` allows).
pub fn is_large_enough(rect: &Rect, minimum: Size, bounds: &Rect) -> bool {
    rect.width >= minimum.width.min(bounds.width) && rect.height >= minimum.height.min(bounds.height)
}
