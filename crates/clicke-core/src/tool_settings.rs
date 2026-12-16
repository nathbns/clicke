//! Settings of the tools (Capture Text, Scan Codes…), stored as JSON under `ToolSettings` like
//! the Swift `ToolSettings`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::decode::{field, object};
use crate::hotkey::Hotkey;

pub const STORAGE_KEY: &str = "ToolSettings";

/// Where a tool shows in the status menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuPlacement {
    TopLevel,
    MoreTools,
    Hidden,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolSettings {
    /// Shortcuts chosen by the user, by tool id. A tool in neither this nor `disabled_hotkeys`
    /// uses its default shortcut.
    pub hotkeys: BTreeMap<String, Hotkey>,
    /// Tools whose shortcut the user removed.
    pub disabled_hotkeys: BTreeSet<String>,
    /// Tools hidden from the status menu.
    pub hidden_from_menu_bar: BTreeSet<String>,
    /// Tools at the top level of the status menu; `None` until the user moves one (each tool's
    /// default applies).
    pub pinned_tools: Option<BTreeSet<String>>,
    /// Translation target (BCP 47), `None` = system language.
    pub target_language: Option<String>,
    /// Plays the capture sound when a tool captures.
    pub plays_capture_sound: bool,
}

impl ToolSettings {
    /// The shortcut in effect for tool `id` whose default is `default`.
    pub fn hotkey(&self, id: &str, default: Option<Hotkey>) -> Option<Hotkey> {
        if self.disabled_hotkeys.contains(id) {
            return None;
        }
        self.hotkeys.get(id).copied().or(default)
    }

    pub fn is_pinned(&self, id: &str, pinned_by_default: bool) -> bool {
        self.pinned_tools.as_ref().map_or(pinned_by_default, |p| p.contains(id))
    }

    /// A tool that can't start with a capture is never at the top level.
    pub fn menu_placement(&self, id: &str, pinned_by_default: bool, starts_with_capture: bool) -> MenuPlacement {
        if self.hidden_from_menu_bar.contains(id) {
            return MenuPlacement::Hidden;
        }
        if self.is_pinned(id, pinned_by_default) && starts_with_capture { MenuPlacement::TopLevel } else { MenuPlacement::MoreTools }
    }

    /// Moves tool `id` to `placement`. The first move away from the defaults writes every tool's
    /// default place (`pinned_by_default`: the ids pinned by default), so the others stay put.
    pub fn set_menu_placement(&mut self, placement: MenuPlacement, id: &str, pinned_by_default: &[&str]) {
        if placement == MenuPlacement::Hidden {
            self.hidden_from_menu_bar.insert(id.to_string());
            return;
        }
        self.hidden_from_menu_bar.remove(id);
        let pins = placement == MenuPlacement::TopLevel;
        if self.is_pinned(id, pinned_by_default.contains(&id)) == pins {
            return;
        }
        let mut pinned = self.pinned_tools.clone().unwrap_or_else(|| pinned_by_default.iter().map(|s| s.to_string()).collect());
        if pins {
            pinned.insert(id.to_string());
        } else {
            pinned.remove(id);
        }
        self.pinned_tools = Some(pinned);
    }

    /// Puts every tool of `ids` (this build's) back where it is by default: pinned or not, and
    /// shown. Tools that aren't in this build stay hidden if they were.
    pub fn restore_menu_placements(&mut self, ids: &[&str]) {
        self.pinned_tools = None;
        for id in ids {
            self.hidden_from_menu_bar.remove(*id);
        }
    }

