//! Settings ▸ Shortcuts: one recorder per capture, why a shortcut can't be used, Restore
//! Defaults, then the tools' shortcuts (`tools::settings_section`). Port of
//! `ShortcutsSettingsView.swift` and `ReservedShortcuts.swift` (the table is in
//! `clicke_core::reserved_shortcuts`).

use clicke_core::hotkey::Hotkey;
use clicke_core::reserved_shortcuts::{ReservedUsage, reserved_usage};
use clicke_core::settings::{AppSettings, CaptureMode};
use rune::{Cx, El, Tx, col, el, row, text};

use crate::app::Clicke;
use crate::i18n::{tr, trf};
use crate::settings::form::{self, Paint};
use crate::settings::recorder::{self, Event};
use crate::settings::{beep, hotkey_label, key_label};

/// Why a shortcut isn't (or can't be) used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShortcutIssue {
    /// No ⌘, ⌥ or ⌃, and not an F-key.
    Invalid(Hotkey),
    /// Already another capture's or tool's (its title).
    Conflict(Hotkey, String),
    Reserved(Hotkey, ReservedUsage),
    /// Taken by another app (registration failed).
    Unavailable(Hotkey),
}

impl ShortcutIssue {
    /// The sentence under the row.
    pub fn message(&self) -> String {
        match self {
            ShortcutIssue::Invalid(h) => trf("%@ can’t be used. Include ⌘, ⌥ or ⌃, or use a function key.", &[&hotkey_label(*h)]),
            ShortcutIssue::Conflict(h, other) => trf("%@ is already used for “%@”.", &[&hotkey_label(*h), other]),
            ShortcutIssue::Unavailable(h) => trf("%@ is used by another app. Choose a different shortcut.", &[&hotkey_label(*h)]),
            ShortcutIssue::Reserved(h, ReservedUsage::Screenshot { purpose }) => trf("macOS uses %@ to %@.", &[&hotkey_label(*h), &tr(purpose)]),
            ShortcutIssue::Reserved(h, ReservedUsage::Known { purpose }) => {
                trf("macOS uses %@ to %@. Choose a different shortcut.", &[&hotkey_label(*h), &tr(purpose)])
            }
            ShortcutIssue::Reserved(h, ReservedUsage::System) => trf(
                "%@ is used by macOS. Choose a different shortcut, or turn it off in System Settings > Keyboard > Keyboard Shortcuts.",
                &[&hotkey_label(*h)],
            ),
            ShortcutIssue::Reserved(h, ReservedUsage::AppCommand) => {
                trf("Apps use %@ for menu commands. Choose a different shortcut.", &[&hotkey_label(*h)])
            }
        }
    }

    /// macOS's own screenshot shortcuts may be taken anyway.
    pub fn can_use_anyway(&self) -> bool {
        matches!(self, ShortcutIssue::Reserved(_, usage) if usage.can_be_used_anyway())
    }
}

/// How macOS uses a shortcut, if it does (the shortcuts on in System Settings included).
pub fn reserved(shortcut: Hotkey) -> Option<ReservedUsage> {
    let system = if cfg!(test) { None } else { clicke_mac::system::enabled_system_shortcuts() };
    reserved_usage(shortcut, system.as_deref(), |code| key_label(code).to_uppercase())
}

/// The message under a row, with "Use Anyway" for macOS's screenshot shortcuts.
pub fn issue_line(p: &Paint, key: &str, issue: &ShortcutIssue, use_anyway: impl Fn(&mut Clicke, &mut Tx) + 'static) -> El {
    let glyph = match issue {
        ShortcutIssue::Invalid(_) => form::invalid_glyph(p, 14.0),
        _ => form::warning_glyph(p, 14.0),
    };
    let mut line = row()
        .key(key.to_string())
        .role("alert")
        .w_full()
        .gap(6.0)
        .items_start()
        .child(el().pt(1.5).child(glyph))
        .child(text(issue.message()).key("message").font(form::CALLOUT).color(p.secondary).wrap().shrink().grow(1.0));
    if issue.can_use_anyway() {
        line = line.child(form::small_button(p, "use-anyway", &tr("Use Anyway"), use_anyway));
    }
    line
}

/// The capture whose shortcut this is, other than `mode`, or the tool's title.
fn conflicting_owner(s: &Clicke, shortcut: Hotkey, mode: CaptureMode) -> Option<String> {
    CaptureMode::ALL
        .into_iter()
        .find(|other| *other != mode && s.settings.hotkey(*other) == Some(shortcut))
        .map(|other| tr(other.title()))
        .or_else(|| tool_using(s, shortcut))
}

/// The tool using a shortcut (`ToolsSettingsModel.toolUsing`).
// Not ported yet: the tools module has no `tool_using` hook; captures only check each other.
fn tool_using(_s: &Clicke, _shortcut: Hotkey) -> Option<String> {
    None
}

/// The problem of a saved shortcut: invalid (older settings), a duplicate of an earlier
/// capture's (only the first one works), or taken by another app.
pub fn saved_issue(s: &Clicke, mode: CaptureMode) -> Option<ShortcutIssue> {
    let shortcut = s.settings.hotkey(mode)?;
    if !shortcut.is_valid_global_shortcut() {
        return Some(ShortcutIssue::Invalid(shortcut));
    }
    let earlier = CaptureMode::ALL.into_iter().take_while(|m| *m != mode);
    if let Some(other) = earlier.into_iter().find(|m| s.settings.hotkey(*m) == Some(shortcut)) {
        return Some(ShortcutIssue::Conflict(shortcut, tr(other.title())));
    }
    if s.shortcuts.unavailable.contains(&mode) {
        return Some(ShortcutIssue::Unavailable(shortcut));
    }
    None
}

