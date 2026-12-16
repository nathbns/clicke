//! Activities the island shows while they last (a confirmation, progress, posts being
//! written…), where features post them, and how they size the island. Port of
//! `IslandCenter.swift` (`IslandActivity`, `IslandAction`, `IslandCenter`) and of
//! `IslandActivityMetrics` (`IslandModel.swift`).
//!
//! Recording activities aren't offered in this build (`ProFeature.isRecordingOffered`): the
//! clock still sizes the island for any activity that shows one.

use crate::island::geometry::{IslandButtonSize, IslandLayout};
use crate::selection::Size;

/// The accent of an activity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ActivityStyle {
    #[default]
    Neutral,
    /// Recording: red.
    Recording,
    Success,
    Warning,
    Error,
    /// AI at work (writing posts…).
    Intelligence,
}

/// Which activity wins when several run at once (then the newest).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActivityPriority {
    Low,
    #[default]
    Normal,
    High,
}

/// The role of an activity's button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ActionRole {
    #[default]
    Normal,
    /// The main action (filled).
    Primary,
    /// Stops or discards something (red).
    Destructive,
}

/// A button of an activity. What it does is kept by the app, under the activity's id and this
/// button's `id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityAction {
    /// Stable within its activity ("stop", "undo"…).
    pub id: String,
    /// Also the VoiceOver label: always set, even when only the symbol shows.
    pub title: String,
    pub symbol_name: String,
    pub role: ActionRole,
}

impl ActivityAction {
    pub fn new(id: &str, title: &str, symbol_name: &str) -> ActivityAction {
        ActivityAction { id: id.to_string(), title: title.to_string(), symbol_name: symbol_name.to_string(), role: ActionRole::Normal }
    }
}

/// Something the island shows while it lasts.
#[derive(Clone, Debug, PartialEq)]
pub struct IslandActivity {
    /// Given by the center when shown.
    pub id: u64,
    /// Who posted it ("scrolling", "posts", "flash"…): one activity per source at a time.
    pub source: String,
    pub title: String,
    pub detail: Option<String>,
    pub symbol_name: String,
    pub style: ActivityStyle,
    pub priority: ActivityPriority,
    /// Determinate progress, 0…1. `None`: none, unless `is_indeterminate`.
    pub progress: Option<f64>,
    /// Shows an indeterminate progress (spinner) when `progress` is `None`.
    pub is_indeterminate: bool,
    /// A running clock: elapsed = `accumulated_time` + time since `timer_start` (seconds on the
    /// caller's clock). `None` while paused or when there's no clock.
    pub timer_start: Option<f64>,
    /// Time counted before the last pause.
    pub accumulated_time: f64,
    /// Whether the activity shows a clock at all.
    pub shows_timer: bool,
    /// Whether it carries a small image (the app keeps the pixels).
    pub has_thumbnail: bool,
    /// Buttons, most important first (the compact island shows the first one).
    pub actions: Vec<ActivityAction>,
}

impl IslandActivity {
    pub fn new(source: &str, title: &str, symbol_name: &str) -> IslandActivity {
        IslandActivity {
            id: 0,
            source: source.to_string(),
            title: title.to_string(),
            detail: None,
            symbol_name: symbol_name.to_string(),
            style: ActivityStyle::Neutral,
            priority: ActivityPriority::Normal,
            progress: None,
            is_indeterminate: false,
            timer_start: None,
            accumulated_time: 0.0,
            shows_timer: false,
            has_thumbnail: false,
            actions: Vec::new(),
        }
    }

    /// Time shown by the clock at `now`.
    pub fn elapsed_time(&self, now: f64) -> f64 {
        self.accumulated_time + self.timer_start.map(|start| (now - start).max(0.0)).unwrap_or(0.0)
    }

    /// Flash messages are shown as a short banner under the notch.
    pub fn is_banner(&self) -> bool {
        self.source == IslandCenter::FLASH_SOURCE
    }
}

