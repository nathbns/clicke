//! Shortcuts macOS (or apps in general) already use, so Settings can warn before a capture
//! shortcut breaks one (the Swift `ReservedShortcuts`).

use crate::hotkey::{Hotkey, flags};

/// Why a shortcut is already taken by macOS or by apps in general.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReservedUsage {
    /// A macOS screenshot shortcut (⌘⇧3, ⌘⇧4, ⌘⇧5…), which the user may deliberately hand over to
    /// Clické. `purpose` completes "macOS uses ⌘⇧4 to …" (English key of the string catalog).
    Screenshot { purpose: &'static str },
    /// Another well-known macOS shortcut (⌘Q, ⌘W, ⌘Tab, ⌘Space…). A global shortcut would break
    /// it in every app.
    Known { purpose: &'static str },
    /// Another shortcut enabled in System Settings > Keyboard > Keyboard Shortcuts.
    System,
    /// A ⌘-only combination, which apps use for their menu commands.
    AppCommand,
}

impl ReservedUsage {
    /// Whether the user may save the shortcut anyway: only the macOS screenshot shortcuts.
    pub fn can_be_used_anyway(self) -> bool {
        matches!(self, ReservedUsage::Screenshot { .. })
    }
}

enum Key {
    /// A physical key (system shortcuts such as ⌘⇧4 or ⌘Space).
    Code(u16),
    /// The letter a key types in the current layout (menu commands such as ⌘Q, which is on a
    /// different key with AZERTY).
    Letter(&'static str),
}

struct Reserved {
    key: Key,
    modifiers: u64,
    purpose: &'static str,
    /// A system shortcut the user can turn off in System Settings > Keyboard > Keyboard Shortcuts.
    can_be_turned_off: bool,
    is_screenshot: bool,
}

const fn code(key: u16, modifiers: u64, purpose: &'static str, can_be_turned_off: bool) -> Reserved {
    Reserved { key: Key::Code(key), modifiers, purpose, can_be_turned_off, is_screenshot: false }
}

const fn screenshot(key: u16, modifiers: u64, purpose: &'static str) -> Reserved {
    Reserved { key: Key::Code(key), modifiers, purpose, can_be_turned_off: true, is_screenshot: true }
}

const fn letter(letter: &'static str, modifiers: u64, purpose: &'static str) -> Reserved {
    Reserved { key: Key::Letter(letter), modifiers, purpose, can_be_turned_off: false, is_screenshot: false }
}

const CMD: u64 = flags::COMMAND;
const SHIFT: u64 = flags::SHIFT;
const OPT: u64 = flags::OPTION;
const CTRL: u64 = flags::CONTROL;
const ANSI_3: u16 = 0x14;
const ANSI_4: u16 = 0x15;
const ANSI_5: u16 = 0x17;
const ANSI_6: u16 = 0x16;
const SPACE: u16 = 0x31;
const GRAVE: u16 = 0x32;
const TAB: u16 = 0x30;
const ESCAPE: u16 = 0x35;

const WELL_KNOWN: &[Reserved] = &[
    // Screenshots
    screenshot(ANSI_3, SHIFT | CMD, "take a screenshot of the screen"),
    screenshot(ANSI_3, CTRL | SHIFT | CMD, "copy a screenshot of the screen"),
    screenshot(ANSI_4, SHIFT | CMD, "take a screenshot of an area"),
    screenshot(ANSI_4, CTRL | SHIFT | CMD, "copy a screenshot of an area"),
    screenshot(ANSI_5, SHIFT | CMD, "show the screenshot and recording options"),
    screenshot(ANSI_6, SHIFT | CMD, "take a screenshot of the Touch Bar"),
    // Spotlight & input sources
    code(SPACE, CMD, "show Spotlight", true),
    code(SPACE, OPT | CMD, "show the Finder search window", true),
    code(SPACE, CTRL, "select the previous input source", true),
    code(SPACE, CTRL | OPT, "select the next input source", true),
    code(GRAVE, CMD, "move the focus to the next window", true),
    // App switching and standard commands
    code(TAB, CMD, "switch between apps", false),
    code(TAB, SHIFT | CMD, "switch between apps", false),
    letter("Q", CMD, "quit apps"),
    letter("W", CMD, "close windows"),
    letter("H", CMD, "hide apps"),
    letter("H", OPT | CMD, "hide other apps"),
    letter("M", CMD, "minimize windows"),
    code(ESCAPE, OPT | CMD, "force quit apps", false),
    letter("Q", CTRL | CMD, "lock the screen"),
    letter("F", CTRL | CMD, "enter full screen"),
    code(SPACE, CTRL | CMD, "show emoji and symbols", false),
];

/// What macOS (or apps in general) already use `shortcut` for, or `None` if it looks free.
///
/// `system`: the shortcuts enabled in System Settings > Keyboard > Keyboard Shortcuts (`None`
/// when they can't be read); system-wide shortcuts the user turned off there aren't reported.
/// `letter`: the uppercase letter a key code types in the current keyboard layout.
pub fn reserved_usage(shortcut: Hotkey, system: Option<&[Hotkey]>, letter: impl Fn(u16) -> String) -> Option<ReservedUsage> {
    let known = WELL_KNOWN.iter().find(|r| {
        r.modifiers == shortcut.modifiers
            && match r.key {
                Key::Code(code) => code == shortcut.key_code,
                Key::Letter(l) => letter(shortcut.key_code) == l,
            }
    });
    if let Some(known) = known {
        if known.can_be_turned_off
            && let Some(system) = system
            && !system.contains(&shortcut)
        {
            return None;
        }
        return Some(if known.is_screenshot {
            ReservedUsage::Screenshot { purpose: known.purpose }
        } else {
            ReservedUsage::Known { purpose: known.purpose }
        });
    }
    if system.is_some_and(|s| s.contains(&shortcut)) {
        return Some(ReservedUsage::System);
    }
    (shortcut.modifiers == CMD).then_some(ReservedUsage::AppCommand)
}

/// Carbon modifier bits (`cmdKey`, `shiftKey`, `optionKey`, `controlKey`) → AppKit flags.
pub fn modifiers_from_carbon(carbon: i64) -> u64 {
    let mut m = 0;
    if carbon & 0x0100 != 0 { m |= CMD; }
    if carbon & 0x0200 != 0 { m |= SHIFT; }
    if carbon & 0x0800 != 0 { m |= OPT; }
    if carbon & 0x1000 != 0 { m |= CTRL; }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotkey::display_key;

    fn usage(h: Hotkey, system: Option<&[Hotkey]>) -> Option<ReservedUsage> {
        reserved_usage(h, system, display_key)
    }

    #[test]
    fn screenshot_shortcuts_can_be_handed_over() {
        let h = Hotkey::new(ANSI_4, SHIFT | CMD);
        let u = usage(h, None).unwrap();
        assert_eq!(u, ReservedUsage::Screenshot { purpose: "take a screenshot of an area" });
        assert!(u.can_be_used_anyway());
        // Turned off in System Settings: free.
        assert_eq!(usage(h, Some(&[])), None);
        assert_eq!(usage(h, Some(&[h])), Some(u));
    }

    #[test]
    fn standard_commands_and_app_commands() {
        let quit = Hotkey::new(0x0C, CMD);
        assert_eq!(usage(quit, Some(&[])), Some(ReservedUsage::Known { purpose: "quit apps" }));
        assert!(!usage(quit, None).unwrap().can_be_used_anyway());
        // AZERTY: ⌘Q is typed on the A key.
        let a = Hotkey::new(0x00, CMD);
        assert_eq!(reserved_usage(a, None, |c| if c == 0 { "Q".into() } else { display_key(c) }), Some(ReservedUsage::Known { purpose: "quit apps" }));
        assert_eq!(usage(Hotkey::new(0x28, CMD), None), Some(ReservedUsage::AppCommand));
        assert_eq!(usage(Hotkey::new(TAB, CMD), Some(&[])), Some(ReservedUsage::Known { purpose: "switch between apps" }));
    }

    #[test]
    fn system_shortcuts_and_free_ones() {
        let h = Hotkey::new(0x12, CTRL | OPT);
        assert_eq!(usage(h, Some(&[h])), Some(ReservedUsage::System));
        assert_eq!(usage(h, None), None);
        assert_eq!(usage(Hotkey::new(ANSI_4, OPT | SHIFT), Some(&[])), None);
    }

    #[test]
    fn carbon_modifiers() {
        assert_eq!(modifiers_from_carbon(0x0100 | 0x0200), CMD | SHIFT);
        assert_eq!(modifiers_from_carbon(0x0800 | 0x1000), OPT | CTRL);
    }
}
