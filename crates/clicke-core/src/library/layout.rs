//! What the History window shows (`HistoryLayout`, `HistoryModel.tally`, `HistorySubtitle`,
//! `HistoryCardAction`, `HistorySelectionActions`, `HistoryFormat`, `LibraryApps`): filters, day
//! sections and their titles, grid metrics, keyboard navigation, counts, the actions of a card
//! and of the selection.
//!
//! Titles are the Swift app's English source strings: the app passes them through `tr()`.

use std::collections::HashMap;

use super::item::{Item, ItemId, ItemKind};
use super::time::{Day, Zone, day_of, weekday};
use crate::codes::civil_from_days;

/// Screen recordings and GIFs aren't offered in this build (`ProFeature.isRecordingOffered`):
/// their rows and actions stay out.
pub const RECORDING_OFFERED: bool = false;

// MARK: - Filter

/// What the History window shows: every capture, a kind, the favorites or an app's captures.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Filter {
    All,
    Screenshots,
    Recordings,
    Gifs,
    Favorites,
    /// Captures made while this app (bundle identifier) was in front.
    App(String),
}

impl Filter {
    const APP_ROW_PREFIX: &'static str = "library.app:";

    /// The library's rows, in order (recordings and GIFs only when recording is offered).
    pub fn library() -> Vec<Filter> {
        [Filter::All, Filter::Screenshots, Filter::Recordings, Filter::Gifs, Filter::Favorites]
            .into_iter()
            .filter(|f| RECORDING_OFFERED || !matches!(f, Filter::Recordings | Filter::Gifs))
            .collect()
    }

    pub fn includes(&self, item: &Item) -> bool {
        match self {
            Filter::All => true,
            Filter::Screenshots => item.kind == ItemKind::Screenshot,
            Filter::Recordings => item.kind == ItemKind::Recording,
            Filter::Gifs => item.kind == ItemKind::Gif,
            Filter::Favorites => item.is_favorite,
            Filter::App(bundle_id) => item.source_app.as_deref() == Some(bundle_id),
        }
    }

    /// English source text of the row's title; `None` for an app (its name).
    pub fn title(&self) -> Option<&'static str> {
        match self {
            Filter::All => Some("All Captures"),
            Filter::Screenshots => Some("Screenshots"),
            Filter::Recordings => Some("Recordings"),
            Filter::Gifs => Some("GIFs"),
            Filter::Favorites => Some("Favorites"),
            Filter::App(_) => None,
        }
    }

    /// SF Symbol name.
    pub fn symbol(&self) -> &'static str {
        match self {
            // The symbol of Capture History.
            Filter::All => "clock.arrow.circlepath",
            Filter::Screenshots => "camera.viewfinder",
            Filter::Recordings => "record.circle",
            Filter::Gifs => "photo.stack",
            Filter::Favorites => "star",
            Filter::App(_) => "app",
        }
    }

    /// The row showing this filter ("library.all", "library.app:com.apple.Safari").
    pub fn row_id(&self) -> String {
        match self {
            Filter::All => "library.all".into(),
            Filter::Screenshots => "library.screenshots".into(),
            Filter::Recordings => "library.recordings".into(),
            Filter::Gifs => "library.gifs".into(),
            Filter::Favorites => "library.favorites".into(),
            Filter::App(bundle_id) => format!("{}{bundle_id}", Filter::APP_ROW_PREFIX),
        }
    }

    /// The filter of a row; `None` for a row that isn't the library's.
    pub fn from_row_id(row_id: &str) -> Option<Filter> {
        if let Some(bundle_id) = row_id.strip_prefix(Filter::APP_ROW_PREFIX) {
            return (!bundle_id.is_empty()).then(|| Filter::App(bundle_id.to_string()));
        }
        Filter::library().into_iter().find(|f| f.row_id() == row_id)
    }
}

// MARK: - Sections

/// One day of the grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub day: Day,
    pub ids: Vec<ItemId>,
}

/// `items` (newest first) grouped by local day, newest day first.
pub fn sections<'a>(items: impl IntoIterator<Item = &'a Item>, zone: &dyn Zone) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    for item in items {
        let day = day_of(item.date, zone);
        match sections.last_mut() {
            Some(last) if last.day == day => last.ids.push(item.id),
            _ => sections.push(Section { day, ids: vec![item.id] }),
        }
    }
    sections
}

