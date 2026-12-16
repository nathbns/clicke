//! Settings: the tabs' ids, the shortcut recorder's keys and the shortcuts' problems.

use clicke_core::hotkey::{Hotkey, flags};
use clicke_core::reserved_shortcuts::ReservedUsage;
use clicke_core::settings::{AppSettings, CaptureMode};
use rune::{Mods, PhysicalKeyCode, Tx};

use super::recorder::{self, Event};
use super::shortcuts::{self, ShortcutIssue};
use super::*;
use crate::app::Clicke;

#[test]
fn panes_open_from_their_swift_ids() {
    for pane in Pane::ALL {
        assert_eq!(Pane::from_id(pane.id()), Some(pane));
    }
    assert_eq!(Pane::from_id("capture"), Some(Pane::General));
    assert_eq!(Pane::from_id("pro.privacy"), Some(Pane::General));
    assert_eq!(Pane::from_id("tools"), Some(Pane::Shortcuts));
    assert_eq!(Pane::from_id("pro.posts"), Some(Pane::General));
    assert_eq!(Pane::from_id("recording"), None);
}

#[test]
fn show_pane_opens_settings_on_it() {
    let mut s = Clicke::new();
    let mut tx = Tx::default();
    show_pane(&mut s, Pane::Shortcuts, &mut tx);
    assert!(s.settings_window.is_open);
    assert_eq!(s.settings_window.pane, Pane::Shortcuts);
}

#[test]
fn the_recorder_reads_physical_keys_and_modifiers() {
    assert_eq!(recorder::virtual_key(PhysicalKeyCode::KeyA), Some(0x00));
    assert_eq!(recorder::virtual_key(PhysicalKeyCode::Digit4), Some(0x15));
    assert_eq!(recorder::virtual_key(PhysicalKeyCode::F5), Some(0x60));
    assert_eq!(recorder::virtual_key(PhysicalKeyCode::Space), Some(0x31));
    let mods = Mods { shift: true, cmd: true, ..Mods::default() };
    assert_eq!(recorder::modifier_flags(mods), flags::SHIFT | flags::COMMAND);
    let mods = Mods { ctrl: true, alt: true, ..Mods::default() };
    assert_eq!(recorder::modifier_flags(mods), flags::CONTROL | flags::OPTION);
}

#[test]
fn problems_read_like_the_swift_app() {
    let shift_cmd_4 = Hotkey::new(0x15, flags::SHIFT | flags::COMMAND);
    let issue = ShortcutIssue::Reserved(shift_cmd_4, ReservedUsage::Screenshot { purpose: "take a screenshot of an area" });
    assert!(issue.can_use_anyway());
    if !is_french() {
        assert_eq!(issue.message(), "macOS uses ⇧⌘4 to take a screenshot of an area.");
        let a = Hotkey::new(0x00, 0);
        assert_eq!(ShortcutIssue::Invalid(a).message(), "A can’t be used. Include ⌘, ⌥ or ⌃, or use a function key.");
        assert_eq!(
            ShortcutIssue::Conflict(shift_cmd_4, "Capture Window".into()).message(),
            "⇧⌘4 is already used for “Capture Window”."
        );
    }
    assert!(!ShortcutIssue::Unavailable(shift_cmd_4).can_use_anyway());
}

#[test]
fn recording_saves_refuses_and_restores() {
    let mut s = Clicke::new();
    let mut tx = Tx::default();
    let mut settings = s.settings.clone();
    for mode in CaptureMode::ALL {
        settings.set_hotkey(mode, None);
    }
    s.set_settings(settings, &mut tx);

    // A free shortcut is saved.
    let ctrl_opt_k = Hotkey::new(0x28, flags::CONTROL | flags::OPTION);
    shortcuts::record(&mut s, CaptureMode::Area, Event::Recorded(ctrl_opt_k), &mut tx);
    assert_eq!(s.settings.area_hotkey, Some(ctrl_opt_k));
    assert!(!s.settings_window.issues.contains_key(&CaptureMode::Area));

    // Another capture's is refused, with its name.
    shortcuts::record(&mut s, CaptureMode::Window, Event::Recorded(ctrl_opt_k), &mut tx);
    assert!(matches!(s.settings_window.issues.get(&CaptureMode::Window), Some(ShortcutIssue::Conflict(..))));
    assert_eq!(s.settings.window_hotkey, None);

    // A macOS screenshot shortcut waits for "Use Anyway"; ⌘Q never goes.
    let shift_cmd_4 = Hotkey::new(0x15, flags::SHIFT | flags::COMMAND);
    shortcuts::record(&mut s, CaptureMode::FullScreen, Event::Recorded(shift_cmd_4), &mut tx);
    assert!(s.settings_window.issues.get(&CaptureMode::FullScreen).is_some_and(ShortcutIssue::can_use_anyway));
    let cmd_q = Hotkey::new(0x0C, flags::COMMAND);
    shortcuts::record(&mut s, CaptureMode::FullScreen, Event::Recorded(cmd_q), &mut tx);
    assert!(s.settings_window.issues.get(&CaptureMode::FullScreen).is_some_and(|i| !i.can_use_anyway()));
    assert_eq!(s.settings.full_screen_hotkey, None);

    // A chord without ⌘, ⌥ or ⌃ is rejected by the recorder; starting again clears it.
    shortcuts::record(&mut s, CaptureMode::Window, Event::Rejected(Hotkey::new(0x00, 0)), &mut tx);
    assert!(matches!(s.settings_window.issues.get(&CaptureMode::Window), Some(ShortcutIssue::Invalid(_))));
    shortcuts::record(&mut s, CaptureMode::Window, Event::Started, &mut tx);
    assert!(!s.settings_window.issues.contains_key(&CaptureMode::Window));

    // Delete turns a shortcut off.
    shortcuts::record(&mut s, CaptureMode::Area, Event::Cleared, &mut tx);
    assert_eq!(s.settings.area_hotkey, None);

    // Restore Defaults.
    let mut settings = s.settings.clone();
    settings.set_hotkey(CaptureMode::Area, Some(AppSettings::DEFAULT_AREA_HOTKEY));
    settings.set_hotkey(CaptureMode::Window, Some(AppSettings::DEFAULT_WINDOW_HOTKEY));
    settings.set_hotkey(CaptureMode::FullScreen, Some(AppSettings::DEFAULT_FULL_SCREEN_HOTKEY));
    s.set_settings(settings, &mut tx);
    assert_eq!(s.settings.area_hotkey, Some(AppSettings::DEFAULT_AREA_HOTKEY));
}

#[test]
fn hotkeys_read_like_macos_menus() {
    let hotkey = Hotkey::new(0x15, flags::SHIFT | flags::COMMAND);
    assert_eq!(hotkey_label(hotkey), "⇧⌘4");
    assert_eq!(key_label(0x31), clicke_core::hotkey::display_key(0x31));
}
