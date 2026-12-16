//! The Settings window, in OpenCode's settings layout: the panes (General, Shortcuts, Notch) in
//! a sidebar on the left, the chosen pane's title and form on the right (a long pane scrolls).
//! Port of `SettingsWindowController`, `SettingsModel` and `SettingsTabViewController`.
//!
//! Not ported yet: the frame autosave (`ClickeSettingsWindow`); the window opens centered.

pub mod capture;
pub mod dock;
pub mod form;
pub mod general;
pub mod glyphs;
pub mod recorder;
pub mod scenes;
pub mod shortcuts;

use std::collections::HashMap;

use clicke_core::capture_settings::CaptureSettings;
use clicke_core::hotkey::{Hotkey, display_key, key_name};
use clicke_core::settings::CaptureMode;
use rune::{Color, Cx, El, Icon, LoginItemStatus, MacWindowOptions, ScrollSpec, SharedWindowSpec, TextStyle, Titlebar, Tx, col, el, icon, row, text};

use crate::app::Clicke;
use crate::i18n::tr;
use form::Paint;

pub const KEY: &str = "settings";
/// The preferences key of the tab the user last chose (`SettingsSelectedTab`).
const SELECTED_TAB_KEY: &str = "SettingsSelectedTab";
/// The window's width: the sidebar and a pane.
pub const WIDTH: f32 = 780.0;
/// The window's height: a longer pane scrolls.
const HEIGHT: f32 = 620.0;
const SIDEBAR_WIDTH: f32 = 200.0;
/// A pane's width, for previews of its sections.
pub const PANE_WIDTH: f32 = WIDTH - SIDEBAR_WIDTH - 1.0;
/// The band at the top of the window that moves it; the traffic lights sit in the sidebar's.
const TITLEBAR: f32 = 52.0;

/// The tabs, in toolbar order. Recording is hidden (`ProFeature.isRecordingOffered`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Pane {
    #[default]
    General,
    Shortcuts,
    Notch,
}

impl Pane {
    pub const ALL: [Pane; 3] = [Pane::General, Pane::Shortcuts, Pane::Notch];

    pub fn id(self) -> &'static str {
        match self {
            Pane::General => "general",
            Pane::Shortcuts => "shortcuts",
            Pane::Notch => "pro.island",
        }
    }

    /// The tab's title, also the window's.
    pub fn title(self) -> String {
        tr(match self {
            Pane::General => "General",
            Pane::Shortcuts => "Shortcuts",
            Pane::Notch => "Notch",
        })
    }

    fn icon(self) -> &'static Icon {
        match self {
            Pane::General => &rune_theme_opencode::icons::SETTINGS_GEAR,
            Pane::Shortcuts => &glyphs::OC_KEYBOARD,
            Pane::Notch => &glyphs::OC_NOTCH,
        }
    }

    /// A pane by id, former ids included: Capture, the edition's sections and the license pane
    /// are in General, Tools in Shortcuts.
    pub fn from_id(id: &str) -> Option<Pane> {
        Some(match id {
            "general" | "capture" | "pro.capture" | "pro.history" | "pro.privacy" | "pro" | "pro.posts" => Pane::General,
            "shortcuts" | "tools" => Pane::Shortcuts,
            "pro.island" => Pane::Notch,
            _ => return None,
        })
    }
}

/// The window's state while it's open (and what it remembers between openings).
pub struct SettingsWindow {
    pub is_open: bool,
    pub pane: Pane,
    /// "Advanced Options" unfolded (`SettingsShowsAdvancedOptions`).
    pub(crate) advanced: bool,
    /// Screen Recording, re-read when the window becomes key.
    pub(crate) has_screen_access: bool,
    /// Whether Clické opens at login, re-read when the window becomes key.
    pub(crate) login_item: Option<LoginItemStatus>,
    /// The volume slider while it's dragged (saved when the drag ends).
    pub(crate) volume_drag: Option<f64>,
    /// The selection, scrolling and pin options (`Pro.Capture`).
    pub(crate) capture: CaptureSettings,
    /// The recorder listening for a shortcut, and the modifiers held so far.
    pub(crate) recording: Option<String>,
    pub(crate) held: u64,
    /// The last recording's problem per capture.
    pub(crate) issues: HashMap<CaptureMode, shortcuts::ShortcutIssue>,
}

