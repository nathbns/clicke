//! Keyboard shortcuts as Clické stores them: a macOS virtual key code (`kVK_*`) and AppKit
//! modifier flags, coded `{"keyCode":21,"modifierFlagsRaw":655360}` like the Swift
//! `HotkeyConfiguration`.

use serde::{Deserialize, Serialize};

/// `NSEvent.ModifierFlags` bits.
pub mod flags {
    pub const SHIFT: u64 = 1 << 17;
    pub const CONTROL: u64 = 1 << 18;
    pub const OPTION: u64 = 1 << 19;
    pub const COMMAND: u64 = 1 << 20;
    pub const SUPPORTED: u64 = SHIFT | CONTROL | OPTION | COMMAND;
}

/// A shortcut: a virtual key code (0 is a real key, `kVK_ANSI_A`) and ⌘ ⌥ ⌃ ⇧ flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Hotkey {
    #[serde(rename = "keyCode")]
    pub key_code: u16,
    #[serde(rename = "modifierFlagsRaw", deserialize_with = "supported_flags")]
    pub modifiers: u64,
}

fn supported_flags<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    Ok(u64::deserialize(d)? & flags::SUPPORTED)
}

impl Hotkey {
    pub const fn new(key_code: u16, modifiers: u64) -> Hotkey {
        Hotkey { key_code, modifiers: modifiers & flags::SUPPORTED }
    }

    pub fn has(self, flag: u64) -> bool { self.modifiers & flag != 0 }

    /// F1–F20 may be used without modifiers.
    pub fn is_function_key(self) -> bool { key_name(self.key_code).is_some_and(|n| n.starts_with('f') && n.len() > 1) }

    /// A global shortcut needs ⌘, ⌥ or ⌃ (⇧ alone would take a key from typing), unless it's an F-key.
    pub fn is_valid_global_shortcut(self) -> bool {
        self.is_function_key() || self.modifiers & (flags::COMMAND | flags::OPTION | flags::CONTROL) != 0
    }

    /// Modifier symbols in macOS order (⌃ ⌥ ⇧ ⌘).
    pub fn modifier_symbols(self) -> Vec<&'static str> {
        let mut parts = Vec::with_capacity(4);
        if self.has(flags::CONTROL) { parts.push("⌃"); }
        if self.has(flags::OPTION) { parts.push("⌥"); }
        if self.has(flags::SHIFT) { parts.push("⇧"); }
        if self.has(flags::COMMAND) { parts.push("⌘"); }
        parts
    }

    /// "⌥⇧4". `key_label` names the key (the platform layer passes one that follows the keyboard
    /// layout); `None` uses [`display_key`].
    pub fn display(self, key_label: Option<String>) -> String {
        let mut s: String = self.modifier_symbols().concat();
        s.push_str(&key_label.unwrap_or_else(|| display_key(self.key_code)));
        s
    }

    /// The accelerator Rune registers ("alt+shift+4"), or `None` for a key Rune can't bind.
    pub fn accelerator(self) -> Option<String> {
        let key = key_name(self.key_code)?;
        let mut parts: Vec<&str> = Vec::with_capacity(5);
        if self.has(flags::CONTROL) { parts.push("ctrl"); }
        if self.has(flags::OPTION) { parts.push("alt"); }
        if self.has(flags::SHIFT) { parts.push("shift"); }
        if self.has(flags::COMMAND) { parts.push("cmd"); }
        parts.push(key);
        Some(parts.join("+"))
    }
}

