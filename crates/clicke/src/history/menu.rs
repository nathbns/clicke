//! The history in the status menu: "Capture History" with the tools pinned at the top, and in
//! More Tools "Restore Last Capture" and Recent Captures (`RecentCapturesMenu`, the history
//! tools of `ProEdition`).
//!
//! Not ported yet: the items' thumbnails and subtitles ("Safari · Screenshot"), the ⌥ alternate
//! "Copy" and the tooltip (the Rust tray items have a title only), and the ⌥⇧H shortcut of
//! Capture History (a tool shortcut in Settings ▸ Shortcuts in Swift).

use clicke_core::image::Bitmap;
use clicke_core::library::{Item, ItemId, ItemKind};
use rune::{TrayItem, Tx};

use super::{format, store};
use crate::app::Clicke;
use crate::capture::Shot;
use crate::i18n::tr;
use crate::toast::{self, Toast};

/// How many captures Recent Captures lists.
const RECENT_COUNT: usize = 5;

mod id {
    pub const SHOW: &str = "history.show";
    pub const RESTORE: &str = "history.restoreLast";
    pub const RECENT: &str = "history.recent:";
    pub const NONE: &str = "history.none";
}

/// "Capture History", after the captures and the pinned tools.
pub fn top_level_items(_s: &Clicke) -> Vec<TrayItem> { vec![TrayItem::action(id::SHOW, tr("Capture History"))] }

/// Puts the history's entries in More Tools as Swift does: "Restore Last Capture" after the
/// tools, then Recent Captures between separators, before the tools on images.
pub fn insert_more_tools_items(s: &Clicke, more: &mut Vec<TrayItem>) {
    let mut entries = more_tools_items(s);
    let on_images = more.iter().position(|i| matches!(i, TrayItem::Submenu { .. })).unwrap_or(more.len());
    let tools_end = if on_images > 0 && matches!(more[on_images - 1], TrayItem::Separator) { on_images - 1 } else { on_images };
    let rest = more.split_off(on_images);
    more.truncate(tools_end);
    more.push(entries.remove(0));
    more.push(TrayItem::Separator);
    more.extend(entries);
    more.extend(rest);
}

/// More Tools' history entries: "Restore Last Capture", then Recent Captures (the five latest,
/// "Show History"), then a separator.
pub fn more_tools_items(s: &Clicke) -> Vec<TrayItem> {
    let now = store::now();
    let mut recent: Vec<TrayItem> = s
        .history
        .library
        .items()
        .iter()
        .take(RECENT_COUNT)
        .map(|item| TrayItem::action(format!("{}{}", id::RECENT, item.id), format::menu_title(item, now)))
        .collect();
    if recent.is_empty() {
        recent.push(TrayItem::Action { id: id::NONE.into(), label: tr("No Captures Yet"), enabled: false });
    }
    recent.push(TrayItem::Separator);
    recent.push(TrayItem::action(id::SHOW, tr("Show History")));
    vec![
        TrayItem::action(id::RESTORE, tr("Restore Last Capture")),
        TrayItem::submenu(tr("Recent Captures"), recent),
        TrayItem::Separator,
    ]
}

/// Handles a history item of the status menu; `false` when `id` isn't one.
pub fn handle_menu_item(s: &mut Clicke, id: &str, tx: &mut Tx) -> bool {
    match id {
        id::SHOW => super::show(s, tx),
        id::RESTORE => restore_last(s, tx),
        id::NONE => {}
        other => {
            let Some(item_id) = other.strip_prefix(id::RECENT).and_then(ItemId::parse) else { return false };
            if let Some(item) = s.history.library.item(item_id).cloned() {
                restore(s, &item, tx);
            }
        }
    }
    true
}

/// Shows the latest screenshot again in its preview card, with its actions.
pub fn restore_last(s: &mut Clicke, tx: &mut Tx) {
    let latest = s.history.library.items().iter().find(|item| item.kind == ItemKind::Screenshot).cloned();
    match latest {
        Some(item) => restore(s, &item, tx),
        None => toast::show(s, tx, Toast { message: tr("No Captures Yet"), icon: "clock.arrow.circlepath", success: false }),
    }
}

/// Shows a capture again in the preview card.
pub(crate) fn restore(s: &mut Clicke, item: &Item, tx: &mut Tx) {
    if item.kind != ItemKind::Screenshot {
        // Not ported yet: recordings and GIFs come back in their own card.
        return;
    }
    let pending = s.history.pending.get(&item.id).cloned();
    let path = store::file_path(s, item);
    let source_app = item.source_app.clone();
    let base_name = item.file_name.rsplit_once('.').map_or(item.file_name.clone(), |(stem, _)| stem.to_string());
    let work = move || {
        let bitmap: Bitmap = match (pending, path) {
            (Some(bitmap), _) => bitmap,
            (None, Some(path)) => clicke_mac::import::load_file(&path).ok()?,
            (None, None) => return None,
        };
        let mut shot = Shot::make(bitmap, source_app)?;
        shot.base_name = base_name;
        Some(shot)
    };
    let done = |s: &mut Clicke, shot: Option<Shot>, tx: &mut Tx| match shot {
        Some(shot) => crate::preview::show(s, shot, tx),
        None => toast::show(s, tx, Toast::error(tr("Couldn’t Open the Screenshot"))),
    };
    match s.handle.clone().filter(|_| !rune::is_headless() && !cfg!(test)) {
        Some(handle) => {
            let _ = rune::task::spawn("clicke history restore", move || {
                let shot = work();
                handle.update(move |s, tx| done(s, shot, tx));
            });
        }
        None => done(s, work(), tx),
    }
}
