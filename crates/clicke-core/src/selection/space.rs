//! The coordinate spaces a capture goes through (port of `ScreenSpace.swift`):
//!
//! - **AppKit global** (points, y up, origin at the bottom left of the primary display): the
//!   selection model, [`AreaSelection::rect`](super::AreaSelection).
//! - **Quartz global** (points, y down, origin at the top left of the primary display): the
//!   window list, ScreenCaptureKit's window and display frames.
//! - **Display-local** (points, y down, origin at the top left of one display): an overlay's
//!   view, ScreenCaptureKit's `sourceRect`.
//! - **Pixels** (y down, origin at the top left of one display's image): cropping a frozen image.
//!
//! The primary display is the one whose AppKit and Quartz origins coincide.

use super::geometry::{Point, Rect};

/// A display as the selection sees it: plain values, so the math is tested without screens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayGeometry {
    /// `CGDirectDisplayID`.
    pub display_id: u32,
    /// In global AppKit coordinates.
    pub frame: Rect,
    /// Pixels per point of the display's backing store (2 on Retina, also when scaled).
    pub scale: f64,
}

/// The same flip both ways (it's its own inverse): AppKit global ⇄ Quartz global.
pub fn flipped_rect(rect: &Rect, primary_height: f64) -> Rect {
    Rect::new(rect.min_x(), primary_height - rect.max_y(), rect.width, rect.height)
}

/// AppKit global ⇄ Quartz global, for a point.
pub fn flipped_point(point: Point, primary_height: f64) -> Point {
    Point::new(point.x, primary_height - point.y)
}

/// `rect` (AppKit global) relative to the top left of `display`, in points (y down).
pub fn display_local_rect(rect: &Rect, display: &DisplayGeometry) -> Rect {
    Rect::new(rect.min_x() - display.frame.min_x(), display.frame.max_y() - rect.max_y(), rect.width, rect.height)
}

/// `point` (AppKit global) relative to the top left of `display`, in points (y down).
pub fn display_local_point(point: Point, display: &DisplayGeometry) -> Point {
    Point::new(point.x - display.frame.min_x(), display.frame.max_y() - point.y)
}

/// A display-local point (y down) in AppKit global coordinates.
pub fn global_point(local: Point, display: &DisplayGeometry) -> Point {
    Point::new(display.frame.min_x() + local.x, display.frame.max_y() - local.y)
}

/// `rect` (AppKit global) in the pixels of an image of the whole `display` whose pixel density
/// is `scale` (whole pixels, inside the image). `None` when it's off the image.
pub fn pixel_rect(rect: &Rect, display: &DisplayGeometry, scale: f64) -> Option<Rect> {
    let local = display_local_rect(rect, display);
    let pixels = Rect::new(local.x * scale, local.y * scale, local.width * scale, local.height * scale);
    let image = Rect::new(0.0, 0.0, (display.frame.width * scale).round(), (display.frame.height * scale).round());
    pixels.rounded().intersection(&image).filter(|r| !r.is_empty())
}

/// The display containing `point`, or the nearest one (a pointer can sit on the very edge).
pub fn display_containing(point: Point, displays: &[DisplayGeometry]) -> Option<&DisplayGeometry> {
    if let Some(inside) = displays.iter().find(|d| d.frame.contains(point)) {
        return Some(inside);
    }
    // `contains` excludes the max edges: the pointer at the top or right edge of a display.
    let on_edge = displays.iter().find(|d| {
        point.x >= d.frame.min_x() && point.x <= d.frame.max_x() && point.y >= d.frame.min_y() && point.y <= d.frame.max_y()
    });
    if on_edge.is_some() {
        return on_edge;
    }
    displays.iter().min_by(|a, b| distance(point, &a.frame).total_cmp(&distance(point, &b.frame)))
}

/// The display showing most of `rect`.
pub fn display_showing_most_of<'a>(rect: &Rect, displays: &'a [DisplayGeometry]) -> Option<&'a DisplayGeometry> {
    let area = |d: &DisplayGeometry| d.frame.intersection(rect).map_or(0.0, |r| r.area());
    // `max_by` keeps the last of equals; Swift's `max` keeps the first.
    let mut best: Option<&DisplayGeometry> = None;
    for display in displays {
        if best.is_none_or(|b| area(display) > area(b)) {
            best = Some(display);
        }
    }
    best.filter(|d| area(d) > 0.0)
}

fn distance(point: Point, rect: &Rect) -> f64 {
    let dx = (rect.min_x() - point.x).max(0.0).max(point.x - rect.max_x());
    let dy = (rect.min_y() - point.y).max(0.0).max(point.y - rect.max_y());
    dx.hypot(dy)
}
