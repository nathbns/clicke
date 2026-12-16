//! The history's storage (`CaptureLibrary`'s disk side): the history on disk and this session's
//! folder, each with a thread where its work runs in the order it was asked for (so an index is
//! always written after the files it lists). Adding, favorites, deleting and the Trash, the
//! debounced saves, the cleanup of expired captures, switching History on and off, and quitting.

use std::collections::{BTreeMap, HashSet};
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use clicke_core::image::Bitmap;
use clicke_core::library::{Item, ItemId, ItemKind, Retention, Settings, Size};
use clicke_core::style::ExportFormat;
use clicke_mac::library_store::system::SystemZone;
use clicke_mac::library_store::{self as disk, DiskStore, Loaded, StoreKind, media};
use rune::{QuitCleanup, Tx};

use super::{changed, indexer};
use crate::app::Clicke;

/// How long saves wait for more changes (`saveDelay`).
const SAVE_DELAY: Duration = Duration::from_millis(500);
/// Recognized text is saved less often, and rarely while a backlog is being read.
const TEXT_SAVE_DELAY: Duration = Duration::from_secs(2);
const BACKLOG_TEXT_SAVE_DELAY: Duration = Duration::from_secs(20);
/// Expired captures go at launch, every hour and after the Mac wakes.
const CLEANUP_INTERVAL: Duration = Duration::from_secs(3600);
/// Disk usage is measured once changes pause.
const MEASURE_DELAY: Duration = Duration::from_millis(600);
/// The longest quitting waits for a store's earlier work.
const QUIT_WAIT: Duration = Duration::from_secs(4);

type Job = Box<dyn FnOnce(&mut DiskStore) + Send>;

fn lock(disk: &Mutex<DiskStore>) -> MutexGuard<'_, DiskStore> { disk.lock().unwrap_or_else(|e| e.into_inner()) }

/// One store and the thread its work runs on (none in tests: work runs inline).
#[derive(Clone)]
pub(crate) struct Store {
    disk: Arc<Mutex<DiskStore>>,
    pub(crate) root: PathBuf,
    queue: Option<Sender<Job>>,
}

impl Store {
    pub(crate) fn new(disk: DiskStore, threaded: bool, name: &str) -> Store {
        let root = disk.root().to_path_buf();
        let disk = Arc::new(Mutex::new(disk));
        let queue = threaded.then(|| {
            let (sender, receiver) = mpsc::channel::<Job>();
            let shared = disk.clone();
            let served = rune::task::serve(name.to_string(), receiver, move |job: Job| {
                job(&mut lock(&shared));
                ControlFlow::Continue(())
            });
            served.ok().map(|()| sender)
        });
        Store { disk, root, queue: queue.flatten() }
    }

    /// Runs `work` after the store's earlier work.
    pub(crate) fn enqueue(&self, work: impl FnOnce(&mut DiskStore) + Send + 'static) {
        let job: Job = Box::new(work);
        let job = match &self.queue {
            Some(queue) => match queue.send(job) {
                Ok(()) => return,
                Err(failed) => failed.0,
            },
            None => job,
        };
        job(&mut lock(&self.disk));
    }

    /// Runs `work` on this thread once the store's earlier work is done (quitting).
    pub(crate) fn perform_sync<T>(&self, work: impl FnOnce(&mut DiskStore) -> T) -> T {
        if let Some(queue) = &self.queue {
            let (done, wait) = mpsc::channel();
            if queue.send(Box::new(move |_| {
                let _ = done.send(());
            })).is_ok() {
                let _ = wait.recv_timeout(QUIT_WAIT);
            }
        }
        work(&mut lock(&self.disk))
    }

    /// The store itself, for a thread that reads it (thumbnails).
    pub(crate) fn shared(&self) -> Arc<Mutex<DiskStore>> { self.disk.clone() }
}

/// The history on disk and this session's folder.
#[derive(Clone)]
pub(crate) struct Stores {
    pub(crate) persistent: Store,
    pub(crate) session: Store,
    /// Work runs on the stores' threads, completions come back through the app's handle.
    pub(crate) threaded: bool,
}

/// Saves waiting for more changes, and switches waiting for the history to be read.
#[derive(Default)]
pub(crate) struct Saves {
    index: bool,
    texts: bool,
    /// Bumped when scheduled saves must not run (History cleared).
    generation: u64,
    needs_storage_update: bool,
    measure_scheduled: bool,
}