    pub fn decode(bytes: &[u8]) -> ToolSettings {
        let c = object(bytes);
        ToolSettings {
            hotkeys: field(&c, "hotkeys", BTreeMap::new()),
            disabled_hotkeys: field(&c, "disabledHotkeys", BTreeSet::new()),
            hidden_from_menu_bar: field(&c, "hiddenFromMenuBar", BTreeSet::new()),
            pinned_tools: field(&c, "pinnedTools", None),
            target_language: field(&c, "targetLanguage", None),
            plays_capture_sound: field(&c, "playsCaptureSound", false),
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut v = json!({
            "hotkeys": self.hotkeys,
            "disabledHotkeys": self.disabled_hotkeys,
            "hiddenFromMenuBar": self.hidden_from_menu_bar,
            "playsCaptureSound": self.plays_capture_sound,
        });
        if let Some(map) = v.as_object_mut() {
            if let Some(p) = &self.pinned_tools {
                map.insert("pinnedTools".into(), json!(p));
            }
            if let Some(l) = &self.target_language {
                map.insert("targetLanguage".into(), Value::String(l.clone()));
            }
        }
        serde_json::to_vec(&v).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotkey::flags;

    #[test]
    fn hotkeys_and_placement() {
        let mut t = ToolSettings::default();
        let d = Hotkey::new(0x11, flags::COMMAND);
        assert_eq!(t.hotkey("captureText", Some(d)), Some(d));
        t.disabled_hotkeys.insert("captureText".into());
        assert_eq!(t.hotkey("captureText", Some(d)), None);
        assert_eq!(t.menu_placement("scanCodes", true, false), MenuPlacement::MoreTools);
        t.pinned_tools = Some(BTreeSet::new());
        assert_eq!(t.menu_placement("captureText", true, true), MenuPlacement::MoreTools);
        assert_eq!(ToolSettings::decode(&t.encode()), t);
    }

    const DEFAULT_PINS: &[&str] = &["pinned", "imageOnly"];

    fn placement(t: &ToolSettings, id: &str) -> MenuPlacement { t.menu_placement(id, DEFAULT_PINS.contains(&id), id != "imageOnly") }

    fn set(items: &[&str]) -> BTreeSet<String> { items.iter().map(|s| s.to_string()).collect() }

    #[test]
    fn defaults_follow_the_descriptors() {
        let t = ToolSettings::default();
        assert_eq!(t.pinned_tools, None);
        assert_eq!(placement(&t, "pinned"), MenuPlacement::TopLevel);
        assert_eq!(placement(&t, "other"), MenuPlacement::MoreTools);
        // Pinned, but it can't start with a capture.
        assert_eq!(placement(&t, "imageOnly"), MenuPlacement::MoreTools);
    }

    #[test]
    fn moving_a_tool_keeps_the_others_in_place() {
        let mut t = ToolSettings::default();
        t.set_menu_placement(MenuPlacement::TopLevel, "other", DEFAULT_PINS);
        assert_eq!(t.pinned_tools, Some(set(&["pinned", "other", "imageOnly"])));
        t.set_menu_placement(MenuPlacement::MoreTools, "pinned", DEFAULT_PINS);
        assert_eq!(t.pinned_tools, Some(set(&["other", "imageOnly"])));
        assert_eq!(placement(&t, "pinned"), MenuPlacement::MoreTools);
        assert_eq!(placement(&t, "other"), MenuPlacement::TopLevel);
    }

    #[test]
    fn choosing_the_current_place_changes_nothing() {
        let mut t = ToolSettings::default();
        t.set_menu_placement(MenuPlacement::TopLevel, "pinned", DEFAULT_PINS);
        t.set_menu_placement(MenuPlacement::MoreTools, "other", DEFAULT_PINS);
        assert_eq!(t, ToolSettings::default());
    }

    #[test]
    fn hiding_keeps_the_place_to_come_back_to() {
        let mut t = ToolSettings::default();
        t.set_menu_placement(MenuPlacement::Hidden, "pinned", DEFAULT_PINS);
        assert_eq!(placement(&t, "pinned"), MenuPlacement::Hidden);
        assert_eq!(t.hidden_from_menu_bar, set(&["pinned"]));
        assert_eq!(t.pinned_tools, None);
        t.set_menu_placement(MenuPlacement::TopLevel, "pinned", DEFAULT_PINS);
        assert!(t.hidden_from_menu_bar.is_empty());
        assert_eq!(t.pinned_tools, None);
        t.set_menu_placement(MenuPlacement::Hidden, "pinned", DEFAULT_PINS);
        t.set_menu_placement(MenuPlacement::MoreTools, "pinned", DEFAULT_PINS);
        assert_eq!(placement(&t, "pinned"), MenuPlacement::MoreTools);
    }

    #[test]
    fn restoring_placements_keeps_other_tools_hidden() {
        let mut t = ToolSettings::default();
        t.set_menu_placement(MenuPlacement::TopLevel, "other", DEFAULT_PINS);
        t.set_menu_placement(MenuPlacement::Hidden, "pinned", DEFAULT_PINS);
        t.hidden_from_menu_bar.insert("notInThisBuild".into());
        t.restore_menu_placements(&["pinned", "other", "imageOnly"]);
        assert_eq!(t.pinned_tools, None);
        assert_eq!(t.hidden_from_menu_bar, set(&["notInThisBuild"]));
    }

    #[test]
    fn pins_survive_encoding_and_defaults_are_not_written() {
        let mut t = ToolSettings::default();
        assert!(!String::from_utf8(t.encode()).unwrap().contains("pinnedTools"));
        t.hotkeys.insert("text.capture".into(), Hotkey::new(0x13, flags::OPTION | flags::SHIFT));
        t.hidden_from_menu_bar = set(&["hidden"]);
        t.pinned_tools = Some(set(&["pinned"]));
        t.target_language = Some("fr".into());
        assert_eq!(ToolSettings::decode(&t.encode()), t);
        // An empty set (every tool under More Tools) isn't the same as the defaults.
        t.pinned_tools = Some(BTreeSet::new());
        assert_eq!(ToolSettings::decode(&t.encode()).pinned_tools, Some(BTreeSet::new()));
    }

    #[test]
    fn older_or_damaged_settings_use_the_defaults() {
        let older = ToolSettings::decode(br#"{"hiddenFromMenuBar":["a"],"playsCaptureSound":true}"#);
        assert_eq!(older.pinned_tools, None);
        assert_eq!(older.hidden_from_menu_bar, set(&["a"]));
        assert!(older.plays_capture_sound);
        let damaged = ToolSettings::decode(br#"{"pinnedTools":"text.capture","hiddenFromMenuBar":["a"]}"#);
        assert_eq!(damaged.pinned_tools, None);
        assert_eq!(damaged.hidden_from_menu_bar, set(&["a"]));
    }
}
