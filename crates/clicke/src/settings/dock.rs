//! Whether Clické appears in the Dock and the app switcher (`ActivationPolicyManager`):
//! always with "Show icon in Dock"; otherwise only while one of its windows (the editor,
//! Settings, the welcome guide, the activation window) is open, so a window buried under other
//! apps can still be found. Going back to a menu bar app waits 300 ms, so closing a window and
//! opening another doesn't make the Dock icon flicker.
//!
//! Windows call [`update`] when they open and close (the editor too, from its own module).

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::app::Clicke;

const DEMOTION_DELAY: Duration = Duration::from_millis(300);

/// Bumped on every update: a pending demotion only applies if nothing changed since.
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Whether Clické should show its Dock icon now.
pub fn wants_dock_icon(s: &Clicke) -> bool {
    s.settings.show_dock_icon
        || s.settings_window.is_open
        || s.editor.is_open
        || s.onboarding.is_open
        || s.history.is_open
}

/// Applies the policy: the Dock icon right away, or its removal after a short delay.
pub fn update(s: &mut Clicke) {
    let Some(handle) = s.handle.clone() else { return };
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    if wants_dock_icon(s) {
        handle.set_dock_icon(true);
        return;
    }
    let _ = rune::task::spawn("clicke dock demotion", move || {
        std::thread::sleep(DEMOTION_DELAY);
        let again = handle.clone();
        handle.update(move |s, _| {
            if GENERATION.load(Ordering::SeqCst) == generation && !wants_dock_icon(s) {
                again.set_dock_icon(false);
            }
        });
    });
}