/// The current store (where new captures go).
pub(crate) fn current(s: &Clicke) -> Option<Store> {
    let stores = s.history.stores.as_ref()?;
    Some(match s.history.storage {
        StoreKind::Persistent => stores.persistent.clone(),
        StoreKind::Session => stores.session.clone(),
    })
}

fn threaded(s: &Clicke) -> bool { s.history.stores.as_ref().is_some_and(|stores| stores.threaded) }

/// Runs `work` on `store`'s thread, then `done` on the UI thread with its result (both inline
/// without threads).
pub(crate) fn run<T: Send + 'static>(
    s: &mut Clicke,
    store: &Store,
    work: impl FnOnce(&mut DiskStore) -> T + Send + 'static,
    done: impl FnOnce(&mut Clicke, T, &mut Tx) + Send + 'static,
    tx: &mut Tx,
) {
    match (&store.queue, s.handle.clone()) {
        (Some(_), Some(handle)) => store.enqueue(move |disk| {
            let result = work(disk);
            handle.update(move |s, tx| done(s, result, tx));
        }),
        _ => {
            let result = work(&mut lock(&store.disk));
            done(s, result, tx);
        }
    }
}

/// Seconds since 1970.
pub(crate) fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

// MARK: - Starting

pub(crate) fn start(s: &mut Clicke, tx: &mut Tx) {
    if s.history.stores.is_some() {
        return;
    }
    let domain = clicke_mac::prefs::domain();
    let threaded = s.handle.is_some() && !rune::is_headless();
    let persistent = DiskStore::new(disk::persistent_root(domain), StoreKind::Persistent, Some(disk::legacy_root(domain)));
    let session = DiskStore::new(disk::make_session_root(domain), StoreKind::Session, None);
    start_with(s, persistent, session, threaded, tx);
    schedule_cleanup(s);
}

/// [`start`] with given stores (tests: temporary folders, no threads).
pub(crate) fn start_with(s: &mut Clicke, persistent: DiskStore, session: DiskStore, threaded: bool, tx: &mut Tx) {
    let persistent = Store::new(persistent, threaded, "clicke history");
    let session = Store::new(session, threaded, "clicke history session");
    let session_root = session.root.clone();
    session.enqueue(move |_| disk::remove_stale_sessions(&session_root));
    persistent.enqueue(|d| d.migrate_legacy_root());
    s.history.stores = Some(Stores { persistent, session, threaded });
    s.history.storage = StoreKind::Session;
    update_storage(s, tx);
    measure_disk_usage(s, tx);
}

/// Every hour, expired captures go.
fn schedule_cleanup(s: &Clicke) {
    let Some(handle) = s.handle.clone().filter(|_| threaded(s)) else { return };
    let _ = rune::task::spawn_after("clicke history cleanup", CLEANUP_INTERVAL, move || {
        handle.update(|s, tx| {
            apply_retention(s, tx);
            schedule_cleanup(s);
        });
    });
}

// MARK: - History On and Off

/// The history on disk while History is on, this session's folder while it's off.
pub(crate) fn update_storage(s: &mut Clicke, tx: &mut Tx) {
    if s.history.is_loading {
        s.history.saves.needs_storage_update = true;
        return;
    }
    match (s.history.settings.keeps_history, s.history.storage) {
        (true, StoreKind::Session) => open_history(s, tx),
        (false, StoreKind::Persistent) => close_history(s, tx),
        _ => {}
    }
}

fn open_history(s: &mut Clicke, tx: &mut Tx) {
    let Some(stores) = &s.history.stores else { return };
    let persistent = stores.persistent.clone();
    s.history.is_loading = true;
    // With "Make text searchable" off, the stored text is deleted rather than read.
    let reads_texts = s.history.settings.makes_text_searchable;
    run(s, &persistent, move |d| d.load(reads_texts), history_loaded, tx);
}

