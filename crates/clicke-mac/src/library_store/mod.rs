//! The capture history on disk (`LibraryDiskStore`): one folder of captures, the persistent
//! history in Application Support or a session's folder in the temporary directory.
//!
//! ```text
//! <root>/Index.json            the items (clicke_core::library::IndexFile)
//! <root>/TextIndex.json        recognized text, for search (TextIndexFile)
//! <root>/Items/<id>/<name>     each file as captured, under its own name (readable when dragged)
//! <root>/Items/<id>/.favorite  a favorite (kept with the file, should the index be lost)
//! <root>/Thumbnails/<id>.thumbnail
//! ```
//!
//! Every method is blocking: the app runs each store's work on one thread, in the order it was
//! asked for, so the index is always written after the files it lists. The root and every folder
//! are private to the user (0700), every file too (0600); the history is excluded from backups
//! and from Spotlight (its folder name ends in `.noindex`).
//!
//! The persistent root is derived from the preferences domain (`prefs::domain()`): a dev build
//! (`nat.clicke-.dev`) never reads or writes the history of the installed app.

pub mod media;
pub mod system;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use clicke_core::library::{IndexFile, Item, ItemId, ItemKind, Size, TextIndexFile, safe_file_name};

/// Where a store keeps its captures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreKind {
    /// On this Mac between launches.
    Persistent,
    /// Until Clické quits.
    Session,
}

/// What a store found on disk.
#[derive(Clone, Debug, Default)]
pub struct Loaded {
    /// Newest first, every one with its file.
    pub items: Vec<Item>,
    /// Recognized text of screenshots, by item.
    pub texts: BTreeMap<ItemId, String>,
    /// The index on disk doesn't match `items` (entries dropped, files found again, damaged
    /// file…): it must be written again.
    pub needs_save: bool,
    /// Videos found without complete information (their size and duration must still be read).
    pub incomplete_videos: Vec<ItemId>,
    /// Items listed again from their files (the index was damaged, or skipped their entry):
    /// their date comes from the file, so the automatic cleanup leaves them alone this time.
    pub adopted: Vec<ItemId>,
}

// MARK: - Locations

/// `~/Library/Application Support/<domain>`.
fn support_folder(domain: &str) -> PathBuf {
    let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("/tmp"), PathBuf::from);
    home.join("Library/Application Support").join(domain)
}

/// `~/Library/Application Support/<domain>/History.noindex`: Spotlight never indexes a folder
/// named `….noindex`, so captures and their text stay out of search results.
pub fn persistent_root(domain: &str) -> PathBuf { support_folder(domain).join("History.noindex") }

/// Where the first builds kept the history (`…/History`, indexed by Spotlight).
pub fn legacy_root(domain: &str) -> PathBuf { support_folder(domain).join("History") }

/// Where the sessions of every run keep their captures (emptied at launch and quit).
pub fn sessions_parent(domain: &str) -> PathBuf { std::env::temp_dir().join(format!("{domain}.Library")) }

/// A new folder for this run's session, named after the process so another running copy of
/// Clické never removes it.
pub fn make_session_root(domain: &str) -> PathBuf { sessions_parent(domain).join(format!("{}-{}", std::process::id(), ItemId::random())) }

/// Removes the session folders other runs left behind (a crash, or a quit that couldn't clean
/// up), next to `current`. Folders of processes still running are left alone.
pub fn remove_stale_sessions(current: &Path) {
    let Some(parent) = current.parent() else { return };
    let Ok(entries) = fs::read_dir(parent) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path == current {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let Some((pid, uuid)) = name.split_once('-') else { continue };
        let (Ok(pid), Some(_)) = (pid.parse::<i32>(), ItemId::parse(uuid)) else { continue };
        if system::process_is_running(pid) {
            continue;
        }
        let _ = fs::remove_dir_all(&path);
    }
}

/// Space used on disk by the folder at `root`, in bytes (allocated blocks, as Finder counts).
pub fn disk_usage(root: &Path) -> u64 {
    fn walk(path: &Path, total: &mut u64) {
        let Ok(entries) = fs::read_dir(path) else { return };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                walk(&entry.path(), total);
            } else if meta.is_file() {
                *total += meta.blocks() * 512;
            }
        }
    }
    let mut total = 0;
    walk(root, &mut total);
    total
}

/// Size of a file, in bytes.
pub fn file_size(path: &Path) -> Option<i64> { fs::metadata(path).ok().map(|m| m.len() as i64) }

