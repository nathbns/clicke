//! The outlines the renderer draws (`ArrowPath` and the shape helpers of
//! `AnnotationRenderer.swift`): arrows with a tapered shaft and swept-back barbs, smooth
//! freehand curves, rounded rectangles, ellipses, the spotlight's openings, and the colors and
//! radii the renderer derives from a style. In image points, origin at the top left, y down.

use super::color::AnnotationColor;
use super::geometry::{self, ArrowMetrics, Point, Rect};
use super::object::{AnnotationKind, AnnotationObject, AnnotationShape};
use super::style::{AnnotationFill, ArrowStyle, SpotlightShape};
use super::text::PathOp;

/// How many samples a segment is drawn with.
pub const SEGMENT_SAMPLES: usize = 48;

/// Softness of the spotlight's edge, in points.
pub const SPOTLIGHT_SOFTNESS: f64 = 5.0;
pub const SPOTLIGHT_CORNER_RADIUS: f64 = 8.0;

/// Circle arcs as cubic Béziers: the control points' distance, as a fraction of the radius.
const KAPPA: f64 = 0.552_284_749_830_793_6;

/// Straight lines through `points`.
pub fn polyline(points: &[Point]) -> Vec<PathOp> {
    let mut path = Vec::with_capacity(points.len());
    let Some(first) = points.first() else { return path };
    path.push(PathOp::Move(*first));
    path.extend(points[1..].iter().map(|p| PathOp::Line(*p)));
    path
}

/// A smooth curve through `points` (Catmull-Rom as cubic Béziers).
pub fn smooth(points: &[Point]) -> Vec<PathOp> {
    if points.len() <= 2 {
        return polyline(points);
    }
    let mut path = vec![PathOp::Move(points[0])];
    let last = points.len() - 1;
    for index in 0..last {
        let p0 = points[index.saturating_sub(1)];
        let p1 = points[index];
        let p2 = points[index + 1];
        let p3 = points[(index + 2).min(last)];
        let c1 = Point::new(p1.x + (p2.x - p0.x) / 6.0, p1.y + (p2.y - p0.y) / 6.0);
        let c2 = Point::new(p2.x - (p3.x - p1.x) / 6.0, p2.y - (p3.y - p1.y) / 6.0);
        path.push(PathOp::Cubic(c1, c2, p2));
    }
    path
}

/// A rectangle with circular corners of `radius` (clamped to half its sides).
pub fn rounded_rect(rect: Rect, radius: f64) -> Vec<PathOp> {
    let r = radius.min(rect.width / 2.0).min(rect.height / 2.0).max(0.0);
    let (x0, y0, x1, y1) = (rect.min_x(), rect.min_y(), rect.max_x(), rect.max_y());
    if r <= 0.0 {
        return vec![
            PathOp::Move(Point::new(x0, y0)),
            PathOp::Line(Point::new(x1, y0)),
            PathOp::Line(Point::new(x1, y1)),
            PathOp::Line(Point::new(x0, y1)),
            PathOp::Close,
        ];
    }
    let k = r * (1.0 - KAPPA);
    vec![
        PathOp::Move(Point::new(x0 + r, y0)),
        PathOp::Line(Point::new(x1 - r, y0)),
        PathOp::Cubic(Point::new(x1 - k, y0), Point::new(x1, y0 + k), Point::new(x1, y0 + r)),
        PathOp::Line(Point::new(x1, y1 - r)),
        PathOp::Cubic(Point::new(x1, y1 - k), Point::new(x1 - k, y1), Point::new(x1 - r, y1)),
        PathOp::Line(Point::new(x0 + r, y1)),
        PathOp::Cubic(Point::new(x0 + k, y1), Point::new(x0, y1 - k), Point::new(x0, y1 - r)),
        PathOp::Line(Point::new(x0, y0 + r)),
        PathOp::Cubic(Point::new(x0, y0 + k), Point::new(x0 + k, y0), Point::new(x0 + r, y0)),
        PathOp::Close,
    ]
}

/// The ellipse inscribed in `rect`.
pub fn ellipse(rect: Rect) -> Vec<PathOp> {
    let (cx, cy) = (rect.mid_x(), rect.mid_y());
    let (rx, ry) = (rect.width / 2.0, rect.height / 2.0);
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    vec![
        PathOp::Move(Point::new(cx + rx, cy)),
        PathOp::Cubic(Point::new(cx + rx, cy + ky), Point::new(cx + kx, cy + ry), Point::new(cx, cy + ry)),
        PathOp::Cubic(Point::new(cx - kx, cy + ry), Point::new(cx - rx, cy + ky), Point::new(cx - rx, cy)),
        PathOp::Cubic(Point::new(cx - rx, cy - ky), Point::new(cx - kx, cy - ry), Point::new(cx, cy - ry)),
        PathOp::Cubic(Point::new(cx + kx, cy - ry), Point::new(cx + rx, cy - ky), Point::new(cx + rx, cy)),
        PathOp::Close,
    ]
}