fn history_loaded(s: &mut Clicke, mut loaded: Loaded, tx: &mut Tx) {
    let Some(stores) = s.history.stores.clone() else { return };
    if !s.history.settings.makes_text_searchable {
        // Turned off while the history was read.
        loaded.texts.clear();
    }
    // Everything kept this session joins the history; new captures go there from now on.
    let session_items: Vec<Item> = s.history.library.items().to_vec();
    let had_session_texts = s.history.library.has_texts();
    s.history.storage = StoreKind::Persistent;
    s.history.library.merge_loaded(loaded.items, loaded.texts, loaded.adopted);
    s.history.is_loading = false;
    if !session_items.is_empty() {
        // After the session's pending writes (same thread), its files move over.
        let into = stores.persistent.shared();
        let from = stores.session.root.clone();
        let items = session_items.clone();
        let import = move |_: &mut DiskStore| {
            let mut persistent = lock(&into);
            items.into_iter().filter(|item| !persistent.import(item, &from)).map(|item| item.id).collect::<Vec<_>>()
        };
        run(s, &stores.session, import, sessions_imported, tx);
    }
    if loaded.needs_save || !session_items.is_empty() {
        save_index_now(s);
    }
    if had_session_texts {
        schedule_text_save(s);
    }
    // Not ported yet: completing videos found without their size (recordings aren't offered).
    apply_retention(s, tx);
    indexer::index_unread(s, tx);
    changed(s, tx);
    if std::mem::take(&mut s.history.saves.needs_storage_update) {
        update_storage(s, tx);
    }
}

fn sessions_imported(s: &mut Clicke, failed: Vec<ItemId>, tx: &mut Tx) {
    let lost: HashSet<ItemId> = failed.into_iter().filter(|id| !s.history.pending.contains_key(id)).collect();
    if lost.is_empty() {
        return;
    }
    eprintln!("clické: {} session captures couldn't move into the history", lost.len());
    s.history.library.forget(&lost);
    schedule_save(s);
    changed(s, tx);
}

/// History turned off: the history stays on disk, untouched, and the library keeps this
/// session's new captures only.
fn close_history(s: &mut Clicke, tx: &mut Tx) {
    save_index_now(s);
    if s.history.saves.texts {
        save_texts_now(s);
    }
    indexer::cancel_all(s, tx);
    s.history.storage = StoreKind::Session;
    s.history.library.clear();
    s.history.pending.clear();
    s.history.thumbs.clear();
    changed(s, tx);
}

// MARK: - Adding

/// Adds a screenshot: its PNG is encoded and written off the UI thread, its thumbnail made
/// there too. Until the file is written, the bitmap stands in for it.
pub(crate) fn add(s: &mut Clicke, bitmap: Bitmap, source_app: Option<String>, tx: &mut Tx) -> Option<ItemId> {
    let store = current(s)?;
    let id = ItemId::random();
    let [point_width, point_height] = bitmap.point_size();
    let mut item = Item::new(id, ItemKind::Screenshot, now(), format!("{}.png", crate::capture::base_file_name()));
    item.pixel_size = Size::new(f64::from(bitmap.width), f64::from(bitmap.height));
    item.point_size = Size::new(point_width, point_height);
    item.source_app = source_app;
    s.history.pending.insert(id, bitmap.clone());
    s.history.library.insert(item.clone());
    let thumbs = s.history.thumbs.clone();
    let work = move |d: &mut DiskStore| {
        // The thumbnail first: the window shows it while the file is written.
        let thumbnail = media::thumbnail_of_bitmap(&bitmap);
        if let Some(thumbnail) = &thumbnail {
            thumbs.insert(id, thumbnail);
        }
        let png = clicke_mac::imageio::encode(&bitmap, ExportFormat::Png, 1.0).ok();
        let written = png.as_ref().is_some_and(|png| d.write_file(png, &item));
        if written && let Some(encoded) = thumbnail.as_ref().and_then(media::encode_thumbnail) {
            d.write_thumbnail(&encoded, id);
        }
        (written, png.map(|png| png.len() as i64))
    };
    run(s, &store, work, move |s, (written, size), tx| file_written(s, id, written, size, tx), tx);
    schedule_save(s);
    indexer::enqueue(s, vec![id], tx);
    changed(s, tx);
    Some(id)
}

/// The file is written (or couldn't be: the capture leaves the history).
fn file_written(s: &mut Clicke, id: ItemId, written: bool, size: Option<i64>, tx: &mut Tx) {
    if s.history.pending.remove(&id).is_none() {
        // Deleted meanwhile.
        return;
    }
    if written {
        if let Some(mut item) = s.history.library.item(id).cloned() {
            item.file_size = size;
            s.history.library.replace(item);
            schedule_save(s);
        }
        return;
    }
    s.history.library.forget(&HashSet::from([id]));
    s.history.thumbs.remove(id);
    schedule_save(s);
    changed(s, tx);
}

