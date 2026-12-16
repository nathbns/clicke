//! The history on disk (`CaptureLibraryTests`, `LibraryRecoveryTests`), in temporary folders.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use clicke_core::image::Bitmap;
use clicke_core::library::{IndexFile, Item, ItemId, ItemKind, Size};
use clicke_core::style::ExportFormat;

use super::*;

/// A temporary folder removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("clicke-library-{name}-{}-{}", std::process::id(), ItemId::random()));
        Folder(path)
    }

    fn store(&self) -> DiskStore { DiskStore::new(self.0.join("History.noindex"), StoreKind::Persistent, None) }
}

impl Drop for Folder {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

/// A 40 × 30 PNG at 144 DPI (a 20 × 15 pt Retina capture).
fn png() -> Vec<u8> {
    let rgba: Vec<u8> = (0..40 * 30).flat_map(|i| [(i % 251) as u8, 90, 200, 255]).collect();
    crate::imageio::encode(&Bitmap::new(40, 30, 2.0, rgba).unwrap(), ExportFormat::Png, 1.0).unwrap()
}

fn screenshot(date: f64, name: &str) -> Item { screenshot_item(ItemId::random(), date, name.into(), &png(), Size::new(20.0, 15.0), Some("com.apple.Safari".into())) }

fn folders(store: &DiskStore) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(store.items_dir()).map(|e| e.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
    names.sort();
    names
}

fn mode(path: &Path) -> u32 { fs::metadata(path).unwrap().permissions().mode() & 0o777 }

#[test]
fn history_round_trips_across_launches() {
    let folder = Folder::new("roundtrip");
    let mut store = folder.store();
    let mut item = screenshot(1_790_000_000.0, "Clické 2026-10-26 at 10.12.03.png");
    item.is_favorite = true;
    assert!(store.write_file(&png(), &item));
    store.sync_favorite_marker(true, item.id);
    store.write_index(std::slice::from_ref(&item));
    store.write_texts(&BTreeMap::from([(item.id, "Hello history".to_string())]));

    let loaded = folder.store().load(true);
    assert_eq!(loaded.items, vec![item.clone()]);
    assert!(!loaded.needs_save);
    assert_eq!(loaded.items[0].pixel_size, Size::new(40.0, 30.0));
    assert_eq!(loaded.texts.get(&item.id).map(String::as_str), Some("Hello history"));
    let path = store.file_path(&item);
    assert_eq!(path.file_name().unwrap().to_string_lossy(), item.file_name);
    assert_eq!(fs::read(&path).unwrap(), png());
}

#[test]
fn history_folder_and_files_are_private() {
    let folder = Folder::new("private");
    let mut store = folder.store();
    let item = screenshot(1.0, "a.png");
    assert!(store.write_file(&png(), &item));
    store.write_index(std::slice::from_ref(&item));
    store.write_texts(&BTreeMap::from([(item.id, "secret".to_string())]));
    assert_eq!(mode(store.root()), 0o700);
    assert_eq!(mode(&store.items_dir()), 0o700);
    assert_eq!(mode(&store.folder(item.id)), 0o700);
    assert_eq!(mode(&store.file_path(&item)), 0o600);
    assert_eq!(mode(&store.index_path()), 0o600);
    assert_eq!(mode(&store.text_index_path()), 0o600);
    assert!(system::is_excluded_from_backup(store.root()));
    assert!(store.root().to_string_lossy().ends_with("History.noindex"));
}

#[test]
fn removing_deletes_files() {
    let folder = Folder::new("remove");
    let mut store = folder.store();
    let (first, second) = (screenshot(2.0, "first.png"), screenshot(1.0, "second.png"));
    assert!(store.write_file(&png(), &first) && store.write_file(&png(), &second));
    store.write_thumbnail(b"thumb", first.id);
    assert_eq!(folders(&store).len(), 2);
    store.remove(&[first.id]);
    store.write_index(std::slice::from_ref(&second));
    assert_eq!(folders(&store), [second.id.to_string()]);
    assert!(!store.thumbnail_path(first.id).exists());
    assert_eq!(folder.store().load(true).items, vec![second]);
}

#[test]
fn damaged_index_is_rebuilt_from_the_files() {
    let folder = Folder::new("damaged");
    let mut store = folder.store();
    let item = screenshot(1.0, "Shot.png");
    assert!(store.write_file(&png(), &item));
    fs::write(store.index_path(), b"{ not json").unwrap();

    let loaded = folder.store().load(true);
    assert_eq!(loaded.items.len(), 1);
    let rebuilt = &loaded.items[0];
    assert_eq!(rebuilt.id, item.id);
    assert_eq!(rebuilt.kind, ItemKind::Screenshot);
    assert_eq!(rebuilt.pixel_size, Size::new(40.0, 30.0));
    assert_eq!(rebuilt.point_size, Size::new(20.0, 15.0));
    assert!(loaded.needs_save);
    assert_eq!(loaded.adopted, [item.id]);
    assert!(store.root().join("Index.damaged.json").exists());
}

#[test]
fn entries_without_files_are_dropped_and_stray_files_adopted() {
    let folder = Folder::new("stray");
    let mut store = folder.store();
    let kept = screenshot(3.0, "kept.png");
    let gone = screenshot(2.0, "gone.png");
    assert!(store.write_file(&png(), &kept));
    store.write_index(&[kept.clone(), gone.clone()]);
    // A file whose entry never made it to the index (a crash).
    let stray = ItemId::random();
    fs::create_dir_all(store.folder(stray)).unwrap();
    fs::write(store.folder(stray).join("Stray.png"), png()).unwrap();
    // Junk that isn't an item.
    fs::create_dir_all(store.items_dir().join("not-an-item")).unwrap();
    let empty = ItemId::random();
    fs::create_dir_all(store.folder(empty)).unwrap();

    let loaded = folder.store().load(true);
    let mut ids: Vec<ItemId> = loaded.items.iter().map(|i| i.id).collect();
    ids.sort();
    let mut expected = vec![kept.id, stray];
    expected.sort();
    assert_eq!(ids, expected);
    assert_eq!(loaded.items.iter().find(|i| i.id == stray).unwrap().file_name, "Stray.png");
    assert!(loaded.needs_save);
    assert!(!store.folder(empty).exists());
}

#[test]
fn favorites_survive_a_lost_index() {
    let folder = Folder::new("favorites");
    let mut store = folder.store();
    let (mut favorite, plain) = (screenshot(2.0, "fav.png"), screenshot(1.0, "plain.png"));
    favorite.is_favorite = true;
    assert!(store.write_file(&png(), &favorite) && store.write_file(&png(), &plain));
    store.sync_favorite_marker(true, favorite.id);
    // Never taken for the capture itself.
    assert_eq!(super::main_file(&store.folder(favorite.id)).unwrap().file_name().unwrap().to_string_lossy(), "fav.png");

    let loaded = folder.store().load(true);
    assert!(loaded.items.iter().find(|i| i.id == favorite.id).unwrap().is_favorite);
    assert!(!loaded.items.iter().find(|i| i.id == plain.id).unwrap().is_favorite);
    assert_eq!(loaded.adopted.len(), 2);

    store.sync_favorite_marker(false, favorite.id);
    assert!(!store.favorite_marker(favorite.id).exists());
}

#[test]
fn thumbnails_are_never_written_for_removed_items_or_stores() {
    let folder = Folder::new("thumbs");
    let mut store = folder.store();
    let item = screenshot(1.0, "a.png");
    assert!(store.write_file(&[0], &item));
    store.write_thumbnail(b"thumb", item.id);
    assert!(store.thumbnail_path(item.id).exists());
    store.remove(&[item.id]);
    // A thumbnail decoded before the removal arrives after it.
    store.write_thumbnail(b"thumb", item.id);
    assert!(!store.thumbnail_path(item.id).exists());
    // Nor recreates a store that was removed.
    store.remove_root();
    store.write_thumbnail(b"thumb", item.id);
    assert!(!store.root().exists());
}

#[test]
fn session_items_move_into_the_history() {
    let folder = Folder::new("session");
    let mut session = DiskStore::new(folder.0.join("session"), StoreKind::Session, None);
    let mut history = folder.store();
    let item = screenshot(1.0, "a.png");
    assert!(session.write_file(&png(), &item));
    session.write_thumbnail(b"thumb", item.id);
    assert!(history.import(&item, session.root()));
    assert!(folders(&session).is_empty());
    assert_eq!(folders(&history), [item.id.to_string()]);
    assert!(history.thumbnail_path(item.id).exists());
    history.merge_into_index(std::slice::from_ref(&item));
    assert_eq!(IndexFile::decode(&fs::read(history.index_path()).unwrap()).unwrap().items, vec![item]);
    // Quitting deletes the session's captures.
    session.remove_root();
    assert!(!session.root().exists());
}

#[test]
fn clearing_deletes_everything_but_the_folder() {
    let folder = Folder::new("clear");
    let mut store = folder.store();
    let mut favorite = screenshot(1.0, "a.png");
    favorite.is_favorite = true;
    assert!(store.write_file(&png(), &favorite));
    store.write_index(std::slice::from_ref(&favorite));
    store.write_texts(&BTreeMap::from([(favorite.id, "text".to_string())]));
    store.remove_everything();
    assert!(folders(&store).is_empty());
    assert!(!store.index_path().exists() && !store.text_index_path().exists());
    assert!(store.root().exists());
    assert!(folder.store().load(true).items.is_empty());
}

#[test]
fn text_search_off_deletes_the_stored_text() {
    let folder = Folder::new("text-off");
    let mut store = folder.store();
    let item = screenshot(1.0, "a.png");
    assert!(store.write_file(&png(), &item));
    store.write_index(std::slice::from_ref(&item));
    store.write_texts(&BTreeMap::from([(item.id, "private".to_string())]));
    let loaded = folder.store().load(false);
    assert!(loaded.texts.is_empty());
    assert!(!store.text_index_path().exists());
}

#[test]
fn history_moves_out_of_the_old_folder() {
    let folder = Folder::new("legacy");
    let legacy = folder.0.join("History");
    let mut old = DiskStore::new(legacy.clone(), StoreKind::Persistent, None);
    let item = screenshot(1.0, "a.png");
    assert!(old.write_file(&png(), &item));
    old.write_index(std::slice::from_ref(&item));
    let mut store = DiskStore::new(folder.0.join("History.noindex"), StoreKind::Persistent, Some(legacy.clone()));
    assert_eq!(store.load(true).items, vec![item]);
    assert!(!legacy.exists());
}

#[test]
fn trashed_items_can_be_put_back() {
    let folder = Folder::new("trash");
    let mut store = folder.store();
    let item = screenshot(1.0, &format!("Clické trash test {}.png", ItemId::random()));
    assert!(store.write_file(&png(), &item));
    let Some(trashed) = store.trash(&item) else { return eprintln!("no Trash on this host") };
    assert!(trashed.exists());
    assert!(!store.folder(item.id).exists());
    assert!(store.restore(&item, &trashed));
    assert!(!trashed.exists());
    assert_eq!(fs::read(store.file_path(&item)).unwrap(), png());
}

#[test]
fn stale_sessions_are_removed() {
    let folder = Folder::new("sessions");
    let current = folder.0.join(format!("{}-{}", std::process::id(), ItemId::random()));
    let stale = folder.0.join(format!("999999-{}", ItemId::random()));
    let other = folder.0.join("unrelated");
    for path in [&current, &stale, &other] {
        fs::create_dir_all(path).unwrap();
    }
    remove_stale_sessions(&current);
    assert!(current.exists() && other.exists());
    assert!(!stale.exists());
}

#[test]
fn locations_follow_the_preferences_domain() {
    let root = persistent_root("nat.clicke-.dev");
    assert!(root.ends_with("Library/Application Support/nat.clicke-.dev/History.noindex"));
    assert_eq!(legacy_root("nat.clicke-.dev").parent(), root.parent());
    assert!(make_session_root("nat.clicke-.dev").starts_with(sessions_parent("nat.clicke-.dev")));
}

#[test]
fn disk_usage_counts_the_files() {
    let folder = Folder::new("usage");
    let mut store = folder.store();
    assert_eq!(disk_usage(store.root()), 0);
    assert!(store.write_file(&png(), &screenshot(1.0, "a.png")));
    assert!(disk_usage(store.root()) >= png().len() as u64);
}
