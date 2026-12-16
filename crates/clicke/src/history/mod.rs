//! The capture history (Clické Pro's library: `CaptureLibrary`, `ProLibrary`): every capture
//! kept on this Mac and searchable by its text, in the History window; its options in Settings ▸
//! General; Capture History, Recent Captures and Restore Last Capture in the menu bar.
//!
//! The library lives in [`History`]: the items newest first, their recognized text, the captures
//! whose file isn't written yet. Disk work runs on one thread per store, in order (`store`),
//! thumbnails load on threads of their own (`thumbs`), and text is recognized in the background
//! (`indexer`). Tests and headless scenes run without stores (scenes fill the library in memory).
//!
//! Storage follows the Swift app: `~/Library/Application Support/<domain>/History.noindex`, where
//! `<domain>` is the preferences domain (`nat.clicke-.dev` for dev builds), so a dev build never
//! touches the installed app's history. Captures made while History is off are kept in a session
//! folder in the temporary directory until Clické quits.

mod actions;
mod browser;
mod card;
mod format;
mod glyphs;
mod indexer;
mod island;
mod menu;
mod scenes;
mod settings_ui;
mod store;
mod thumbs;
mod window;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use clicke_core::image::Bitmap;
use clicke_core::library::{ItemId, Library, Settings};
use clicke_mac::library_store::StoreKind;
use rune::{PowerEvent, QuitCleanup, Tx};

use crate::app::Clicke;

pub use menu::{handle_menu_item, insert_more_tools_items, top_level_items};
pub use scenes::SCENES;
pub use settings_ui::section as settings_section;
pub use window::show;
pub(crate) use island::{add_to_shelf, shelf_action, shelf_items};
/// The History window's key, and its content for a window that embeds the library (the Studio).
#[allow(unused_imports)] // For the Studio (editor area), which may embed the library.
pub use window::{KEY, library_view};

/// The history's state: the library, its storage, the window's browser.
pub struct History {
    /// "Keep a history", how long, text search (`Pro.Library`).
    pub(crate) settings: Settings,
    pub(crate) library: Library,
    /// Where new captures go: the history on disk, or this session's folder.
    pub(crate) storage: StoreKind,
    /// The history is being read: it can't be saved yet, nor cleaned up.
    pub(crate) is_loading: bool,
    /// The stores, from launch on (`None` in tests and headless scenes until set up).
    pub(crate) stores: Option<store::Stores>,
    /// Captures whose file isn't written yet.
    pub(crate) pending: HashMap<ItemId, Bitmap>,
    pub(crate) thumbs: thumbs::Thumbs,
    pub(crate) indexer: indexer::Indexer,
    pub(crate) browser: browser::Browser,
    /// Bytes the history takes on disk; `None` until measured.
    pub(crate) disk_usage: Option<u64>,
    pub(crate) is_clearing: bool,
    pub(crate) saves: store::Saves,
    /// Undo and Redo of Move to Trash.
    pub(crate) undo: actions::Undo,
    /// The History window is open.
    pub(crate) is_open: bool,
}

impl Default for History {
    /// No disk work: the stores are set up by [`start`].
    fn default() -> History {
        let settings = clicke_mac::prefs::data(Settings::STORAGE_KEY).map(|b| Settings::decode(&b)).unwrap_or_default();
        History {
            settings,
            library: Library::default(),
            storage: StoreKind::Session,
            is_loading: false,
            stores: None,
            pending: HashMap::new(),
            thumbs: thumbs::Thumbs::default(),
            indexer: indexer::Indexer::default(),
            browser: browser::Browser::default(),
            disk_usage: None,
            is_clearing: false,
            saves: store::Saves::default(),
            undo: actions::Undo::default(),
            is_open: false,
        }
    }
}

/// Opens the history and starts its cleanup (once Clické may be used, `ProLibrary.start`).
pub fn start(s: &mut Clicke, tx: &mut Tx) {
    store::start(s, tx);
}

/// `capture::FinishedHook`: a capture made by the user just finished; keep it.
pub fn record_capture(s: &mut Clicke, image: &Bitmap, source_app: Option<&str>, tx: &mut Tx) {
    store::add(s, image.clone(), source_app.map(str::to_string), tx);
}

/// `App::on_quit_cleanup`: writes what's pending and removes the session's folder.
pub fn quit_cleanup(s: &mut Clicke, cleanup: QuitCleanup, tx: &mut Tx) {
    store::quit(s, cleanup, tx);
}

/// `App::on_power`: after the Mac wakes, expired captures go.
pub fn power_changed(s: &mut Clicke, event: PowerEvent, tx: &mut Tx) {
    if matches!(event, PowerEvent::DidWake { .. }) {
        store::apply_retention(s, tx);
    }
}

/// Saves new settings and applies them (`LibrarySettings.current`, then `settingsDidChange`).
pub(crate) fn set_settings(s: &mut Clicke, settings: Settings, tx: &mut Tx) {
    if settings == s.history.settings {
        return;
    }
    let previous = std::mem::replace(&mut s.history.settings, settings);
    clicke_mac::prefs::set_data(Settings::STORAGE_KEY, &settings.encode());
    store::settings_changed(s, previous, tx);
}

/// Call after the library changed: the window, the menu and the counts follow.
pub(crate) fn changed(s: &mut Clicke, tx: &mut Tx) {
    browser::library_changed(s, tx);
    crate::tray::refresh(s);
}