/// An item's file, once written (`existingFileURL`).
pub(crate) fn file_path(s: &Clicke, item: &Item) -> Option<PathBuf> {
    let store = current(s)?;
    let path = disk::file_in(&store.root, item);
    path.exists().then_some(path)
}

// MARK: - Changing

pub(crate) fn set_favorite(s: &mut Clicke, id: ItemId, favorite: bool, tx: &mut Tx) {
    if !s.history.library.set_favorite(id, favorite) {
        return;
    }
    if let Some(store) = current(s) {
        store.enqueue(move |d| d.sync_favorite_marker(favorite, id));
    }
    schedule_save(s);
    changed(s, tx);
}

/// Takes items out of memory (their text, thumbnail, pending file and recognition too).
fn forget(s: &mut Clicke, ids: &HashSet<ItemId>) {
    if s.history.library.forget(ids) {
        schedule_text_save(s);
    }
    for id in ids {
        s.history.pending.remove(id);
        s.history.thumbs.remove(*id);
    }
    s.history.indexer.remove(ids);
}

/// Deletes items for good (the cleanup).
pub(crate) fn remove(s: &mut Clicke, ids: Vec<ItemId>, tx: &mut Tx) {
    if ids.is_empty() {
        return;
    }
    forget(s, &ids.iter().copied().collect());
    if let Some(store) = current(s) {
        store.enqueue(move |d| d.remove(&ids));
    }
    schedule_save(s);
    changed(s, tx);
}

/// An item moved to the Trash: where it went, and its text (Undo puts both back).
#[derive(Clone, Debug)]
pub(crate) struct Trashed {
    pub(crate) item: Item,
    pub(crate) path: PathBuf,
    pub(crate) text: Option<String>,
}

/// Moves items' files to the Trash; `done` gets those that went (the others are deleted).
pub(crate) fn move_to_trash(
    s: &mut Clicke,
    ids: &[ItemId],
    done: impl FnOnce(&mut Clicke, Vec<Trashed>, &mut Tx) + Send + 'static,
    tx: &mut Tx,
) {
    let targets: Vec<Item> = s.history.library.items().iter().filter(|i| ids.contains(&i.id)).cloned().collect();
    if targets.is_empty() {
        return;
    }
    let texts: BTreeMap<ItemId, String> = targets.iter().filter_map(|i| Some((i.id, s.history.library.text(i.id)?.to_string()))).collect();
    forget(s, &targets.iter().map(|i| i.id).collect());
    schedule_save(s);
    changed(s, tx);
    let Some(store) = current(s) else { return };
    let work = move |d: &mut DiskStore| {
        let mut trashed = Vec::new();
        let mut rest = Vec::new();
        for item in targets {
            match d.trash(&item) {
                Some(path) => trashed.push(Trashed { text: texts.get(&item.id).cloned(), item, path }),
                None => rest.push(item.id),
            }
        }
        // What couldn't go to the Trash is deleted.
        if !rest.is_empty() {
            d.remove(&rest);
        }
        trashed
    };
    run(s, &store, work, done, tx);
}

/// Puts trashed items back (Undo).
pub(crate) fn restore(s: &mut Clicke, trashed: Vec<Trashed>, tx: &mut Tx) {
    let Some(store) = current(s) else { return };
    let work = move |d: &mut DiskStore| trashed.into_iter().filter(|t| d.restore(&t.item, &t.path)).collect::<Vec<_>>();
    run(s, &store, work, restored, tx);
}

fn restored(s: &mut Clicke, restored: Vec<Trashed>, tx: &mut Tx) {
    if restored.is_empty() {
        return;
    }
    let keeps_texts = s.history.settings.makes_text_searchable;
    for entry in restored {
        if s.history.library.contains(entry.item.id) {
            continue;
        }
        let id = entry.item.id;
        s.history.library.insert(entry.item);
        if keeps_texts && let Some(text) = entry.text {
            s.history.library.set_text(id, text);
        }
    }
    schedule_save(s);
    schedule_text_save(s);
    changed(s, tx);
}

