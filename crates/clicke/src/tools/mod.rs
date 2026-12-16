//! Tools run on a capture or an image: Capture Text (OCR) and Scan QR Code, with their HUD and
//! result panels, menu items, global shortcuts and Settings rows.
//!
//! - `registry`: the tools of this build and what runs them;
//! - `engine`: input (capture, clipboard, last screenshot, an image), runs off the UI thread,
//!   one run per tool, progress after 400 ms, results;
//! - `hud`: the floating result bar at the bottom of the screen;
//! - `panels`: the text and codes panels;
//! - `shortcuts`, `settings`: the tools' shortcuts and their part of Settings ▸ Shortcuts.

mod codes;
mod demo;
mod engine;
mod glyphs;
mod hud;
mod panels;
mod registry;
mod results;
mod settings;
mod shortcuts;

use std::collections::BTreeMap;

use clicke_core::image::Bitmap;
use clicke_core::tool_settings::{STORAGE_KEY, ToolSettings};
use clicke_core::tools::ToolDescriptor;
use clicke_core::tools::menu::{Group, status_menu};
use rune::{App, Cx, El, OverlayHandle, ShortcutId, TrayItem, Tx};
use rune_kit::ShortcutRecorderState;

use crate::app::Clicke;
use crate::i18n::tr;

pub use engine::Input;

/// The tools' state, in `Clicke::tools`.
pub struct Tools {
    /// A tool is running.
    pub busy: bool,
    /// Stored as JSON under `ToolSettings`, like the Swift app.
    pub settings: ToolSettings,
    hud: hud::Hud,
    panel: Option<OverlayHandle<panels::PanelOverlay>>,
    jobs: BTreeMap<u64, engine::Job>,
    next_job: u64,
    shortcut_ids: Vec<ShortcutId>,
    /// Tools whose shortcut isn't active (taken by a capture, an earlier tool or another app).
    inactive_shortcuts: Vec<&'static str>,
    /// A tool's shortcut recorder is listening: the tools' shortcuts are off.
    recording: bool,
    recorders: BTreeMap<&'static str, ShortcutRecorderState>,
    /// Why the last recording of a row wasn't saved.
    recording_issues: BTreeMap<&'static str, String>,
}

impl Default for Tools {
    fn default() -> Tools {
        Tools {
            busy: false,
            settings: clicke_mac::prefs::data(STORAGE_KEY).map(|d| ToolSettings::decode(&d)).unwrap_or_default(),
            hud: hud::Hud::default(),
            panel: None,
            jobs: BTreeMap::new(),
            next_job: 0,
            shortcut_ids: Vec::new(),
            inactive_shortcuts: Vec::new(),
            recording: false,
            recorders: BTreeMap::new(),
            recording_issues: BTreeMap::new(),
        }
    }
}

/// Adds the HUD and the result panel to the app (headless runs show them with `--window "Tool
/// HUD"` or `--window "Tool Panel"`), lets Esc be a shortcut while a run's progress shows, and
/// registers the tools' shortcuts once the app runs. Call before `run`.
pub fn register(app: App<Clicke>) -> App<Clicke> {
    let mut app = app.allow_unmodified_shortcuts();
    let handle = app.handle();
    let hud = app.overlay(hud::spec(), hud::HudOverlay { view: None, app: Some(handle.clone()) });
    let panel = app.overlay(panels::spec(), panels::PanelOverlay::new(handle.clone()));
    let demo = std::env::args().any(|a| a == "--tool-demo");
    handle.update(move |s, tx| {
        s.tools.hud.overlay = Some(hud);
        s.tools.panel = Some(panel);
        shortcuts::apply(s, tx);
        crate::tray::refresh(s);
        // The barcode model's first use takes over a second: load it now. Contact and event
        // files handed to Contacts and Calendar by an earlier launch are removed.
        let _ = rune::task::spawn_background("tool-prewarm", || {
            clicke_mac::vision::prewarm_barcodes();
            clicke_mac::handoff::remove_handoff_files();
        });
        if demo {
            demo::run(s, tx);
        }
    });
    app
}

/// The tools of this build, in menu order (for the editor and the preview).
#[allow(dead_code)] // Called by the editor and preview areas.
pub fn descriptors() -> Vec<ToolDescriptor> { registry::descriptors() }

/// Runs tool `id` on `input` (the editor and the preview pass `Input::Image`).
#[allow(dead_code)] // Called by the editor and preview areas.
pub fn run(s: &mut Clicke, id: &str, input: Input, tx: &mut Tx) { engine::invoke(s, id, input, tx); }

/// Runs tool `id` on `image`.
#[allow(dead_code)] // Called by the editor and preview areas.
pub fn run_on_image(s: &mut Clicke, id: &str, image: Bitmap, tx: &mut Tx) { engine::invoke(s, id, Input::Image(image), tx); }

