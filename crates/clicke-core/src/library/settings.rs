//! Settings ▸ General ▸ History (`LibrarySettings`, `LibraryRetention`), stored as one JSON
//! value under `"Pro.Library"` like the Swift app, and the browser's card size.

use serde_json::{Value, json};

use super::item::Item;
use super::time::{Zone, adding_days, adding_months};
use crate::decode::{field, object};

/// How long captures stay in the history. Favorites are never removed automatically.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Retention {
    Day,
    Week,
    #[default]
    Month,
    Forever,
}

impl Retention {
    pub const ALL: [Retention; 4] = [Retention::Day, Retention::Week, Retention::Month, Retention::Forever];

    pub fn raw(self) -> &'static str {
        match self {
            Retention::Day => "day",
            Retention::Week => "week",
            Retention::Month => "month",
            Retention::Forever => "forever",
        }
    }

    pub fn from_raw(raw: &str) -> Option<Retention> { Retention::ALL.into_iter().find(|r| r.raw() == raw) }

    /// English source text of the Settings picker's title.
    pub fn title(self) -> &'static str {
        match self {
            Retention::Day => "1 Day",
            Retention::Week => "1 Week",
            Retention::Month => "1 Month",
            Retention::Forever => "Forever",
        }
    }

    /// The oldest date a capture may have at `now`; `None` when captures are kept forever.
    pub fn cutoff(self, now: f64, zone: &dyn Zone) -> Option<f64> {
        match self {
            Retention::Day => Some(adding_days(now, -1, zone)),
            Retention::Week => Some(adding_days(now, -7, zone)),
            Retention::Month => Some(adding_months(now, -1, zone)),
            Retention::Forever => None,
        }
    }

    /// Whether `item` is removed by `self` at `now`: older than the cutoff and not a favorite.
    pub fn expires(self, item: &Item, now: f64, zone: &dyn Zone) -> bool {
        self.cutoff(now, zone).is_some_and(|cutoff| !item.is_favorite && item.date < cutoff)
    }

    /// Whether `self` keeps captures for less time than `other` (Settings asks before).
    pub fn is_shorter_than(self, other: Retention) -> bool { self.rank() < other.rank() }

    fn rank(self) -> u8 {
        match self {
            Retention::Day => 0,
            Retention::Week => 1,
            Retention::Month => 2,
            Retention::Forever => 3,
        }
    }
}

/// Settings ▸ History. Decoding is tolerant: missing or invalid fields fall back to their
/// defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Captures stay on this Mac between launches. Off: they're kept until Clické quits.
    pub keeps_history: bool,
    pub retention: Retention,
    /// Screenshots' text is recognized in the background so the History window can find it.
    pub makes_text_searchable: bool,
}

impl Default for Settings {
    fn default() -> Settings { Settings { keeps_history: true, retention: Retention::Month, makes_text_searchable: true } }
}

impl Settings {
    pub const STORAGE_KEY: &'static str = "Pro.Library";

    pub fn decode(bytes: &[u8]) -> Settings {
        let object = object(bytes);
        let defaults = Settings::default();
        Settings {
            keeps_history: field(&object, "keepsHistory", defaults.keeps_history),
            retention: object.get("retention").and_then(Value::as_str).and_then(Retention::from_raw).unwrap_or(defaults.retention),
            makes_text_searchable: field(&object, "makesTextSearchable", defaults.makes_text_searchable),
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let value = json!({
            "keepsHistory": self.keeps_history,
            "retention": self.retention.raw(),
            "makesTextSearchable": self.makes_text_searchable,
        });
        serde_json::to_vec(&value).unwrap_or_default()
    }
}

/// The browser's thumbnail size (the smallest width of a card), stored as a number.
pub mod card_width {
    /// The Studio's cards are larger than the History window's were: a new key, so everyone
    /// starts at the new default.
    pub const STORAGE_KEY: &str = "Pro.Library.StudioCardWidth";
    /// The size slider's range (thumbnails are 640 px long: sharp up to about 420 pt on Retina).
    pub const MIN: f64 = 180.0;
    pub const MAX: f64 = 420.0;
    pub const DEFAULT: f64 = 280.0;
    /// ⌘+ and ⌘− change it by this much.
    pub const STEP: f64 = 40.0;

    /// The stored value, or the default when there's none.
    pub fn stored(value: Option<f64>) -> f64 { value.filter(|v| *v > 0.0).unwrap_or(DEFAULT) }

    pub fn zoomed_in(width: f64) -> f64 { (width + STEP).min(MAX) }

    pub fn zoomed_out(width: f64) -> f64 { (width - STEP).max(MIN) }
}

#[cfg(test)]
mod tests {
    use super::super::item::{ItemId, ItemKind};
    use super::super::time::{CentralEuropeanZone, instant_of};
    use super::*;

    #[test]
    fn settings_decode_tolerantly() {
        let settings = Settings::decode(br#"{"keepsHistory": false, "retention": "fortnight", "makesTextSearchable": 3}"#);
        assert!(!settings.keeps_history);
        assert_eq!(settings.retention, Retention::Month);
        assert!(settings.makes_text_searchable);
        assert_eq!(Settings::decode(b"{}"), Settings::default());
        assert_eq!(Settings::decode(b"garbage"), Settings::default());
        let custom = Settings { keeps_history: false, retention: Retention::Week, makes_text_searchable: false };
        assert_eq!(Settings::decode(&custom.encode()), custom);
    }

    /// Retention at Monday 26 October 2026, 15:00 in Paris.
    #[test]
    fn retention_removes_old_captures_but_never_favorites() {
        let zone = CentralEuropeanZone;
        let now = instant_of(2026, 10, 26, 15, 0, &zone);
        let item = |name: &str, date: f64, favorite: bool| {
            let mut item = Item::new(ItemId::random(), ItemKind::Screenshot, date, name);
            item.is_favorite = favorite;
            item
        };
        let items = [
            item("fresh", now - 3_600.0, false),
            item("lastWeek", instant_of(2026, 10, 21, 12, 0, &zone), false),
            item("lastMonth", instant_of(2026, 10, 2, 12, 0, &zone), false),
            item("ancient", instant_of(2024, 1, 1, 12, 0, &zone), false),
            item("ancientFavorite", instant_of(2024, 1, 1, 12, 0, &zone), true),
        ];
        let expired = |retention: Retention| -> Vec<&str> {
            items.iter().filter(|i| retention.expires(i, now, &zone)).map(|i| i.file_name.as_str()).collect()
        };
        assert_eq!(expired(Retention::Day), ["lastWeek", "lastMonth", "ancient"]);
        assert_eq!(expired(Retention::Week), ["lastMonth", "ancient"]);
        assert_eq!(expired(Retention::Month), ["ancient"]);
        assert!(expired(Retention::Forever).is_empty());
    }

    #[test]
    fn shorter_retentions() {
        assert!(Retention::Day.is_shorter_than(Retention::Week));
        assert!(Retention::Month.is_shorter_than(Retention::Forever));
        assert!(!Retention::Forever.is_shorter_than(Retention::Month));
        assert!(!Retention::Week.is_shorter_than(Retention::Week));
    }

    #[test]
    fn card_widths() {
        assert_eq!(card_width::stored(None), 280.0);
        assert_eq!(card_width::stored(Some(0.0)), 280.0);
        assert_eq!(card_width::zoomed_in(400.0), 420.0);
        assert_eq!(card_width::zoomed_out(200.0), 180.0);
    }
}