/// Deletes every capture, favorites included, from the current store and the history on disk.
pub(crate) fn clear_history(s: &mut Clicke, tx: &mut Tx) {
    let Some(stores) = s.history.stores.clone() else { return };
    let Some(current) = current(s) else { return };
    let ids: HashSet<ItemId> = s.history.library.items().iter().map(|i| i.id).collect();
    forget(s, &ids);
    s.history.library.clear();
    s.history.pending.clear();
    s.history.saves.index = false;
    s.history.saves.texts = false;
    s.history.saves.generation += 1;
    indexer::cancel_all(s, tx);
    s.history.is_clearing = true;
    let persistent = (current.root != stores.persistent.root).then(|| stores.persistent.shared());
    let work = move |d: &mut DiskStore| {
        d.remove_everything();
        if let Some(persistent) = persistent {
            let mut persistent = lock(&persistent);
            if persistent.root().exists() {
                persistent.remove_everything();
            }
        }
    };
    run(s, &current, work, |s, (), tx| {
        s.history.is_clearing = false;
        measure_disk_usage(s, tx);
    }, tx);
    changed(s, tx);
}

/// Removes the captures the retention setting no longer keeps (never while reading the
/// history, nor in a session).
pub(crate) fn apply_retention(s: &mut Clicke, tx: &mut Tx) {
    if s.history.is_loading || s.history.storage != StoreKind::Persistent || s.history.stores.is_none() {
        return;
    }
    let expired = s.history.library.expired(s.history.settings.retention, now(), &SystemZone);
    remove(s, expired, tx);
}

/// How many captures `retention` would delete now.
pub(crate) fn expired_count(s: &Clicke, retention: Retention) -> usize {
    if s.history.storage != StoreKind::Persistent {
        return 0;
    }
    s.history.library.expired(retention, now(), &SystemZone).len()
}

/// The settings changed (`settingsDidChange`).
pub(crate) fn settings_changed(s: &mut Clicke, previous: Settings, tx: &mut Tx) {
    let settings = s.history.settings;
    if settings.makes_text_searchable != previous.makes_text_searchable {
        if settings.makes_text_searchable {
            indexer::index_unread(s, tx);
        } else {
            forget_all_texts(s, tx);
        }
    }
    if settings.keeps_history != previous.keeps_history {
        update_storage(s, tx);
    }
    if settings.retention != previous.retention {
        apply_retention(s, tx);
    }
    changed(s, tx);
}

/// "Make text searchable" turned off: the text is forgotten and its file deleted.
fn forget_all_texts(s: &mut Clicke, tx: &mut Tx) {
    s.history.saves.texts = false;
    s.history.library.forget_all_texts();
    indexer::cancel_all(s, tx);
    if let Some(stores) = &s.history.stores {
        for store in [&stores.session, &stores.persistent] {
            store.enqueue(|d| d.remove_text_index());
        }
    }
}

/// Recognized text for a screenshot.
pub(crate) fn set_text(s: &mut Clicke, id: ItemId, text: String, tx: &mut Tx) {
    if !s.history.settings.makes_text_searchable || !s.history.library.set_text(id, text) {
        return;
    }
    schedule_text_save(s);
    changed(s, tx);
}

// MARK: - Saving

/// Writes the index once changes pause (at once without threads).
pub(crate) fn schedule_save(s: &mut Clicke) {
    if s.history.saves.index || s.history.stores.is_none() {
        return;
    }
    let handle = s.handle.clone().filter(|_| threaded(s));
    let Some(handle) = handle else {
        save_index_now(s);
        return;
    };
    s.history.saves.index = true;
    let generation = s.history.saves.generation;
    let _ = rune::task::spawn_after("clicke history save", SAVE_DELAY, move || {
        handle.update(move |s, _| {
            if s.history.saves.index && s.history.saves.generation == generation {
                save_index_now(s);
            }
        });
    });
}

pub(crate) fn save_index_now(s: &mut Clicke) {
    s.history.saves.index = false;
    if s.history.is_loading {
        return;
    }
    let Some(store) = current(s) else { return };
    let snapshot = s.history.library.items().to_vec();
    store.enqueue(move |d| d.write_index(&snapshot));
}

pub(crate) fn schedule_text_save(s: &mut Clicke) {
    if s.history.saves.texts || s.history.stores.is_none() {
        return;
    }
    let handle = s.handle.clone().filter(|_| threaded(s));
    let Some(handle) = handle else {
        save_texts_now(s);
        return;
    };
    s.history.saves.texts = true;
    let generation = s.history.saves.generation;
    let delay = if s.history.indexer.pending_count() > 0 { BACKLOG_TEXT_SAVE_DELAY } else { TEXT_SAVE_DELAY };
    let _ = rune::task::spawn_after("clicke history text save", delay, move || {
        handle.update(move |s, _| {
            if s.history.saves.texts && s.history.saves.generation == generation {
                save_texts_now(s);
            }
        });
    });
}