/// How a day's header reads: "Today", "Yesterday", "Monday" (this week), "Sunday, October 12"
/// (this year), then "October 12, 2025". The app writes the dates in the user's language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayTitle {
    Today,
    Yesterday,
    /// The weekday's name.
    Weekday,
    /// Weekday, month and day.
    ThisYear,
    /// Month, day and year.
    Full,
}

impl DayTitle {
    pub fn of(day: Day, now: f64, zone: &dyn Zone) -> DayTitle {
        let today = day_of(now, zone);
        match today - day {
            0 => DayTitle::Today,
            1 => DayTitle::Yesterday,
            2..=6 => DayTitle::Weekday,
            _ if civil_from_days(day).0 == civil_from_days(today).0 => DayTitle::ThisYear,
            _ => DayTitle::Full,
        }
    }
}

/// English day titles, as `HistorySections.title` writes them with `en_US` (tests, and the
/// fallback when the system can't format dates).
pub fn english_day_title(day: Day, now: f64, zone: &dyn Zone) -> String {
    const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let (year, month, number) = civil_from_days(day);
    let weekday = WEEKDAYS[weekday(day) as usize];
    let month = MONTHS[month as usize - 1];
    match DayTitle::of(day, now, zone) {
        DayTitle::Today => "Today".into(),
        DayTitle::Yesterday => "Yesterday".into(),
        DayTitle::Weekday => weekday.into(),
        DayTitle::ThisYear => format!("{weekday}, {month} {number}"),
        DayTitle::Full => format!("{month} {number}, {year}"),
    }
}

// MARK: - Grid Metrics

/// Sizes of the grid for a width: as many columns of at least the chosen card width as fit,
/// sharing the leftover space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridMetrics {
    pub columns: usize,
    pub card_width: f64,
}

impl GridMetrics {
    pub const MARGIN: f64 = 28.0;
    pub const SPACING: f64 = 20.0;
    pub const ROW_SPACING: f64 = 24.0;
    /// Height of the two lines under a thumbnail.
    pub const CAPTION_HEIGHT: f64 = 54.0;
    /// Thumbnail areas are 16:10.
    pub const THUMBNAIL_ASPECT_RATIO: f64 = 10.0 / 16.0;

    pub fn new(container_width: f64, minimum_card_width: f64) -> GridMetrics {
        use super::settings::card_width::{MAX, MIN};
        let minimum = minimum_card_width.clamp(MIN, MAX);
        let available = (container_width - 2.0 * GridMetrics::MARGIN).max(minimum);
        let columns = (((available + GridMetrics::SPACING) / (minimum + GridMetrics::SPACING)).floor() as usize).max(1);
        let card_width = ((available - GridMetrics::SPACING * (columns as f64 - 1.0)) / columns as f64).floor();
        GridMetrics { columns, card_width }
    }

    pub fn thumbnail_height(&self) -> f64 { (self.card_width * GridMetrics::THUMBNAIL_ASPECT_RATIO).round() }

    pub fn card_height(&self) -> f64 { self.thumbnail_height() + GridMetrics::CAPTION_HEIGHT }
}

// MARK: - Keyboard Navigation

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// Moves through the grid with the arrow keys: left and right follow the reading order, up and
/// down go to the row above or below (across day sections), keeping the column when they can.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Navigator {
    /// Rows of the grid, top to bottom: item ids of each row, left to right.
    pub rows: Vec<Vec<ItemId>>,
}

impl Navigator {
    pub fn new(sections: &[Section], columns: usize) -> Navigator {
        let columns = columns.max(1);
        Navigator { rows: sections.iter().flat_map(|s| s.ids.chunks(columns).map(<[ItemId]>::to_vec)).collect() }
    }

    /// The item after a move from `id`; the first item when nothing is selected.
    pub fn target(&self, id: Option<ItemId>, direction: Direction) -> Option<ItemId> {
        let position = id.and_then(|id| self.rows.iter().enumerate().find_map(|(r, row)| row.iter().position(|x| *x == id).map(|c| (r, c))));
        let (Some(id), Some((row, column))) = (id, position) else { return self.rows.first().and_then(|r| r.first().copied()) };
        let rows = &self.rows;
        Some(match direction {
            Direction::Left if column > 0 => rows[row][column - 1],
            Direction::Left => if row > 0 { *rows[row - 1].last()? } else { id },
            Direction::Right if column + 1 < rows[row].len() => rows[row][column + 1],
            Direction::Right => if row + 1 < rows.len() { rows[row + 1][0] } else { id },
            Direction::Up if row > 0 => rows[row - 1][column.min(rows[row - 1].len() - 1)],
            Direction::Down if row + 1 < rows.len() => rows[row + 1][column.min(rows[row + 1].len() - 1)],
            Direction::Up | Direction::Down => id,
        })
    }
}

