//! The math of a pinned screenshot's frame (port of `PinGeometry.swift`), in AppKit coordinates
//! (points, y up): it always keeps its image's aspect ratio, between `MINIMUM_SIDE` and
//! `MAXIMUM_SCALE` times the image's size. And the few rules of a pin's controls.

use crate::selection::{Handle, Point, Rect, Size};

/// The smallest a pin's smaller side gets.
pub const MINIMUM_SIDE: f64 = 40.0;
/// 400 %.
pub const MAXIMUM_SCALE: f64 = 4.0;
/// Pins open at most this share of the screen.
pub const MAXIMUM_SCREEN_FRACTION: f64 = 0.8;
/// Offset of each new pin from the previous one.
pub const CASCADE_OFFSET: f64 = 24.0;
/// The opacities a pin offers (the first is opaque).
pub const OPACITIES: [f64; 4] = [1.0, 0.75, 0.5, 0.25];
/// How close to its edge the pointer resizes a pin rather than moving it.
pub const RESIZE_MARGIN: f64 = 8.0;
/// A pin opens over the area it was captured from when that selection is this recent (seconds).
pub const CAPTURED_HERE_SECONDS: f64 = 30.0;
/// Below this width (points), a pin's bar keeps only More and Close.
pub const COMPACT_BAR_WIDTH: f64 = 260.0;

/// The scale (1 = 100 %) of a pin of `frame` showing an image of `image` points.
pub fn scale(frame: &Rect, image: Size) -> f64 {
    if image.width <= 0.0 { 1.0 } else { frame.width / image.width }
}

/// The smallest allowed scale for `image`.
pub fn minimum_scale(image: Size) -> f64 {
    if image.width <= 0.0 || image.height <= 0.0 {
        return 1.0;
    }
    (MINIMUM_SIDE / image.width.min(image.height)).min(1.0)
}

/// The size at `scale`, clamped to the allowed scales.
pub fn size(image: Size, scale: f64) -> Size {
    let clamped = scale.max(minimum_scale(image)).min(MAXIMUM_SCALE);
    Size::new(image.width * clamped, image.height * clamped)
}

/// Where a new pin opens:
/// - over the area it was captured from (`preferred`), when given;
/// - otherwise centered in `visible` at 100 % (smaller if it doesn't fit), each new pin a little
///   lower and to the right of the previous one.
pub fn initial_frame(image: Size, preferred: Option<Rect>, visible: &Rect, cascade_index: usize) -> Rect {
    if let Some(preferred) = preferred.filter(|p| p.width > 0.0 && p.height > 0.0) {
        return preferred;
    }
    let fit = (visible.width * MAXIMUM_SCREEN_FRACTION / image.width.max(1.0))
        .min(visible.height * MAXIMUM_SCREEN_FRACTION / image.height.max(1.0))
        .min(1.0);
    let size = size(image, fit);
    let step = CASCADE_OFFSET * (cascade_index % 8) as f64;
    let x = (visible.mid_x() - size.width / 2.0 + step).max(visible.min_x()).min(visible.max_x() - size.width);
    let y = (visible.mid_y() - size.height / 2.0 - step).max(visible.min_y()).min(visible.max_y() - size.height);
    Rect::new(x, y, size.width, size.height).integral()
}

/// Whether a pin opens over the selection it was captured from: the selection was made in the
/// last `CAPTURED_HERE_SECONDS` and has the image's size (to the point).
pub fn opens_where_captured(selection: Option<(Rect, f64)>, image: Size) -> Option<Rect> {
    let (rect, age) = selection?;
    (age < CAPTURED_HERE_SECONDS && (rect.width - image.width).abs() <= 1.0 && (rect.height - image.height).abs() <= 1.0).then_some(rect)
}

/// `frame` zoomed by `factor` (scroll, pinch, ⌘+), keeping `anchor` (the pointer) in place.
pub fn zoomed_by(frame: &Rect, factor: f64, anchor: Point, image: Size) -> Rect {
    zoomed_to(frame, scale(frame, image) * factor, anchor, image)
}

/// `frame` at `new_scale` (clamped), keeping `anchor` in place.
pub fn zoomed_to(frame: &Rect, new_scale: f64, anchor: Point, image: Size) -> Rect {
    let size = size(image, new_scale);
    // The point under the anchor stays under it.
    let relative_x = if frame.width > 0.0 { (anchor.x - frame.min_x()) / frame.width } else { 0.5 };
    let relative_y = if frame.height > 0.0 { (anchor.y - frame.min_y()) / frame.height } else { 0.5 };
    Rect::new(anchor.x - relative_x * size.width, anchor.y - relative_y * size.height, size.width, size.height)
}

