//! What the History window and the menu do with captures (`HistoryActions`): open in the
//! editor, copy, copy their text, save copies, favorites, Move to Trash (with Undo and Redo), the
//! tools, and the context menu.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use clicke_core::image::Bitmap;
use clicke_core::library::layout::{self, CardAction, Tool};
use clicke_core::library::{Item, ItemId, ItemKind, safe_file_name};
use clicke_mac::library_store::system;
use rune::{AppHandle, FileDialogOptions, PointerPress, PopupItem, PopupMenu, Tx};

use super::browser::{self, selected_items};
use super::store::{self, Trashed};
use crate::app::Clicke;
use crate::i18n::{tr, trf};
use crate::toast::{self, Toast};

/// Undo and Redo of Move to Trash.
#[derive(Default)]
pub(crate) struct Undo {
    undo: Vec<Vec<Trashed>>,
    redo: Vec<Vec<ItemId>>,
}

/// Background work reports back through the handle; tests and scenes run it inline.
fn worker(s: &Clicke) -> Option<AppHandle<Clicke>> { s.handle.clone().filter(|_| !rune::is_headless() && !cfg!(test)) }

/// Runs `work` off the UI thread, then `done` with its result.
fn off_thread<T: Send + 'static>(
    s: &mut Clicke,
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(&mut Clicke, T, &mut Tx) + Send + 'static,
    tx: &mut Tx,
) {
    match worker(s) {
        Some(handle) => {
            let _ = rune::task::spawn("clicke history action", move || {
                let result = work();
                handle.update(move |s, tx| done(s, result, tx));
            });
        }
        None => done(s, work(), tx),
    }
}

/// Where a capture's pixels are: its bitmap until its file is written.
enum Data {
    Bitmap(Bitmap),
    File(PathBuf),
}

fn data(s: &Clicke, item: &Item) -> Option<Data> {
    match s.history.pending.get(&item.id) {
        Some(bitmap) => Some(Data::Bitmap(bitmap.clone())),
        None => store::file_path(s, item).map(Data::File),
    }
}

fn show_error(s: &mut Clicke, message: &str, tx: &mut Tx) { toast::show(s, tx, Toast::error(tr(message))); }

fn show_copied(s: &mut Clicke, tx: &mut Tx) { toast::show(s, tx, Toast::success(tr("Copied to Clipboard"), "doc.on.clipboard.fill")); }

// MARK: - Opening

/// Opens items in the editor: the screenshots (several as layers of one image).
pub(crate) fn open(s: &mut Clicke, items: &[Item], tx: &mut Tx) {
    let refs: Vec<&Item> = items.iter().collect();
    let (screenshots, recording) = layout::opening_plan(&refs);
    if recording.is_some() {
        // Not ported yet: recordings and GIFs open in the recording editor (not offered).
        return;
    }
    let sources: Vec<Data> = screenshots.iter().filter_map(|item| data(s, item)).collect();
    if sources.is_empty() {
        return;
    }
    let work = move || {
        sources
            .into_iter()
            .filter_map(|source| match source {
                Data::Bitmap(bitmap) => clicke_mac::import::prepare(bitmap).ok(),
                Data::File(path) => clicke_mac::import::load_file(&path).ok(),
            })
            .collect::<Vec<Bitmap>>()
    };
    off_thread(s, work, |s, images, tx| {
        if images.is_empty() {
            show_error(s, "Couldn’t Open the Screenshot", tx);
            return;
        }
        for image in images {
            crate::editor::open_image(s, image, tx);
        }
    }, tx);
}

// MARK: - Copying