// MARK: - Counts

/// An app captures came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppEntry {
    pub bundle_id: String,
    pub name: String,
    pub count: usize,
}

/// Items per library row, and the apps captures came from, most used first (then by name).
pub fn tally<'a>(items: impl IntoIterator<Item = &'a Item>, app_name: impl Fn(&str) -> String) -> (HashMap<Filter, usize>, Vec<AppEntry>) {
    let library = Filter::library();
    let mut counts: HashMap<Filter, usize> = HashMap::new();
    let mut app_counts: HashMap<&str, usize> = HashMap::new();
    for item in items {
        for filter in library.iter().filter(|f| f.includes(item)) {
            *counts.entry(filter.clone()).or_default() += 1;
        }
        if let Some(bundle_id) = item.source_app.as_deref() {
            *app_counts.entry(bundle_id).or_default() += 1;
        }
    }
    let mut apps: Vec<AppEntry> = app_counts.into_iter().map(|(id, count)| AppEntry { bundle_id: id.to_string(), name: app_name(id), count }).collect();
    apps.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| standard_compare(&a.name, &b.name)));
    (counts, apps)
}

/// Finder's order (`localizedStandardCompare`), close enough for app names: case-insensitive.
fn standard_compare(a: &str, b: &str) -> std::cmp::Ordering { a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)) }

/// "com.figma.Desktop" → "Figma", "com.apple.iWork.Keynote" → "Keynote", "notion.id" →
/// "Notion": the last meaningful part of an identifier, for an app that isn't installed.
pub fn fallback_app_name(bundle_id: &str) -> String {
    const GENERIC: [&str; 7] = ["desktop", "app", "mac", "macos", "osx", "client", "application"];
    let parts: Vec<&str> = bundle_id.split('.').filter(|p| !p.is_empty()).collect();
    // "com.company.App": the first part is the domain.
    let candidates: Vec<&str> = (if parts.len() > 2 { &parts[1..] } else { &parts[..] })
        .iter()
        .copied()
        .filter(|p| p.chars().count() > 2 && !GENERIC.contains(&p.to_lowercase().as_str()))
        .collect();
    let longest = parts.iter().copied().fold(None::<&str>, |best, p| match best {
        Some(b) if b.chars().count() >= p.chars().count() => Some(b),
        _ => Some(p),
    });
    let Some(name) = candidates.last().copied().or(longest).filter(|n| !n.is_empty()) else { return bundle_id.to_string() };
    let mut chars = name.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

// MARK: - Subtitle

/// A part of the line under the window's title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubtitlePart {
    /// "^[%lld result](inflect: true)".
    Results(usize),
    /// "^[%lld capture](inflect: true)".
    Captures(usize),
    /// Space the history takes, in bytes.
    DiskUsage(u64),
    Screenshots(usize),
    Recordings(usize),
    Gifs(usize),
    Favorites(usize),
    /// "Making text searchable…".
    ReadingText,
}

/// What the grid shows ("532 captures · 1.2 GB", "2 favorites", "12 results"), and whether
/// text is being recognized. Empty when there's nothing at all.
pub fn subtitle(filter: &Filter, is_searching: bool, shown: usize, total: usize, disk_usage: Option<u64>, is_reading_text: bool) -> Vec<SubtitlePart> {
    let mut parts = Vec::new();
    if is_searching {
        parts.push(SubtitlePart::Results(shown));
    } else if total > 0 {
        match filter {
            Filter::All => {
                parts.push(SubtitlePart::Captures(total));
                if let Some(usage) = disk_usage.filter(|u| *u > 0) {
                    parts.push(SubtitlePart::DiskUsage(usage));
                }
            }
            Filter::Screenshots => parts.push(SubtitlePart::Screenshots(shown)),
            Filter::Recordings => parts.push(SubtitlePart::Recordings(shown)),
            Filter::Gifs => parts.push(SubtitlePart::Gifs(shown)),
            Filter::Favorites => parts.push(SubtitlePart::Favorites(shown)),
            Filter::App(_) => parts.push(SubtitlePart::Captures(shown)),
        }
    }
    if is_reading_text {
        parts.push(SubtitlePart::ReadingText);
    }
    parts
}