/// `frame` at 100 %, around its center.
pub fn actual_size(frame: &Rect, image: Size) -> Rect {
    Rect::new(frame.mid_x() - image.width / 2.0, frame.mid_y() - image.height / 2.0, image.width, image.height)
}

/// `frame` with `handle` dragged to `point`: the opposite corner (or edge) stays, the ratio is
/// kept.
pub fn resized(frame: &Rect, handle: Handle, point: Point, image: Size) -> Rect {
    if image.width <= 0.0 || image.height <= 0.0 {
        return *frame;
    }
    let ratio = image.width / image.height;
    let (h, v) = (handle.horizontal_edge(), handle.vertical_edge());
    let anchor_x = if h < 0 { frame.max_x() } else { frame.min_x() };
    let anchor_y = if v < 0 { frame.max_y() } else { frame.min_y() };
    // How far the pointer is from the edges that stay, toward the handle (negative past them).
    let dx = if h < 0 { anchor_x - point.x } else { point.x - anchor_x };
    let dy = if v < 0 { anchor_y - point.y } else { point.y - anchor_y };
    let width = match (h, v) {
        (0, _) => dy * ratio,
        (_, 0) => dx,
        _ => dx.max(dy * ratio),
    };
    let size = size(image, width / image.width);
    let x = match h {
        -1 => anchor_x - size.width,
        1 => anchor_x,
        _ => frame.mid_x() - size.width / 2.0,
    };
    let y = match v {
        -1 => anchor_y - size.height,
        1 => anchor_y,
        _ => frame.mid_y() - size.height / 2.0,
    };
    Rect::new(x, y, size.width, size.height)
}

/// The edge or corner of a pin of `size` under `point` (y up, from its bottom-left corner),
/// within `margin`.
pub fn handle_at(point: Point, size: Size, margin: f64) -> Option<Handle> {
    let near_left = point.x <= margin;
    let near_right = point.x >= size.width - margin;
    let near_bottom = point.y <= margin;
    let near_top = point.y >= size.height - margin;
    match (near_left, near_right, near_bottom, near_top) {
        (true, _, true, _) => Some(Handle::BottomLeft),
        (true, _, _, true) => Some(Handle::TopLeft),
        (_, true, true, _) => Some(Handle::BottomRight),
        (_, true, _, true) => Some(Handle::TopRight),
        (true, _, _, _) => Some(Handle::Left),
        (_, true, _, _) => Some(Handle::Right),
        (_, _, true, _) => Some(Handle::Bottom),
        (_, _, _, true) => Some(Handle::Top),
        _ => None,
    }
}

/// The zoom factor of a scroll: trackpads scroll in many small precise steps, wheels in a few
/// big ones.
pub fn wheel_zoom_factor(delta_y: f64, precise: bool) -> f64 {
    let delta = if precise { delta_y * 0.01 } else { delta_y * 0.08 };
    (1.0 + delta).max(0.5)
}

/// "75 %" style percentages (no decimals), as `NumberFormatter`'s percent style writes them.
pub fn percent_text(fraction: f64, french: bool) -> String {
    let value = (fraction * 100.0).round() as i64;
    if french { format!("{value}\u{a0}%") } else { format!("{value}%") }
}

/// The opacity a pin keeps: at least 10 %.
pub fn clamped_opacity(opacity: f64) -> f64 {
    opacity.clamp(0.1, 1.0)
}

#[cfg(test)]
mod tests {
    //! Port of `PinGeometryTests` (`PinAndSettingsTests.swift`).
    use super::*;

    const IMAGE: Size = Size::new(400.0, 300.0);
    const VISIBLE: Rect = Rect::new(0.0, 40.0, 1512.0, 900.0);

    #[test]
    fn a_pin_opens_where_it_was_captured() {
        let captured = Rect::new(120.0, 300.0, 400.0, 300.0);
        assert_eq!(initial_frame(IMAGE, Some(captured), &VISIBLE, 3), captured);
        assert_eq!(opens_where_captured(Some((captured, 4.0)), IMAGE), Some(captured));
        assert_eq!(opens_where_captured(Some((captured, 31.0)), IMAGE), None);
        assert_eq!(opens_where_captured(Some((captured, 4.0)), Size::new(200.0, 300.0)), None);
        assert_eq!(opens_where_captured(None, IMAGE), None);
    }

