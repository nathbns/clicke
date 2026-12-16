//! Settings ▸ Notch. Port of `IslandSettings.swift`: stored as JSON data under `"Pro.Island"`,
//! with the Swift keys. Decoding is tolerant: missing or invalid fields fall back to their
//! defaults, so a new option never resets the others. New captures and messages always show in
//! the notch.

use serde::Serialize;
use serde_json::Value;

use crate::island::state_machine::{IslandConfiguration, OpenTrigger};

/// How the island opens when the pointer reaches it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum IslandOpenTrigger {
    /// After a short hover (≈0.3 s).
    #[default]
    Hover,
    /// On a click (hovering only grows it slightly).
    Click,
}

/// The screens that get an island.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum IslandDisplays {
    /// The Mac's own screen (the main display when it's closed or absent).
    #[default]
    BuiltIn,
    /// The display with the menu bar.
    Main,
    All,
}

impl IslandOpenTrigger {
    pub const ALL: [IslandOpenTrigger; 2] = [IslandOpenTrigger::Hover, IslandOpenTrigger::Click];

    /// The raw value Swift stores.
    pub fn raw(self) -> &'static str {
        match self {
            IslandOpenTrigger::Hover => "hover",
            IslandOpenTrigger::Click => "click",
        }
    }

    pub fn from_raw(raw: &str) -> Option<IslandOpenTrigger> {
        IslandOpenTrigger::ALL.into_iter().find(|t| t.raw() == raw)
    }
}

impl IslandDisplays {
    pub const ALL: [IslandDisplays; 3] = [IslandDisplays::BuiltIn, IslandDisplays::Main, IslandDisplays::All];

    /// The raw value Swift stores.
    pub fn raw(self) -> &'static str {
        match self {
            IslandDisplays::BuiltIn => "builtIn",
            IslandDisplays::Main => "main",
            IslandDisplays::All => "all",
        }
    }

    pub fn from_raw(raw: &str) -> Option<IslandDisplays> {
        IslandDisplays::ALL.into_iter().find(|d| d.raw() == raw)
    }
}

/// Settings ▸ Notch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandSettings {
    /// "Show Clické in the notch".
    pub is_enabled: bool,
    pub open_trigger: IslandOpenTrigger,
    pub displays: IslandDisplays,
    /// How many recent captures the shelf shows (kept in [`IslandSettings::SHELF_ITEM_COUNT_RANGE`]).
    shelf_item_count: i64,
    pub haptic_feedback: bool,
    /// Whether hovering opens the island over full-screen apps (activities always show).
    pub shows_in_full_screen: bool,
}

impl Default for IslandSettings {
    fn default() -> Self {
        IslandSettings {
            is_enabled: true,
            open_trigger: IslandOpenTrigger::Hover,
            displays: IslandDisplays::BuiltIn,
            shelf_item_count: 8,
            haptic_feedback: true,
            shows_in_full_screen: false,
        }
    }
}

impl IslandSettings {
    /// The preferences key (JSON data).
    pub const STORAGE_KEY: &'static str = "Pro.Island";
    /// The choices offered for the shelf.
    pub const SHELF_ITEM_COUNT_CHOICES: [i64; 5] = [4, 6, 8, 12, 16];
    pub const SHELF_ITEM_COUNT_RANGE: std::ops::RangeInclusive<i64> = 1..=30;

    pub fn shelf_item_count(&self) -> i64 {
        self.shelf_item_count
    }

    /// Sets the shelf's size, kept in range.
    pub fn set_shelf_item_count(&mut self, count: i64) {
        self.shelf_item_count = Self::clamped_shelf_count(count);
    }

    fn clamped_shelf_count(count: i64) -> i64 {
        count.clamp(*Self::SHELF_ITEM_COUNT_RANGE.start(), *Self::SHELF_ITEM_COUNT_RANGE.end())
    }

    /// Reads stored data: the defaults when it's missing or not a JSON object, the default of
    /// each field that's missing or invalid.
    pub fn decode(data: Option<&[u8]>) -> IslandSettings {
        let mut settings = IslandSettings::default();
        let Some(Value::Object(object)) = data.and_then(|d| serde_json::from_slice::<Value>(d).ok()) else { return settings };
        if let Some(flag) = object.get("isEnabled").and_then(Value::as_bool) {
            settings.is_enabled = flag;
        }
        if let Some(trigger) = object.get("openTrigger").and_then(Value::as_str).and_then(IslandOpenTrigger::from_raw) {
            settings.open_trigger = trigger;
        }
        if let Some(displays) = object.get("displays").and_then(Value::as_str).and_then(IslandDisplays::from_raw) {
            settings.displays = displays;
        }
        if let Some(count) = object.get("shelfItemCount").and_then(Value::as_i64) {
            settings.shelf_item_count = Self::clamped_shelf_count(count);
        }
        if let Some(flag) = object.get("hapticFeedback").and_then(Value::as_bool) {
            settings.haptic_feedback = flag;
        }
        if let Some(flag) = object.get("showsInFullScreen").and_then(Value::as_bool) {
            settings.shows_in_full_screen = flag;
        }
        settings
    }

