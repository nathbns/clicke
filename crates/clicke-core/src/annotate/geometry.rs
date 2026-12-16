//! Pure geometry of annotations (`AnnotationGeometry.swift`), in image points with the origin at
//! the top left and y down: curves, frames, hit testing, handles, resizing, the Shift
//! constraints, stroke simplification, and the soft shadow's extent.

use std::collections::HashSet;

use super::object::{AnnotationId, AnnotationKind, AnnotationObject, AnnotationShape, PaintLayer};
use super::style::{AnnotationFill, ArrowStyle};

// MARK: - Points and Rectangles

/// A point, in image points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const ZERO: Point = Point { x: 0.0, y: 0.0 };

    pub const fn new(x: f64, y: f64) -> Point { Point { x, y } }

    pub fn offset(self, delta: [f64; 2]) -> Point { Point::new(self.x + delta[0], self.y + delta[1]) }

    pub fn distance(self, other: Point) -> f64 { (other.x - self.x).hypot(other.y - self.y) }
}

/// A rectangle with Core Graphics' semantics: a null rectangle (`Rect::NULL`) is nowhere, and
/// `contains` is half-open.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    /// Nowhere (`CGRect.null`).
    pub const NULL: Rect = Rect { x: f64::INFINITY, y: f64::INFINITY, width: 0.0, height: 0.0 };

    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Rect { Rect { x, y, width, height } }

    pub fn is_null(&self) -> bool { self.x.is_infinite() || self.y.is_infinite() }

    /// Null, or without area.
    pub fn is_empty(&self) -> bool { self.is_null() || self.width == 0.0 || self.height == 0.0 }

    pub fn standardized(self) -> Rect {
        if self.is_null() {
            return self;
        }
        Rect::new(self.x.min(self.x + self.width), self.y.min(self.y + self.height), self.width.abs(), self.height.abs())
    }

    pub fn min_x(&self) -> f64 { self.x }
    pub fn min_y(&self) -> f64 { self.y }
    pub fn max_x(&self) -> f64 { self.x + self.width }
    pub fn max_y(&self) -> f64 { self.y + self.height }
    pub fn mid_x(&self) -> f64 { self.x + self.width / 2.0 }
    pub fn mid_y(&self) -> f64 { self.y + self.height / 2.0 }
    pub fn center(&self) -> Point { Point::new(self.mid_x(), self.mid_y()) }
    pub fn origin(&self) -> Point { Point::new(self.x, self.y) }

    /// Grown (negative) or shrunk (positive) on each side; null when nothing is left.
    pub fn inset(self, dx: f64, dy: f64) -> Rect {
        if self.is_null() {
            return self;
        }
        let r = Rect::new(self.x + dx, self.y + dy, self.width - dx * 2.0, self.height - dy * 2.0);
        if r.width < 0.0 || r.height < 0.0 { Rect::NULL } else { r }
    }

    pub fn offset(self, dx: f64, dy: f64) -> Rect { if self.is_null() { self } else { Rect::new(self.x + dx, self.y + dy, self.width, self.height) } }

    pub fn union(self, other: Rect) -> Rect {
        if self.is_null() {
            return other;
        }
        if other.is_null() {
            return self;
        }
        let (x0, y0) = (self.min_x().min(other.min_x()), self.min_y().min(other.min_y()));
        let (x1, y1) = (self.max_x().max(other.max_x()), self.max_y().max(other.max_y()));
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    pub fn intersection(self, other: Rect) -> Rect {
        if self.is_null() || other.is_null() {
            return Rect::NULL;
        }
        let (x0, y0) = (self.min_x().max(other.min_x()), self.min_y().max(other.min_y()));
        let (x1, y1) = (self.max_x().min(other.max_x()), self.max_y().min(other.max_y()));
        if x1 < x0 || y1 < y0 { Rect::NULL } else { Rect::new(x0, y0, x1 - x0, y1 - y0) }
    }

    /// Whether the rectangles overlap (touching edges don't).
    pub fn intersects(self, other: Rect) -> bool {
        !self.is_null()
            && !other.is_null()
            && self.min_x() < other.max_x()
            && other.min_x() < self.max_x()
            && self.min_y() < other.max_y()
            && other.min_y() < self.max_y()
    }

    pub fn contains(&self, p: Point) -> bool { !self.is_null() && p.x >= self.min_x() && p.x < self.max_x() && p.y >= self.min_y() && p.y < self.max_y() }

    pub fn contains_rect(&self, other: Rect) -> bool {
        !self.is_null()
            && !other.is_null()
            && other.min_x() >= self.min_x()
            && other.max_x() <= self.max_x()
            && other.min_y() >= self.min_y()
            && other.max_y() <= self.max_y()
    }

    /// The smallest rectangle of whole units that holds it.
    pub fn integral(self) -> Rect {
        if self.is_null() {
            return self;
        }
        let (x0, y0) = (self.min_x().floor(), self.min_y().floor());
        Rect::new(x0, y0, self.max_x().ceil() - x0, self.max_y().ceil() - y0)
    }
}

