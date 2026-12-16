//! Reads the text in screenshots so they can be searched (`LibraryTextIndexer`,
//! `LibraryTextRecognition`): newest first, one at a time, after a short delay and with pauses
//! between them; waiting while the Mac saves energy or is hot; stopping after three failures in a
//! row until the next launch. The text never leaves this Mac.

use std::collections::HashSet;
use std::time::Duration;

use clicke_core::cancel::Cancel;
use clicke_core::image::Bitmap;
use clicke_core::library::{ItemId, ItemKind};
use clicke_core::text::TextRecognitionOptions;
use clicke_core::text::recognition::ToolTextRecognition;
use clicke_mac::library_store::{self as disk, system};
use clicke_mac::vision::{self, VisionImage};
use rune::Tx;

use super::{changed, store};
use crate::app::Clicke;

/// Before the first screenshot of a run.
const START_DELAY: Duration = Duration::from_secs(2);
/// Between two screenshots.
const PAUSE: Duration = Duration::from_millis(300);
/// How often a pause checks whether the Mac still saves energy.
const PAUSE_CHECK: Duration = Duration::from_secs(30);
const MAXIMUM_CONSECUTIVE_FAILURES: u32 = 3;

/// The queue of screenshots to read.
#[derive(Default)]
pub(crate) struct Indexer {
    /// Newest first.
    queue: Vec<ItemId>,
    current: Option<ItemId>,
    /// Not tried again until the next launch.
    failed: HashSet<ItemId>,
    consecutive_failures: u32,
    /// A run is going on (or waiting to start).
    running: bool,
    generation: u64,
    cancel: Option<Cancel>,
    /// Waiting for the Mac to stop saving energy.
    pub(crate) is_paused: bool,
}

impl Indexer {
    /// Screenshots waiting, the one being read included.
    pub(crate) fn pending_count(&self) -> usize { self.queue.len() + usize::from(self.current.is_some()) }

    /// Adds screenshots at the front (newer than the ones waiting). `false` if none is new.
    pub(crate) fn push(&mut self, ids: &[ItemId]) -> bool {
        let new: Vec<ItemId> = ids.iter().copied().filter(|id| Some(*id) != self.current && !self.failed.contains(id) && !self.queue.contains(id)).collect();
        if new.is_empty() {
            return false;
        }
        self.queue.splice(0..0, new);
        true
    }

    pub(crate) fn remove(&mut self, ids: &HashSet<ItemId>) { self.queue.retain(|id| !ids.contains(id)); }

    fn cancel(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.cancel();
        }
        self.generation += 1;
        self.queue.clear();
        self.current = None;
        self.running = false;
        self.is_paused = false;
    }

    /// A screenshot couldn't be read: after three in a row, the rest wait for the next launch.
    fn failed(&mut self, id: ItemId) {
        self.failed.insert(id);
        self.consecutive_failures += 1;
        if self.consecutive_failures >= MAXIMUM_CONSECUTIVE_FAILURES {
            eprintln!("clické: text recognition keeps failing; stopped until the next launch");
            self.failed.extend(self.queue.drain(..));
        }
    }
}

/// Reads these screenshots' text (new captures).
pub(crate) fn enqueue(s: &mut Clicke, ids: Vec<ItemId>, tx: &mut Tx) {
    if !s.history.settings.makes_text_searchable {
        return;
    }
    let ids: Vec<ItemId> = ids
        .into_iter()
        .filter(|id| s.history.library.item(*id).is_some_and(|i| i.kind == ItemKind::Screenshot) && s.history.library.text(*id).is_none())
        .collect();
    if s.history.indexer.push(&ids) {
        start_if_needed(s, tx);
    }
}

/// Every screenshot not read yet (the history was opened, the setting turned on).
pub(crate) fn index_unread(s: &mut Clicke, tx: &mut Tx) {
    let ids = s.history.library.unread_screenshots();
    enqueue(s, ids, tx);
}

pub(crate) fn cancel_all(s: &mut Clicke, tx: &mut Tx) {
    let was_busy = s.history.indexer.pending_count() > 0;
    s.history.indexer.cancel();
    if was_busy {
        changed(s, tx);
    }
}