/// A short message in the tools' bar ("No Text Found"); errors stay longer.
#[allow(dead_code)] // Called by the editor and preview areas.
pub fn show_message(s: &mut Clicke, message: String, symbol: &'static str, is_error: bool, tx: &mut Tx) {
    hud::show_message(s, message, symbol, is_error, tx);
}

/// Saves new tool settings and re-applies what depends on them (shortcuts, the status menu).
pub fn set_settings(s: &mut Clicke, new: ToolSettings, tx: &mut Tx) {
    if new == s.tools.settings {
        return;
    }
    s.tools.settings = new;
    clicke_mac::prefs::set_data(STORAGE_KEY, &s.tools.settings.encode());
    shortcuts::apply(s, tx);
    crate::tray::refresh(s);
}

/// Registers the tools' shortcuts again: call after the capture shortcuts change (they win a
/// conflict) or come back after a recorder.
#[allow(dead_code)] // Called by the capture shortcuts (`crate::shortcuts::apply`).
pub fn apply_shortcuts(s: &mut Clicke, tx: &mut Tx) { shortcuts::apply(s, tx); }

// MARK: - Status menu

mod id {
    pub const CAPTURE: &str = "tool:";
    pub const CLIPBOARD: &str = "tool.clipboard:";
    pub const LAST: &str = "tool.last:";
    pub const HEADER: &str = "tool.header:";
}

/// The tools' rows in the status menu: the top-level ones (after the captures), then More
/// Tools' entries (`tray.rs` adds its own after them).
pub fn menu_items(s: &Clicke) -> (Vec<TrayItem>, Vec<TrayItem>) {
    let descriptors = registry::descriptors();
    let Some(menu) = status_menu(&descriptors, &s.tools.settings) else { return (Vec::new(), Vec::new()) };
    let top = menu.top_level.iter().map(|d| item(s, id::CAPTURE, d, true)).collect();
    let mut more = grouped_items(s, &menu.more_tools, id::CAPTURE, true);
    if !more.is_empty() {
        more.push(TrayItem::Separator);
    }
    // Always enabled: the menu isn't rebuilt when the clipboard changes; without an image the
    // bar says "No Image on the Clipboard".
    more.push(TrayItem::submenu(tr("On Clipboard Image"), grouped_items(s, &menu.image_tools, id::CLIPBOARD, false)));
    more.push(TrayItem::Submenu {
        label: tr("On Last Screenshot"),
        enabled: s.capture.last.is_some(),
        items: grouped_items(s, &menu.image_tools, id::LAST, false),
    });
    more.push(TrayItem::Separator);
    (top, more)
}

/// Items by category, with a header per category when there's more than one.
fn grouped_items(s: &Clicke, groups: &[Group], prefix: &str, shortcuts: bool) -> Vec<TrayItem> {
    let mut items = Vec::new();
    for group in groups {
        if let Some(category) = group.header {
            items.push(TrayItem::Action { id: format!("{}{}", id::HEADER, category.title()), label: tr(category.title()), enabled: false });
        }
        items.extend(group.tools.iter().map(|d| item(s, prefix, d, shortcuts)));
    }
    items
}

fn item(s: &Clicke, prefix: &str, descriptor: &ToolDescriptor, shows_shortcut: bool) -> TrayItem {
    let item = TrayItem::action(format!("{prefix}{}", descriptor.id), tr(descriptor.title));
    // Only a shortcut that's registered.
    let active = shows_shortcut && !s.tools.inactive_shortcuts.contains(&descriptor.id) && !s.tools.shortcut_ids.is_empty();
    let shortcut = clicke_core::tools::shortcuts::shortcut(&s.tools.settings, descriptor).filter(|_| active).and_then(shortcuts::shortcut_of);
    match shortcut {
        Some(shortcut) => item.key_equivalent(shortcut),
        None => item,
    }
}

/// Runs the tool behind a status menu item id. `false` when the id isn't a tool's.
pub fn handle_menu_item(s: &mut Clicke, id: &str, tx: &mut Tx) -> bool {
    let (tool, input) = if let Some(tool) = id.strip_prefix(id::CLIPBOARD) {
        (tool, Input::Clipboard)
    } else if let Some(tool) = id.strip_prefix(id::LAST) {
        (tool, Input::LastCapture)
    } else if let Some(tool) = id.strip_prefix(id::CAPTURE) {
        (tool, Input::Capture)
    } else {
        return id.starts_with(id::HEADER);
    };
    engine::invoke(s, tool, input, tx);
    true
}

/// The tools' part of Settings ▸ Shortcuts: each tool's shortcut and place in the menu bar, the
/// capture sound, and "Restore Defaults".
#[allow(dead_code)] // Embedded by Settings ▸ Shortcuts (settings area).
pub fn settings_section(s: &Clicke, cx: &mut Cx<Clicke>) -> El { settings::section(s, cx) }