    #[test]
    fn otherwise_it_opens_centered_at_actual_size_and_cascades() {
        let first = initial_frame(IMAGE, None, &VISIBLE, 0);
        assert_eq!(first, Rect::new(556.0, 340.0, 400.0, 300.0));
        let second = initial_frame(IMAGE, None, &VISIBLE, 1);
        assert_eq!(second, first.offset(24.0, -24.0));
        // The ninth starts over.
        assert_eq!(initial_frame(IMAGE, None, &VISIBLE, 8), first);
    }

    #[test]
    fn a_large_image_opens_scaled_to_fit() {
        let large = Size::new(3000.0, 1000.0);
        let frame = initial_frame(large, None, &VISIBLE, 0);
        assert!((frame.width - VISIBLE.width * 0.8).abs() <= 1.0);
        assert!((frame.width / frame.height - 3.0).abs() < 0.02);
        assert!(VISIBLE.min_x() <= frame.min_x() && frame.max_x() <= VISIBLE.max_x());
        assert!(VISIBLE.min_y() <= frame.min_y() && frame.max_y() <= VISIBLE.max_y());
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let frame = Rect::new(100.0, 100.0, 400.0, 300.0);
        let anchor = Point::new(200.0, 175.0);
        assert_eq!(zoomed_by(&frame, 2.0, anchor, IMAGE), Rect::new(0.0, 25.0, 800.0, 600.0));
        // Limits: 400 % and a 40-point smaller side.
        assert_eq!(zoomed_by(&frame, 100.0, anchor, IMAGE).size(), Size::new(1600.0, 1200.0));
        let tiny = zoomed_by(&frame, 0.001, anchor, IMAGE);
        assert!((tiny.height - 40.0).abs() < 0.001);
        assert!((tiny.width / tiny.height - 4.0 / 3.0).abs() < 0.001);
    }

    #[test]
    fn edges_resize_keeping_the_ratio() {
        let frame = Rect::new(100.0, 100.0, 400.0, 300.0);
        // The top-right corner: the bottom-left one stays.
        assert_eq!(resized(&frame, Handle::TopRight, Point::new(900.0, 200.0), IMAGE), Rect::new(100.0, 100.0, 800.0, 600.0));
        // The left edge: the right edge stays, the height follows around the middle.
        assert_eq!(resized(&frame, Handle::Left, Point::new(300.0, 0.0), IMAGE), Rect::new(300.0, 175.0, 200.0, 150.0));
        // The bottom edge, dragged up past the top: the minimum size.
        let bottom = resized(&frame, Handle::Bottom, Point::new(0.0, 900.0), IMAGE);
        assert!((bottom.height - 40.0).abs() < 0.001);
        assert_eq!(bottom.max_y(), frame.max_y());
    }

    #[test]
    fn actual_size_and_scale() {
        let frame = Rect::new(100.0, 100.0, 800.0, 600.0);
        assert_eq!(scale(&frame, IMAGE), 2.0);
        assert_eq!(actual_size(&frame, IMAGE), Rect::new(300.0, 250.0, 400.0, 300.0));
    }

    #[test]
    fn edges_and_corners_of_a_pin() {
        let size = Size::new(400.0, 300.0);
        assert_eq!(handle_at(Point::new(2.0, 2.0), size, 8.0), Some(Handle::BottomLeft));
        assert_eq!(handle_at(Point::new(398.0, 295.0), size, 8.0), Some(Handle::TopRight));
        assert_eq!(handle_at(Point::new(200.0, 296.0), size, 8.0), Some(Handle::Top));
        assert_eq!(handle_at(Point::new(3.0, 150.0), size, 8.0), Some(Handle::Left));
        assert_eq!(handle_at(Point::new(200.0, 150.0), size, 8.0), None);
    }

    #[test]
    fn controls() {
        assert_eq!(wheel_zoom_factor(10.0, true), 1.1);
        assert_eq!(wheel_zoom_factor(-100.0, false), 0.5);
        assert_eq!(percent_text(0.75, false), "75%");
        assert_eq!(percent_text(2.0, true), "200\u{a0}%");
        assert_eq!(clamped_opacity(0.0), 0.1);
    }
}