// MARK: - Center

/// Where features post what the island shows.
#[derive(Clone, Debug, Default)]
pub struct IslandCenter {
    /// Whether an island is on screen and shows activities. Set by the island only.
    pub is_showing: bool,
    /// Activities in the order they were posted, with when each goes away (`None`: on dismiss).
    activities: Vec<(IslandActivity, Option<f64>)>,
    next_id: u64,
}

impl IslandCenter {
    /// The source of `flash` messages.
    pub const FLASH_SOURCE: &'static str = "flash";
    /// How long `flash` messages stay.
    pub const FLASH_DURATION: f64 = 1.8;
    /// How long `flash` errors stay.
    pub const FLASH_ERROR_DURATION: f64 = 4.0;

    pub fn activities(&self) -> impl Iterator<Item = &IslandActivity> {
        self.activities.iter().map(|(a, _)| a)
    }

    /// The activity the island shows: the highest priority, then the newest.
    pub fn current(&self) -> Option<&IslandActivity> {
        self.activities.iter().enumerate().max_by_key(|(i, (a, _))| (a.priority, *i)).map(|(_, (a, _))| a)
    }

    /// Shows `activity`, replacing the activity of the same source if there's one (an activity
    /// with the same id is updated in place). It's removed at `until` (seconds on the caller's
    /// clock), or on [`IslandCenter::dismiss`]. Returns its id.
    pub fn show(&mut self, mut activity: IslandActivity, until: Option<f64>) -> u64 {
        if activity.id == 0 || !self.activities.iter().any(|(a, _)| a.id == activity.id) {
            self.next_id += 1;
            activity.id = self.next_id;
        }
        let id = activity.id;
        if let Some(slot) = self.activities.iter_mut().find(|(a, _)| a.id == id) {
            *slot = (activity, until);
        } else {
            self.activities.retain(|(a, _)| a.source != activity.source);
            self.activities.push((activity, until));
        }
        id
    }

    /// Removes the activity `id`, if it's still shown.
    pub fn dismiss(&mut self, id: u64) {
        self.activities.retain(|(a, _)| a.id != id);
    }

    /// Removes the activity of `source`, if any.
    pub fn dismiss_source(&mut self, source: &str) {
        self.activities.retain(|(a, _)| a.source != source);
    }

    /// The activity of `source`, if one is shown.
    pub fn activity_from(&self, source: &str) -> Option<&IslandActivity> {
        self.activities.iter().rev().map(|(a, _)| a).find(|a| a.source == source)
    }

    /// A brief confirmation or error ("Copied to Clipboard"), from `now`. Returns `None` when no
    /// island is shown: the caller then shows it its own way.
    pub fn flash(&mut self, title: &str, symbol_name: &str, style: ActivityStyle, now: f64) -> Option<u64> {
        if !self.is_showing {
            return None;
        }
        let mut activity = IslandActivity::new(Self::FLASH_SOURCE, title, symbol_name);
        activity.style = style;
        activity.priority = ActivityPriority::Low;
        let duration = if style == ActivityStyle::Error { Self::FLASH_ERROR_DURATION } else { Self::FLASH_DURATION };
        Some(self.show(activity, Some(now + duration)))
    }

    /// Removes what's due at `now`. Returns whether anything went.
    pub fn expire(&mut self, now: f64) -> bool {
        let before = self.activities.len();
        self.activities.retain(|(_, until)| until.is_none_or(|t| t > now));
        self.activities.len() != before
    }

    /// When the next activity goes away.
    pub fn next_expiry(&self) -> Option<f64> {
        self.activities.iter().filter_map(|(_, until)| *until).min_by(f64::total_cmp)
    }
}

// MARK: - Metrics

/// A font the metrics measure text in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MetricsFont {
    pub size: f64,
    /// CSS-like weight: 400 regular, 600 semibold.
    pub weight: f64,
    /// Digits of equal width (clocks).
    pub monospaced_digits: bool,
}

