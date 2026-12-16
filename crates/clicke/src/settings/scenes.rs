//! Headless scenes of Settings: `clicke --scene settings-general --window settings --snap OUT.png`.

use clicke_core::hotkey::{Hotkey, flags};
use clicke_core::reserved_shortcuts::ReservedUsage;
use clicke_core::settings::CaptureMode;

use super::shortcuts::ShortcutIssue;
use super::{Pane, spec};
use crate::app::Clicke;

pub const SCENES: &[(&str, fn(&mut Clicke))] = &[
    ("settings-general", |s| open(s, Pane::General)),
    ("settings-general-advanced", |s| {
        open(s, Pane::General);
        s.settings_window.advanced = true;
    }),
    ("settings-general-no-permission", |s| {
        open(s, Pane::General);
        s.settings_window.has_screen_access = false;
    }),
    ("settings-general-updates", |s| {
        open(s, Pane::General);
        s.updates.automatic = true;
    }),
    ("settings-shortcuts", |s| open(s, Pane::Shortcuts)),
    ("settings-shortcuts-issues", shortcut_issues),
    ("settings-notch", |s| open(s, Pane::Notch)),
];

fn open(s: &mut Clicke, pane: Pane) {
    let w = &mut s.settings_window;
    w.is_open = true;
    w.pane = pane;
    w.advanced = false;
    w.has_screen_access = true;
    w.login_item = Some(rune::LoginItemStatus::Disabled);
    rune::scene_window(spec(pane));
}

/// The problems a recorded shortcut can have: one capture's is reserved by macOS (with Use
/// Anyway), another's is taken by another app.
fn shortcut_issues(s: &mut Clicke) {
    open(s, Pane::Shortcuts);
    let issues = &mut s.settings_window.issues;
    let window = Hotkey::new(21, flags::COMMAND | flags::SHIFT);
    issues.insert(CaptureMode::Window, ShortcutIssue::Reserved(window, ReservedUsage::Screenshot { purpose: "take a screenshot of an area" }));
    let full = Hotkey::new(1, flags::COMMAND | flags::OPTION);
    issues.insert(CaptureMode::FullScreen, ShortcutIssue::Unavailable(full));
}