// MARK: - Styles

/// Corner radius of rectangles: soft, growing with the stroke.
pub fn corner_radius(object: &AnnotationObject, rect: Rect) -> f64 {
    let size = object.style.size;
    let radius = if object.style.fill == AnnotationFill::Solid { (size * 0.9).max(3.0) } else { (size * 1.3).max(3.0) };
    radius.min(rect.width.min(rect.height) / 2.0)
}

/// The highlighter's ink: the color lightened, multiplied with the image (dark text stays dark).
pub fn highlighter_color(color: AnnotationColor) -> AnnotationColor {
    color.mixed(AnnotationColor::WHITE, if color.is_light() { 0.25 } else { 0.45 }).with_alpha(1.0)
}

/// The thin stroke that rounds an arrow's tip and barbs.
pub fn arrow_rounding(size: f64) -> f64 { (size * 0.32).clamp(0.8, 3.0) }

/// The counter's ring, and its alpha over the counter's color.
pub fn counter_ring(diameter: f64, color: AnnotationColor) -> (f64, AnnotationColor) {
    let ring = (diameter * 0.055).max(1.0);
    (ring, color.contrasting().with_alpha(if color.is_light() { 0.18 } else { 0.9 }))
}

/// The opening of a spotlight, grown by `outset` points.
pub fn spotlight(object: &AnnotationObject, outset: f64) -> Option<Vec<PathOp>> {
    let AnnotationShape::Box(rect) = object.shape else { return None };
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return None;
    }
    let rect = rect.inset(-outset, -outset);
    Some(match object.style.spotlight_shape {
        SpotlightShape::Ellipse => ellipse(rect),
        SpotlightShape::Rectangle => rounded_rect(rect, (SPOTLIGHT_CORNER_RADIUS + outset).min(rect.width.min(rect.height) / 2.0)),
    })
}

/// How dark the spotlights make the rest of the image: the darkest one's dimming.
pub fn dimming(spotlights: &[&AnnotationObject]) -> f64 {
    spotlights.iter().map(|o| o.style.dimming).fold(None, |a: Option<f64>, d| Some(a.map_or(d, |a| a.max(d)))).unwrap_or(0.55)
}

// MARK: - Arrows

/// The filled outline of an arrow, or its polyline for "line with dot" arrows (`None` when too
/// short to draw).
pub fn arrow(object: &AnnotationObject) -> Option<(Vec<PathOp>, ArrowMetrics)> {
    let AnnotationShape::Segment { start, end, bend } = object.shape else { return None };
    if object.kind != AnnotationKind::Arrow {
        return None;
    }
    let points = geometry::samples(start, end, bend, SEGMENT_SAMPLES);
    let length = geometry::length(&points);
    if length <= 0.5 {
        return None;
    }
    let style = object.style.arrow_style;
    let metrics = ArrowMetrics::new(object.style.size, length, style);
    let path = match style {
        ArrowStyle::Dot => polyline(&points),
        _ => outline(&points, &metrics, style == ArrowStyle::Double, style != ArrowStyle::Double),
    };
    Some((path, metrics))
}