fn start_if_needed(s: &mut Clicke, tx: &mut Tx) {
    // Only with threads (not in tests or scenes).
    let threaded = s.history.stores.as_ref().is_some_and(|stores| stores.threaded);
    let indexer = &mut s.history.indexer;
    if indexer.running || indexer.queue.is_empty() || !threaded {
        return;
    }
    indexer.running = true;
    indexer.generation += 1;
    schedule_step(s, START_DELAY);
    changed(s, tx);
}

fn schedule_step(s: &Clicke, delay: Duration) {
    let Some(handle) = s.handle.clone() else { return };
    let generation = s.history.indexer.generation;
    let _ = rune::task::spawn_after("clicke history text", delay, move || handle.update(move |s, tx| step(s, generation, tx)));
}

/// The next screenshot of the run.
fn step(s: &mut Clicke, generation: u64, tx: &mut Tx) {
    if s.history.indexer.generation != generation {
        return;
    }
    if s.history.indexer.queue.is_empty() {
        let indexer = &mut s.history.indexer;
        indexer.running = false;
        indexer.current = None;
        indexer.is_paused = false;
        store::flush_texts_if_scheduled(s);
        changed(s, tx);
        return;
    }
    if system::wants_to_save_energy() {
        if !s.history.indexer.is_paused {
            s.history.indexer.is_paused = true;
            changed(s, tx);
        }
        schedule_step(s, PAUSE_CHECK);
        return;
    }
    if std::mem::take(&mut s.history.indexer.is_paused) {
        changed(s, tx);
    }
    let id = s.history.indexer.queue.remove(0);
    let image = match (s.history.pending.get(&id), s.history.library.item(id), store::current(s)) {
        (Some(bitmap), _, _) => Image::Bitmap(bitmap.clone()),
        (None, Some(item), Some(store)) => Image::File(disk::file_in(&store.root, item)),
        _ => {
            schedule_step(s, Duration::ZERO);
            return;
        }
    };
    s.history.indexer.current = Some(id);
    let cancel = Cancel::new();
    s.history.indexer.cancel = Some(cancel.clone());
    let Some(handle) = s.handle.clone() else { return };
    let spawned = rune::task::spawn_background("clicke history text", move || {
        let result = image.load().map(|bitmap| recognize(&bitmap, &cancel));
        handle.update(move |s, tx| finished(s, generation, id, result, tx));
    });
    if spawned.is_err() {
        s.history.indexer.current = None;
        schedule_step(s, PAUSE);
    }
}

fn finished(s: &mut Clicke, generation: u64, id: ItemId, result: Option<Result<String, ()>>, tx: &mut Tx) {
    let indexer = &mut s.history.indexer;
    if indexer.generation != generation {
        return;
    }
    indexer.current = None;
    indexer.cancel = None;
    match result {
        Some(Ok(text)) => {
            indexer.consecutive_failures = 0;
            store::set_text(s, id, text, tx);
        }
        Some(Err(())) => indexer.failed(id),
        // The file is gone.
        None => {}
    }
    changed(s, tx);
    schedule_step(s, PAUSE);
}

enum Image {
    Bitmap(Bitmap),
    File(std::path::PathBuf),
}

impl Image {
    fn load(self) -> Option<Bitmap> {
        match self {
            Image::Bitmap(bitmap) => Some(bitmap),
            Image::File(path) => clicke_mac::imageio::decode_file(&path).ok(),
        }
    }
}

/// The text of a screenshot (`LibraryTextRecognition`): prose, then again in tiles when a large
/// image's text was too small to read.
fn recognize(bitmap: &Bitmap, cancel: &Cancel) -> Result<String, ()> {
    let image = VisionImage::new(bitmap).ok_or(())?;
    let mut options = TextRecognitionOptions::prose();
    options.tiles_large_images = false;
    let mut document = vision::recognize_text(&image, &options, cancel).map_err(|_| ())?;
    if ToolTextRecognition::needs_tiles(&document) {
        if cancel.is_cancelled() {
            return Err(());
        }
        options.tiles_large_images = true;
        document = vision::recognize_text(&image, &options, cancel).map_err(|_| ())?;
    }
    Ok(document.plain_text())
}
