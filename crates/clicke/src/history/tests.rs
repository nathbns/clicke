//! The history with stores in a temporary folder (never the user's history, no threads): a
//! capture is kept, written privately and read back; History off keeps captures for the session;
//! retention, Move to Trash with Undo, the menu, search and the settings' texts.

use std::collections::HashSet;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use clicke_core::image::Bitmap;
use clicke_core::library::layout::{Direction, Filter};
use clicke_core::library::{ItemId, Retention};
use clicke_mac::library_store::{DiskStore, StoreKind};
use rune::{TextEdit, TrayItem, Tx};

use super::*;
use crate::app::Clicke;

/// A folder of its own for a test, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        let path = std::env::temp_dir().join(format!("clicke-history-tests-{}", ItemId::random()));
        std::fs::create_dir_all(&path).expect("a temporary folder");
        Folder(path)
    }

    fn history(&self) -> PathBuf { self.0.join("History.noindex") }
}

impl Drop for Folder {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

/// A Clické whose history lives in `folder`.
fn clicke(folder: &Folder, keeps_history: bool) -> (Clicke, Tx) {
    let mut s = Clicke::new();
    let mut tx = Tx::default();
    s.history.settings.keeps_history = keeps_history;
    s.history.settings.makes_text_searchable = false;
    let persistent = DiskStore::new(folder.history(), StoreKind::Persistent, None);
    let session = DiskStore::new(folder.0.join(format!("{}-{}", std::process::id(), ItemId::random())), StoreKind::Session, None);
    store::start_with(&mut s, persistent, session, false, &mut tx);
    (s, tx)
}

fn image() -> Bitmap {
    let rgba: Vec<u8> = (0..40 * 30).flat_map(|i| [(i % 255) as u8, 90, 160, 255]).collect();
    Bitmap::new(40, 30, 2.0, rgba).expect("an image")
}

fn mode(path: &Path) -> u32 { std::fs::metadata(path).expect("metadata").permissions().mode() & 0o777 }

#[test]
fn a_capture_is_kept_privately_and_read_back() {
    let folder = Folder::new();
    let (mut s, mut tx) = clicke(&folder, true);
    assert_eq!(s.history.storage, StoreKind::Persistent);
    record_capture(&mut s, &image(), Some("com.apple.Safari"), &mut tx);
    let item = s.history.library.items().first().cloned().expect("the capture");
    assert!(s.history.pending.is_empty(), "written");
    assert_eq!(item.source_app.as_deref(), Some("com.apple.Safari"));
    assert_eq!((item.pixel_size.width, item.point_size.width), (40.0, 20.0));
    let file = store::file_path(&s, &item).expect("a file");
    assert!(file.starts_with(folder.history()));
    assert_eq!(mode(&file), 0o600);
    assert_eq!(mode(&folder.history()), 0o700);
    store::save_index_now(&mut s);
    assert!(folder.history().join("Index.json").exists());

    // Another launch reads it back.
    let (again, _) = clicke(&folder, true);
    assert_eq!(again.history.library.items().iter().map(|i| i.id).collect::<Vec<_>>(), vec![item.id]);
}

#[test]
fn history_off_keeps_captures_for_the_session_only() {
    let folder = Folder::new();
    let (mut s, mut tx) = clicke(&folder, false);
    assert_eq!(s.history.storage, StoreKind::Session);
    record_capture(&mut s, &image(), None, &mut tx);
    let item = s.history.library.items().first().cloned().expect("the capture");
    let file = store::file_path(&s, &item).expect("a file");
    assert!(!file.starts_with(folder.history()), "not in the history");
    assert!(!folder.history().join("Index.json").exists());

    // Turned on: the session's captures move into the history.
    let previous = s.history.settings;
    s.history.settings.keeps_history = true;
    store::settings_changed(&mut s, previous, &mut tx);
    assert_eq!(s.history.storage, StoreKind::Persistent);
    let moved = store::file_path(&s, &item).expect("moved");
    assert!(moved.starts_with(folder.history()));
    assert!(moved.exists());
}

#[test]
fn retention_deletes_old_captures_but_never_favorites() {
    let folder = Folder::new();
    let (mut s, mut tx) = clicke(&folder, true);
    for _ in 0..3 {
        record_capture(&mut s, &image(), None, &mut tx);
    }
    let ids: Vec<ItemId> = s.history.library.items().iter().map(|i| i.id).collect();
    let two_days = store::now() - 2.0 * 86_400.0;
    for id in &ids[..2] {
        let mut item = s.history.library.item(*id).cloned().expect("item");
        item.date = two_days;
        s.history.library.replace(item);
    }
    store::set_favorite(&mut s, ids[0], true, &mut tx);
    assert_eq!(store::expired_count(&s, Retention::Day), 1);
    assert_eq!(store::expired_count(&s, Retention::Week), 0);

    let previous = s.history.settings;
    s.history.settings.retention = Retention::Day;
    store::settings_changed(&mut s, previous, &mut tx);
    let left: HashSet<ItemId> = s.history.library.items().iter().map(|i| i.id).collect();
    assert_eq!(left, HashSet::from([ids[0], ids[2]]));
}

#[test]
#[ignore = "uses the user's real Trash; run with --ignored"]
fn move_to_trash_is_undone_and_redone() {
    let folder = Folder::new();
    let (mut s, mut tx) = clicke(&folder, true);
    record_capture(&mut s, &image(), None, &mut tx);
    let item = s.history.library.items()[0].clone();
    let file = store::file_path(&s, &item).expect("a file");
    actions::trash(&mut s, vec![item.id], &mut tx);
    assert!(s.history.library.is_empty());
    assert!(!file.exists());

    assert!(actions::undo(&mut s, &mut tx));
    assert!(s.history.library.contains(item.id));
    assert!(file.exists());
    assert!(actions::redo(&mut s, &mut tx));
    assert!(s.history.library.is_empty());
    // Out of the Trash once more, so the test leaves nothing in the user's Trash.
    assert!(actions::undo(&mut s, &mut tx));
    assert!(!actions::undo(&mut s, &mut tx));
}

#[test]
fn clear_history_removes_everything() {
    let folder = Folder::new();
    let (mut s, mut tx) = clicke(&folder, true);
    record_capture(&mut s, &image(), None, &mut tx);
    let id = s.history.library.items()[0].id;
    store::set_favorite(&mut s, id, true, &mut tx);
    store::clear_history(&mut s, &mut tx);
    assert!(s.history.library.is_empty());
    assert_eq!(s.history.disk_usage, Some(0));
}

#[test]
fn quitting_with_history_off_removes_the_session() {
    let folder = Folder::new();
    let (mut s, mut tx) = clicke(&folder, false);
    record_capture(&mut s, &image(), None, &mut tx);
    let item = s.history.library.items()[0].clone();
    let file = store::file_path(&s, &item).expect("a file");
    assert!(file.exists());
    store::finish(&mut s, &mut tx);
    assert!(!file.exists(), "the session is gone");
}

#[test]
fn the_menu_lists_recent_captures() {
    let mut s = Clicke::new();
    let labels = |items: &[TrayItem]| -> Vec<String> {
        items
            .iter()
            .map(|i| match i {
                TrayItem::Action { label, .. } | TrayItem::Submenu { label, .. } => label.clone(),
                TrayItem::Separator => "—".into(),
                _ => "?".into(),
            })
            .collect()
    };
    let more = menu::more_tools_items(&s);
    assert_eq!(labels(&more), ["Restore Last Capture", "Recent Captures", "—"]);
    let TrayItem::Submenu { items, .. } = &more[1] else { panic!("a submenu") };
    assert_eq!(labels(items), ["No Captures Yet", "—", "Show History"]);
    assert!(matches!(&items[0], TrayItem::Action { enabled: false, .. }));

    scenes::fill(&mut s);
    let more = menu::more_tools_items(&s);
    let TrayItem::Submenu { items, .. } = &more[1] else { panic!("a submenu") };
    assert_eq!(items.len(), 5 + 2);
    assert!(!handle_menu_item(&mut s, "capture.area", &mut Tx::default()));
}

#[test]
fn search_filters_and_selection_move_through_the_grid() {
    let mut s = Clicke::new();
    let mut tx = Tx::default();
    scenes::fill(&mut s);
    browser::library_changed(&mut s, &mut tx);
    browser::rebuild(&mut s);
    let total = s.history.library.items().len();
    assert_eq!(s.history.browser.shown_count, total);
    assert_eq!(s.history.browser.counts.get(&Filter::Favorites), Some(&2));

    // "boarding" is in the flight and in "Onboarding mockup".
    s.history.browser.search = TextEdit::new("boarding".to_string());
    browser::search_changed(&mut s, &mut tx);
    assert_eq!(s.history.browser.shown_count, 2);
    s.history.browser.search = TextEdit::new("gate k32".to_string());
    browser::search_changed(&mut s, &mut tx);
    assert_eq!(s.history.browser.shown_count, 1);
    let found = s.history.browser.shown_ids()[0];
    assert_eq!(s.history.library.item(found).map(|i| i.source_app.as_deref()), Some(Some("com.apple.Safari")));
    browser::clear_search(&mut s, &mut tx);
    assert_eq!(s.history.browser.shown_count, total);

    browser::set_filter(&mut s, Filter::Favorites);
    assert_eq!(s.history.browser.shown_count, 2);
    browser::set_filter(&mut s, Filter::All);

    s.history.browser.columns.set(3);
    browser::move_selection(&mut s, Direction::Right, false, &mut tx);
    let first = s.history.browser.shown_ids()[0];
    assert_eq!(s.history.browser.selection, HashSet::from([first]));
    browser::move_selection(&mut s, Direction::Right, true, &mut tx);
    assert_eq!(s.history.browser.selection.len(), 2);
    browser::select_all(&mut s);
    assert_eq!(s.history.browser.selection.len(), total);
}

#[test]
fn settings_texts() {
    assert_eq!(settings_ui::usage_text(0, Some(3)), "Nothing stored");
    let text = settings_ui::usage_text(1_200_000, Some(1));
    assert!(text.ends_with(" · 1 capture"), "{text}");
    assert!(!settings_ui::usage_text(1_200_000, None).contains('·'));
    let message = settings_ui::retention_message(3, Retention::Week);
    assert_eq!(message, "3 captures older than 1 week will be deleted from this Mac now. Favorites are kept.");
    assert_eq!(format::inflected("^[%lld GIF](inflect: true)", 2), "2 GIFs");
    assert_eq!(format::inflected("^[%lld capture](inflect: true)", 0), "0 captures");
}
