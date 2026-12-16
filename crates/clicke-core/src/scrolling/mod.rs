//! Scrolling capture, the part without a screen: frames matched and stitched into one tall
//! image, the live preview, and the rules of a session (port of `ScrollStitcher.swift`,
//! `ScrollStitchingEngine.swift` and the logic of `ScrollingCapture.swift` and
//! `ScrollingPanel.swift`).
//!
//! - `signature`: frames reduced to gray rows for matching, and the right edge for scrollbars;
//! - `matcher`: the offset between two frames, with sticky headers and footers left out;
//! - `stitcher`: the frames placed and the new rows kept, the result composed;
//! - `preview`: the live preview, in pieces that stay the same bitmaps as it grows;
//! - `engine`: the stitcher and when to make a preview.

mod engine;
mod matcher;
mod preview;
mod signature;
mod stitcher;

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;

use crate::capture_settings::AutoScrollSpeed;
use crate::selection::{Point, Rect, Size};

pub use engine::{Progress, StitchingEngine};
pub use matcher::{FrameMatch, MatchKind, match_frames, row_differences, trimmed_mean};
pub use preview::{PREVIEW_CHUNK_HEIGHT, PreviewPiece, ScrollPreview, scaled};
pub use signature::{EdgeColumns, ScrollSignature};
pub use stitcher::{Event, ScrollStitcher, compose, scrollbar_band};

/// The tallest image made, in pixels (about 30 screens on a laptop).
pub const MAXIMUM_HEIGHT: usize = 30_000;
/// Time between frames (about 12 per second), in milliseconds.
pub const FRAME_INTERVAL_MS: u64 = 80;
/// Time between preview updates (the panel isn't redrawn for every frame), in milliseconds.
pub const PREVIEW_INTERVAL_MS: u64 = 250;
/// A manual capture ends this long after the content stops moving, in seconds.
pub const IDLE_TIMEOUT_SECONDS: f64 = 3.0;
/// Frames that fail in a row before the capture ends.
pub const MAXIMUM_FAILURES: u32 = 5;
/// How long "Too fast" stays, in seconds.
pub const TOO_FAST_SECONDS: f64 = 2.0;
/// Time between two Auto-Scroll steps, in milliseconds.
pub const AUTO_SCROLL_INTERVAL_MS: u64 = 450;
/// Steps in a row without movement that mean the end of the content.
pub const AUTO_SCROLL_STALLS: u32 = 3;
/// Auto-Scroll stops when the pointer goes this far from where it put it (the user took the
/// mouse back), in points.
pub const POINTER_TAKEN_BACK_DISTANCE: f64 = 60.0;
/// Columns of the right edge (in points) where a scrollbar may be.
pub const SCROLLBAR_ZONE_POINTS: f64 = 20.0;
/// The smallest area a scrolling capture accepts, in points.
pub const MINIMUM_AREA: Size = Size::new(80.0, 80.0);

/// What the scrolling capture's shortcut does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartDecision {
    Start,
    /// Done: the capture running is finished.
    FinishCurrent,
    Ignore,
}

/// While one captures, the shortcut finishes it. While its area is selected, or while another
/// capture runs (a selection, a timer, Capture Previous Area, the system's), it does nothing.
pub fn decision(is_selecting: bool, is_capturing: bool, is_other_capture_running: bool) -> StartDecision {
    if is_capturing {
        StartDecision::FinishCurrent
    } else if is_selecting || is_other_capture_running {
        StartDecision::Ignore
    } else {
        StartDecision::Start
    }
}

/// How far each Auto-Scroll step goes, in points: a share of the area (consecutive frames must
/// overlap), at least 20.
pub fn auto_scroll_step(area_height: f64, speed: AutoScrollSpeed) -> i32 {
    ((area_height * speed.step_fraction()).round() as i32).max(20)
}

/// What the side panel says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanelState {
    /// Nothing scrolled yet.
    #[default]
    Waiting,
    Scrolling,
    AutoScrolling,
    TooFast,
    NeedsAccessibility,
    LimitReached,
}

impl PanelState {
    /// English source text of the message under the preview.
    pub fn message(self) -> &'static str {
        match self {
            PanelState::Waiting => "Scroll down slowly. The image grows as you scroll.",
            PanelState::Scrolling => "Keep scrolling, or click Done.",
            PanelState::AutoScrolling => "Scrolling for you… Press Esc to stop.",
            PanelState::TooFast => "Too fast: scroll back up a little.",
            PanelState::NeedsAccessibility => "Allow Clické in Privacy & Security ▸ Accessibility, then click Auto-Scroll again.",
            PanelState::LimitReached => "Maximum height reached.",
        }
    }

    /// SF Symbol of the message.
    pub fn symbol(self) -> &'static str {
        match self {
            PanelState::Waiting | PanelState::Scrolling => "computermouse",
            PanelState::AutoScrolling => "arrow.down.circle",
            PanelState::TooFast | PanelState::NeedsAccessibility => "exclamationmark.triangle.fill",
            PanelState::LimitReached => "arrow.down.to.line",
        }
    }

    pub fn is_warning(self) -> bool {
        matches!(self, PanelState::TooFast | PanelState::NeedsAccessibility)
    }
}

/// `value` with its thousands grouped ("12,480"; French groups with a narrow no-break space).
pub fn grouped_number(value: usize, french: bool) -> String {
    let digits = value.to_string();
    let separator = if french { '\u{202f}' } else { ',' };
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(separator);
        }
        out.push(c);
    }
    out
}

/// Where the side panel goes (AppKit coordinates, y up): next to `area` (right, else left, else
/// over the right edge of the screen), top-aligned, inside `visible` (the screen's visible frame).
pub fn panel_origin(area: &Rect, panel: Size, visible: &Rect) -> Point {
    const SPACING: f64 = 16.0;
    let visible = visible.inset(8.0, 8.0);
    let mut x = area.max_x() + SPACING;
    if x + panel.width > visible.max_x() {
        x = area.min_x() - SPACING - panel.width;
        if x < visible.min_x() {
            x = visible.max_x() - panel.width;
        }
    }
    let y = (area.max_y() - panel.height).max(visible.min_y()).min(visible.max_y() - panel.height);
    Point::new(x.round(), y.round())
}
