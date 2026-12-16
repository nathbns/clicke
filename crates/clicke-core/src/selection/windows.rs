//! The windows the selection can pick (port of `WindowCandidates.swift`).

use super::geometry::{Point, Rect};
use super::space::{DisplayGeometry, flipped_rect};

/// Window server levels (`CGWindowLevelForKey`), stable across macOS versions.
pub mod level {
    /// `kCGMainMenuWindowLevelKey`: the menu bar.
    pub const MAIN_MENU: i64 = 24;
    /// `kCGStatusWindowLevelKey`: menu bar extras.
    pub const STATUS: i64 = 25;
    /// `kCGPopUpMenuWindowLevelKey`: open menus.
    pub const POP_UP_MENU: i64 = 101;
}

/// A window as the window list describes it (`CGWindowListCopyWindowInfo`), in plain values.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowInfo {
    pub window_id: u32,
    pub layer: i64,
    pub owner_pid: i32,
    /// Quartz global coordinates (y down).
    pub bounds: Rect,
    pub alpha: f64,
    pub owner_name: String,
}

/// A window the user can pick while selecting (the one under the pointer gets highlighted).
#[derive(Clone, Debug, PartialEq)]
pub struct WindowCandidate {
    pub window_id: u32,
    /// In global AppKit coordinates.
    pub frame: Rect,
    /// The window server level (0 for document windows, 101 for menus…).
    pub layer: i64,
    pub owner_pid: i32,
    /// The app's name, shown next to the size.
    pub owner_name: String,
}

impl WindowCandidate {
    /// A menu, a tooltip or another small transient window: square corners.
    pub fn is_menu(&self) -> bool {
        self.layer >= level::POP_UP_MENU
    }
}

/// Window server levels that can be picked: document windows, floating panels and utility
/// windows, the Dock, the menu bar and its extras, and open menus. Not the desktop, the cursor,
/// overlays above the screen saver level or the status indicators.
pub fn is_pickable(layer: i64) -> bool {
    (0..=level::STATUS).contains(&layer) || layer == level::MAIN_MENU || layer == level::POP_UP_MENU
}

/// The pickable windows of `info` (front to back), in AppKit coordinates.
///
/// - `excluded_windows`: Clické's overlays (the island, previews…): never picked.
/// - `excluded_pid`: a process whose windows are never picked.
/// - `is_background_app`: whether a process isn't a regular app (a menu-bar utility): its
///   windows covering a whole display are invisible overlays, not something to pick.
pub fn candidates(
    info: &[WindowInfo],
    excluded_windows: &[u32],
    excluded_pid: Option<i32>,
    primary_height: f64,
    displays: &[DisplayGeometry],
    mut is_background_app: impl FnMut(i32) -> bool,
) -> Vec<WindowCandidate> {
    info.iter()
        .filter(|w| {
            Some(w.owner_pid) != excluded_pid
                && !excluded_windows.contains(&w.window_id)
                && w.alpha > 0.01
                && is_pickable(w.layer)
                && w.bounds.width >= 8.0
                && w.bounds.height >= 8.0
        })
        .filter_map(|w| {
            let frame = flipped_rect(&w.bounds, primary_height);
            if covers_a_display(&frame, displays) && is_background_app(w.owner_pid) {
                return None;
            }
            Some(WindowCandidate {
                window_id: w.window_id,
                frame,
                layer: w.layer,
                owner_pid: w.owner_pid,
                owner_name: w.owner_name.clone(),
            })
        })
        .collect()
}

/// The front-most candidate under `point` (`candidates` front to back).
pub fn topmost(point: Point, candidates: &[WindowCandidate]) -> Option<&WindowCandidate> {
    candidates.iter().find(|w| w.frame.contains(point))
}

/// Whether `frame` covers nearly a whole display.
pub fn covers_a_display(frame: &Rect, displays: &[DisplayGeometry]) -> bool {
    displays.iter().any(|d| d.frame.intersection(frame).is_some_and(|o| o.area() >= d.frame.area() * 0.95))
}
