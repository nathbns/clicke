//! The menu bar item and its menu.

use std::sync::{Arc, Mutex};

use clicke_core::settings::CaptureMode;
use rune::{Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};

use crate::app::Clicke;
use crate::i18n::tr;
use crate::{editor, history, onboarding, settings, tools, updates};

/// The live status item (dropping it removes it from the menu bar).
#[derive(Clone, Default)]
pub struct TraySlot(Arc<Mutex<Option<Tray>>>);

impl TraySlot {
    fn with(&self, f: impl FnOnce(&Tray)) {
        if let Ok(guard) = self.0.lock() && let Some(tray) = guard.as_ref() {
            f(tray);
        }
    }
}

const ICON: &[u8] = include_bytes!("../assets/menubar.png");

fn icon() -> TrayIcon {
    TrayIcon::from_png(ICON).map(|i| i.template(true)).unwrap_or_else(|_| TrayIcon::rgba(1, 1, vec![0, 0, 0, 0]))
}

/// Menu item ids.
mod id {
    pub const AREA: &str = "capture.area";
    pub const WINDOW: &str = "capture.window";
    pub const FULL_SCREEN: &str = "capture.fullScreen";
    pub const OPEN_IMAGE: &str = "image.open";
    pub const CLIPBOARD: &str = "image.clipboard";
    pub const LAST: &str = "image.last";
    pub const EDITOR: &str = "editor.show";
    pub const SETTINGS: &str = "settings";
    pub const REPLAY_ONBOARDING: &str = "debug.replayOnboarding";
    pub const REPLAY_TOUR: &str = "debug.replayEditorTour";
    pub const QUIT: &str = "quit";
}

fn capture_item(s: &Clicke, mode: CaptureMode, item_id: &str) -> TrayItem {
    let item = TrayItem::action(item_id, tr(mode.title()));
    match s.settings.hotkey(mode).and_then(|h| h.accelerator()).and_then(|a| a.parse().ok()) {
        Some(shortcut) => item.key_equivalent(shortcut),
        None => item,
    }
}

/// The menu for the current state (shortcuts shown next to the captures).
fn menu(s: &Clicke) -> Vec<TrayItem> {
    let (mut top_tools, mut more) = tools::menu_items(s);
    top_tools.extend(history::top_level_items(s));
    history::insert_more_tools_items(s, &mut more);
    more.extend([
        TrayItem::action(id::OPEN_IMAGE, tr("Open Image…")),
        TrayItem::action(id::CLIPBOARD, tr("Edit Clipboard Image")),
        TrayItem::Action { id: id::LAST.into(), label: tr("Edit Last Screenshot"), enabled: s.capture.last.is_some() },
        updates::menu_item(s),
    ]);
    let mut items = vec![
        capture_item(s, CaptureMode::Area, id::AREA),
        capture_item(s, CaptureMode::Window, id::WINDOW),
        capture_item(s, CaptureMode::FullScreen, id::FULL_SCREEN),
    ];
    items.extend(top_tools);
    items.extend(crate::pin::menu_items(s));
    items.push(TrayItem::Separator);
    if s.editor.is_open {
        items.push(TrayItem::action(id::EDITOR, tr("Show Editor")));
    }
    items.push(TrayItem::submenu(tr("More Tools"), more));
    items.push(TrayItem::Separator);
    // Not localized on purpose, in every build: testers replay the welcome guide.
    let tour_enabled = s.editor.is_open || s.capture.last.is_some();
    items.push(TrayItem::submenu("Debug", vec![
        TrayItem::action(id::REPLAY_ONBOARDING, "Replay Onboarding"),
        TrayItem::Action { id: id::REPLAY_TOUR.into(), label: "Replay Editor Tour".into(), enabled: tour_enabled },
    ]));
    items.extend(updates::footer_item(s));
    items.push(TrayItem::action(id::SETTINGS, tr("Settings…")));
    items.push(TrayItem::action(id::QUIT, crate::i18n::trf("Quit %@", &[&"Clické"])));
    items
}

/// Puts the item in the menu bar.
pub fn install(s: &mut Clicke) {
    let handle = s.handle().clone();
    let spec = TraySpec::new("nat.clicke-", "Clické", icon()).tooltip("Clické").menu(menu(s));
    let result = Tray::new(spec, move |event| {
        let TrayEvent::Menu(item) = event else { return };
        handle.update(move |s, tx| match item.as_str() {
            id::AREA => s.capture(CaptureMode::Area, tx),
            id::WINDOW => s.capture(CaptureMode::Window, tx),
            id::FULL_SCREEN => s.capture(CaptureMode::FullScreen, tx),
            id::OPEN_IMAGE => editor::present_open_panel(s, tx),
            id::CLIPBOARD => editor::open_clipboard_image(s, tx),
            id::LAST => editor::open_last_capture(s, tx),
            id::EDITOR => editor::show(s, tx),
            id::SETTINGS => settings::show(s, tx),
            id::REPLAY_ONBOARDING => onboarding::replay(s, tx),
            id::REPLAY_TOUR => onboarding::replay_tour(s, tx),
            id::QUIT => tx.quit(),
            other => {
                if !updates::handle_menu_item(s, other) && !crate::pin::handle_menu_item(s, other, tx) && !history::handle_menu_item(s, other, tx) {
                    tools::handle_menu_item(s, other, tx);
                }
            }
        });
    });
    match result {
        Ok(tray) => {
            if let Ok(mut slot) = s.tray.0.lock() {
                *slot = Some(tray);
            }
        }
        Err(err) => eprintln!("clické: no menu bar item: {err}"),
    }
}

/// Rebuilds the menu (after settings, a capture, the editor opening or closing).
pub fn refresh(s: &Clicke) {
    let items = menu(s);
    s.tray.with(|t| t.set_menu(items));
}
