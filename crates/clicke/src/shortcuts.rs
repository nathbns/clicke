//! Global capture shortcuts, registered from the settings and re-registered when they change.

use clicke_core::settings::CaptureMode;
use rune::{Shortcut, ShortcutId, Tx};

use crate::app::Clicke;

#[derive(Default)]
pub struct Shortcuts {
    registered: Vec<ShortcutId>,
    /// Enabled in Settings but not active (taken by another app, refused by macOS, invalid).
    pub unavailable: Vec<CaptureMode>,
    /// While a shortcut recorder listens, shortcuts are off so the typed chord doesn't capture.
    pub suspended: bool,
}

/// Registers the shortcuts the settings ask for (none while suspended), then the tools'.
pub fn apply(s: &mut Clicke, tx: &mut Tx) {
    apply_captures(s);
    crate::tools::apply_shortcuts(s, tx);
}

fn apply_captures(s: &mut Clicke) {
    let Some(handle) = s.handle.clone() else { return };
    for id in s.shortcuts.registered.drain(..) {
        let _ = handle.unregister_shortcut(id);
    }
    s.shortcuts.unavailable.clear();
    if s.shortcuts.suspended {
        return;
    }
    for mode in CaptureMode::ALL {
        let Some(hotkey) = s.settings.hotkey(mode) else { continue };
        let parsed: Option<Shortcut> = hotkey.accelerator().and_then(|a| a.parse().ok());
        let result = match parsed {
            Some(shortcut) if hotkey.is_valid_global_shortcut() => {
                handle.register_shortcut(shortcut, move |s: &mut Clicke, tx: &mut Tx| s.capture(mode, tx)).ok()
            }
            _ => None,
        };
        match result {
            Some(id) => s.shortcuts.registered.push(id),
            None => s.shortcuts.unavailable.push(mode),
        }
    }
}

/// Turns the shortcuts off (a recorder is listening) or back on.
pub fn set_suspended(s: &mut Clicke, suspended: bool, tx: &mut Tx) {
    if s.shortcuts.suspended != suspended {
        s.shortcuts.suspended = suspended;
        apply(s, tx);
    }
}