impl MetricsFont {
    pub const fn new(size: f64, weight: f64) -> MetricsFont {
        MetricsFont { size, weight, monospaced_digits: false }
    }
}

/// Measures text in points (the app measures with AppKit; tests and headless runs may use
/// [`approximate_width`]).
pub type Measure<'a> = &'a dyn Fn(&str, MetricsFont) -> f64;

/// A width close to SF Pro's for `text` in `font`, without a font engine.
pub fn approximate_width(text: &str, font: MetricsFont) -> f64 {
    let em: f64 = text
        .chars()
        .map(|c| match c {
            'i' | 'l' | 'j' | '\'' | '.' | ',' | ':' | ';' | '!' | '|' | 'I' => 0.26,
            ' ' => 0.26,
            'f' | 't' | 'r' => 0.37,
            'm' | 'w' | 'M' | 'W' | '…' => 0.86,
            '0'..='9' => 0.6,
            c if c.is_uppercase() => 0.66,
            _ => 0.56,
        })
        .sum();
    let bold = if font.weight >= 600.0 { 1.04 } else { 1.0 };
    (em * font.size * bold).ceil()
}

/// What the compact island shows on the trailing side, besides its button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompactTrailing {
    /// A clock, and its first button (Stop).
    Timer,
    /// A ring filling up.
    Progress,
    /// A short title ("Writing…") and a turning ring when there's room.
    Spinner,
    /// The title, and the first button when there's room.
    Title,
}

/// Measures activities to size the island (compact wings, banner width, expanded height).
pub struct ActivityMetrics;

impl ActivityMetrics {
    // Compact: the menu bar's scale (its text is 13 points).
    pub const TIMER_FONT: MetricsFont = MetricsFont { size: 13.0, weight: 600.0, monospaced_digits: true };
    pub const COMPACT_TITLE_FONT: MetricsFont = MetricsFont::new(13.0, 600.0);
    pub const COMPACT_ICON_SIZE: f64 = 18.0;
    pub const COMPACT_THUMBNAIL_SIZE: Size = Size::new(27.0, 18.0);
    pub const COMPACT_SPACING: f64 = 6.0;
    pub const PROGRESS_RING_SIZE: f64 = 15.0;
    pub const SPINNER_SIZE: f64 = 14.0;
    /// Free space above and below a compact control.
    pub const COMPACT_CONTROL_MARGIN: f64 = 3.0;

    // Banner: one line of body text, and at most one glass button (Undo).
    pub const BANNER_FONT: MetricsFont = MetricsFont::new(13.0, 600.0);
    /// The symbol's column.
    pub const BANNER_ICON_WIDTH: f64 = 18.0;
    pub const BANNER_SPACING: f64 = 8.0;

    // Expanded: the strip keeps the compact places (glyph leading, clock trailing); under it,
    // one row: the title and its detail, then the buttons.
    pub const EXPANDED_TOP: f64 = 8.0;
    pub const EXPANDED_BOTTOM: f64 = 16.0;
    pub const EXPANDED_TEXT_HEIGHT: f64 = 32.0;
    pub const EXPANDED_BUTTON_SPACING: f64 = 8.0;
    /// Between the text and the buttons, and after a thumbnail.
    pub const EXPANDED_GAP: f64 = 16.0;
    pub const EXPANDED_THUMBNAIL_WIDTH: f64 = 56.0;
    pub const EXPANDED_PROGRESS_TOP: f64 = 12.0;
    pub const EXPANDED_PROGRESS_HEIGHT: f64 = 4.0;
    pub const EXPANDED_TITLE_FONT: MetricsFont = MetricsFont::new(13.0, 600.0);
    pub const EXPANDED_DETAIL_FONT: MetricsFont = MetricsFont::new(11.0, 400.0);
    pub const EXPANDED_TIMER_FONT_SIZE: f64 = 15.0;
    pub const EXPANDED_GLYPH_SIZE: f64 = 18.0;