// MARK: - Handles

/// A handle of a selected annotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnnotationHandle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
    /// The ends of arrows and lines.
    Start,
    End,
    /// The middle of an arrow, dragged to bend it.
    Bend,
}

impl AnnotationHandle {
    pub const CORNERS: [AnnotationHandle; 4] = [AnnotationHandle::TopLeft, AnnotationHandle::TopRight, AnnotationHandle::BottomRight, AnnotationHandle::BottomLeft];
    pub const EDGES: [AnnotationHandle; 4] = [AnnotationHandle::Top, AnnotationHandle::Right, AnnotationHandle::Bottom, AnnotationHandle::Left];

    /// The handle's position on `rect`.
    pub fn point(self, rect: Rect) -> Point {
        use AnnotationHandle as H;
        match self {
            H::TopLeft => Point::new(rect.min_x(), rect.min_y()),
            H::Top => Point::new(rect.mid_x(), rect.min_y()),
            H::TopRight => Point::new(rect.max_x(), rect.min_y()),
            H::Right => Point::new(rect.max_x(), rect.mid_y()),
            H::BottomRight => Point::new(rect.max_x(), rect.max_y()),
            H::Bottom => Point::new(rect.mid_x(), rect.max_y()),
            H::BottomLeft => Point::new(rect.min_x(), rect.max_y()),
            H::Left => Point::new(rect.min_x(), rect.mid_y()),
            H::Start | H::End | H::Bend => rect.center(),
        }
    }

    /// The opposite handle of a box (fixed while this one is dragged).
    pub fn opposite(self) -> AnnotationHandle {
        use AnnotationHandle as H;
        match self {
            H::TopLeft => H::BottomRight,
            H::Top => H::Bottom,
            H::TopRight => H::BottomLeft,
            H::Right => H::Left,
            H::BottomRight => H::TopLeft,
            H::Bottom => H::Top,
            H::BottomLeft => H::TopRight,
            H::Left => H::Right,
            H::Start => H::End,
            H::End => H::Start,
            H::Bend => H::Bend,
        }
    }

    pub fn moves_horizontally(self) -> bool { !matches!(self, AnnotationHandle::Top | AnnotationHandle::Bottom) }
    pub fn moves_vertically(self) -> bool { !matches!(self, AnnotationHandle::Left | AnnotationHandle::Right) }
}

// MARK: - Arrow Metrics

/// The proportions of an arrow, shared by the renderer and hit testing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArrowMetrics {
    /// Shaft width where it meets the head.
    pub shaft_width: f64,
    /// Shaft width at the tail (tapered arrows).
    pub tail_width: f64,
    /// From the tip to the back of the barbs.
    pub head_length: f64,
    /// Half the head's width.
    pub head_half_width: f64,
    /// From the tip to where the shaft enters the head.
    pub neck_length: f64,
    /// Radius of the dot of "line with dot" arrows.
    pub dot_radius: f64,
}

impl ArrowMetrics {
    pub fn new(size: f64, length: f64, style: ArrowStyle) -> ArrowMetrics {
        let size = size.max(0.5);
        let mut head_length = size * 4.2 + 4.0;
        let mut head_half_width = size * 2.1 + 3.0;
        // Short arrows: the head takes at most 45 % of the arrow (both heads: 30 % each).
        let maximum = length * if style == ArrowStyle::Double { 0.3 } else { 0.45 };
        if head_length > maximum && head_length > 0.0 {
            let factor = maximum.max(1.0) / head_length;
            head_length *= factor;
            head_half_width *= factor.max(0.55);
        }
        let (shaft_width, tail_width) = match style {
            ArrowStyle::Standard | ArrowStyle::Curved => (size, size * 0.3),
            ArrowStyle::Double => (size * 0.8, size * 0.8),
            ArrowStyle::Dot => ((size * 0.55).max(1.0), (size * 0.55).max(1.0)),
        };
        ArrowMetrics { shaft_width, tail_width, head_length, head_half_width, neck_length: head_length * 0.72, dot_radius: size * 1.15 + 2.5 }
    }
}

