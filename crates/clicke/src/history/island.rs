//! The notch island's shelf is the history (`IslandHomeView`'s shelf and `IslandItemActions` in
//! Swift): its latest items, what their buttons do, and the images dropped on it.

use std::path::PathBuf;

use clicke_core::library::layout::Tool;
use clicke_core::library::{ItemId, ItemKind};
use rune::Tx;

use super::{actions, format, store, thumbs};
use crate::app::Clicke;
use crate::i18n::trf;
use crate::island::{ShelfAction, ShelfItem};

/// The latest captures, newest first, with their thumbnail (drawn once loaded).
pub(crate) fn shelf_items(s: &Clicke) -> Vec<ShelfItem> {
    s.history
        .library
        .items()
        .iter()
        .take(usize::try_from(crate::island::settings(s).shelf_item_count()).unwrap_or(0))
        .map(|item| {
            let time = format::time(item.date);
            let title = match item.kind {
                ItemKind::Screenshot => trf("Screenshot, %@", &[&time]),
                ItemKind::Recording => trf("Recording, %@", &[&time]),
                ItemKind::Gif => trf("GIF, %@", &[&time]),
            };
            let detail = (item.kind == ItemKind::Screenshot && item.pixel_size.width > 0.0)
                .then(|| format!("{} × {}", item.pixel_size.width as i64, item.pixel_size.height as i64));
            ShelfItem {
                id: item.id.to_string(),
                thumbnail: Some(thumbs::pixels(s, item)),
                title,
                detail,
                badge: (item.kind == ItemKind::Gif).then(|| "GIF".to_string()),
                file: store::file_path(s, item),
            }
        })
        .collect()
}

/// A shelf card's button or click.
pub(crate) fn shelf_action(s: &mut Clicke, id: &str, action: ShelfAction, tx: &mut Tx) {
    let Some(item) = ItemId::parse(id).and_then(|id| s.history.library.item(id).cloned()) else { return };
    match action {
        // Not ported yet: Quick Look (no panel API); the card opens in the editor instead.
        ShelfAction::QuickLook | ShelfAction::Edit => actions::open(s, &[item], tx),
        ShelfAction::Copy => actions::copy(s, &[item], tx),
        ShelfAction::Save => actions::save(s, &[item], tx),
        ShelfAction::MoveToTrash => actions::trash(s, vec![item.id], tx),
        ShelfAction::Tool(tool) => {
            if let Some(tool) = Tool::ALL.into_iter().find(|t| t.id() == tool) {
                actions::run_tool(s, tool, &item, tx);
            }
        }
    }
}

/// Images dropped on the shelf join the history as screenshots. `false` when none could be read.
// Not ported yet: animated GIFs are kept as their first frame (Swift keeps the GIF).
pub(crate) fn add_to_shelf(s: &mut Clicke, paths: &[PathBuf], tx: &mut Tx) -> bool {
    let mut added = false;
    for path in paths {
        if let Ok(image) = clicke_mac::imageio::decode_file(path) {
            added |= store::add(s, image, None, tx).is_some();
        }
    }
    added
}