/// One screenshot is copied as an image; anything else as files.
pub(crate) fn copy(s: &mut Clicke, items: &[Item], tx: &mut Tx) {
    if let [item] = items
        && item.kind == ItemKind::Screenshot
    {
        let Some(source) = data(s, item) else {
            show_error(s, "Couldn’t Copy the Screenshot", tx);
            return;
        };
        let work = move || match source {
            Data::Bitmap(bitmap) => clicke_mac::pasteboard::write_image(&bitmap),
            Data::File(path) => std::fs::read(&path).is_ok_and(|png| clicke_mac::pasteboard::write_png(&png, None)),
        };
        off_thread(s, work, |s, copied, tx| if copied { show_copied(s, tx) } else { show_error(s, "Couldn’t Copy the Screenshot", tx) }, tx);
        return;
    }
    // The clipboard is only replaced when there's a file to put on it.
    let paths: Vec<PathBuf> = items.iter().filter_map(|item| store::file_path(s, item)).collect();
    if system::copy_files(&paths) {
        show_copied(s, tx);
    } else {
        show_error(s, "Couldn’t Copy", tx);
    }
}

/// Copies the text read in a screenshot.
pub(crate) fn copy_text(s: &mut Clicke, item: &Item, tx: &mut Tx) {
    let Some(text) = s.history.library.text(item.id).filter(|t| !t.is_empty()).map(|t| t.to_string()) else { return };
    if clicke_mac::pasteboard::write_text(&text) {
        show_copied(s, tx);
    }
}

// MARK: - Saving

/// Asks where to save copies: a file name for one item, a folder for several.
pub(crate) fn save(s: &mut Clicke, items: &[Item], tx: &mut Tx) {
    match items {
        [] => {}
        [item] => save_one(s, item.clone(), tx),
        several => save_several(s, several.to_vec(), tx),
    }
}

fn save_one(s: &mut Clicke, item: Item, tx: &mut Tx) {
    if !s.history.library.contains(item.id) {
        show_error(s, "Couldn’t Save the Capture", tx);
        return;
    }
    let name = safe_file_name(&item.file_name, item.kind);
    let extension = clicke_core::library::item::path_extension(&name).to_string();
    let mut options = FileDialogOptions {
        directory: Some(crate::settings::general::save_folder(s)),
        file_name: Some(item.file_name.clone()),
        ..FileDialogOptions::default()
    };
    if !extension.is_empty() {
        options = options.filter(extension.to_uppercase(), &[extension.as_str()]);
    }
    tx.save_file(options, move |s: &mut Clicke, answer, tx| {
        let Ok(Some(destination)) = answer else { return };
        let Some(source) = store::file_path(s, &item) else {
            show_error(s, "Couldn’t Save the Capture", tx);
            return;
        };
        copy_files(s, vec![(source, destination)], true, 1, tx);
    });
}

fn save_several(s: &mut Clicke, items: Vec<Item>, tx: &mut Tx) {
    let message = format_choose_folder(items.len());
    let options = FileDialogOptions {
        directory: Some(crate::settings::general::save_folder(s)),
        confirm_label: Some(tr("Save")),
        message: Some(message),
        ..FileDialogOptions::default()
    };
    tx.open_folder(options, move |s: &mut Clicke, answer, tx| {
        let Ok(Some(folder)) = answer else { return };
        let expected = items.len();
        let pairs: Vec<(PathBuf, PathBuf)> = items
            .iter()
            .filter_map(|item| Some((store::file_path(s, item)?, folder.join(safe_file_name(&item.file_name, item.kind)))))
            .collect();
        copy_files(s, pairs, false, expected, tx);
    });
}

/// "Choose a folder for the 3 captures."
fn format_choose_folder(count: usize) -> String {
    super::format::inflect("Choose a folder for the ^[%lld capture](inflect: true).", count, &[&count])
}

/// Copies files (never over another unless asked: "name (2).png"…), then confirms.
fn copy_files(s: &mut Clicke, pairs: Vec<(PathBuf, PathBuf)>, replacing: bool, expected: usize, tx: &mut Tx) {
    let work = move || pairs.iter().filter_map(|(source, destination)| copy_file(source, destination, replacing)).collect::<Vec<PathBuf>>();
    off_thread(s, work, move |s, saved, tx| {
        match saved.first().and_then(|p| p.parent()) {
            Some(folder) if saved.len() == expected => {
                let name = clicke_mac::workspace::display_name(&folder.to_string_lossy());
                toast::show(s, tx, Toast::success(trf("Saved to “%@”", &[&name]), "checkmark.circle.fill"));
            }
            _ => show_error(s, "Couldn’t Save the Capture", tx),
        }
    }, tx);
}