// MARK: - Segments

/// The unit normal to the left of `start → end` (y down), or zero for a point.
pub fn normal(start: Point, end: Point) -> [f64; 2] {
    let (dx, dy) = (end.x - start.x, end.y - start.y);
    let length = dx.hypot(dy);
    if length <= f64::EPSILON {
        return [0.0, 0.0];
    }
    [dy / length, -dx / length]
}

/// The point the bend handle sits on: the middle of the curve.
pub fn curve_midpoint(start: Point, end: Point, bend: f64) -> Point {
    let n = normal(start, end);
    Point::new((start.x + end.x) / 2.0 + n[0] * bend, (start.y + end.y) / 2.0 + n[1] * bend)
}

/// The quadratic Bézier control point that puts the curve's middle at `curve_midpoint`.
pub fn control_point(start: Point, end: Point, bend: f64) -> Point {
    let n = normal(start, end);
    Point::new((start.x + end.x) / 2.0 + n[0] * bend * 2.0, (start.y + end.y) / 2.0 + n[1] * bend * 2.0)
}

/// The bend that puts the curve's middle closest to `point`.
pub fn bend_through(start: Point, end: Point, point: Point) -> f64 {
    let n = normal(start, end);
    let mid = Point::new((start.x + end.x) / 2.0, (start.y + end.y) / 2.0);
    (point.x - mid.x) * n[0] + (point.y - mid.y) * n[1]
}

pub fn quadratic_point(start: Point, control: Point, end: Point, t: f64) -> Point {
    let u = 1.0 - t;
    Point::new(u * u * start.x + 2.0 * u * t * control.x + t * t * end.x, u * u * start.y + 2.0 * u * t * control.y + t * t * end.y)
}

/// Points along an arrow or line, from start to end (just the ends when straight).
pub fn samples(start: Point, end: Point, bend: f64, count: usize) -> Vec<Point> {
    if bend.abs() <= 0.01 {
        return vec![start, end];
    }
    let control = control_point(start, end, bend);
    let steps = count.max(2);
    (0..=steps).map(|i| quadratic_point(start, control, end, i as f64 / steps as f64)).collect()
}

pub fn length(points: &[Point]) -> f64 { points.windows(2).map(|w| w[0].distance(w[1])).sum() }

// MARK: - Frames

/// The annotation's frame: the box, or the bounds of its line or stroke (without width).
pub fn frame(object: &AnnotationObject) -> Rect {
    match &object.shape {
        AnnotationShape::Box(rect) => *rect,
        AnnotationShape::Segment { start, end, bend } => bounds(&samples(*start, *end, *bend, 32)),
        AnnotationShape::Stroke(points) => bounds(points),
    }
}

/// Everything the annotation may paint, shadow included.
pub fn painted_bounds(object: &AnnotationObject) -> Rect {
    // A text knows how far its glyphs and its effect reach.
    if object.kind == AnnotationKind::Text {
        return super::text::painted_bounds(object);
    }
    let frame = frame(object);
    let style = &object.style;
    let mut outset = match object.kind {
        AnnotationKind::Arrow => {
            let metrics = ArrowMetrics::new(style.size, f64::MAX, style.arrow_style);
            metrics.head_half_width.max(metrics.dot_radius).max(style.size) + 2.0
        }
        AnnotationKind::Line | AnnotationKind::Pen | AnnotationKind::Rectangle | AnnotationKind::Ellipse | AnnotationKind::Highlighter => style.size / 2.0 + 2.0,
        AnnotationKind::Magnifier => style.size + 2.0,
        AnnotationKind::Text | AnnotationKind::Counter => 4.0,
        AnnotationKind::Spotlight | AnnotationKind::Censor => 2.0,
    };
    if style.has_shadow {
        outset += shadow::extent(object.kind, style.size);
    }
    frame.inset(-outset, -outset)
}