/// The filled outline of an arrow along `points`: a shaft tapering from the tail (when
/// `tapered`), with a rounded tail, and a head with swept-back barbs at the end (and at the
/// start for double arrows).
pub fn outline(points: &[Point], metrics: &ArrowMetrics, head_at_start: bool, tapered: bool) -> Vec<PathOp> {
    let mut path = Vec::new();
    if points.len() < 2 {
        return path;
    }
    let total = geometry::length(points);
    if total <= 0.0 {
        return path;
    }
    // Arc length at each point.
    let mut distances = vec![0.0];
    for w in points.windows(2) {
        distances.push(distances[distances.len() - 1] + w[0].distance(w[1]));
    }
    let point_at = |distance: f64| -> Point {
        let d = distance.clamp(0.0, total);
        let Some(index) = distances.iter().position(|x| *x >= d).filter(|i| *i > 0) else { return points[0] };
        let span = distances[index] - distances[index - 1];
        let t = if span > 0.0 { (d - distances[index - 1]) / span } else { 0.0 };
        let (a, b) = (points[index - 1], points[index]);
        Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
    };
    let last = points[points.len() - 1];
    let end_neck = total - metrics.neck_length;
    let start_neck = if head_at_start { metrics.neck_length } else { 0.0 };
    if end_neck <= start_neck {
        // Too short for a shaft: just the head.
        head(&mut path, last, unit(points[0], last), metrics, true);
        path.push(PathOp::Close);
        return path;
    }
    // Shaft samples between the necks.
    let mut shaft: Vec<(Point, f64)> = vec![(point_at(start_neck), start_neck)];
    shaft.extend(points.iter().zip(&distances).filter(|(_, d)| **d > start_neck && **d < end_neck).map(|(p, d)| (*p, *d)));
    shaft.push((point_at(end_neck), end_neck));
    let width = |distance: f64| {
        if !tapered {
            return metrics.shaft_width;
        }
        let t = (distance - start_neck) / (end_neck - start_neck).max(f64::EPSILON);
        metrics.tail_width + (metrics.shaft_width - metrics.tail_width) * t
    };
    let normal = |index: usize| {
        let (a, b) = (shaft[index.saturating_sub(1)].0, shaft[(index + 1).min(shaft.len() - 1)].0);
        let u = unit(a, b);
        [u[1], -u[0]]
    };
    let mut left = Vec::with_capacity(shaft.len());
    let mut right = Vec::with_capacity(shaft.len());
    for (index, (p, d)) in shaft.iter().enumerate() {
        let n = normal(index);
        let half = width(*d) / 2.0;
        left.push(Point::new(p.x + n[0] * half, p.y + n[1] * half));
        right.push(Point::new(p.x - n[0] * half, p.y - n[1] * half));
    }
    let end_direction = unit(point_at(total - metrics.head_length), last);
    let start = points[0];
    if head_at_start {
        path.push(PathOp::Move(right[0]));
        head(&mut path, start, unit(point_at(metrics.head_length), start), metrics, false);
        path.push(PathOp::Line(left[0]));
    } else if tapered {
        // A rounded tail: half a circle behind the shaft's start, from its right side to its left.
        let n = normal(0);
        let back = unit(shaft[(1).min(shaft.len() - 1)].0, shaft[0].0);
        let half = width(start_neck) / 2.0;
        let center = shaft[0].0;
        path.push(PathOp::Move(right[0]));
        let steps = 8;
        for step in 1..steps {
            let angle = std::f64::consts::PI * step as f64 / steps as f64;
            let (c, s) = (angle.cos(), angle.sin());
            path.push(PathOp::Line(Point::new(center.x + half * (-n[0] * c + back[0] * s), center.y + half * (-n[1] * c + back[1] * s))));
        }
        path.push(PathOp::Line(left[0]));
    } else {
        path.push(PathOp::Move(left[0]));
    }
    path.extend(left[1..].iter().map(|p| PathOp::Line(*p)));
    head(&mut path, last, end_direction, metrics, false);
    path.extend(right.iter().rev().map(|p| PathOp::Line(*p)));
    path.push(PathOp::Close);
    path
}

fn unit(from: Point, to: Point) -> [f64; 2] {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = dx.hypot(dy).max(f64::EPSILON);
    [dx / length, dy / length]
}