    /// The compact Stop: a small glass button.
    pub fn compact_button_size() -> f64 {
        IslandButtonSize::Small.diameter()
    }
    pub fn banner_button_size() -> f64 {
        IslandButtonSize::Small.diameter()
    }
    /// The row with buttons (their height); without, the two lines of text.
    pub fn expanded_button_size() -> f64 {
        IslandButtonSize::Large.diameter()
    }

    /// A compact control of `size` in a strip of `strip_height`: a virtual notch follows the
    /// menu bar, which can be shorter than the hardware notch.
    pub fn compact_control_size(size: f64, strip_height: f64) -> f64 {
        size.min((strip_height - 2.0 * Self::COMPACT_CONTROL_MARGIN).max(12.0))
    }

    /// "0:12", "12:34", "1:02:03".
    pub fn formatted_time(interval: f64) -> String {
        let total = if interval.is_finite() { interval.floor().max(0.0) as u64 } else { 0 };
        let (hours, minutes, seconds) = (total / 3600, (total % 3600) / 60, total % 60);
        if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
    }

    pub fn compact_trailing(activity: &IslandActivity) -> CompactTrailing {
        if activity.shows_timer {
            CompactTrailing::Timer
        } else if activity.progress.is_some() {
            CompactTrailing::Progress
        } else if activity.is_indeterminate {
            CompactTrailing::Spinner
        } else {
            CompactTrailing::Title
        }
    }

