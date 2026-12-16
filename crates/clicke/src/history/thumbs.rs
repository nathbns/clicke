//! Thumbnails and app icons (`thumbnail(for:)`, `LibraryApps`): decoded off the UI thread, kept
//! in a bounded cache, and drawn as soon as they're ready (a `Pixels` handle updates in place).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use clicke_core::image::Bitmap;
use clicke_core::library::cache::CostCache;
use clicke_core::library::layout::fallback_app_name;
use clicke_core::library::{Item, ItemId};
use clicke_mac::library_store::{self as disk, media, system};
use rune::Pixels;

use super::store::{self, Store};
use crate::app::Clicke;

/// Pixels kept for thumbnails (`thumbnailCache.totalCostLimit`).
const CACHE_LIMIT: usize = 48 * 1024 * 1024;
/// App icons are drawn at 16 points (32 pixels on Retina).
const ICON_PIXELS: u32 = 32;

struct Inner {
    cache: CostCache<ItemId, Pixels>,
    loading: HashSet<ItemId>,
    names: HashMap<String, String>,
    icons: HashMap<String, Option<Pixels>>,
}

/// Shared with the threads that load (clone it freely).
#[derive(Clone)]
pub(crate) struct Thumbs(Arc<Mutex<Inner>>);

impl Default for Thumbs {
    fn default() -> Thumbs {
        Thumbs(Arc::new(Mutex::new(Inner { cache: CostCache::new(CACHE_LIMIT), loading: HashSet::new(), names: HashMap::new(), icons: HashMap::new() })))
    }
}

fn cost(bitmap: &Bitmap) -> usize { bitmap.rgba.len() }

impl Thumbs {
    fn inner(&self) -> MutexGuard<'_, Inner> { self.0.lock().unwrap_or_else(|e| e.into_inner()) }

    /// Keeps a thumbnail (from any thread); a card already showing the item draws it at once.
    pub(crate) fn insert(&self, id: ItemId, bitmap: &Bitmap) {
        let mut inner = self.inner();
        inner.loading.remove(&id);
        let pixels = inner.cache.peek(&id).cloned().unwrap_or_default();
        pixels.set_shared(bitmap.width, bitmap.height, bitmap.rgba.clone());
        inner.cache.insert(id, pixels, cost(bitmap));
    }

    pub(crate) fn remove(&self, id: ItemId) {
        let mut inner = self.inner();
        inner.cache.remove(&id);
        inner.loading.remove(&id);
    }

    pub(crate) fn clear(&self) {
        let mut inner = self.inner();
        inner.cache.clear();
        inner.loading.clear();
    }

    /// An app's name as the Finder shows it, or one made from its identifier.
    pub(crate) fn app_name(&self, bundle_id: &str) -> String {
        if let Some(name) = self.inner().names.get(bundle_id) {
            return name.clone();
        }
        let name = system::app_name(bundle_id).unwrap_or_else(|| fallback_app_name(bundle_id));
        self.inner().names.insert(bundle_id.to_string(), name.clone());
        name
    }

    /// Names known for demo scenes (apps that may not be on this Mac).
    pub(crate) fn set_app_name(&self, bundle_id: &str, name: &str) { self.inner().names.insert(bundle_id.to_string(), name.to_string()); }
}

/// What a thumbnail is made from.
enum Source {
    /// A capture whose file isn't written yet.
    Bitmap(Bitmap),
    /// The cached thumbnail file, else the capture's file (then the thumbnail is written).
    File { store: Store, item: Item },
}

impl Source {
    fn load(self, id: ItemId) -> Option<Bitmap> {
        match self {
            Source::Bitmap(bitmap) => media::thumbnail_of_bitmap(&bitmap),
            Source::File { store, item } => {
                if let Some(cached) = media::decode_thumbnail(&disk::thumbnail_in(&store.root, id)) {
                    return Some(cached);
                }
                let made = media::thumbnail_of_file(&disk::file_in(&store.root, &item))?;
                if let Some(encoded) = media::encode_thumbnail(&made) {
                    store.enqueue(move |d| d.write_thumbnail(&encoded, id));
                }
                Some(made)
            }
        }
    }
}

/// An item's thumbnail: loaded now (empty until it's ready), then drawn without the view
/// running again.
pub(crate) fn pixels(s: &Clicke, item: &Item) -> Pixels {
    let thumbs = &s.history.thumbs;
    let id = item.id;
    {
        let mut inner = thumbs.inner();
        if let Some(pixels) = inner.cache.peek(&id) {
            return pixels.clone();
        }
        if !inner.loading.insert(id) {
            return Pixels::new();
        }
        // A placeholder the card draws; the load fills it.
        inner.cache.insert(id, Pixels::new(), 1);
    }
    let pixels = thumbs.inner().cache.peek(&id).cloned().unwrap_or_default();
    let source = match s.history.pending.get(&id) {
        Some(bitmap) => Source::Bitmap(bitmap.clone()),
        None => match store::current(s) {
            Some(store) => Source::File { store, item: item.clone() },
            None => {
                thumbs.inner().loading.remove(&id);
                return pixels;
            }
        },
    };
    let shared = thumbs.clone();
    let load = move || match source.load(id) {
        Some(bitmap) => shared.insert(id, &bitmap),
        None => {
            shared.inner().loading.remove(&id);
        }
    };
    if s.history.stores.as_ref().is_some_and(|stores| stores.threaded) {
        let _ = rune::task::spawn_background("clicke history thumbnail", load);
    } else {
        load();
    }
    pixels
}

/// An app's icon (16 points), loaded off the UI thread the first time.
pub(crate) fn app_icon(s: &Clicke, bundle_id: &str) -> Option<Pixels> {
    let thumbs = &s.history.thumbs;
    if let Some(icon) = thumbs.inner().icons.get(bundle_id) {
        return icon.clone();
    }
    let pixels = Pixels::new();
    thumbs.inner().icons.insert(bundle_id.to_string(), Some(pixels.clone()));
    let bundle = bundle_id.to_string();
    let shared = thumbs.clone();
    let load = move || match system::app_icon(&bundle, ICON_PIXELS) {
        Some(icon) => pixels.set_shared(icon.width, icon.height, icon.rgba),
        None => {
            shared.inner().icons.insert(bundle, None);
        }
    };
    if s.history.stores.as_ref().is_some_and(|stores| stores.threaded) {
        let _ = rune::task::spawn_background("clicke history app icon", load);
    } else {
        load();
    }
    thumbs.inner().icons.get(bundle_id).cloned().flatten()
}
