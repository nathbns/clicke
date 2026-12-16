//! Which Spaces one of Clické's windows shows on (pins follow "Show Pins on All Spaces", as
//! `PinWindow.applySettings` does).

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSWindowCollectionBehavior as Behavior};

/// Shows Clické's window `window_number` on every Space (and over full-screen apps), or only on
/// the Space it's on. Main thread; `false` when the window isn't Clické's or it's called
/// elsewhere.
pub fn set_on_all_spaces(window_number: u32, all_spaces: bool) -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let Some(window) = NSApplication::sharedApplication(mtm).windowWithWindowNumber(window_number as isize) else { return false };
    let spaces = if all_spaces { Behavior::CanJoinAllSpaces } else { Behavior::Managed };
    window.setCollectionBehavior(Behavior::FullScreenAuxiliary | Behavior::IgnoresCycle | spaces);
    true
}
