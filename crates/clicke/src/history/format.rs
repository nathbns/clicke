//! What the history writes, in the app's language: dates ("Today", "10:12 AM"), counts ("532
//! captures"), sizes, cards' captions and the window's subtitle.

use clicke_core::library::layout::{self, DayTitle, Filter, SubtitlePart};
use clicke_core::library::search::{Excerpt, Query, excerpt};
use clicke_core::library::time::{Day, day_of, start_of_day};
use clicke_core::library::{Item, ItemKind};
use clicke_mac::library_store::system::{self, SystemZone};

use crate::app::Clicke;
use crate::i18n::{tr, trf};
use crate::settings::is_french;

/// "^[%lld capture](inflect: true)" for `count`: "1 capture", "12 captures".
pub(crate) fn inflected(key: &str, count: usize) -> String { inflect(key, count, &[&count]) }

/// A string with Foundation's `^[…](inflect: true)` markup, formatted with `args`; the words in
/// the markup agree with `count` ("3 captures", French "2 captures" but "0 capture").
pub(crate) fn inflect(key: &str, count: usize, args: &[&dyn std::fmt::Display]) -> String {
    const END: &str = "](inflect: true)";
    let formatted = trf(key, args);
    let (Some(start), Some(end)) = (formatted.find("^["), formatted.find(END)) else { return formatted };
    if start > end {
        return formatted;
    }
    let plural = if is_french() { count >= 2 } else { count != 1 };
    let inner = &formatted[start + 2..end];
    let agreed = if plural { inner.split(' ').map(plural_word).collect::<Vec<_>>().join(" ") } else { inner.to_string() };
    format!("{}{agreed}{}", &formatted[..start], &formatted[end + END.len()..])
}

fn plural_word(word: &str) -> String {
    let is_number = word.chars().next().is_some_and(|c| c.is_ascii_digit());
    if word.is_empty() || is_number || word.ends_with('s') || word.ends_with('x') { word.to_string() } else { format!("{word}s") }
}

/// The locale dates are written in (the app's language, the user's region).
pub(crate) fn locale() -> String { system::locale_identifier(is_french()) }

/// "10:12 AM".
pub(crate) fn time(instant: f64) -> String { system::format_time(instant, &locale()) }

/// A day's header: "Today", "Yesterday", "Monday", "Sunday, October 12", "October 12, 2025".
pub(crate) fn day_title(day: Day, now: f64) -> String {
    let zone = SystemZone;
    // Noon: the date is that day wherever the clocks change.
    let noon = start_of_day(day, &zone) + 12.0 * 3600.0;
    let template = match DayTitle::of(day, now, &zone) {
        DayTitle::Today => return tr("Today"),
        DayTitle::Yesterday => return tr("Yesterday"),
        DayTitle::Weekday => "EEEE",
        DayTitle::ThisYear => "EEEEMMMMd",
        DayTitle::Full => "MMMMdy",
    };
    system::format_template(noon, template, &locale())
}

/// "1 capture", "12 captures" (`HistoryCount.captures`).
pub(crate) fn captures(count: usize) -> String { inflected("^[%lld capture](inflect: true)", count) }

/// "Screenshot", "Recording", "GIF".
pub(crate) fn kind(kind: ItemKind) -> String { tr(layout::kind_title(kind)) }

/// "1.2 GB" (`ByteCountFormatter`, `.file`).
pub(crate) fn bytes(bytes: u64) -> String { layout::format_bytes(bytes, is_french()) }

/// The line under the window's title: "532 captures · 1.2 GB", "2 favorites", "12 results",
/// "Making text searchable…" (`HistorySubtitle`).
pub(crate) fn subtitle(parts: &[SubtitlePart]) -> String {
    parts
        .iter()
        .map(|part| match *part {
            SubtitlePart::Results(n) => inflected("^[%lld result](inflect: true)", n),
            SubtitlePart::Captures(n) => captures(n),
            SubtitlePart::DiskUsage(b) => bytes(b),
            SubtitlePart::Screenshots(n) => inflected("^[%lld screenshot](inflect: true)", n),
            SubtitlePart::Recordings(n) => inflected("^[%lld recording](inflect: true)", n),
            SubtitlePart::Gifs(n) => inflected("^[%lld GIF](inflect: true)", n),
            SubtitlePart::Favorites(n) => inflected("^[%lld favorite](inflect: true)", n),
            SubtitlePart::ReadingText => tr("Making text searchable…"),
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// A filter's title (the sidebar row and the window's title): an app's name for its row.
pub(crate) fn filter_title(s: &Clicke, filter: &Filter) -> String {
    match filter {
        Filter::App(bundle_id) => s.history.thumbs.app_name(bundle_id),
        other => tr(other.title().unwrap_or("All Captures")),
    }
}

/// What a card says under its thumbnail (`content(for:)`).
pub(crate) struct Caption {
    pub title: String,
    pub subtitle: String,
    /// The words found in its text, when that's why it's shown.
    pub excerpt: Option<Excerpt>,
    pub accessibility: String,
}

pub(crate) fn caption(s: &Clicke, item: &Item, query: Option<&Query>, matches_text: bool) -> Caption {
    let app = item.source_app.as_deref().map(|id| s.history.thumbs.app_name(id));
    let time = time(item.date);
    let kind = kind(item.kind);
    let source = app.clone().unwrap_or_else(|| kind.clone());
    let mut parts = vec![source.clone()];
    if item.kind != ItemKind::Screenshot && let Some(duration) = item.duration.filter(|d| *d > 0.0) {
        parts.push(layout::format_duration(duration));
    }
    let has_size = item.pixel_size.width > 0.0 && item.pixel_size.height > 0.0;
    if has_size {
        parts.push(layout::format_dimensions(item.pixel_size.width, item.pixel_size.height));
    }
    let mut details = vec![kind, time.clone()];
    details.extend(app);
    if has_size {
        details.push(layout::format_dimensions(item.pixel_size.width, item.pixel_size.height));
    }
    if item.kind != ItemKind::Screenshot && let Some(duration) = item.duration {
        details.push(layout::format_duration(duration));
    }
    if item.is_favorite {
        details.push(tr("Favorite"));
    }
    let found = query.filter(|_| matches_text).and_then(|q| excerpt(s.history.library.text(item.id)?, q, 80));
    let (title, subtitle) = match &found {
        // Why it matched: the words found in its text, under where it came from.
        Some(found) => (format!("{time} · {source}"), found.text.clone()),
        None => (time, parts.join(" · ")),
    };
    Caption { title, subtitle, excerpt: found, accessibility: details.join(", ") }
}

/// A capture in Recent Captures: "10:12 AM" today, "Yesterday, 9:41 PM", then "Oct 12, 9:41 PM".
pub(crate) fn menu_title(item: &Item, now: f64) -> String {
    let zone = SystemZone;
    let time = time(item.date);
    match day_of(now, &zone) - day_of(item.date, &zone) {
        0 => time,
        1 => trf("Yesterday, %@", &[&time]),
        _ => system::format_template(item.date, "MMMdjmm", &locale()),
    }
}