impl Default for SettingsWindow {
    fn default() -> SettingsWindow {
        let pane = clicke_mac::prefs::string(SELECTED_TAB_KEY).and_then(|id| Pane::from_id(&id)).unwrap_or_default();
        SettingsWindow {
            is_open: false,
            pane,
            advanced: clicke_mac::prefs::bool(general::ADVANCED_KEY).unwrap_or(false),
            has_screen_access: true,
            login_item: None,
            volume_drag: None,
            capture: CaptureSettings::default(),
            recording: None,
            held: 0,
            issues: HashMap::new(),
        }
    }
}

pub(crate) fn spec(pane: Pane) -> SharedWindowSpec<Clicke> {
    SharedWindowSpec::new(KEY, pane.title(), (WIDTH, HEIGHT), view)
        .min_size((660.0, 420.0))
        .centered()
        .macos_window(MacWindowOptions::default().show_title(false))
        .titlebar(Titlebar::new(TITLEBAR).traffic_lights(18.0, 19.0))
        .on_focus(focused)
        .on_close(closed)
}

/// Opens Settings, or brings it to the front.
pub fn show(s: &mut Clicke, tx: &mut Tx) {
    crate::settings::activate_app();
    if s.settings_window.is_open {
        tx.focus_window(KEY);
        return;
    }
    s.settings_window.is_open = true;
    s.settings_window.issues.clear();
    refresh(s);
    tx.open_shared_window(spec(s.settings_window.pane));
    dock::update(s);
}

/// Opens Settings on a pane. The tab the user last chose stays the one remembered.
pub fn show_pane(s: &mut Clicke, pane: Pane, tx: &mut Tx) {
    s.settings_window.pane = pane;
    show(s, tx);
}

/// The user picked a tab.
fn select(s: &mut Clicke, pane: Pane, tx: &mut Tx) {
    if s.settings_window.pane == pane {
        return;
    }
    recorder::stop(s, tx);
    s.settings_window.pane = pane;
    clicke_mac::prefs::set_string(SELECTED_TAB_KEY, pane.id());
    tx.set_title(pane.title());
}

/// Re-reads what the user changes elsewhere: the permission, the login item, the options other
/// windows write.
pub(crate) fn refresh(s: &mut Clicke) {
    // Scenes show the state they set up.
    if !cfg!(test) && rune::is_headless() {
        return;
    }
    let w = &mut s.settings_window;
    w.has_screen_access = clicke_mac::system::has_screen_recording_access();
    w.capture = clicke_mac::prefs::data(clicke_core::capture_settings::STORAGE_KEY).map(|b| CaptureSettings::decode(&b)).unwrap_or_default();
    general::refresh_login_item(s);
}

/// The window becomes key when it's shown and when the user comes back to it (from System
/// Settings): the only times system statuses are re-read.
fn focused(s: &mut Clicke, focused: bool, tx: &mut Tx) {
    if focused {
        refresh(s);
        // `show_pane` from another window can't title this one: it follows the tab here.
        tx.set_title(s.settings_window.pane.title());
    } else {
        recorder::stop(s, tx);
    }
}

fn closed(s: &mut Clicke, tx: &mut Tx) {
    recorder::stop(s, tx);
    s.settings_window.is_open = false;
    s.settings_window.volume_drag = None;
    dock::update(s);
}

// MARK: - View

fn view(s: &Clicke, cx: &mut Cx<Clicke>) -> El {
    let p = Paint::new(cx);
    let pane = s.settings_window.pane;
    let content = match pane {
        Pane::General => general::view(s, &p, cx),
        Pane::Shortcuts => shortcuts::view(s, &p, cx),
        Pane::Notch => notch_pane(s, &p),
    };
    row()
        .key("settings")
        .w_full()
        .h_full()
        .fill(p.window)
        .child(sidebar(pane, &p))
        .child(el().key("sidebar-edge").w(1.0).h_full().fill(p.section_border).a11y_hidden())
        .child(
            col()
                .key("content")
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .child(header(pane, &p))
                .child(col().key(format!("pane-{}", pane.id())).w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(content)),
        )
}