/// A size on disk as `ByteCountFormatter` writes it for files: decimal units, no decimals for
/// KB, one for MB, two for GB and up, trailing zeros dropped ("9 MB", "1.2 GB").
pub fn format_bytes(bytes: u64, french: bool) -> String {
    let (zero, byte, bytes_unit, units) =
        if french { ("Zéro Ko", "octet", "octets", ["Ko", "Mo", "Go", "To"]) } else { ("Zero KB", "byte", "bytes", ["KB", "MB", "GB", "TB"]) };
    if bytes == 0 {
        return zero.into();
    }
    if bytes < 1_000 {
        return format!("{bytes} {}", if bytes == 1 { byte } else { bytes_unit });
    }
    let mut value = bytes as f64 / 1_000.0;
    let mut unit = 0;
    while value >= 999.5 && unit < units.len() - 1 {
        value /= 1_000.0;
        unit += 1;
    }
    let decimals = match unit {
        0 => 0,
        1 => 1,
        _ => 2,
    };
    let mut text = format!("{value:.decimals$}");
    if text.contains('.') {
        text = text.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if french {
        text = text.replace('.', ",");
    }
    format!("{text} {}", units[unit])
}

// MARK: - Formats

/// "0:12", "1:05:09".
pub fn format_duration(seconds: f64) -> String {
    let total = seconds.round().max(0.0) as u64;
    let (hours, minutes, secs) = (total / 3600, total % 3600 / 60, total % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{secs:02}") } else { format!("{minutes}:{secs:02}") }
}

/// "2880 × 1800".
pub fn format_dimensions(width: f64, height: f64) -> String { format!("{} × {}", width.round() as i64, height.round() as i64) }

/// English source text of a kind ("Screenshot", "Recording", "GIF").
pub fn kind_title(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Screenshot => "Screenshot",
        ItemKind::Recording => "Recording",
        ItemKind::Gif => "GIF",
    }
}

// MARK: - Actions

/// Tools offered on a screenshot when this build has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Annotate,
    Pin,
    Post,
}

impl Tool {
    pub const ALL: [Tool; 3] = [Tool::Annotate, Tool::Pin, Tool::Post];

    /// The tool's id in the tools registry.
    pub fn id(self) -> &'static str {
        match self {
            Tool::Annotate => "annotate.image",
            Tool::Pin => "pin.image",
            Tool::Post => "posts.captureAndPost",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Tool::Annotate => "Annotate",
            Tool::Pin => "Pin",
            Tool::Post => "Post",
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Tool::Annotate => "pencil.tip.crop.circle",
            Tool::Pin => "pin",
            Tool::Post => "paperplane",
        }
    }
}

/// What a card's buttons, the selection bar and the menus ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CardAction {
    Copy,
    /// Opens the capture: a screenshot in the editor.
    Open,
    Tool(Tool),
    Save,
    ToggleFavorite,
    Trash,
}

impl CardAction {
    /// The actions of a card, in the order of every capture surface: Copy · Save… · Edit ·
    /// Annotate · Pin · Post, then Delete.
    pub fn for_kind(kind: ItemKind, tools: &[Tool]) -> Vec<CardAction> {
        let mut actions = vec![CardAction::Copy, CardAction::Save, CardAction::Open];
        if kind == ItemKind::Screenshot {
            actions.extend(tools.iter().map(|t| CardAction::Tool(*t)));
        }
        actions.push(CardAction::Trash);
        actions
    }

