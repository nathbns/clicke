//! Posting events for Auto-Scroll (port of `ScrollingCapture.AutoScroller`): the pointer moved
//! onto the captured area and scroll-wheel events sent to the app under it. Posting events needs
//! the Accessibility permission ("Privacy & Security ▸ Accessibility").
//!
//! Tests never call `move_pointer` or `scroll`: they act on the real screen.

use clicke_core::selection::Point;
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{
    CGAssociateMouseAndMouseCursorPosition, CGEvent, CGEventTapLocation, CGPreflightPostEventAccess, CGRequestPostEventAccess, CGScrollEventUnit,
    CGWarpMouseCursorPosition,
};

use crate::displays;

/// Whether Clické may post events (no prompt).
pub fn can_post_events() -> bool {
    CGPreflightPostEventAccess()
}

/// Asks macOS for the permission: the first time it shows its prompt, later it does nothing
/// (only System Settings can grant it then). Returns whether it's granted now.
pub fn request_post_events() -> bool {
    CGRequestPostEventAccess()
}

/// Global AppKit coordinates (y up) to Quartz's (y down from the top of the primary display).
fn quartz(point: Point) -> CGPoint {
    CGPoint::new(point.x, displays::primary_height() - point.y)
}

/// Moves the pointer to `point` (global AppKit coordinates), without a mouse event: the scroll
/// events go to the window under it.
pub fn move_pointer(point: Point) {
    let _ = CGWarpMouseCursorPosition(quartz(point));
    // Warping leaves the pointer frozen for a moment unless it's associated again.
    let _ = CGAssociateMouseAndMouseCursorPosition(true);
}

/// Scrolls the content under `at` (global AppKit coordinates) down by `points` (up when
/// negative), like a precise trackpad scroll.
pub fn scroll(points: i32, at: Point) {
    let Some(event) = CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Pixel, 1, -points, 0, 0) else { return };
    CGEvent::set_location(Some(&event), quartz(at));
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
}