fn save(s: &mut Clicke, mode: CaptureMode, shortcut: Option<Hotkey>, tx: &mut Tx) {
    s.settings_window.issues.remove(&mode);
    let mut settings = s.settings.clone();
    settings.set_hotkey(mode, shortcut);
    s.set_settings(settings, tx);
}

/// A recorder's event for a capture's row.
pub fn record(s: &mut Clicke, mode: CaptureMode, event: Event, tx: &mut Tx) {
    match event {
        Event::Started => {
            s.settings_window.issues.remove(&mode);
        }
        Event::Cleared => save(s, mode, None, tx),
        Event::Rejected(shortcut) => {
            s.settings_window.issues.insert(mode, ShortcutIssue::Invalid(shortcut));
        }
        Event::Recorded(shortcut) => {
            // Typing the current shortcut again changes nothing.
            if s.settings.hotkey(mode) == Some(shortcut) {
                s.settings_window.issues.remove(&mode);
                return;
            }
            if let Some(other) = conflicting_owner(s, shortcut, mode) {
                beep();
                s.settings_window.issues.insert(mode, ShortcutIssue::Conflict(shortcut, other));
                return;
            }
            if let Some(usage) = reserved(shortcut) {
                if !usage.can_be_used_anyway() {
                    beep();
                }
                s.settings_window.issues.insert(mode, ShortcutIssue::Reserved(shortcut, usage));
                return;
            }
            save(s, mode, Some(shortcut), tx);
        }
    }
}

/// "Use Anyway" for a macOS screenshot shortcut.
fn use_anyway(s: &mut Clicke, mode: CaptureMode, tx: &mut Tx) {
    let Some(ShortcutIssue::Reserved(shortcut, usage)) = s.settings_window.issues.get(&mode).cloned() else { return };
    if !usage.can_be_used_anyway() {
        return;
    }
    if let Some(other) = conflicting_owner(s, shortcut, mode) {
        s.settings_window.issues.insert(mode, ShortcutIssue::Conflict(shortcut, other));
        return;
    }
    save(s, mode, Some(shortcut), tx);
}

fn default_hotkey(mode: CaptureMode) -> Hotkey {
    match mode {
        CaptureMode::Area => AppSettings::DEFAULT_AREA_HOTKEY,
        CaptureMode::Window => AppSettings::DEFAULT_WINDOW_HOTKEY,
        CaptureMode::FullScreen => AppSettings::DEFAULT_FULL_SCREEN_HOTKEY,
    }
}

fn uses_defaults(s: &Clicke) -> bool {
    CaptureMode::ALL.into_iter().all(|mode| s.settings.hotkey(mode) == Some(default_hotkey(mode)))
}

fn restore_defaults(s: &mut Clicke, tx: &mut Tx) {
    let mut settings = s.settings.clone();
    for mode in CaptureMode::ALL {
        settings.set_hotkey(mode, Some(default_hotkey(mode)));
    }
    s.settings_window.issues.clear();
    s.set_settings(settings, tx);
}

fn mode_key(mode: CaptureMode) -> &'static str {
    match mode {
        CaptureMode::Area => "shortcut-area",
        CaptureMode::Window => "shortcut-window",
        CaptureMode::FullScreen => "shortcut-full-screen",
    }
}

fn shortcut_row(s: &Clicke, p: &Paint, mode: CaptureMode) -> El {
    let title = tr(mode.title());
    let field = recorder::recorder(s, p, mode_key(mode), &title, s.settings.hotkey(mode), true, move |s, event, tx| record(s, mode, event, tx));
    let mut out = col()
        .key(format!("row-{}", mode_key(mode)))
        .w_full()
        .min_h(48.0)
        .px(14.0)
        .py(10.0)
        .gap(8.0)
        .justify_center()
        .child(row().w_full().min_h(28.0).center_y().justify_between().child(text(title).font(form::BODY).color(p.label)).child(field));
    let issue = s.settings_window.issues.get(&mode).cloned().or_else(|| saved_issue(s, mode));
    if let Some(issue) = issue {
        out = out.child(issue_line(p, "issue", &issue, move |s, tx| use_anyway(s, mode, tx)));
    }
    out
}

pub fn view(s: &Clicke, p: &Paint, cx: &mut Cx<Clicke>) -> El {
    let rows = CaptureMode::ALL.into_iter().map(|mode| shortcut_row(s, p, mode)).collect();
    let can_restore = !(uses_defaults(s) && s.settings_window.issues.is_empty());
    let footer = row()
        .w_full()
        .gap(12.0)
        .items_start()
        .child(
            form::footnote(p, "help", tr("Click a shortcut, then type the new key combination. Press Delete to turn it off, or Escape to cancel."))
                .shrink()
                .grow(1.0),
        )
        .child(form::button(p, "restore", &tr("Restore Defaults"), can_restore, restore_defaults));
    let captures = form::section(p, "captures", None, rows, Some(footer));
    col().key("shortcuts").w_full().child(form::form([captures, crate::tools::settings_section(s, cx)]))
}