/// `kVK_*` codes and Rune's physical key names (US positions).
const KEYS: &[(u16, &str)] = &[
    (0x00, "a"), (0x01, "s"), (0x02, "d"), (0x03, "f"), (0x04, "h"), (0x05, "g"), (0x06, "z"), (0x07, "x"),
    (0x08, "c"), (0x09, "v"), (0x0B, "b"), (0x0C, "q"), (0x0D, "w"), (0x0E, "e"), (0x0F, "r"), (0x10, "y"),
    (0x11, "t"), (0x12, "1"), (0x13, "2"), (0x14, "3"), (0x15, "4"), (0x16, "6"), (0x17, "5"), (0x18, "equal"),
    (0x19, "9"), (0x1A, "7"), (0x1B, "minus"), (0x1C, "8"), (0x1D, "0"), (0x1E, "bracketright"), (0x1F, "o"),
    (0x20, "u"), (0x21, "bracketleft"), (0x22, "i"), (0x23, "p"), (0x24, "enter"), (0x25, "l"), (0x26, "j"),
    (0x27, "quote"), (0x28, "k"), (0x29, "semicolon"), (0x2A, "backslash"), (0x2B, "comma"), (0x2C, "slash"),
    (0x2D, "n"), (0x2E, "m"), (0x2F, "period"), (0x30, "tab"), (0x31, "space"), (0x32, "backquote"),
    (0x33, "backspace"), (0x35, "escape"), (0x40, "f17"), (0x4F, "f18"), (0x50, "f19"), (0x5A, "f20"),
    (0x60, "f5"), (0x61, "f6"), (0x62, "f7"), (0x63, "f3"), (0x64, "f8"), (0x65, "f9"), (0x67, "f11"),
    (0x69, "f13"), (0x6A, "f16"), (0x6B, "f14"), (0x6D, "f10"), (0x6F, "f12"), (0x71, "f15"), (0x73, "home"),
    (0x74, "pageup"), (0x75, "delete"), (0x76, "f4"), (0x77, "end"), (0x78, "f2"), (0x79, "pagedown"),
    (0x7A, "f1"), (0x7B, "left"), (0x7C, "right"), (0x7D, "down"), (0x7E, "up"),
];

/// Rune's name for a `kVK_*` code.
pub fn key_name(key_code: u16) -> Option<&'static str> {
    KEYS.iter().find(|(k, _)| *k == key_code).map(|(_, n)| *n)
}

/// The `kVK_*` code for one of Rune's physical key names.
pub fn key_code(name: &str) -> Option<u16> {
    KEYS.iter().find(|(_, n)| *n == name).map(|(k, _)| *k)
}

/// A layout-independent label: symbols for special keys, the digit for number-row keys (as
/// macOS shows ⇧⌘4 even on AZERTY), the US letter otherwise.
pub fn display_key(key_code: u16) -> String {
    let special = match key_code {
        0x24 => "↩", 0x4C => "⌤", 0x30 => "⇥", 0x31 => "Space", 0x33 => "⌫", 0x75 => "⌦", 0x35 => "⎋",
        0x72 => "Help", 0x73 => "↖", 0x77 => "↘", 0x74 => "⇞", 0x79 => "⇟",
        0x7B => "←", 0x7C => "→", 0x7D => "↓", 0x7E => "↑",
        0x18 => "=", 0x1B => "-", 0x1E => "]", 0x21 => "[", 0x27 => "'", 0x29 => ";", 0x2A => "\\",
        0x2B => ",", 0x2C => "/", 0x2F => ".", 0x32 => "`",
        _ => "",
    };
    if !special.is_empty() { return special.to_string(); }
    match key_name(key_code) {
        Some(n) if n.starts_with('f') && n.len() > 1 => n.to_uppercase(),
        Some(n) => n.to_uppercase(),
        None => format!("Key {key_code}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_area_shortcut() {
        let h = Hotkey::new(0x15, flags::OPTION | flags::SHIFT);
        assert_eq!(h.accelerator().as_deref(), Some("alt+shift+4"));
        assert_eq!(h.display(None), "⌥⇧4");
        assert!(h.is_valid_global_shortcut());
    }

    #[test]
    fn codes_like_swift() {
        let h: Hotkey = serde_json::from_str(r#"{"keyCode":21,"modifierFlagsRaw":655616}"#).unwrap();
        assert_eq!(h.modifiers, flags::OPTION | flags::SHIFT, "unsupported bits are dropped");
        assert_eq!(serde_json::to_string(&h).unwrap(), r#"{"keyCode":21,"modifierFlagsRaw":655360}"#);
    }

    #[test]
    fn shift_alone_is_not_global() {
        assert!(!Hotkey::new(0x00, flags::SHIFT).is_valid_global_shortcut());
        assert!(Hotkey::new(0x7A, 0).is_valid_global_shortcut());
    }
}