/// The panes, as OpenCode's settings list them: an icon and a name, the chosen one raised.
fn sidebar(selected: Pane, p: &Paint) -> El {
    let mut tabs = col().key("tabs").w_full().px(10.0).gap(2.0).role("tablist");
    for pane in Pane::ALL {
        let on = pane == selected;
        tabs = tabs.child(
            row()
                .key(pane.id())
                .role("tab")
                .label(pane.title())
                .a11y_selected(on)
                .focusable(true)
                .w_full()
                .h(30.0)
                .px(10.0)
                .gap(10.0)
                .center_y()
                .radius(6.0)
                .fill(if on { p.selected } else { Color::TRANSPARENT })
                .hover(if on { Color::TRANSPARENT } else { p.hover })
                .on_press(move |s: &mut Clicke, tx: &mut Tx| select(s, pane, tx))
                .child(icon(pane.icon(), 16.0).color(if on { p.icon } else { p.icon_muted }).a11y_hidden())
                .child(
                    text(pane.title())
                        .font(if on { form::BODY_BOLD } else { form::BODY })
                        .color(if on { p.label } else { p.secondary })
                        .truncate()
                        .a11y_hidden(),
                ),
        );
    }
    col()
        .key("sidebar")
        .w(SIDEBAR_WIDTH)
        .h_full()
        .child(el().key("sidebar-titlebar").w_full().h(TITLEBAR).window_drag().a11y_hidden())
        .child(tabs)
        .child(el().grow(1.0).w_full().window_drag())
        .child(
            text(format!("Clické {}", version()))
                .key("version")
                .font(TextStyle::new(11.0, 400.0).mono().lh(14.0))
                .color(p.faint)
                .px(20.0)
                .pb(16.0)
                .a11y_hidden(),
        )
}

/// The pane's title, in the band that moves the window.
fn header(pane: Pane, p: &Paint) -> El {
    row()
        .key("header")
        .w_full()
        .h(TITLEBAR + 8.0)
        .px(26.0)
        .pb(14.0)
        .items_end()
        .window_drag()
        .child(text(pane.title()).key("title").font(TextStyle::new(16.0, 600.0).lh(22.0).tracking(-0.2)).color(p.label).role("heading"))
}

/// The running version, read once.
fn version() -> &'static str {
    static VERSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VERSION.get_or_init(crate::updates::current_version)
}

/// Settings ▸ Notch: the island's options.
fn notch_pane(s: &Clicke, p: &Paint) -> El {
    crate::island::settings_pane(s, p)
}

// MARK: - Shared helpers

/// A shortcut as Settings shows it: "⌥⇧4", the letter as the keyboard layout types it.
pub fn hotkey_label(hotkey: Hotkey) -> String {
    hotkey.display(Some(key_label(hotkey.key_code)))
}

/// A key's label: symbols for special keys, the digit for number-row keys (as macOS shows ⇧⌘4
/// even on AZERTY), the letter the current layout types otherwise.
pub fn key_label(key_code: u16) -> String {
    let fallback = display_key(key_code);
    let layout_dependent = fallback.chars().count() == 1 && fallback.is_ascii() && !fallback.chars().all(|c| c.is_ascii_digit());
    if !layout_dependent {
        return fallback;
    }
    key_name(key_code)
        .and_then(|name| name.parse::<rune::Shortcut>().ok())
        .and_then(|shortcut| shortcut.keycaps().pop())
        .unwrap_or(fallback)
}

/// Whether Clické speaks French (dates and prices follow the language).
pub fn is_french() -> bool {
    tr("Cancel") == "Annuler"
}

/// Brings Clické in front of the other apps (it may run without a Dock icon); not in tests.
pub(crate) fn activate_app() {
    if !cfg!(test) {
        clicke_mac::system::activate_app();
    }
}

/// The system alert sound (`NSSound.beep()`), silent in tests.
pub(crate) fn beep() {
    if !cfg!(test) {
        clicke_mac::system::beep();
    }
}

#[cfg(test)]
mod tests;