    /// English source text (button tooltip, menu item).
    pub fn title(self) -> &'static str {
        match self {
            CardAction::Copy => "Copy",
            CardAction::Open => "Edit",
            CardAction::Tool(tool) => tool.title(),
            CardAction::Save => "Save…",
            CardAction::ToggleFavorite => "Favorite",
            // It really goes to the Trash (Undo puts it back).
            CardAction::Trash => "Move to Trash",
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            CardAction::Copy => "doc.on.doc",
            // The editor beautifies (background, frame, crop); Annotate draws.
            CardAction::Open => "slider.horizontal.3",
            CardAction::Tool(tool) => tool.symbol(),
            CardAction::Save => "square.and.arrow.down",
            CardAction::ToggleFavorite => "star",
            CardAction::Trash => "trash",
        }
    }

    /// The symbol on a capture of `kind`: a recording's Edit trims it (scissors).
    pub fn symbol_for(self, kind: ItemKind) -> &'static str {
        if self == CardAction::Open && kind != ItemKind::Screenshot { "scissors" } else { self.symbol() }
    }
}

/// A button of the selection bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionEntry {
    pub action: CardAction,
    /// English source text.
    pub title: &'static str,
    pub symbol: &'static str,
    pub is_locked: bool,
}

impl SelectionEntry {
    /// The one prominent button.
    pub fn is_primary(&self) -> bool { self.action == CardAction::Open }

    /// Keeps its name when the bar is short of room (the others show their symbol only).
    pub fn is_main(&self) -> bool { matches!(self.action, CardAction::Copy | CardAction::Save | CardAction::Open | CardAction::Tool(Tool::Annotate)) }
}

/// What the selection can do: Copy · Save… · Edit · Annotate · Pin · Post, then Favorite and
/// Move to Trash. Edit opens the screenshots (as layers), or the one recording; the tools take
/// one screenshot.
pub fn selection_actions(items: &[&Item], tools: &[Tool], locked: &[Tool]) -> Vec<SelectionEntry> {
    let entry = |action: CardAction| SelectionEntry { action, title: action.title(), symbol: action.symbol(), is_locked: false };
    let mut entries = vec![entry(CardAction::Copy), entry(CardAction::Save)];
    let has_screenshot = items.iter().any(|i| i.kind == ItemKind::Screenshot);
    if let Some(first) = items.first()
        && (has_screenshot || items.len() == 1)
    {
        let kind = if has_screenshot { ItemKind::Screenshot } else { first.kind };
        entries.push(SelectionEntry { symbol: CardAction::Open.symbol_for(kind), ..entry(CardAction::Open) });
    }
    if items.len() == 1 && items[0].kind == ItemKind::Screenshot {
        entries.extend(tools.iter().map(|t| SelectionEntry { is_locked: locked.contains(t), ..entry(CardAction::Tool(*t)) }));
    }
    let all_favorites = !items.is_empty() && items.iter().all(|i| i.is_favorite);
    entries.push(SelectionEntry {
        action: CardAction::ToggleFavorite,
        title: if all_favorites { "Unfavorite" } else { "Favorite" },
        symbol: if all_favorites { "star.slash" } else { "star" },
        is_locked: false,
    });
    entries.push(entry(CardAction::Trash));
    entries
}

/// What opening `items` opens: one document at a time, so the screenshots (as layers of one
/// image) when there are any, else the first recording or GIF.
pub fn opening_plan<'a>(items: &[&'a Item]) -> (Vec<&'a Item>, Option<&'a Item>) {
    let screenshots: Vec<&Item> = items.iter().copied().filter(|i| i.kind == ItemKind::Screenshot).collect();
    if screenshots.is_empty() { (Vec::new(), items.first().copied()) } else { (screenshots, None) }
}

#[cfg(test)]
mod tests {
    use super::super::item::Size;
    use super::super::time::{CentralEuropeanZone, instant_of};
    use super::*;

    const ZONE: CentralEuropeanZone = CentralEuropeanZone;

    fn now() -> f64 { instant_of(2026, 10, 26, 15, 0, &ZONE) }

    fn date(day: u32, month: u32, year: i32, hour: u32) -> f64 { instant_of(year, month, day, hour, 0, &ZONE) }

    fn item(kind: ItemKind, date: f64, favorite: bool, app: Option<&str>) -> Item {
        let mut item = Item::new(ItemId::random(), kind, date, "Capture.png");
        item.is_favorite = favorite;
        item.source_app = app.map(str::to_string);
        item.pixel_size = Size::new(100.0, 80.0);
        item
    }

    fn shot(date: f64) -> Item { item(ItemKind::Screenshot, date, false, None) }

