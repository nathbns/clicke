//! The app settings, stored as JSON under the `Settings` key of the app's preferences, exactly
//! like the Swift `AppSettings` (same keys, tolerant decoding, explicit `null` = disabled shortcut).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::decode::{field, nullable, object};
use crate::hotkey::{Hotkey, flags};

/// The preferences key holding the encoded settings.
pub const SETTINGS_KEY: &str = "Settings";

/// The sounds offered for captures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CaptureSound {
    #[serde(rename = "Screen Capture")]
    ScreenCapture,
    Hero,
    Submarine,
    Blow,
    Frog,
    Funk,
    Sosumi,
    Basso,
    Pop,
}

impl CaptureSound {
    pub const ALL: [CaptureSound; 9] = [
        CaptureSound::ScreenCapture, CaptureSound::Hero, CaptureSound::Submarine, CaptureSound::Blow,
        CaptureSound::Frog, CaptureSound::Funk, CaptureSound::Sosumi, CaptureSound::Basso, CaptureSound::Pop,
    ];

    /// The system name ("Screen Capture", "Hero"…), also shown in Settings (localized for the first).
    pub fn name(self) -> &'static str {
        match self {
            CaptureSound::ScreenCapture => "Screen Capture",
            CaptureSound::Hero => "Hero",
            CaptureSound::Submarine => "Submarine",
            CaptureSound::Blow => "Blow",
            CaptureSound::Frog => "Frog",
            CaptureSound::Funk => "Funk",
            CaptureSound::Sosumi => "Sosumi",
            CaptureSound::Basso => "Basso",
            CaptureSound::Pop => "Pop",
        }
    }

    /// The sound file on disk.
    pub fn path(self) -> String {
        match self {
            CaptureSound::ScreenCapture => {
                "/System/Library/Components/CoreAudio.component/Contents/SharedSupport/SystemSounds/system/Screen Capture.aif".into()
            }
            other => format!("/System/Library/Sounds/{}.aiff", other.name()),
        }
    }
}

/// What happens right after a capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AfterCaptureAction {
    /// The floating preview (in the notch when the island is on).
    ShowPreview,
    /// Straight to the editor.
    OpenEditor,
    /// Nothing visible (still copied / saved as set).
    Nothing,
}

/// The kinds of capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CaptureMode {
    /// Drag an area (Space switches to window picking).
    Area,
    /// Pick a window.
    Window,
    /// The display under the pointer.
    FullScreen,
}

impl CaptureMode {
    pub const ALL: [CaptureMode; 3] = [CaptureMode::Area, CaptureMode::Window, CaptureMode::FullScreen];

    pub fn title(self) -> &'static str {
        match self {
            CaptureMode::Area => "Capture Area",
            CaptureMode::Window => "Capture Window",
            CaptureMode::FullScreen => "Capture Full Screen",
        }
    }
}

/// Application settings.
#[derive(Clone, Debug, PartialEq)]
pub struct AppSettings {
    /// Area capture shortcut; `None` = disabled.
    pub area_hotkey: Option<Hotkey>,
    pub window_hotkey: Option<Hotkey>,
    pub full_screen_hotkey: Option<Hotkey>,
    pub show_dock_icon: bool,
    pub copy_to_clipboard: bool,
    pub after_capture_action: AfterCaptureAction,
    pub auto_save_captures: bool,
    /// Folder for saved captures; `None` = the Desktop.
    pub save_directory_path: Option<String>,
    pub sound_effects_enabled: bool,
    /// 0…1.
    pub sound_effects_volume: f64,
    pub capture_sound: CaptureSound,
}

impl Default for AppSettings {
    fn default() -> AppSettings {
        AppSettings {
            area_hotkey: Some(AppSettings::DEFAULT_AREA_HOTKEY),
            window_hotkey: Some(AppSettings::DEFAULT_WINDOW_HOTKEY),
            full_screen_hotkey: Some(AppSettings::DEFAULT_FULL_SCREEN_HOTKEY),
            show_dock_icon: true,
            copy_to_clipboard: true,
            after_capture_action: AfterCaptureAction::ShowPreview,
            auto_save_captures: false,
            save_directory_path: None,
            sound_effects_enabled: true,
            sound_effects_volume: 0.5,
            capture_sound: CaptureSound::ScreenCapture,
        }
    }
}

impl AppSettings {
    /// ⌥⇧4, ⌥⇧T, ⌥⇧3.
    pub const DEFAULT_AREA_HOTKEY: Hotkey = Hotkey::new(0x15, flags::OPTION | flags::SHIFT);
    pub const DEFAULT_WINDOW_HOTKEY: Hotkey = Hotkey::new(0x11, flags::OPTION | flags::SHIFT);
    pub const DEFAULT_FULL_SCREEN_HOTKEY: Hotkey = Hotkey::new(0x14, flags::OPTION | flags::SHIFT);