    /// The JSON data to store.
    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// The state machine's configuration for these settings. With VoiceOver on, an island
    /// opened from it stays while it's explored.
    pub fn configuration(&self, voice_over_running: bool) -> IslandConfiguration {
        let mut configuration = IslandConfiguration {
            open_trigger: match self.open_trigger {
                IslandOpenTrigger::Hover => OpenTrigger::Hover,
                IslandOpenTrigger::Click => OpenTrigger::Click,
            },
            ..IslandConfiguration::default()
        };
        if voice_over_running {
            configuration.unattended_close_delay = 60.0;
        }
        configuration
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(json: &str) -> IslandSettings {
        IslandSettings::decode(Some(json.as_bytes()))
    }

    #[test]
    fn defaults() {
        let settings = IslandSettings::default();
        assert!(settings.is_enabled);
        assert_eq!(settings.open_trigger, IslandOpenTrigger::Hover);
        assert_eq!(settings.displays, IslandDisplays::BuiltIn);
        assert_eq!(settings.shelf_item_count(), 8);
        assert!(settings.haptic_feedback);
        assert!(!settings.shows_in_full_screen);
    }

    #[test]
    fn an_empty_object_gives_the_defaults() {
        assert_eq!(decode("{}"), IslandSettings::default());
        assert_eq!(IslandSettings::decode(None), IslandSettings::default());
        assert_eq!(decode("not json"), IslandSettings::default());
    }

    #[test]
    fn invalid_fields_fall_back_without_losing_the_others() {
        let settings = decode(
            r#"{"isEnabled": false, "openTrigger": "sideways", "displays": 3, "capturePresentation": "corner",
                "showsMessages": "yes", "shelfItemCount": "lots", "hapticFeedback": false, "showsInFullScreen": true,
                "futureOption": 42}"#,
        );
        assert!(!settings.is_enabled);
        assert_eq!(settings.open_trigger, IslandOpenTrigger::Hover);
        assert_eq!(settings.displays, IslandDisplays::BuiltIn);
        assert_eq!(settings.shelf_item_count(), 8);
        assert!(!settings.haptic_feedback);
        assert!(settings.shows_in_full_screen);
    }

    #[test]
    fn the_shelf_count_stays_in_range() {
        assert_eq!(decode(r#"{"shelfItemCount": 500}"#).shelf_item_count(), 30);
        assert_eq!(decode(r#"{"shelfItemCount": 0}"#).shelf_item_count(), 1);
        let mut settings = IslandSettings::default();
        settings.set_shelf_item_count(-3);
        assert_eq!(settings.shelf_item_count(), 1);
        settings.set_shelf_item_count(12);
        assert_eq!(settings.shelf_item_count(), 12);
    }

    #[test]
    fn round_trips_with_the_swift_keys() {
        let mut settings = IslandSettings {
            open_trigger: IslandOpenTrigger::Click,
            displays: IslandDisplays::All,
            ..IslandSettings::default()
        };
        settings.set_shelf_item_count(16);
        settings.haptic_feedback = false;
        let data = settings.encode();
        assert_eq!(IslandSettings::decode(Some(&data)), settings);
        let json: Value = serde_json::from_slice(&data).unwrap();
        assert_eq!(json["openTrigger"], "click");
        assert_eq!(json["displays"], "all");
        assert_eq!(json["shelfItemCount"], 16);
        assert_eq!(json["isEnabled"], true);
        assert_eq!(json["hapticFeedback"], false);
        assert_eq!(json["showsInFullScreen"], false);
        let main = decode(r#"{"displays": "main", "openTrigger": "hover"}"#);
        assert_eq!(main.displays, IslandDisplays::Main);
    }

    #[test]
    fn stored_under_the_module_key() {
        assert_eq!(IslandSettings::STORAGE_KEY, "Pro.Island");
    }

    #[test]
    fn machine_configuration_follows_the_open_trigger() {
        let mut settings = IslandSettings::default();
        assert_eq!(settings.configuration(false).open_trigger, OpenTrigger::Hover);
        settings.open_trigger = IslandOpenTrigger::Click;
        assert_eq!(settings.configuration(false).open_trigger, OpenTrigger::Click);
        assert!(settings.configuration(true).unattended_close_delay > settings.configuration(false).unattended_close_delay);
    }
}