pub(crate) fn save_texts_now(s: &mut Clicke) {
    s.history.saves.texts = false;
    if s.history.is_loading {
        return;
    }
    let Some(store) = current(s) else { return };
    let snapshot = s.history.library.texts().clone();
    store.enqueue(move |d| d.write_texts(&snapshot));
}

/// The index text waiting for the recognition to finish is saved now.
pub(crate) fn flush_texts_if_scheduled(s: &mut Clicke) {
    if s.history.saves.texts {
        save_texts_now(s);
    }
}

// MARK: - Disk Usage

/// Measures the history on disk again, once changes pause (after the changes already asked).
pub(crate) fn measure_disk_usage(s: &mut Clicke, tx: &mut Tx) {
    if s.history.stores.is_none() || s.history.saves.measure_scheduled {
        return;
    }
    match s.handle.clone().filter(|_| threaded(s)) {
        Some(handle) => {
            s.history.saves.measure_scheduled = true;
            let _ = rune::task::spawn_after("clicke history usage", MEASURE_DELAY, move || {
                handle.update(|s, tx| {
                    s.history.saves.measure_scheduled = false;
                    measure_now(s, tx);
                });
            });
        }
        None => measure_now(s, tx),
    }
}

fn measure_now(s: &mut Clicke, tx: &mut Tx) {
    if s.history.saves.index {
        save_index_now(s);
    }
    flush_texts_if_scheduled(s);
    let Some(stores) = &s.history.stores else { return };
    let persistent = stores.persistent.clone();
    let root = persistent.root.clone();
    let work = move |_: &mut DiskStore| if root.exists() { disk::disk_usage(&root) } else { 0 };
    run(s, &persistent, work, |s, usage, _| s.history.disk_usage = Some(usage), tx);
}

// MARK: - Quitting

/// Writes the files still pending, the index and the text (`applicationWillTerminate`), then
/// removes this session's folder.
pub(crate) fn quit(s: &mut Clicke, cleanup: QuitCleanup, tx: &mut Tx) {
    finish(s, tx);
    cleanup.finish();
}

/// What [`quit`] does before it reports back.
pub(crate) fn finish(s: &mut Clicke, tx: &mut Tx) {
    let Some(stores) = s.history.stores.clone() else { return };
    indexer::cancel_all(s, tx);
    if s.history.is_loading && s.history.settings.keeps_history {
        keep_session_in_history(s, &stores);
    } else if s.history.storage == StoreKind::Persistent {
        let pending = std::mem::take(&mut s.history.pending);
        let snapshot = s.history.library.items().to_vec();
        let texts = s.history.library.texts().clone();
        let had_pending_texts = std::mem::take(&mut s.history.saves.texts);
        s.history.saves.index = false;
        stores.persistent.perform_sync(|d| {
            write_pending(d, &snapshot, &pending);
            d.write_index(&snapshot);
            if had_pending_texts {
                d.write_texts(&texts);
            }
        });
    }
    stores.session.perform_sync(|d| d.remove_root());
}

/// Quitting while the history is read: this session's captures join it.
fn keep_session_in_history(s: &mut Clicke, stores: &Stores) {
    let pending = std::mem::take(&mut s.history.pending);
    let snapshot = s.history.library.items().to_vec();
    if snapshot.is_empty() {
        return;
    }
    stores.session.perform_sync(|d| write_pending(d, &snapshot, &pending));
    let from = stores.session.root.clone();
    stores.persistent.perform_sync(|d| {
        let moved: Vec<Item> = snapshot.iter().filter(|item| d.import(item, &from)).cloned().collect();
        d.merge_into_index(&moved);
    });
}

fn write_pending(d: &mut DiskStore, items: &[Item], pending: &std::collections::HashMap<ItemId, Bitmap>) {
    for item in items {
        if let Some(bitmap) = pending.get(&item.id)
            && let Ok(png) = clicke_mac::imageio::encode(bitmap, ExportFormat::Png, 1.0)
        {
            d.write_file_if_needed(&png, item);
        }
    }
}