    #[test]
    fn items_are_grouped_by_day_newest_first() {
        let items = [shot(date(26, 10, 2026, 14)), shot(date(26, 10, 2026, 9)), shot(date(25, 10, 2026, 23)), shot(date(12, 10, 2026, 10))];
        let sections = sections(&items, &ZONE);
        let days: Vec<Day> = sections.iter().map(|s| s.day).collect();
        assert_eq!(days, [day_of(date(26, 10, 2026, 0), &ZONE), day_of(date(25, 10, 2026, 0), &ZONE), day_of(date(12, 10, 2026, 0), &ZONE)]);
        assert_eq!(sections.iter().map(|s| s.ids.len()).collect::<Vec<_>>(), [2, 1, 1]);
        assert_eq!(sections[0].ids, [items[0].id, items[1].id]);
    }

    #[test]
    fn day_titles() {
        let title = |date: f64| english_day_title(day_of(date, &ZONE), now(), &ZONE);
        assert_eq!(title(date(26, 10, 2026, 10)), "Today");
        assert_eq!(title(date(25, 10, 2026, 10)), "Yesterday");
        assert_eq!(title(date(22, 10, 2026, 10)), "Thursday");
        assert_eq!(title(date(12, 10, 2026, 10)), "Monday, October 12");
        assert_eq!(title(date(3, 3, 2025, 10)), "March 3, 2025");
        assert_eq!(DayTitle::of(day_of(date(3, 3, 2025, 10), &ZONE), now(), &ZONE), DayTitle::Full);
    }

    #[test]
    fn grid_fits_as_many_columns_as_possible() {
        let wide = GridMetrics::new(1000.0, 220.0);
        // 1000 − 56 margins = 944; (944 + 20) / (220 + 20) = 4.02 → 4 columns.
        assert_eq!(wide.columns, 4);
        assert_eq!(wide.card_width, ((944.0 - 3.0 * 20.0) / 4.0_f64).floor());
        assert_eq!(wide.card_height(), wide.thumbnail_height() + GridMetrics::CAPTION_HEIGHT);
        assert_eq!(GridMetrics::new(100.0, 220.0).columns, 1);
        // Sizes outside the slider's range are clamped.
        assert_eq!(GridMetrics::new(1000.0, 10.0), GridMetrics::new(1000.0, 180.0));
        assert_eq!(GridMetrics::new(3000.0, 900.0), GridMetrics::new(3000.0, 420.0));
    }

    #[test]
    fn default_cards_are_three_a_row_at_1000_points() {
        let metrics = GridMetrics::new(1000.0, super::super::settings::card_width::DEFAULT);
        assert_eq!(metrics.columns, 3);
        assert!(metrics.card_width >= 280.0);
    }

    #[test]
    fn arrow_keys_move_across_rows_and_sections() {
        let [a, b, c, d, e] = [0; 5].map(|_| ItemId::random());
        // Today: a b c (columns of 2 → [a b] [c]); yesterday: d e.
        let sections = [Section { day: 2, ids: vec![a, b, c] }, Section { day: 1, ids: vec![d, e] }];
        let navigator = Navigator::new(&sections, 2);
        assert_eq!(navigator.rows, vec![vec![a, b], vec![c], vec![d, e]]);
        assert_eq!(navigator.target(None, Direction::Down), Some(a));
        assert_eq!(navigator.target(Some(a), Direction::Right), Some(b));
        assert_eq!(navigator.target(Some(b), Direction::Right), Some(c));
        assert_eq!(navigator.target(Some(c), Direction::Left), Some(b));
        assert_eq!(navigator.target(Some(b), Direction::Down), Some(c));
        assert_eq!(navigator.target(Some(c), Direction::Down), Some(d));
        assert_eq!(navigator.target(Some(e), Direction::Up), Some(c));
        assert_eq!(navigator.target(Some(a), Direction::Up), Some(a));
        assert_eq!(navigator.target(Some(e), Direction::Down), Some(e));
        assert_eq!(navigator.target(Some(a), Direction::Left), Some(a));
    }

    #[test]
    fn filters() {
        let shot = item(ItemKind::Screenshot, now(), false, Some("com.apple.Safari"));
        let video = item(ItemKind::Recording, now(), true, None);
        assert!(Filter::Screenshots.includes(&shot));
        assert!(!Filter::Screenshots.includes(&video));
        assert!(Filter::Recordings.includes(&video));
        assert!(Filter::Favorites.includes(&video));
        assert!(!Filter::Favorites.includes(&shot));
        assert!(Filter::App("com.apple.Safari".into()).includes(&shot));
        assert!(!Filter::App("com.apple.Safari".into()).includes(&video));
    }