    pub fn hotkey(&self, mode: CaptureMode) -> Option<Hotkey> {
        match mode {
            CaptureMode::Area => self.area_hotkey,
            CaptureMode::Window => self.window_hotkey,
            CaptureMode::FullScreen => self.full_screen_hotkey,
        }
    }

    pub fn set_hotkey(&mut self, mode: CaptureMode, hotkey: Option<Hotkey>) {
        match mode {
            CaptureMode::Area => self.area_hotkey = hotkey,
            CaptureMode::Window => self.window_hotkey = hotkey,
            CaptureMode::FullScreen => self.full_screen_hotkey = hotkey,
        }
    }

    /// The folder for saved captures: the chosen one, else `desktop`.
    pub fn save_directory(&self, desktop: &str) -> String {
        match &self.save_directory_path {
            Some(p) if !p.is_empty() => p.clone(),
            _ => desktop.to_string(),
        }
    }

    /// Decodes the stored JSON; missing or unreadable keys take their defaults. The first three
    /// keys keep their v1 names (`hotkey`, `tabCaptureHotkey`).
    pub fn decode(bytes: &[u8]) -> AppSettings {
        let c = object(bytes);
        AppSettings::from_object(&c)
    }

    fn from_object(c: &Map<String, Value>) -> AppSettings {
        let d = AppSettings::default();
        AppSettings {
            area_hotkey: nullable(c, "hotkey", d.area_hotkey),
            window_hotkey: nullable(c, "tabCaptureHotkey", d.window_hotkey),
            full_screen_hotkey: nullable(c, "fullScreenHotkey", d.full_screen_hotkey),
            show_dock_icon: field(c, "showDockIcon", d.show_dock_icon),
            copy_to_clipboard: field(c, "copyToClipboard", d.copy_to_clipboard),
            after_capture_action: field(c, "afterCaptureAction", d.after_capture_action),
            auto_save_captures: field(c, "autoSaveCaptures", d.auto_save_captures),
            save_directory_path: field(c, "saveDirectoryPath", None),
            sound_effects_enabled: field(c, "soundEffectsEnabled", d.sound_effects_enabled),
            sound_effects_volume: field(c, "soundEffectsVolume", d.sound_effects_volume),
            capture_sound: field(c, "captureSound", d.capture_sound),
        }
    }

    /// Encodes like the Swift app: shortcuts always written (explicit `null` when disabled).
    pub fn encode(&self) -> Vec<u8> {
        let mut v = json!({
            "hotkey": self.area_hotkey,
            "tabCaptureHotkey": self.window_hotkey,
            "fullScreenHotkey": self.full_screen_hotkey,
            "showDockIcon": self.show_dock_icon,
            "copyToClipboard": self.copy_to_clipboard,
            "afterCaptureAction": self.after_capture_action,
            "autoSaveCaptures": self.auto_save_captures,
            "soundEffectsEnabled": self.sound_effects_enabled,
            "soundEffectsVolume": self.sound_effects_volume,
            "captureSound": self.capture_sound,
        });
        if let (Some(path), Some(map)) = (&self.save_directory_path, v.as_object_mut()) {
            map.insert("saveDirectoryPath".into(), Value::String(path.clone()));
        }
        serde_json::to_vec(&v).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_keys_take_defaults() {
        let s = AppSettings::decode(br#"{"copyToClipboard":false,"captureSound":"Pop"}"#);
        assert!(!s.copy_to_clipboard);
        assert_eq!(s.capture_sound, CaptureSound::Pop);
        assert_eq!(s.area_hotkey, Some(AppSettings::DEFAULT_AREA_HOTKEY));
    }

    #[test]
    fn null_shortcut_stays_disabled() {
        let s = AppSettings::decode(br#"{"hotkey":null}"#);
        assert_eq!(s.area_hotkey, None);
        let round = AppSettings::decode(&s.encode());
        assert_eq!(round, s);
    }

    #[test]
    fn unreadable_value_falls_back() {
        let s = AppSettings::decode(br#"{"afterCaptureAction":"teleport","soundEffectsVolume":"loud"}"#);
        assert_eq!(s.after_capture_action, AfterCaptureAction::ShowPreview);
        assert_eq!(s.sound_effects_volume, 0.5);
    }

    #[test]
    fn garbage_is_default() {
        assert_eq!(AppSettings::decode(b"not json"), AppSettings::default());
    }
}