pub fn bounds(points: &[Point]) -> Rect {
    let Some(first) = points.first() else { return Rect::NULL };
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (first.x, first.x, first.y, first.y);
    for p in &points[1..] {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    Rect::new(min_x, min_y, max_x - min_x, max_y - min_y)
}

// MARK: - Hit Testing

/// Whether `point` touches the annotation. Outlines (empty rectangles, spotlights) only count
/// near their edge, so a click inside them still reaches what's underneath.
pub fn hit_test(object: &AnnotationObject, point: Point, tolerance: f64) -> bool {
    let style = &object.style;
    match &object.shape {
        AnnotationShape::Segment { start, end, bend } => {
            let points = samples(*start, *end, *bend, 32);
            let distance = distance_to_polyline(point, &points);
            if object.kind == AnnotationKind::Arrow {
                let metrics = ArrowMetrics::new(style.size, length(&points), style.arrow_style);
                let near_tip = point.distance(*end) <= metrics.head_length + tolerance
                    || (style.arrow_style == ArrowStyle::Double && point.distance(*start) <= metrics.head_length + tolerance);
                let reach = if near_tip { metrics.head_half_width.max(metrics.dot_radius) } else { metrics.shaft_width / 2.0 };
                return distance <= reach + tolerance;
            }
            distance <= style.size / 2.0 + tolerance
        }
        AnnotationShape::Stroke(points) => !points.is_empty() && distance_to_polyline(point, points) <= style.size / 2.0 + tolerance,
        AnnotationShape::Box(rect) => match object.kind {
            AnnotationKind::Rectangle if style.fill == AnnotationFill::None => is_near_edge(*rect, point, style.size / 2.0 + tolerance),
            AnnotationKind::Spotlight => is_near_edge(*rect, point, style.size / 2.0 + tolerance),
            AnnotationKind::Ellipse if style.fill == AnnotationFill::None => is_near_ellipse_edge(*rect, point, style.size / 2.0 + tolerance),
            AnnotationKind::Ellipse | AnnotationKind::Magnifier => ellipse_contains(rect.inset(-tolerance, -tolerance), point),
            AnnotationKind::Counter => point.distance(rect.center()) <= rect.width / 2.0 + tolerance,
            _ => rect.inset(-tolerance, -tolerance).contains(point),
        },
    }
}

/// The front-most annotation under `point`, as painted: annotations front to back, then
/// spotlights, then hidden areas.
pub fn topmost(objects: &[AnnotationObject], point: Point, tolerance: f64) -> Option<&AnnotationObject> {
    for layer in [PaintLayer::Annotations, PaintLayer::Spotlights, PaintLayer::HiddenAreas] {
        if let Some(hit) = objects.iter().rev().find(|o| o.kind.paint_layer() == layer && hit_test(o, point, tolerance)) {
            return Some(hit);
        }
    }
    None
}

/// What a magnifier enlarges: the part of the image around its center that fills it.
pub fn magnified_area(object: &AnnotationObject) -> Option<Rect> {
    let AnnotationShape::Box(rect) = object.shape else { return None };
    if object.kind != AnnotationKind::Magnifier || object.style.magnification <= 0.0 {
        return None;
    }
    let (w, h) = (rect.width / object.style.magnification, rect.height / object.style.magnification);
    Some(Rect::new(rect.mid_x() - w / 2.0, rect.mid_y() - h / 2.0, w, h))
}

/// The annotations a marquee selects: any that `rect` touches.
pub fn objects_intersecting(objects: &[AnnotationObject], rect: Rect) -> Vec<AnnotationId> {
    objects
        .iter()
        .filter(|object| match &object.shape {
            AnnotationShape::Box(r) => r.intersects(rect) || (r.width == 0.0 && r.height == 0.0 && rect.contains(r.origin())),
            AnnotationShape::Segment { start, end, bend } => polyline_intersects(&samples(*start, *end, *bend, 32), rect),
            AnnotationShape::Stroke(points) => polyline_intersects(points, rect),
        })
        .map(|o| o.id)
        .collect()
}

pub fn distance_to_segment(point: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length_squared = dx * dx + dy * dy;
    if length_squared <= f64::EPSILON {
        return point.distance(a);
    }
    let t = (((point.x - a.x) * dx + (point.y - a.y) * dy) / length_squared).clamp(0.0, 1.0);
    point.distance(Point::new(a.x + t * dx, a.y + t * dy))
}

pub fn distance_to_polyline(point: Point, points: &[Point]) -> f64 {
    match points {
        [] => f64::MAX,
        [only] => point.distance(*only),
        _ => points.windows(2).map(|w| distance_to_segment(point, w[0], w[1])).fold(f64::MAX, f64::min),
    }
}

pub fn polyline_intersects(points: &[Point], rect: Rect) -> bool {
    if points.iter().any(|p| rect.contains(*p)) {
        return true;
    }
    let corners = [
        Point::new(rect.min_x(), rect.min_y()),
        Point::new(rect.max_x(), rect.min_y()),
        Point::new(rect.max_x(), rect.max_y()),
        Point::new(rect.min_x(), rect.max_y()),
    ];
    points.windows(2).any(|w| (0..4).any(|i| segments_intersect(w[0], w[1], corners[i], corners[(i + 1) % 4])))
}

pub fn segments_intersect(p1: Point, p2: Point, p3: Point, p4: Point) -> bool {
    let cross = |o: Point, a: Point, b: Point| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let (d1, d2) = (cross(p3, p4, p1), cross(p3, p4, p2));
    let (d3, d4) = (cross(p1, p2, p3), cross(p1, p2, p4));
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

pub fn ellipse_contains(rect: Rect, point: Point) -> bool {
    if rect.is_null() {
        return false;
    }
    let (rx, ry) = (rect.width / 2.0, rect.height / 2.0);
    if rx <= 0.0 || ry <= 0.0 {
        return false;
    }
    let (x, y) = ((point.x - rect.mid_x()) / rx, (point.y - rect.mid_y()) / ry);
    x * x + y * y <= 1.0
}

fn is_near_edge(rect: Rect, point: Point, reach: f64) -> bool {
    if !rect.inset(-reach, -reach).contains(point) {
        return false;
    }
    let inner = rect.inset(reach, reach);
    inner.is_empty() || !inner.contains(point)
}

fn is_near_ellipse_edge(rect: Rect, point: Point, reach: f64) -> bool {
    if !ellipse_contains(rect.inset(-reach, -reach), point) {
        return false;
    }
    let inner = rect.inset(reach, reach);
    inner.is_null() || inner.width <= 0.0 || inner.height <= 0.0 || !ellipse_contains(inner, point)
}

// MARK: - Handles

/// The handles of a selected annotation, and where they are.
pub fn handles(object: &AnnotationObject) -> Vec<(AnnotationHandle, Point)> {
    match &object.shape {
        AnnotationShape::Segment { start, end, bend } => {
            let mut handles = vec![(AnnotationHandle::Start, *start), (AnnotationHandle::End, *end)];
            if object.kind == AnnotationKind::Arrow && start.distance(*end) > 1.0 {
                handles.push((AnnotationHandle::Bend, curve_midpoint(*start, *end, *bend)));
            }
            handles
        }
        AnnotationShape::Box(rect) => match object.kind {
            AnnotationKind::Counter => Vec::new(),
            AnnotationKind::Text | AnnotationKind::Magnifier => AnnotationHandle::CORNERS.iter().map(|h| (*h, h.point(*rect))).collect(),
            _ => AnnotationHandle::CORNERS.iter().chain(&AnnotationHandle::EDGES).map(|h| (*h, h.point(*rect))).collect(),
        },
        AnnotationShape::Stroke(points) => {
            let rect = bounds(points);
            if !(rect.width > 1.0 || rect.height > 1.0) {
                return Vec::new();
            }
            AnnotationHandle::CORNERS.iter().map(|h| (*h, h.point(rect))).collect()
        }
    }
}

/// The handle under `point`, if any (the nearest).
pub fn handle_at(object: &AnnotationObject, point: Point, radius: f64) -> Option<AnnotationHandle> {
    handles(object)
        .into_iter()
        .filter(|(_, p)| p.distance(point) <= radius)
        .min_by(|a, b| a.1.distance(point).total_cmp(&b.1.distance(point)))
        .map(|(h, _)| h)
}

// MARK: - Moving

pub fn translated_shape(shape: &AnnotationShape, delta: [f64; 2]) -> AnnotationShape {
    match shape {
        AnnotationShape::Segment { start, end, bend } => AnnotationShape::Segment { start: start.offset(delta), end: end.offset(delta), bend: *bend },
        AnnotationShape::Box(rect) => AnnotationShape::Box(rect.offset(delta[0], delta[1])),
        AnnotationShape::Stroke(points) => AnnotationShape::Stroke(points.iter().map(|p| p.offset(delta)).collect()),
    }
}

pub fn translated(object: &AnnotationObject, delta: [f64; 2]) -> AnnotationObject {
    AnnotationObject { shape: translated_shape(&object.shape, delta), ..object.clone() }
}

// MARK: - Resizing

/// `original` with `handle` dragged to `point`. `constrained` (Shift): 45° for line ends,
/// original proportions for boxes; `from_center` (Option): boxes grow around their center.
pub fn resized(original: &AnnotationObject, handle: AnnotationHandle, point: Point, constrained: bool, from_center: bool) -> AnnotationObject {
    let mut object = original.clone();
    match &original.shape {
        AnnotationShape::Segment { start, end, bend } => match handle {
            AnnotationHandle::Start => {
                let target = if constrained { snapped_angle(*end, point) } else { point };
                object.shape = AnnotationShape::Segment { start: target, end: *end, bend: *bend };
            }
            AnnotationHandle::End => {
                let target = if constrained { snapped_angle(*start, point) } else { point };
                object.shape = AnnotationShape::Segment { start: *start, end: target, bend: *bend };
            }
            AnnotationHandle::Bend => {
                let mut new_bend = bend_through(*start, *end, point);
                // Shift, or very close to straight: snap straight.
                if constrained || new_bend.abs() < 2.0 {
                    new_bend = 0.0;
                }
                object.shape = AnnotationShape::Segment { start: *start, end: *end, bend: new_bend };
            }
            _ => {}
        },
        AnnotationShape::Box(rect) => {
            let proportional = constrained || matches!(original.kind, AnnotationKind::Text | AnnotationKind::Magnifier);
            object.shape = AnnotationShape::Box(resized_rect(*rect, handle, point, proportional, from_center));
        }
        AnnotationShape::Stroke(points) => {
            let rect = bounds(points);
            let new_rect = resized_rect(rect, handle, point, constrained, from_center);
            object.shape = AnnotationShape::Stroke(points.iter().map(|p| map(*p, rect, new_rect)).collect());
        }
    }
    object
}

/// `rect` with one of its handles moved to `point`, standardized (dragging past the opposite side
/// flips it).
pub fn resized_rect(rect: Rect, handle: AnnotationHandle, point: Point, proportional: bool, from_center: bool) -> Rect {
    let center = rect.center();
    let anchor = if from_center { center } else { handle.opposite().point(rect) };
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (rect.min_x(), rect.max_x(), rect.min_y(), rect.max_y());
    if handle.moves_horizontally() {
        if from_center {
            let half = (point.x - center.x).abs();
            min_x = center.x - half;
            max_x = center.x + half;
        } else {
            min_x = anchor.x.min(point.x);
            max_x = anchor.x.max(point.x);
        }
    }
    if handle.moves_vertically() {
        if from_center {
            let half = (point.y - center.y).abs();
            min_y = center.y - half;
            max_y = center.y + half;
        } else {
            min_y = anchor.y.min(point.y);
            max_y = anchor.y.max(point.y);
        }
    }
    let mut result = Rect::new(min_x, min_y, max_x - min_x, max_y - min_y);
    if !proportional || rect.width <= 0.0 || rect.height <= 0.0 {
        return result;
    }
    let aspect = rect.width / rect.height;
    if handle.moves_horizontally() && handle.moves_vertically() {
        // Corners: the larger change wins.
        let (mut width, mut height) = (result.width, result.height);
        if width / height.max(f64::EPSILON) > aspect {
            height = width / aspect;
        } else {
            width = height * aspect;
        }
        if from_center {
            result = Rect::new(center.x - width / 2.0, center.y - height / 2.0, width, height);
        } else {
            let x = if point.x >= anchor.x { anchor.x } else { anchor.x - width };
            let y = if point.y >= anchor.y { anchor.y } else { anchor.y - height };
            result = Rect::new(x, y, width, height);
        }
    } else if handle.moves_horizontally() {
        let height = result.width / aspect;
        result = Rect::new(result.min_x(), rect.mid_y() - height / 2.0, result.width, height);
    } else {
        let width = result.height * aspect;
        result = Rect::new(rect.mid_x() - width / 2.0, result.min_y(), width, result.height);
    }
    result
}

/// Maps `point` from `source` to `destination` (each axis on its own; a flat axis stays put).
pub fn map(point: Point, source: Rect, destination: Rect) -> Point {
    let x = if source.width > f64::EPSILON {
        destination.min_x() + (point.x - source.min_x()) / source.width * destination.width
    } else {
        point.x + (destination.mid_x() - source.mid_x())
    };
    let y = if source.height > f64::EPSILON {
        destination.min_y() + (point.y - source.min_y()) / source.height * destination.height
    } else {
        point.y + (destination.mid_y() - source.mid_y())
    };
    Point::new(x, y)
}

// MARK: - Constraints

/// `point` moved so that `anchor → point` is a multiple of 45°, keeping its projected length.
pub fn snapped_angle(anchor: Point, point: Point) -> Point {
    let (dx, dy) = (point.x - anchor.x, point.y - anchor.y);
    if dx.hypot(dy) <= f64::EPSILON {
        return point;
    }
    let step = std::f64::consts::FRAC_PI_4;
    let angle = (dy.atan2(dx) / step).round() * step;
    let (ux, uy) = (angle.cos(), angle.sin());
    let projected = dx * ux + dy * uy;
    // Exact axes: no floating-point drift on the other coordinate.
    let x = if ux.abs() < 1e-9 { anchor.x } else { anchor.x + ux * projected };
    let y = if uy.abs() < 1e-9 { anchor.y } else { anchor.y + uy * projected };
    Point::new(x, y)
}

/// The rectangle a drag from `anchor` to `point` draws: a square with `square` (Shift), around
/// `anchor` with `from_center` (Option).
pub fn rect_from(anchor: Point, point: Point, square: bool, from_center: bool) -> Rect {
    let (mut dx, mut dy) = (point.x - anchor.x, point.y - anchor.y);
    if square {
        let side = dx.abs().max(dy.abs());
        dx = if dx < 0.0 { -side } else { side };
        dy = if dy < 0.0 { -side } else { side };
    }
    if from_center {
        return Rect::new(anchor.x - dx.abs(), anchor.y - dy.abs(), dx.abs() * 2.0, dy.abs() * 2.0);
    }
    Rect::new(anchor.x.min(anchor.x + dx), anchor.y.min(anchor.y + dy), dx.abs(), dy.abs())
}

// MARK: - Strokes

/// Simplifies a freehand stroke (Ramer–Douglas–Peucker): drops points closer than `tolerance`
/// to the line through their neighbors.
pub fn simplified(points: &[Point], tolerance: f64) -> Vec<Point> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0, points.len() - 1)];
    while let Some((first, last)) = stack.pop() {
        if last <= first + 1 {
            continue;
        }
        let (mut farthest, mut max_distance) = (first, 0.0);
        for (index, point) in points.iter().enumerate().take(last).skip(first + 1) {
            let d = distance_to_segment(*point, points[first], points[last]);
            if d > max_distance {
                max_distance = d;
                farthest = index;
            }
        }
        if max_distance > tolerance {
            keep[farthest] = true;
            stack.push((first, farthest));
            stack.push((farthest, last));
        }
    }
    points.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// The IDs of `objects`, as a set.
pub fn ids(objects: &[AnnotationObject]) -> HashSet<AnnotationId> { objects.iter().map(|o| o.id).collect() }

// MARK: - Shadow

/// The soft drop shadow of annotations, in points (scaled to the output by the renderer).
pub mod shadow {
    use super::AnnotationKind;

    pub fn blur(kind: AnnotationKind, size: f64) -> f64 {
        match kind {
            AnnotationKind::Text => 4.0,
            AnnotationKind::Counter | AnnotationKind::Magnifier => 6.0,
            _ => (size * 0.9).clamp(3.0, 8.0),
        }
    }

    pub fn offset(kind: AnnotationKind, size: f64) -> f64 {
        match kind {
            AnnotationKind::Counter | AnnotationKind::Magnifier => 2.0,
            _ => (size * 0.25).clamp(1.0, 2.5),
        }
    }

    pub const OPACITY: f64 = 0.32;

    /// How far the shadow reaches past the shape.
    pub fn extent(kind: AnnotationKind, size: f64) -> f64 { blur(kind, size) * 1.5 + offset(kind, size) }
}