    #[test]
    fn every_filter_has_a_row_and_back() {
        let mut filters = Filter::library();
        filters.push(Filter::App("com.apple.Safari".into()));
        for filter in &filters {
            assert_eq!(Filter::from_row_id(&filter.row_id()).as_ref(), Some(filter));
        }
        assert_eq!(Filter::All.row_id(), "library.all");
        assert_eq!(Filter::from_row_id("document"), None);
        assert_eq!(Filter::from_row_id("library.app:"), None);
        assert_eq!(Filter::from_row_id(""), None);
        assert_eq!(Filter::library(), [Filter::All, Filter::Screenshots, Filter::Favorites]);
    }

    #[test]
    fn apps_are_sorted_by_use_then_name() {
        let items = [
            item(ItemKind::Screenshot, now(), false, Some("com.apple.Notes")),
            item(ItemKind::Screenshot, now(), false, Some("com.apple.Safari")),
            item(ItemKind::Screenshot, now(), true, Some("com.apple.Safari")),
            item(ItemKind::Recording, now(), false, Some("com.apple.Calendar")),
            item(ItemKind::Screenshot, now(), false, None),
        ];
        let (counts, apps) = tally(&items, fallback_app_name);
        assert_eq!(apps.iter().map(|a| a.bundle_id.as_str()).collect::<Vec<_>>(), ["com.apple.Safari", "com.apple.Calendar", "com.apple.Notes"]);
        assert_eq!(counts.get(&Filter::All), Some(&5));
        assert_eq!(counts.get(&Filter::Screenshots), Some(&4));
        assert_eq!(counts.get(&Filter::Recordings), None);
        assert_eq!(counts.get(&Filter::Favorites), Some(&1));
        assert_eq!(counts.get(&Filter::Gifs), None);
    }

    #[test]
    fn app_names_without_the_app() {
        assert_eq!(fallback_app_name("com.apple.Numbers"), "Numbers");
        assert_eq!(fallback_app_name("com.figma.Desktop"), "Figma");
        assert_eq!(fallback_app_name("com.apple.iWork.Keynote"), "Keynote");
        assert_eq!(fallback_app_name("notion.id"), "Notion");
        assert_eq!(fallback_app_name("single"), "Single");
    }

    #[test]
    fn subtitle_follows_the_row() {
        let parts = |filter: Filter, shown: usize, total: usize, searching: bool, reading: bool| {
            subtitle(&filter, searching, shown, total, Some(9_000_000), reading)
        };
        assert_eq!(parts(Filter::Favorites, 2, 16, false, false), [SubtitlePart::Favorites(2)]);
        assert_eq!(parts(Filter::Screenshots, 14, 16, false, false), [SubtitlePart::Screenshots(14)]);
        assert_eq!(parts(Filter::App("com.apple.Safari".into()), 5, 16, false, false), [SubtitlePart::Captures(5)]);
        assert_eq!(parts(Filter::All, 16, 16, false, false), [SubtitlePart::Captures(16), SubtitlePart::DiskUsage(9_000_000)]);
        assert_eq!(parts(Filter::All, 5, 16, true, false), [SubtitlePart::Results(5)]);
        // Nothing at all: no "0 captures".
        assert!(parts(Filter::All, 0, 0, false, false).is_empty());
        assert_eq!(parts(Filter::Favorites, 2, 16, false, true), [SubtitlePart::Favorites(2), SubtitlePart::ReadingText]);
    }

    #[test]
    fn byte_counts() {
        assert_eq!(format_bytes(0, false), "Zero KB");
        assert_eq!(format_bytes(532, false), "532 bytes");
        assert_eq!(format_bytes(9_000_000, false), "9 MB");
        assert_eq!(format_bytes(1_234_567, false), "1.2 MB");
        assert_eq!(format_bytes(1_234_567_890, false), "1.23 GB");
        assert_eq!(format_bytes(45_300, false), "45 KB");
        assert_eq!(format_bytes(1_234_567, true), "1,2 Mo");
    }