/// The barbs and the tip of a head pointing along `direction` at `tip`.
fn head(path: &mut Vec<PathOp>, tip: Point, direction: [f64; 2], metrics: &ArrowMetrics, is_first: bool) {
    let n = [direction[1], -direction[0]];
    let base = Point::new(tip.x - direction[0] * metrics.head_length, tip.y - direction[1] * metrics.head_length);
    let left = Point::new(base.x + n[0] * metrics.head_half_width, base.y + n[1] * metrics.head_half_width);
    let right = Point::new(base.x - n[0] * metrics.head_half_width, base.y - n[1] * metrics.head_half_width);
    path.push(if is_first { PathOp::Move(left) } else { PathOp::Line(left) });
    path.push(PathOp::Line(tip));
    path.push(PathOp::Line(right));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotate::style::AnnotationStyle;
    use crate::annotate::text::path_bounds;

    fn arrow_object(style: ArrowStyle, start: Point, end: Point) -> AnnotationObject {
        let mut s = AnnotationStyle::new(AnnotationColor::RED, 5.0);
        s.arrow_style = style;
        AnnotationObject::new(AnnotationKind::Arrow, AnnotationShape::Segment { start, end, bend: 0.0 }, s)
    }

    #[test]
    fn arrows_reach_their_tip_and_stay_within_their_head() {
        let object = arrow_object(ArrowStyle::Standard, Point::new(10.0, 50.0), Point::new(210.0, 50.0));
        let (path, metrics) = arrow(&object).unwrap();
        let bounds = path_bounds(&path);
        assert!((bounds.max_x() - 210.0).abs() < 1e-9);
        // The rounded tail reaches behind the start by half the tail's width.
        assert!((bounds.min_x() - (10.0 - metrics.tail_width / 2.0)).abs() < 1e-6, "{bounds:?}");
        assert!((bounds.height - metrics.head_half_width * 2.0).abs() < 1e-6);
        assert!(matches!(path.last(), Some(PathOp::Close)));
        // Double arrows have a head at each end; dots are a polyline.
        let double = arrow(&arrow_object(ArrowStyle::Double, Point::new(10.0, 50.0), Point::new(210.0, 50.0))).unwrap().0;
        assert!((path_bounds(&double).min_x() - 10.0).abs() < 1e-9);
        let dot = arrow(&arrow_object(ArrowStyle::Dot, Point::new(0.0, 0.0), Point::new(100.0, 0.0))).unwrap().0;
        assert!(matches!(dot[..], [PathOp::Move(_), PathOp::Line(_), ..]));
        // Too short to draw.
        assert!(arrow(&arrow_object(ArrowStyle::Standard, Point::new(0.0, 0.0), Point::new(0.2, 0.0))).is_none());
        // Short arrows are all head.
        let short = arrow(&arrow_object(ArrowStyle::Standard, Point::new(0.0, 0.0), Point::new(0.6, 0.0))).unwrap().0;
        assert_eq!(short.len(), 4);
    }

    #[test]
    fn smooth_curves_go_through_every_point() {
        let points = [Point::new(0.0, 0.0), Point::new(10.0, 5.0), Point::new(20.0, 0.0), Point::new(30.0, 8.0)];
        let path = smooth(&points);
        assert_eq!(path.len(), 4);
        let ends: Vec<Point> = path.iter().filter_map(|op| if let PathOp::Cubic(_, _, p) = op { Some(*p) } else { None }).collect();
        assert_eq!(ends, points[1..].to_vec());
        assert_eq!(smooth(&points[..2]), polyline(&points[..2]));
    }

    #[test]
    fn shapes_fill_their_rect() {
        let rect = Rect::new(10.0, 20.0, 100.0, 40.0);
        let r = path_bounds(&rounded_rect(rect, 50.0));
        assert!((r.min_x() - 10.0).abs() < 1e-9 && (r.max_y() - 60.0).abs() < 1e-9);
        let e = path_bounds(&ellipse(rect));
        assert!((e.width - 100.0).abs() < 1e-9 && (e.height - 40.0).abs() < 1e-9);
        assert_eq!(rounded_rect(rect, 0.0).len(), 5);
    }

    #[test]
    fn style_derived_values_match_swift() {
        let mut object = arrow_object(ArrowStyle::Standard, Point::new(0.0, 0.0), Point::new(1.0, 1.0));
        object.style.size = 4.0;
        assert!((corner_radius(&object, Rect::new(0.0, 0.0, 100.0, 100.0)) - 5.2).abs() < 1e-9);
        object.style.fill = AnnotationFill::Solid;
        assert!((corner_radius(&object, Rect::new(0.0, 0.0, 4.0, 100.0)) - 2.0).abs() < 1e-9);
        assert_eq!(arrow_rounding(1.0), 0.8);
        assert_eq!(arrow_rounding(20.0), 3.0);
        // Yellow is light: lightened a quarter of the way to white.
        let ink = highlighter_color(AnnotationColor::YELLOW);
        assert!((ink.blue - 0.25).abs() < 1e-9 && ink.alpha == 1.0);
        let (ring, color) = counter_ring(32.0, AnnotationColor::RED);
        assert!((ring - 1.76).abs() < 1e-9 && color == AnnotationColor::WHITE.with_alpha(0.9));
    }

    #[test]
    fn spotlights_grow_their_opening() {
        let mut style = AnnotationStyle::new(AnnotationColor::INK, 0.0);
        style.dimming = 0.4;
        let object = AnnotationObject::new(AnnotationKind::Spotlight, AnnotationShape::Box(Rect::new(10.0, 10.0, 50.0, 30.0)), style);
        let grown = path_bounds(&spotlight(&object, 5.0).unwrap());
        assert!((grown.min_x() - 5.0).abs() < 1e-9 && (grown.width - 60.0).abs() < 1e-9);
        assert_eq!(dimming(&[&object]), 0.4);
        assert_eq!(dimming(&[]), 0.55);
    }
}