/// Writes `bytes` readable by the user only, atomically (a temporary file, then a rename).
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let temporary = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let result = (|| {
        let mut file = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_data()?;
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn create_private_dir(path: &Path) -> std::io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

// MARK: - Store

/// One folder of captures. See the module docs.
#[derive(Debug)]
pub struct DiskStore {
    root: PathBuf,
    kind: StoreKind,
    /// Where an earlier build kept this store: moved to `root` before it's first used.
    legacy_root: Option<PathBuf>,
    is_prepared: bool,
}

impl DiskStore {
    pub fn new(root: PathBuf, kind: StoreKind, legacy_root: Option<PathBuf>) -> DiskStore { DiskStore { root, kind, legacy_root, is_prepared: false } }

    pub fn root(&self) -> &Path { &self.root }

    pub fn kind(&self) -> StoreKind { self.kind }

    pub fn index_path(&self) -> PathBuf { self.root.join("Index.json") }

    pub fn text_index_path(&self) -> PathBuf { self.root.join("TextIndex.json") }

    pub fn items_dir(&self) -> PathBuf { self.root.join("Items") }

    pub fn thumbnails_dir(&self) -> PathBuf { self.root.join("Thumbnails") }

    pub fn folder(&self, id: ItemId) -> PathBuf { folder_in(&self.root, id) }

    /// The item's file, named like the capture ("Clické 2026-10-26 at 10.12.03.png").
    pub fn file_path(&self, item: &Item) -> PathBuf { file_in(&self.root, item) }

    pub fn thumbnail_path(&self, id: ItemId) -> PathBuf { thumbnail_in(&self.root, id) }

    /// An empty file next to a favorite's file (hidden: it's never taken for the capture).
    pub fn favorite_marker(&self, id: ItemId) -> PathBuf { self.folder(id).join(".favorite") }

    // MARK: Loading

    /// Reads the index and checks it against the files: entries without a file are dropped,
    /// files without an entry (a crash between the two writes) are listed again, a damaged index
    /// is set aside and rebuilt from the files. Without `reads_texts` ("Make text searchable" is
    /// off), the stored text is deleted rather than read.
    pub fn load(&mut self, reads_texts: bool) -> Loaded {
        self.prepare();
        let mut result = Loaded::default();

        let mut indexed = Vec::new();
        if let Ok(bytes) = fs::read(self.index_path()) {
            if let Some(file) = IndexFile::decode(&bytes) {
                indexed = file.items;
                result.needs_save = file.skipped > 0;
            } else {
                // Damaged: set aside and rebuilt from the files.
                let damaged = self.root.join("Index.damaged.json");
                let _ = fs::remove_file(&damaged);
                let _ = fs::rename(self.index_path(), &damaged);
                result.needs_save = true;
            }
        }

        let mut folders: HashMap<ItemId, PathBuf> = HashMap::new();
        if let Ok(entries) = fs::read_dir(self.items_dir()) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if !name.starts_with('.')
                    && let Some(id) = ItemId::parse(&name)
                {
                    folders.insert(id, entry.path());
                }
            }
        }

        let mut kept = Vec::new();
        let mut seen = HashSet::new();
        for mut item in indexed {
            let Some(folder) = folders.get(&item.id).filter(|_| seen.insert(item.id)) else {
                result.needs_save = true;
                continue;
            };
            if !self.file_path(&item).exists() {
                // Renamed by hand: keep the folder's file.
                let Some(file) = main_file(folder) else {
                    result.needs_save = true;
                    continue;
                };
                item.file_name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                result.needs_save = true;
            }
            if item.file_size.is_none() {
                item.file_size = file_size(&self.file_path(&item));
                result.needs_save = true;
            }
            if item.kind == ItemKind::Recording && (item.pixel_size.is_zero() || item.duration.is_none()) {
                result.incomplete_videos.push(item.id);
            }
            self.sync_favorite_marker(item.is_favorite, item.id);
            kept.push(item);
        }

        for (id, folder) in &folders {
            if seen.contains(id) {
                continue;
            }
            let Some(file) = main_file(folder) else {
                let _ = fs::remove_dir_all(folder);
                continue;
            };
            let Some(item) = self.adopted_item(*id, &file) else { continue };
            if item.kind == ItemKind::Recording {
                result.incomplete_videos.push(*id);
            }
            kept.push(item);
            result.adopted.push(*id);
            result.needs_save = true;
        }

        kept.sort_by(|a, b| b.date.total_cmp(&a.date));
        let ids: HashSet<ItemId> = kept.iter().map(|i| i.id).collect();
        result.items = kept;

        if !reads_texts {
            self.remove_text_index();
        } else if let Ok(bytes) = fs::read(self.text_index_path()) {
            result.texts = TextIndexFile::decode(&bytes).into_iter().filter(|(id, _)| ids.contains(id)).collect();
        }
        self.remove_orphan_thumbnails(&ids);
        result
    }

    /// An entry for a file found without one. Videos get their size and duration later.
    fn adopted_item(&self, id: ItemId, file: &Path) -> Option<Item> {
        let kind = media::kind_of_file(file)?;
        let meta = fs::metadata(file).ok()?;
        let date = meta.created().or_else(|_| meta.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        let mut item = Item::new(id, kind, date.map_or(now, |d| d.as_secs_f64()), file.file_name()?.to_string_lossy().to_string());
        if kind != ItemKind::Recording {
            let (pixel_size, point_size, duration) = media::image_info(file)?;
            item.pixel_size = pixel_size;
            item.point_size = point_size;
            item.duration = if kind == ItemKind::Gif { duration } else { None };
        }
        item.is_favorite = self.favorite_marker(id).exists();
        item.file_size = Some(meta.len() as i64);
        Some(item)
    }

    fn remove_orphan_thumbnails(&self, keeping: &HashSet<ItemId>) {
        let Ok(entries) = fs::read_dir(self.thumbnails_dir()) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if ItemId::parse(&stem).is_none_or(|id| !keeping.contains(&id)) {
                let _ = fs::remove_file(&path);
            }
        }
    }

    // MARK: Writing

    /// Moves the store from where an earlier build kept it, if it's still there and `root`
    /// isn't.
    pub fn migrate_legacy_root(&self) {
        let Some(legacy) = &self.legacy_root else { return };
        if legacy.exists() && !self.root.exists() {
            let _ = fs::rename(legacy, &self.root);
        }
    }

    /// Creates the folders (private to the user; the history is excluded from backups).
    pub fn prepare(&mut self) -> bool {
        if self.is_prepared {
            return true;
        }
        self.migrate_legacy_root();
        for folder in [self.root.clone(), self.items_dir(), self.thumbnails_dir()] {
            if create_private_dir(&folder).is_err() {
                return false;
            }
        }
        if self.kind == StoreKind::Persistent {
            system::exclude_from_backup(&self.root);
        }
        self.is_prepared = true;
        true
    }

    pub fn write_index(&mut self, items: &[Item]) {
        self.prepare();
        let _ = write_private(&self.index_path(), &IndexFile::encode(items));
    }

    /// Writes the recognized texts (deletes the file when there are none). Errors never
    /// contain the text.
    pub fn write_texts(&mut self, texts: &BTreeMap<ItemId, String>) {
        self.prepare();
        if texts.is_empty() {
            let _ = fs::remove_file(self.text_index_path());
        } else {
            let _ = write_private(&self.text_index_path(), &TextIndexFile::encode(texts));
        }
    }

    /// Deletes the stored text (never creates the store's folder).
    pub fn remove_text_index(&self) { let _ = fs::remove_file(self.text_index_path()); }

    /// Adds items to the index on disk, keeping the entries already there (at quit, while the
    /// history was still being read).
    pub fn merge_into_index(&mut self, items: &[Item]) {
        if items.is_empty() {
            return;
        }
        let existing = fs::read(self.index_path()).ok().and_then(|b| IndexFile::decode(&b)).map(|f| f.items).unwrap_or_default();
        let added: HashSet<ItemId> = items.iter().map(|i| i.id).collect();
        let mut merged: Vec<Item> = existing.into_iter().filter(|i| !added.contains(&i.id)).chain(items.iter().cloned()).collect();
        merged.sort_by(|a, b| b.date.total_cmp(&a.date));
        self.write_index(&merged);
    }

    /// Writes a cached thumbnail, unless its item was removed meanwhile (or moved to another
    /// store, or the store itself was removed).
    pub fn write_thumbnail(&self, bytes: &[u8], id: ItemId) {
        if self.folder(id).exists() && self.thumbnails_dir().exists() {
            let _ = write_private(&self.thumbnail_path(id), bytes);
        }
    }

    /// Marks an item's folder as a favorite's, or not (nothing if the item is gone).
    pub fn sync_favorite_marker(&self, is_favorite: bool, id: ItemId) {
        let marker = self.favorite_marker(id);
        let exists = marker.exists();
        if is_favorite && !exists && self.folder(id).exists() {
            let _ = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&marker);
        } else if !is_favorite && exists {
            let _ = fs::remove_file(&marker);
        }
    }

    /// Writes a screenshot's data as its file, unless it's already there. `false` if it couldn't
    /// be written.
    pub fn write_file_if_needed(&mut self, bytes: &[u8], item: &Item) -> bool { self.file_path(item).exists() || self.write_file(bytes, item) }

    /// Writes a screenshot's data as its file. `false` if it couldn't be written.
    pub fn write_file(&mut self, bytes: &[u8], item: &Item) -> bool {
        self.prepare();
        create_private_dir(&self.folder(item.id)).is_ok() && write_private(&self.file_path(item), bytes).is_ok()
    }

    /// Moves a file (a recording, or one back from the Trash) in as the item's file. `false` if
    /// it couldn't be moved.
    pub fn move_file(&mut self, from: &Path, item: &Item) -> bool {
        self.prepare();
        let destination = self.file_path(item);
        let moved = create_private_dir(&self.folder(item.id)).is_ok() && {
            if destination.exists() {
                let _ = fs::remove_file(&destination);
            }
            fs::rename(from, &destination).is_ok()
        };
        if moved {
            let _ = fs::set_permissions(&destination, fs::Permissions::from_mode(0o600));
        } else {
            let _ = fs::remove_dir_all(self.folder(item.id));
        }
        moved
    }

    /// Moves an item's file and thumbnail from the store at `other_root` into this one. `false`
    /// if its file couldn't be moved.
    pub fn import(&mut self, item: &Item, other_root: &Path) -> bool {
        self.prepare();
        let source = folder_in(other_root, item.id);
        let destination = self.folder(item.id);
        if !source.exists() {
            return self.file_path(item).exists();
        }
        if destination.exists() {
            let _ = fs::remove_dir_all(&destination);
        }
        if fs::rename(&source, &destination).is_err() {
            return false;
        }
        let thumbnail = thumbnail_in(other_root, item.id);
        if thumbnail.exists() {
            let _ = fs::remove_file(self.thumbnail_path(item.id));
            let _ = fs::rename(&thumbnail, self.thumbnail_path(item.id));
        }
        true
    }

    /// Deletes items' files and thumbnails.
    pub fn remove(&self, ids: &[ItemId]) {
        for id in ids {
            let _ = fs::remove_dir_all(self.folder(*id));
            let _ = fs::remove_file(self.thumbnail_path(*id));
        }
    }

    /// Moves an item's file to the Trash (its thumbnail is deleted). Returns where it went.
    pub fn trash(&self, item: &Item) -> Option<PathBuf> {
        let trashed = system::trash(&self.file_path(item))?;
        let _ = fs::remove_dir_all(self.folder(item.id));
        let _ = fs::remove_file(self.thumbnail_path(item.id));
        Some(trashed)
    }

    /// Puts back a file moved to the Trash by `trash`. `false` if it's no longer there.
    pub fn restore(&mut self, item: &Item, trashed: &Path) -> bool {
        if !trashed.exists() || !self.move_file(trashed, item) {
            return false;
        }
        self.sync_favorite_marker(item.is_favorite, item.id);
        true
    }

    /// Deletes everything the store holds (Clear History), keeping its folder.
    pub fn remove_everything(&mut self) {
        let _ = fs::remove_dir_all(self.items_dir());
        let _ = fs::remove_dir_all(self.thumbnails_dir());
        for file in [self.index_path(), self.text_index_path(), self.root.join("Index.damaged.json")] {
            let _ = fs::remove_file(file);
        }
        self.is_prepared = false;
        self.prepare();
    }

    /// Deletes the store's folder (a session's captures, when Clické quits).
    pub fn remove_root(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
        self.is_prepared = false;
    }
}