    #[test]
    fn card_actions_follow_the_shared_order() {
        use CardAction::*;
        assert_eq!(CardAction::for_kind(ItemKind::Screenshot, &super::Tool::ALL), [Copy, Save, Open, Tool(super::Tool::Annotate), Tool(super::Tool::Pin), Tool(super::Tool::Post), Trash]);
        assert_eq!(CardAction::for_kind(ItemKind::Recording, &[super::Tool::Annotate]), [Copy, Save, Open, Trash]);
        assert_eq!(Open.symbol(), "slider.horizontal.3");
        assert_eq!(Open.symbol_for(ItemKind::Recording), "scissors");
        assert_eq!(Open.symbol_for(ItemKind::Gif), "scissors");
        assert_eq!(Open.symbol_for(ItemKind::Screenshot), "slider.horizontal.3");
        assert_eq!(Copy.symbol_for(ItemKind::Recording), "doc.on.doc");
        assert_eq!(Tool(super::Tool::Annotate).symbol(), "pencil.tip.crop.circle");
        assert_eq!(Tool(super::Tool::Pin).title(), "Pin");
        assert_eq!(Save.title(), "Save…");
    }

    #[test]
    fn one_screenshot_gets_every_action() {
        let shot = shot(now());
        let entries = selection_actions(&[&shot], &Tool::ALL, &[Tool::Post]);
        let titles: Vec<&str> = entries.iter().map(|e| e.title).collect();
        assert_eq!(titles, ["Copy", "Save…", "Edit", "Annotate", "Pin", "Post", "Favorite", "Move to Trash"]);
        assert_eq!(entries.iter().filter(|e| e.is_locked).map(|e| e.action).collect::<Vec<_>>(), [CardAction::Tool(Tool::Post)]);
        assert_eq!(entries.iter().filter(|e| e.is_primary()).map(|e| e.action).collect::<Vec<_>>(), [CardAction::Open]);
        let main: Vec<CardAction> = entries.iter().filter(|e| e.is_main()).map(|e| e.action).collect();
        assert_eq!(main, [CardAction::Copy, CardAction::Save, CardAction::Open, CardAction::Tool(Tool::Annotate)]);
    }

    #[test]
    fn one_recording_is_edited_with_scissors() {
        let video = item(ItemKind::Recording, now(), true, None);
        let entries = selection_actions(&[&video], &Tool::ALL, &[]);
        let actions: Vec<CardAction> = entries.iter().map(|e| e.action).collect();
        assert_eq!(actions, [CardAction::Copy, CardAction::Save, CardAction::Open, CardAction::ToggleFavorite, CardAction::Trash]);
        assert_eq!(entries[2].symbol, "scissors");
        assert_eq!(entries[3].title, "Unfavorite");
    }

    #[test]
    fn several_captures_get_no_tools() {
        let (a, b) = (shot(now()), item(ItemKind::Gif, now(), false, None));
        let actions: Vec<CardAction> = selection_actions(&[&a, &b], &Tool::ALL, &[]).iter().map(|e| e.action).collect();
        assert_eq!(actions, [CardAction::Copy, CardAction::Save, CardAction::Open, CardAction::ToggleFavorite, CardAction::Trash]);
        let (r1, r2) = (item(ItemKind::Recording, now(), false, None), item(ItemKind::Gif, now(), false, None));
        assert!(!selection_actions(&[&r1, &r2], &[], &[]).iter().any(|e| e.action == CardAction::Open));
    }

    #[test]
    fn opening_prefers_the_screenshots() {
        let (shot1, gif, shot2) = (shot(now()), item(ItemKind::Gif, now(), false, None), shot(now()));
        let (screenshots, recording) = opening_plan(&[&shot1, &gif, &shot2]);
        assert_eq!(screenshots.iter().map(|i| i.id).collect::<Vec<_>>(), [shot1.id, shot2.id]);
        assert!(recording.is_none());
        let (screenshots, recording) = opening_plan(&[&gif]);
        assert!(screenshots.is_empty());
        assert_eq!(recording.map(|i| i.id), Some(gif.id));
        let (screenshots, recording) = opening_plan(&[]);
        assert!(screenshots.is_empty() && recording.is_none());
    }

    #[test]
    fn formats() {
        assert_eq!(format_duration(0.0), "0:00");
        assert_eq!(format_duration(12.4), "0:12");
        assert_eq!(format_duration(3_909.0), "1:05:09");
        assert_eq!(format_dimensions(2880.0, 1800.0), "2880 × 1800");
    }
}
