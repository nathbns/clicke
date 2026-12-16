//! Options of the selection, scrolling capture and pins (Settings ▸ Capture), stored as JSON
//! under `Pro.Capture` like the Swift `ProCaptureSettings`.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::decode::{field, object};

pub const STORAGE_KEY: &str = "Pro.Capture";

/// How far each auto-scroll step goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AutoScrollSpeed {
    Slow,
    Medium,
    Fast,
}

impl AutoScrollSpeed {
    /// Share of the area scrolled at each step (consecutive frames must overlap).
    pub fn step_fraction(self) -> f64 {
        match self {
            AutoScrollSpeed::Slow => 0.3,
            AutoScrollSpeed::Medium => 0.45,
            AutoScrollSpeed::Fast => 0.6,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CaptureSettings {
    /// Area captures use Clické's selection (sizes, windows, Previous Area).
    pub uses_clicke_selection: bool,
    /// The screen stays as it was while selecting.
    pub freezes_screen: bool,
    pub auto_scroll_speed: AutoScrollSpeed,
    /// A manual scrolling capture ends a few seconds after the content stops moving.
    pub scrolling_finishes_when_idle: bool,
    pub pin_shows_shadow: bool,
    /// Pins follow the user to every Space.
    pub pins_show_on_all_spaces: bool,
    /// How many times the selection showed its tip (it stops after a few).
    pub selection_hints_shown: i64,
}

impl Default for CaptureSettings {
    fn default() -> Self {
        CaptureSettings {
            uses_clicke_selection: true,
            freezes_screen: true,
            auto_scroll_speed: AutoScrollSpeed::Medium,
            scrolling_finishes_when_idle: true,
            pin_shows_shadow: true,
            pins_show_on_all_spaces: true,
            selection_hints_shown: 0,
        }
    }
}

impl CaptureSettings {
    pub fn decode(bytes: &[u8]) -> CaptureSettings {
        let c = object(bytes);
        let d = CaptureSettings::default();
        CaptureSettings {
            uses_clicke_selection: field(&c, "usesClickeSelection", d.uses_clicke_selection),
            freezes_screen: field(&c, "freezesScreen", d.freezes_screen),
            auto_scroll_speed: field(&c, "autoScrollSpeed", d.auto_scroll_speed),
            scrolling_finishes_when_idle: field(&c, "scrollingFinishesWhenIdle", d.scrolling_finishes_when_idle),
            pin_shows_shadow: field(&c, "pinShowsShadow", d.pin_shows_shadow),
            pins_show_on_all_spaces: field(&c, "pinsShowOnAllSpaces", d.pins_show_on_all_spaces),
            selection_hints_shown: field(&c, "selectionHintsShown", d.selection_hints_shown),
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "usesClickeSelection": self.uses_clicke_selection,
            "freezesScreen": self.freezes_screen,
            "autoScrollSpeed": self.auto_scroll_speed,
            "scrollingFinishesWhenIdle": self.scrolling_finishes_when_idle,
            "pinShowsShadow": self.pin_shows_shadow,
            "pinsShowOnAllSpaces": self.pins_show_on_all_spaces,
            "selectionHintsShown": self.selection_hints_shown,
        }))
        .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tolerant_round_trip() {
        let s = CaptureSettings::decode(br#"{"freezesScreen":false,"autoScrollSpeed":"warp"}"#);
        assert!(!s.freezes_screen);
        assert_eq!(s.auto_scroll_speed, AutoScrollSpeed::Medium);
        assert_eq!(CaptureSettings::decode(&s.encode()), s);
    }
}