    /// The compact island's button: the first action when there's room for it. Progress shows
    /// none (a tap expands the activity, with every button).
    pub fn compact_actions<'a>(activity: &'a IslandActivity, now: f64, measure: Measure) -> Vec<&'a ActivityAction> {
        let Some(first) = activity.actions.first() else { return vec![] };
        let button = Self::COMPACT_SPACING + Self::compact_button_size();
        let room = IslandLayout::compact_wing_room();
        let fits = match Self::compact_trailing(activity) {
            CompactTrailing::Timer => Self::timer_width(activity, now, measure) + button <= room,
            CompactTrailing::Title => measure(&Self::compact_title(activity, measure), Self::COMPACT_TITLE_FONT) + button <= room,
            CompactTrailing::Progress | CompactTrailing::Spinner => false,
        };
        if fits { vec![first] } else { vec![] }
    }

    /// The title the compact island shows: whole when it fits, else the first word of an
    /// ongoing activity ("Writing Posts…" → "Writing…"); the view truncates anything longer.
    pub fn compact_title(activity: &IslandActivity, measure: Measure) -> String {
        Self::compact_title_in(&activity.title, IslandLayout::compact_wing_room(), measure)
    }

    pub fn compact_title_in(title: &str, room: f64, measure: Measure) -> String {
        if measure(title, Self::COMPACT_TITLE_FONT) <= room || !title.ends_with('…') {
            return title.to_string();
        }
        match title.split(' ').find(|w| !w.is_empty()) {
            Some(first) if first.chars().count() < title.chars().count() => {
                if first.ends_with('…') { first.to_string() } else { format!("{first}…") }
            }
            _ => title.to_string(),
        }
    }

    /// Whether an indeterminate activity's turning ring fits after its title.
    pub fn compact_shows_spinner(activity: &IslandActivity, measure: Measure) -> bool {
        Self::compact_title_width(activity, measure) + Self::COMPACT_SPACING + Self::SPINNER_SIZE <= IslandLayout::compact_wing_room()
    }

    /// The width of each compact wing.
    pub fn compact_wing(activity: &IslandActivity, now: f64, measure: Measure) -> f64 {
        let leading = if activity.has_thumbnail { Self::COMPACT_THUMBNAIL_SIZE.width } else { Self::COMPACT_ICON_SIZE };
        let buttons = Self::compact_actions(activity, now, measure).len() as f64;
        let trailing = Self::compact_trailing_width(activity, now, measure) + buttons * (Self::COMPACT_SPACING + Self::compact_button_size());
        IslandLayout::compact_wing(leading, trailing)
    }

    fn compact_trailing_width(activity: &IslandActivity, now: f64, measure: Measure) -> f64 {
        match Self::compact_trailing(activity) {
            CompactTrailing::Timer => Self::timer_width(activity, now, measure),
            CompactTrailing::Progress => Self::PROGRESS_RING_SIZE,
            CompactTrailing::Spinner => {
                let title = Self::compact_title_width(activity, measure);
                if Self::compact_shows_spinner(activity, measure) { title + Self::COMPACT_SPACING + Self::SPINNER_SIZE } else { title }
            }
            CompactTrailing::Title => {
                let button = if Self::compact_actions(activity, now, measure).is_empty() {
                    0.0
                } else {
                    Self::compact_button_size() + Self::COMPACT_SPACING
                };
                Self::compact_title_width(activity, measure).min(IslandLayout::compact_wing_room() - button)
            }
        }
    }

    fn compact_title_width(activity: &IslandActivity, measure: Measure) -> f64 {
        measure(&Self::compact_title(activity, measure), Self::COMPACT_TITLE_FONT).min(IslandLayout::compact_wing_room())
    }

    /// Room for "59:59" (or hours), so the island doesn't move as the clock runs.
    fn timer_width(activity: &IslandActivity, now: f64, measure: Measure) -> f64 {
        measure(if activity.elapsed_time(now) >= 3600.0 { "0:00:00" } else { "00:00" }, Self::TIMER_FONT)
    }

    /// The banner's width for a flash message (and its button, if any).
    pub fn banner_width(activity: &IslandActivity, measure: Measure) -> f64 {
        let mut width = Self::BANNER_ICON_WIDTH
            + Self::BANNER_SPACING
            + measure(&activity.title, Self::BANNER_FONT)
            + 2.0 * IslandLayout::BANNER_PADDING;
        if !activity.actions.is_empty() {
            width += Self::BANNER_SPACING + Self::banner_button_size();
        }
        width.ceil()
    }

    /// The expanded activity's size under the notch.
    pub fn expanded_size(activity: &IslandActivity, measure: Measure) -> Size {
        let has_buttons = !activity.actions.is_empty();
        let mut height =
            Self::EXPANDED_TOP + if has_buttons { Self::expanded_button_size() } else { Self::EXPANDED_TEXT_HEIGHT } + Self::EXPANDED_BOTTOM;
        if activity.progress.is_some() || activity.is_indeterminate {
            height += Self::EXPANDED_PROGRESS_TOP + Self::EXPANDED_PROGRESS_HEIGHT;
        }
        let text = measure(&activity.title, Self::EXPANDED_TITLE_FONT)
            .max(measure(activity.detail.as_deref().unwrap_or(""), Self::EXPANDED_DETAIL_FONT));
        let mut row_width = text + 2.0 * IslandLayout::CONTENT_INSET;
        if activity.has_thumbnail {
            row_width += Self::EXPANDED_THUMBNAIL_WIDTH + Self::EXPANDED_GAP;
        }
        if has_buttons {
            let count = activity.actions.len() as f64;
            row_width += Self::EXPANDED_GAP + count * Self::expanded_button_size() + (count - 1.0) * Self::EXPANDED_BUTTON_SPACING;
        }
        Size::new(
            row_width.ceil().clamp(IslandLayout::ACTIVITY_WIDTH, IslandLayout::ACTIVITY_MAXIMUM_WIDTH),
            height.min(IslandLayout::ACTIVITY_MAXIMUM_BODY_HEIGHT),
        )
    }
}

#[cfg(test)]
#[path = "activity_tests.rs"]
mod tests;