fn copy_file(source: &Path, destination: &Path, replacing: bool) -> Option<PathBuf> {
    let mut target = destination.to_path_buf();
    if replacing {
        let _ = std::fs::remove_file(&target);
    } else {
        let base = destination.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let extension = destination.extension().map(|s| s.to_string_lossy().into_owned());
        let mut attempt = 2;
        while target.exists() && attempt < 10_000 {
            let name = match &extension {
                Some(ext) => format!("{base} ({attempt}).{ext}"),
                None => format!("{base} ({attempt})"),
            };
            target = destination.with_file_name(name);
            attempt += 1;
        }
    }
    match std::fs::copy(source, &target) {
        // A copy saved by the user is theirs: the usual permissions, not the history's.
        Ok(_) => {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o644));
            Some(target)
        }
        Err(error) => {
            eprintln!("clické: couldn't save a copy: {error}");
            None
        }
    }
}

/// Shows the capture's file in the Finder.
pub(crate) fn reveal(s: &mut Clicke, item: &Item, tx: &mut Tx) {
    if let Some(path) = store::file_path(s, item) {
        let _ = tx.reveal_path(path);
    }
}

// MARK: - Favorites and the Trash

/// Stars the items, or unstars them when they all are.
pub(crate) fn toggle_favorite(s: &mut Clicke, items: &[Item], tx: &mut Tx) {
    let favorite = !items.iter().all(|i| i.is_favorite);
    for item in items {
        store::set_favorite(s, item.id, favorite, tx);
    }
}

/// Moves the items' files to the Trash; Undo puts them back.
pub(crate) fn trash(s: &mut Clicke, ids: Vec<ItemId>, tx: &mut Tx) {
    store::move_to_trash(s, &ids, |s, trashed, _| {
        if !trashed.is_empty() {
            s.history.undo.undo.push(trashed);
            s.history.undo.redo.clear();
        }
    }, tx);
}

/// ⌘Z: the last Move to Trash is undone.
pub(crate) fn undo(s: &mut Clicke, tx: &mut Tx) -> bool {
    let Some(trashed) = s.history.undo.undo.pop() else { return false };
    s.history.undo.redo.push(trashed.iter().map(|t| t.item.id).collect());
    store::restore(s, trashed, tx);
    true
}

/// ⇧⌘Z: moves them to the Trash again.
pub(crate) fn redo(s: &mut Clicke, tx: &mut Tx) -> bool {
    let Some(ids) = s.history.undo.redo.pop() else { return false };
    store::move_to_trash(s, &ids, |s, trashed, _| {
        if !trashed.is_empty() {
            s.history.undo.undo.push(trashed);
        }
    }, tx);
    true
}

// MARK: - Tools

/// Annotate, Pin and Post, when this build has them (`HistoryTool.isAvailable`).
pub(crate) fn available_tools() -> Vec<Tool> {
    let ids: HashSet<&'static str> = crate::tools::descriptors().iter().map(|d| d.id).collect();
    Tool::ALL.into_iter().filter(|tool| ids.contains(tool.id())).collect()
}

/// Hands a screenshot to a tool.
pub(crate) fn run_tool(s: &mut Clicke, tool: Tool, item: &Item, tx: &mut Tx) {
    if item.kind != ItemKind::Screenshot {
        return;
    }
    let Some(source) = data(s, item) else { return };
    let work = move || match source {
        Data::Bitmap(bitmap) => Some(bitmap),
        Data::File(path) => clicke_mac::imageio::decode_file(&path).ok(),
    };
    off_thread(s, work, move |s, image, tx| match image {
        Some(image) => crate::tools::run_on_image(s, tool.id(), image, tx),
        None => show_error(s, "Couldn’t Open the Screenshot", tx),
    }, tx);
}

// MARK: - Performing