/// `<root>/Items/<id>`.
pub fn folder_in(root: &Path, id: ItemId) -> PathBuf { root.join("Items").join(id.to_string()) }

/// An item's file in the store at `root`.
pub fn file_in(root: &Path, item: &Item) -> PathBuf { folder_in(root, item.id).join(safe_file_name(&item.file_name, item.kind)) }

/// An item's cached thumbnail in the store at `root`.
pub fn thumbnail_in(root: &Path, id: ItemId) -> PathBuf { root.join("Thumbnails").join(format!("{id}.thumbnail")) }

/// The capture file of an item folder (its first visible regular file, by name).
fn main_file(folder: &Path) -> Option<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.') && e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .collect();
    files.sort();
    files.into_iter().next()
}

/// A screenshot's entry, from its PNG (the pixel size read from its header).
pub fn screenshot_item(id: ItemId, date: f64, file_name: String, png: &[u8], point_size: Size, source_app: Option<String>) -> Item {
    let mut item = Item::new(id, ItemKind::Screenshot, date, file_name);
    item.pixel_size = media::pixel_size_of_data(png).unwrap_or(point_size);
    item.point_size = point_size;
    item.source_app = source_app;
    item.file_size = Some(png.len() as i64);
    item
}

#[cfg(test)]
mod tests;
