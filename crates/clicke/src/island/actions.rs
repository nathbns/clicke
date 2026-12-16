//! What the island's buttons do in the app (ports `IslandActions`): the capture card's Copy ·
//! Save… · Edit · tools, the quick captures, the drop targets, the shelf and activities. Also
//! what the island offers in this build (its quick captures, tools and drop targets).

use std::path::PathBuf;

use clicke_core::island::logic::tool_ids;
use clicke_core::island::{ActionStyle, IslandLayout};
use clicke_core::settings::CaptureMode;
use clicke_core::tools::ToolDescriptor;

use super::overlay::{CardTool, DropAction, DropTarget, HomeModel, QuickAction, QuickItem};
use crate::app::Clicke;
use crate::capture::{self, Shot};
use crate::i18n::tr;
use crate::settings::hotkey_label;
use crate::toast::{self, Toast};

/// An action of the capture card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CardAction {
    Copy,
    Save,
    /// Save to “Desktop” (the Settings folder).
    SaveToFolder,
    Edit,
    Tool(&'static str),
    Close,
}

/// An action on a shelf item, for the library to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShelfAction {
    QuickLook,
    Copy,
    Save,
    Edit,
    Tool(&'static str),
    MoveToTrash,
}

// MARK: - What This Build Offers

fn descriptor(id: &str) -> Option<ToolDescriptor> {
    crate::tools::descriptors().into_iter().find(|d| d.id == id)
}

/// A tool's name as the island shows it: its own, without the menu's ellipsis.
fn tool_title(descriptor: &ToolDescriptor) -> String {
    let title = tr(descriptor.title);
    title.strip_suffix('…').map(str::to_string).unwrap_or(title)
}

fn tool_shortcut(s: &Clicke, descriptor: &ToolDescriptor) -> Option<String> {
    s.tools.settings.hotkey(descriptor.id, descriptor.default_hotkey).map(hotkey_label)
}

/// The tools of `ids` this build has, as quick captures.
fn tool_items(s: &Clicke, ids: &[&str]) -> Vec<QuickItem> {
    ids.iter()
        .filter_map(|id| descriptor(id))
        .map(|d| QuickItem {
            id: d.id.to_string(),
            title: tool_title(&d),
            symbol: d.symbol.to_string(),
            shortcut: tool_shortcut(s, &d),
            action: QuickAction::Tool(d.id.to_string()),
        })
        .collect()
}

/// The home panel: Area · Window · Screen · Text, then the tools (Scroll; recording isn't in
/// this build), the shelf from the library.
pub(super) fn home_model(s: &Clicke) -> HomeModel {
    let capture = |id: &str, mode: CaptureMode, symbol: &str| QuickItem {
        id: id.to_string(),
        title: tr(mode.title()),
        symbol: symbol.to_string(),
        shortcut: s.settings.hotkey(mode).map(hotkey_label),
        action: QuickAction::Capture(mode),
    };
    let mut captures = vec![
        capture("area", CaptureMode::Area, "rectangle.dashed"),
        capture("window", CaptureMode::Window, "macwindow"),
        capture("screen", CaptureMode::FullScreen, "display"),
    ];
    captures.extend(tool_items(s, &[tool_ids::CAPTURE_TEXT]));
    let tools = tool_items(s, &[tool_ids::SCROLLING_CAPTURE]);
    let shelf: Vec<_> = s.island.hooks.shelf_items.map(|items| items(s)).unwrap_or_default().into_iter().take(usize::try_from(s.island.settings.shelf_item_count()).unwrap_or(0)).collect();
    let history = (s.island.hooks.show_history.is_some() && !shelf.is_empty())
        .then(|| descriptor(tool_ids::HISTORY).and_then(|d| tool_shortcut(s, &d)));
    HomeModel { captures, tools, history, area_shortcut: s.settings.hotkey(CaptureMode::Area).map(hotkey_label), shelf }
}

/// Annotate · Pin · Post, when this build has them.
pub(super) fn card_tools() -> Vec<CardTool> {
    [(tool_ids::ANNOTATE, ActionStyle::Annotate), (tool_ids::PIN, ActionStyle::Pin), (tool_ids::POST, ActionStyle::Post)]
        .into_iter()
        .filter_map(|(id, style)| descriptor(id).map(|d| CardTool { style, id, menu_title: tool_title(&d) }))
        .collect()
}

/// Where dropped images can go, in order: the shelf (with the library), Edit, then the tools.
pub(super) fn drop_targets(s: &Clicke) -> Vec<DropTarget> {
    let mut targets = Vec::new();
    if s.island.hooks.add_to_shelf.is_some() {
        targets.push(DropTarget { action: DropAction::Shelf, title: tr("Shelf"), symbol: "tray.and.arrow.down" });
    }
    targets.push(DropTarget { action: DropAction::Edit, title: tr(ActionStyle::Edit.title()), symbol: ActionStyle::Edit.symbol_name() });
    for (id, style) in [(tool_ids::ANNOTATE, ActionStyle::Annotate), (tool_ids::PIN, ActionStyle::Pin)] {
        if descriptor(id).is_some() {
            targets.push(DropTarget { action: DropAction::Tool(id), title: tr(style.title()), symbol: style.symbol_name() });
        }
    }
    targets.truncate(IslandLayout::MAXIMUM_DROP_TARGETS);
    targets
}

