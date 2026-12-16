//! The Screen Recording permission (port of `ScreenRecordingPermission.swift`): checking it,
//! asking for it once, then sending the user to System Settings.

use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};

use crate::{prefs, workspace};

/// Set once Clické has asked macOS for the permission (macOS asks only the first time).
pub const REQUESTED_KEY: &str = "ScreenRecordingAccessRequested";

/// The Screen & System Audio Recording pane of System Settings.
pub const SETTINGS_URL: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

/// Whether Clické may capture the screen (no prompt).
pub fn is_granted() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// Whether Clické asked macOS before (then only System Settings can grant it).
pub fn was_requested() -> bool {
    prefs::bool(REQUESTED_KEY).unwrap_or(false)
}

/// Asks macOS (its prompt shows the first time only); when it was asked before and still isn't
/// granted, opens System Settings. Returns whether it's granted now.
pub fn request() -> bool {
    let already_asked = was_requested();
    prefs::set_bool(REQUESTED_KEY, true);
    let granted = CGRequestScreenCaptureAccess();
    if !granted && already_asked {
        open_settings();
    }
    granted
}

/// Opens System Settings at the Screen Recording list.
pub fn open_settings() -> bool {
    workspace::open_url(SETTINGS_URL)
}
