//! The tools' global shortcuts, registered after the captures' (which win a conflict) and again
//! whenever the tool settings or the capture shortcuts change.

use clicke_core::hotkey::{Hotkey, flags, key_code};
use clicke_core::settings::CaptureMode;
use clicke_core::tools::shortcuts::{ShortcutOwner, ShortcutPlan};
use rune::{Shortcut, Tx};

use super::engine::{self, Input};
use super::registry;
use crate::app::Clicke;
use crate::i18n::tr;

/// The capture shortcuts in effect, with the capture's title.
pub fn capture_owners(s: &Clicke) -> Vec<ShortcutOwner> {
    CaptureMode::ALL.iter().filter_map(|m| s.settings.hotkey(*m).map(|hotkey| ShortcutOwner { title: tr(m.title()), hotkey })).collect()
}

/// Registers the tools' shortcuts (none while the capture shortcuts are suspended for a recorder).
pub fn apply(s: &mut Clicke, _tx: &mut Tx) {
    let Some(handle) = s.handle.clone() else { return };
    for id in s.tools.shortcut_ids.drain(..) {
        let _ = handle.unregister_shortcut(id);
    }
    s.tools.inactive_shortcuts.clear();
    if s.shortcuts.suspended || s.tools.recording {
        return;
    }
    let descriptors = registry::descriptors();
    let plan = ShortcutPlan::new(&capture_owners(s), &s.tools.settings, &descriptors);
    s.tools.inactive_shortcuts = plan.duplicate_tools.clone();
    for (tool, hotkey) in plan.tools {
        let registered = hotkey
            .accelerator()
            .and_then(|a| a.parse::<Shortcut>().ok())
            .and_then(|shortcut| handle.register_shortcut(shortcut, move |s: &mut Clicke, tx: &mut Tx| engine::invoke(s, tool, Input::Capture, tx)).ok());
        match registered {
            Some(id) => s.tools.shortcut_ids.push(id),
            // Taken by another app or refused by macOS: Settings says so.
            None => s.tools.inactive_shortcuts.push(tool),
        }
    }
}

/// The `Hotkey` for a shortcut Rune recorded ("alt+shift+1"), `None` for a key Clické can't store.
pub fn hotkey_of(shortcut: &Shortcut) -> Option<Hotkey> {
    let text = shortcut.to_string();
    let mut parts: Vec<&str> = text.split('+').collect();
    let key = key_code(parts.pop()?)?;
    let mut modifiers = 0;
    for part in parts {
        modifiers |= match part {
            "ctrl" => flags::CONTROL,
            "alt" => flags::OPTION,
            "shift" => flags::SHIFT,
            "super" | "cmd" => flags::COMMAND,
            _ => return None,
        };
    }
    Some(Hotkey::new(key, modifiers))
}

/// Rune's shortcut for a `Hotkey`, `None` for a key Rune can't bind.
pub fn shortcut_of(hotkey: Hotkey) -> Option<Shortcut> { hotkey.accelerator()?.parse().ok() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_round_trip_through_runes_shortcuts() {
        for hotkey in [
            Hotkey::new(0x12, flags::OPTION | flags::SHIFT),
            Hotkey::new(0x15, flags::COMMAND | flags::SHIFT),
            Hotkey::new(0x0B, flags::CONTROL | flags::OPTION),
            Hotkey::new(0x60, 0),
        ] {
            let shortcut = shortcut_of(hotkey).expect("a shortcut");
            assert_eq!(hotkey_of(&shortcut), Some(hotkey), "{shortcut}");
        }
    }
}
