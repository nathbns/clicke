//! Remembers, for this session, the annotations applied to editor layers
//! (`AnnotationSessionCache.swift`): annotating the same layer again brings back the original
//! image and editable annotations instead of flat pixels.
//!
//! An entry is found by the applied image itself (the same shared pixels), or else by a hash of
//! its pixels. Only a few are kept (each holds a full-resolution original), in memory only.

use std::sync::Arc;

use sha2::{Digest, Sha256};

use crate::image::Bitmap;

use super::object::AnnotationObject;

/// What an applied image was made of.
#[derive(Clone, Debug)]
pub struct Entry {
    /// The image before the annotations.
    pub base: Bitmap,
    pub objects: Vec<AnnotationObject>,
}

struct Stored {
    /// The image the annotations were applied as.
    output: Bitmap,
    entry: Entry,
    hash: [u8; 32],
}

pub struct SessionCache {
    entries: Vec<Stored>,
    capacity: usize,
}

impl Default for SessionCache {
    fn default() -> Self { SessionCache::new(3) }
}

impl SessionCache {
    pub fn new(capacity: usize) -> SessionCache { SessionCache { entries: Vec::new(), capacity: capacity.max(1) } }

    pub fn is_empty(&self) -> bool { self.entries.is_empty() }

    /// Remembers that `output` was made of `base` and `objects` (nothing to remember without
    /// annotations: the layer then shows `base` itself). Hashes `output`: call it off the UI
    /// thread for large images, or hash first with [`pixel_hash`] and use [`Self::store_hashed`].
    pub fn store(&mut self, output: Bitmap, base: Bitmap, objects: Vec<AnnotationObject>) {
        let hash = pixel_hash(&output);
        self.store_hashed(output, hash, base, objects);
    }

    pub fn store_hashed(&mut self, output: Bitmap, hash: [u8; 32], base: Bitmap, objects: Vec<AnnotationObject>) {
        if objects.is_empty() {
            return;
        }
        self.entries.retain(|s| !Arc::ptr_eq(&s.output.rgba, &output.rgba));
        self.entries.insert(0, Stored { output, entry: Entry { base, objects }, hash });
        self.entries.truncate(self.capacity);
    }

    /// The original and annotations of `image` when it's the very image applied.
    pub fn entry_identical_to(&self, image: &Bitmap) -> Option<&Entry> { self.entries.iter().find(|s| Arc::ptr_eq(&s.output.rgba, &image.rgba)).map(|s| &s.entry) }

    /// The original and annotations of an image whose pixels hash to `hash`.
    pub fn entry_with_hash(&self, hash: &[u8; 32]) -> Option<&Entry> { self.entries.iter().find(|s| &s.hash == hash).map(|s| &s.entry) }

    /// The original and annotations `image` was made of, if this session made it (the same
    /// image, or the same pixels).
    pub fn entry(&self, image: &Bitmap) -> Option<&Entry> {
        if let Some(entry) = self.entry_identical_to(image) {
            return Some(entry);
        }
        if self.entries.is_empty() {
            return None;
        }
        self.entry_with_hash(&pixel_hash(image))
    }

    pub fn remove_all(&mut self) { self.entries.clear(); }
}

/// SHA-256 of the size and the pixels.
pub fn pixel_hash(image: &Bitmap) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(image.width.to_le_bytes());
    hasher.update(image.height.to_le_bytes());
    hasher.update(&image.rgba[..]);
    hasher.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotate::test_support as s;

    fn image(value: u8) -> Bitmap { Bitmap::new(2, 2, 1.0, vec![value; 16]).unwrap() }

    #[test]
    fn finds_the_same_image_and_the_same_pixels() {
        let mut cache = SessionCache::new(2);
        let output = image(10);
        cache.store(output.clone(), image(1), vec![s::arrow(0.0, 0.0, 10.0, 10.0)]);
        assert!(cache.entry_identical_to(&output).is_some());
        let copy = image(10);
        assert!(cache.entry_identical_to(&copy).is_none());
        assert_eq!(cache.entry(&copy).unwrap().objects.len(), 1);
        assert!(cache.entry(&image(11)).is_none());
    }

    #[test]
    fn keeps_only_a_few_and_nothing_without_annotations() {
        let mut cache = SessionCache::new(2);
        cache.store(image(1), image(0), Vec::new());
        assert!(cache.is_empty());
        for v in 1..=3 {
            cache.store(image(v), image(0), vec![s::arrow(0.0, 0.0, 1.0, 1.0)]);
        }
        assert!(cache.entry(&image(1)).is_none());
        assert!(cache.entry(&image(3)).is_some());
    }
}
