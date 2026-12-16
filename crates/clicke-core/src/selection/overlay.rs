//! What each selection overlay draws, computed from the model (the pure parts of
//! `SelectionSession.render`, `SelectionOverlayView`, `SelectionBadgeView` and
//! `SelectionBarPlacement`). Rectangles here are display-local (points, y down), as the overlay's
//! view lays them out.

use super::geometry::{Handle, Point, Rect, Size};
use super::model::{Phase, SelectionModel, Target};
use super::space::{DisplayGeometry, display_local_point, display_local_rect};

/// Height of the dark pill showing sizes and targets.
pub const BADGE_HEIGHT: f64 = 22.0;
/// Diameter of an adjustable selection's handles.
pub const HANDLE_DIAMETER: f64 = 9.0;

/// How the hole in the dimming is outlined.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Highlight {
    /// A drawn or adjusted selection: white edge.
    Selection { shows_handles: bool },
    /// A window to pick.
    Window { is_menu: bool },
    /// The whole display to pick.
    Display,
}

/// The pill's text.
#[derive(Clone, Debug, PartialEq)]
pub enum Badge {
    /// "1280 × 720", under the selection's bottom-right corner.
    Size(Size),
    /// "Safari  1280 × 800", near the top of the target.
    Target { title: String, size: Size },
}

/// What one overlay draws.
#[derive(Clone, Debug, PartialEq)]
pub struct OverlayState {
    /// Display-local (y down).
    pub hole: Option<Rect>,
    pub highlight: Highlight,
    pub badge: Option<Badge>,
    /// Hover changes glide; drawing doesn't.
    pub animates: bool,
}

impl Default for OverlayState {
    fn default() -> Self {
        OverlayState { hole: None, highlight: Highlight::Selection { shows_handles: false }, badge: None, animates: false }
    }
}

/// What the overlay of `display` draws. `bar_shows`: an adjustable selection's bar is up (the
/// size is in it, not in a badge). `full_screen_title`: the badge of a whole display ("Full
/// Screen", localized by the caller).
pub fn overlay_state(model: &SelectionModel, display: &DisplayGeometry, bar_shows: bool, full_screen_title: &str) -> OverlayState {
    let mut state = OverlayState::default();
    if let Some(rect) = model.current_rect()
        && let Some(selected) = model.selected()
        && selected.display.display_id == display.display_id
    {
        state.hole = Some(display_local_rect(&rect, display));
        state.highlight = Highlight::Selection { shows_handles: bar_shows };
        state.badge = (!bar_shows).then_some(Badge::Size(rect.size()));
    } else if let Some(target) = model.hover_target()
        && target.display().display_id == display.display_id
    {
        let frame = target.frame();
        state.hole = Some(display_local_rect(&frame, display));
        match &target {
            Target::Window(window, _) => {
                state.highlight = Highlight::Window { is_menu: window.is_menu() };
                state.badge = Some(Badge::Target { title: window.owner_name.clone(), size: frame.size() });
            }
            Target::Display(_) => {
                state.highlight = Highlight::Display;
                state.badge = Some(Badge::Target { title: full_screen_title.to_string(), size: frame.size() });
            }
        }
        state.animates = true;
    }
    state
}

/// The hole's corner radius: windows have rounded corners (menus barely), areas and displays
/// square ones.
pub fn corner_radius(highlight: Highlight, hole: &Rect) -> f64 {
    match highlight {
        Highlight::Window { is_menu } => (if is_menu { 6.0_f64 } else { 12.0 }).min(hole.width / 4.0).min(hole.height / 4.0),
        _ => 0.0,
    }
}

/// Width of the white band around a window or display target (it sits on a band 2 points wider).
pub fn band_width(highlight: Highlight) -> f64 {
    match highlight {
        Highlight::Display => 4.0,
        _ => 3.0,
    }
}

/// "1280 × 720".
pub fn size_text(size: Size) -> String {
    format!("{} × {}", size.width.round() as i64, size.height.round() as i64)
}

/// Where the badge's top goes in an overlay `bounds_height` tall (y down), for a badge over
/// `hole`: a size under the bottom-right corner (else inside it), a target near its top.
pub fn badge_top(badge: &Badge, hole: &Rect, bounds_height: f64) -> f64 {
    let top = match badge {
        Badge::Size(_) => {
            let below = hole.max_y() + 8.0;
            if below + BADGE_HEIGHT > bounds_height - 4.0 { hole.max_y() - 8.0 - BADGE_HEIGHT } else { below }
        }
        Badge::Target { .. } => {
            let inset = 16f64.min((hole.height - BADGE_HEIGHT).max(0.0) / 2.0);
            hole.min_y() + inset
        }
    };
    top.max(4.0).min(bounds_height - BADGE_HEIGHT - 4.0).round()
}

/// The pointer's look over the overlays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerLook {
    /// The thin white-on-black cross (choosing, drawing, outside an adjustable selection).
    Crosshair,
    /// Over an adjustable selection: it can be moved.
    OpenHand,
    /// Moving the selection.
    ClosedHand,
    /// Over or dragging a handle.
    Resize(Handle),
}

/// The pointer at `point` (global): a crosshair while choosing and drawing and outside an
/// adjustable selection, hands to move it, resize arrows on its handles.
pub fn pointer_look(model: &SelectionModel, point: Point) -> PointerLook {
    match model.phase() {
        Phase::Moving { .. } => PointerLook::ClosedHand,
        Phase::Resizing { handle, .. } => PointerLook::Resize(handle),
        Phase::Adjusting => {
            if let Some(handle) = model.handle_at(point) {
                PointerLook::Resize(handle)
            } else if model.current_rect().is_some_and(|r| r.contains(point)) {
                PointerLook::OpenHand
            } else {
                PointerLook::Crosshair
            }
        }
        _ => PointerLook::Crosshair,
    }
}

/// `point` (global) in the overlay of `display`, if it's on it.
pub fn local_pointer(point: Point, display: &DisplayGeometry) -> Option<Point> {
    let local = display_local_point(point, display);
    (local.x >= 0.0 && local.y >= 0.0 && local.x <= display.frame.width && local.y <= display.frame.height).then_some(local)
}

/// Where an adjustable selection's bar goes (all display-local, y down): centered below the
/// selection, else above it, else inside its bottom edge; always within `available`.
pub fn bar_frame(bar: Size, selection: &Rect, available: &Rect) -> Rect {
    const SPACING: f64 = 12.0;
    let mut y = selection.max_y() + SPACING;
    if y + bar.height > available.max_y() {
        y = selection.min_y() - SPACING - bar.height;
        if y < available.min_y() {
            y = selection.max_y() - SPACING - bar.height;
        }
    }
    let y = y.max(available.min_y()).min(available.max_y() - bar.height);
    let x = (selection.mid_x() - bar.width / 2.0).max(available.min_x()).min(available.max_x() - bar.width);
    Rect::new(x.round(), y.round(), bar.width, bar.height)
}

/// The part of an overlay `size` big the bar can use (display-local): not under the menu bar
/// or the camera housing (`top_inset`).
pub fn bar_available_area(size: Size, top_inset: f64) -> Rect {
    Rect::new(8.0, 8.0 + top_inset, size.width - 16.0, size.height - 16.0 - top_inset)
}