// MARK: - Capture Card

/// Writes the PNG handed to drop targets, off the UI thread.
pub(super) fn write_drag_file(s: &Clicke, display: u32, card: u64, shot: &Shot) {
    let png = shot.png.clone();
    let name = shot.file_name();
    let app = s.handle().clone();
    let spawned = rune::task::spawn("island-drag-file", move || match clicke_mac::capture::write_drag_file(&png, &name) {
        Ok(path) => app.update(move |s, _| {
            super::with_island(s, display, move |v, _| {
                if let Some(card) = v.card.as_mut().filter(|c| c.id == card) {
                    card.drag_file = Some(path);
                }
            });
        }),
        Err(error) => eprintln!("clické: couldn't write the capture for dragging: {error}"),
    });
    if let Err(error) = spawned {
        eprintln!("clické: couldn't write the capture for dragging: {error}");
    }
}

/// Card `card` of the island on `display` asks for `action`.
pub(crate) fn card_action(s: &mut Clicke, display: u32, card: u64, action: CardAction, tx: &mut rune::Tx) {
    let Some(shot) = s.island.shots.iter().find(|(id, _, _)| *id == card).map(|(_, _, shot)| shot.clone()) else { return };
    match action {
        CardAction::Copy => {
            forget(s, card);
            if capture::copy_to_clipboard(&shot) {
                toast::show(s, tx, Toast::success(tr("Copied to Clipboard"), "doc.on.clipboard.fill"));
            } else {
                toast::show(s, tx, Toast::error(tr("Couldn’t Copy")));
            }
        }
        CardAction::Save => capture::present_save_panel(s, &shot, tx, move |s, saved, _| end_busy(s, display, card, saved)),
        CardAction::SaveToFolder => {
            let saved = capture::save_to_default_folder(s, &shot, tx);
            end_busy(s, display, card, saved);
        }
        CardAction::Edit => {
            forget(s, card);
            crate::editor::open_image(s, shot.bitmap, tx);
        }
        CardAction::Tool(id) => {
            forget(s, card);
            crate::tools::run_on_image(s, id, shot.bitmap, tx);
        }
        CardAction::Close => forget(s, card),
    }
}

/// A Save panel or a save ended: the card goes if it saved, else stays.
fn end_busy(s: &mut Clicke, display: u32, card: u64, saved: bool) {
    if saved {
        forget(s, card);
    }
    super::with_island(s, display, move |v, tx| {
        v.set_busy(false, tx);
        if saved && v.card.as_ref().is_some_and(|c| c.id == card) {
            v.dismiss_card(tx);
        }
    });
}

fn forget(s: &mut Clicke, card: u64) {
    s.island.shots.retain(|(id, _, _)| *id != card);
}

// MARK: - Home

/// A quick capture, once the island has closed.
pub(crate) fn run_quick_action(s: &mut Clicke, action: QuickAction, tx: &mut rune::Tx) {
    match action {
        QuickAction::Capture(mode) => s.capture(mode, tx),
        QuickAction::Tool(id) => crate::tools::run(s, &id, crate::tools::Input::Capture, tx),
    }
}

/// "Capture History" in the strip.
pub(crate) fn show_history(s: &mut Clicke, tx: &mut rune::Tx) {
    if let Some(show) = s.island.hooks.show_history {
        show(s, tx);
    }
}

/// An action on a shelf item, for the library.
pub(crate) fn shelf_action(s: &mut Clicke, id: &str, action: ShelfAction, tx: &mut rune::Tx) {
    if let Some(run) = s.island.hooks.shelf_action {
        run(s, id, action, tx);
    }
}

/// A button of the activity `activity`.
pub(crate) fn activity_action(s: &mut Clicke, activity: u64, action: &str, tx: &mut rune::Tx) {
    if let Some((_, handler)) = s.island.handlers.iter().find(|(id, _)| *id == activity).copied() {
        handler(s, action, tx);
    }
}

// MARK: - Drops

/// Image files dropped on a target.
pub(crate) fn drop_files(s: &mut Clicke, action: DropAction, paths: Vec<PathBuf>, tx: &mut rune::Tx) {
    match action {
        DropAction::Shelf => {
            let added = s.island.hooks.add_to_shelf.is_some_and(|add| add(s, &paths, tx));
            if added {
                toast::show(s, tx, Toast::success(tr("Added to the Shelf"), "tray.and.arrow.down.fill"));
            } else {
                toast::show(s, tx, Toast::error(tr("Couldn’t Add the Image")));
            }
        }
        DropAction::Edit => crate::editor::open_files(s, &paths, tx),
        DropAction::Tool(id) => {
            let Some(path) = paths.first().cloned() else { return };
            let app = s.handle().clone();
            let spawned = rune::task::spawn("island-drop", move || {
                let image = clicke_mac::imageio::decode_file(&path);
                app.update(move |s, tx| match image {
                    Ok(image) => crate::tools::run_on_image(s, id, image, tx),
                    Err(_) => toast::show(s, tx, Toast::error(tr("Couldn’t Open the Image"))),
                });
            });
            if let Err(error) = spawned {
                eprintln!("clické: couldn't open the dropped image: {error}");
            }
        }
    }
}