/// A button of a card (on that card, or the selection when the card is part of it) or of the
/// selection's bar.
pub(crate) fn perform(s: &mut Clicke, action: CardAction, targets: Vec<Item>, tx: &mut Tx) {
    let Some(first) = targets.first().cloned() else { return };
    match action {
        CardAction::Copy => copy(s, &targets, tx),
        CardAction::Open => open(s, &targets, tx),
        CardAction::Tool(tool) => run_tool(s, tool, &first, tx),
        CardAction::Save => save(s, &targets, tx),
        CardAction::ToggleFavorite => toggle_favorite(s, &targets, tx),
        CardAction::Trash => trash(s, targets.iter().map(|i| i.id).collect(), tx),
    }
}

/// A card's own button: the card, or the whole selection when it's part of a larger one.
pub(crate) fn card_targets(s: &Clicke, id: ItemId) -> Vec<Item> {
    let b = &s.history.browser;
    if b.selection.contains(&id) && b.selection.len() > 1 {
        selected_items(s)
    } else {
        s.history.library.item(id).cloned().into_iter().collect()
    }
}

// MARK: - Context Menu

/// Right-click on a card: it's selected unless it's part of the selection, then the menu acts
/// on the selection. Copy · Copy Text · Save… · Show in Finder · Edit · tools, favorites, then
/// Move to Trash.
pub(crate) fn context_menu(s: &mut Clicke, id: ItemId, at: PointerPress, tx: &mut Tx) {
    browser::select_for_action(s, id);
    let items = selected_items(s);
    let Some(first) = items.first().cloned() else { return };
    let single = items.len() == 1;
    // Not ported yet: Quick Look (the system preview panel) comes first in the Swift menu.
    let mut menu = PopupMenu::new().item(PopupItem::new("copy", tr(CardAction::Copy.title())).symbol(CardAction::Copy.symbol()));
    let has_text = single && first.kind == ItemKind::Screenshot && s.history.library.text(first.id).is_some_and(|t| !t.is_empty());
    if has_text {
        menu = menu.item(PopupItem::new("copy-text", tr("Copy Text")).symbol("text.viewfinder"));
    }
    menu = menu.item(PopupItem::new("save", tr(CardAction::Save.title())).symbol(CardAction::Save.symbol()));
    if single {
        menu = menu.item(PopupItem::new("reveal", tr("Show in Finder")).symbol("folder"));
    }
    let has_screenshot = items.iter().any(|i| i.kind == ItemKind::Screenshot);
    if has_screenshot || single {
        let kind = if has_screenshot { ItemKind::Screenshot } else { first.kind };
        menu = menu.item(PopupItem::new("open", tr(CardAction::Open.title())).symbol(CardAction::Open.symbol_for(kind)));
    }
    if single && first.kind == ItemKind::Screenshot {
        for tool in available_tools() {
            menu = menu.item(PopupItem::new(format!("tool:{}", tool.id()), tr(tool.title())).symbol(tool.symbol()));
        }
    }
    let all_favorites = items.iter().all(|i| i.is_favorite);
    let (favorite_title, favorite_symbol) = if all_favorites { ("Remove from Favorites", "star.slash") } else { ("Add to Favorites", "star") };
    menu = menu
        .separator()
        .item(PopupItem::new("favorite", tr(favorite_title)).symbol(favorite_symbol))
        .separator()
        .item(PopupItem::new("trash", tr(CardAction::Trash.title())).symbol(CardAction::Trash.symbol()));
    tx.popup_menu(menu, at, move |s: &mut Clicke, pick: Option<&str>, tx: &mut Tx| {
        let Some(pick) = pick else { return };
        let items = selected_items(s);
        let Some(first) = items.first().cloned() else { return };
        match pick {
            "copy" => copy(s, &items, tx),
            "copy-text" => copy_text(s, &first, tx),
            "save" => save(s, &items, tx),
            "reveal" => reveal(s, &first, tx),
            "open" => open(s, &items, tx),
            "favorite" => toggle_favorite(s, &items, tx),
            "trash" => trash(s, items.iter().map(|i| i.id).collect(), tx),
            other => {
                if let Some(tool) = other.strip_prefix("tool:").and_then(|id| Tool::ALL.into_iter().find(|t| t.id() == id)) {
                    run_tool(s, tool, &first, tx);
                }
            }
        }
    });
}
