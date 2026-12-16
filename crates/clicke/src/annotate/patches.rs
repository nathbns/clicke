//! The canvas's pixelated and blurred patches (`CensorPatchCache.swift`): made from the preview
//! when the canvas first draws an area (at once when small, else in the background), and the
//! blur smoothed for the zoom in the background. Kept until the area changes.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use clicke_core::annotate::censor::{self, CensorKey, CensorPatch};
use clicke_core::annotate::object::{AnnotationId, AnnotationObject};
use clicke_core::annotate::style::CensorMode;
use clicke_core::image::Bitmap;
use rune::AppHandle;

use super::render::Patch;
use crate::app::Clicke;
use crate::editor::canvas::pixels_of;

/// Areas up to this many source pixels are pixelated while the canvas draws.
const SYNCHRONOUS_PIXEL_LIMIT: f64 = 1_200_000.0;

struct Entry {
    key: CensorKey,
    patch: Patch,
    smoothing: Option<f64>,
}

#[derive(Default)]
pub struct Patches {
    entries: HashMap<AnnotationId, Entry>,
    /// What's being made in the background, by area.
    pending: HashMap<AnnotationId, (CensorKey, Option<f64>)>,
}

/// A patch, ready to draw.
pub fn pixels(patch: &CensorPatch) -> Patch {
    Patch { rect: patch.rect, mode: patch.mode, grid: pixels_of(&patch.grid), smoothed: patch.smoothed.as_ref().map(pixels_of) }
}

/// Blur smoothing at quarter steps, from 0.25 to 2 pixels per point.
fn quantized(scale: f64) -> f64 { (scale.clamp(0.25, 2.0) * 4.0).round() / 4.0 }

impl Patches {
    /// The patches of the hidden areas among `objects`, as far as they're ready. `source` is
    /// the image the canvas shows; `smoothing` its pixels per image point on screen.
    pub fn get(&mut self, objects: &[AnnotationObject], source: &Bitmap, canvas_size: [f64; 2], smoothing: f64, handle: Option<&AppHandle<Clicke>>) -> HashMap<AnnotationId, Patch> {
        let mut out = HashMap::new();
        for object in objects {
            let Some(key) = censor::key(object) else { continue };
            if let Some(patch) = self.patch(object, key, source, canvas_size, quantized(smoothing), handle) {
                out.insert(object.id, patch);
            }
        }
        out
    }

    fn patch(&mut self, object: &AnnotationObject, key: CensorKey, source: &Bitmap, canvas_size: [f64; 2], scale: f64, handle: Option<&AppHandle<Clicke>>) -> Option<Patch> {
        let is_blur = object.style.censor_mode == CensorMode::Blur;
        let Some(handle) = handle else {
            // Headless: everything at once.
            if self.entries.get(&object.id).is_none_or(|e| e.key != key) {
                let patch = censor::patch(object, source, canvas_size, is_blur.then_some(scale))?;
                self.entries.insert(object.id, Entry { key, patch: pixels(&patch), smoothing: is_blur.then_some(scale) });
            }
            return self.entries.get(&object.id).map(|e| e.patch.clone());
        };
        if let Some(entry) = self.entries.get(&object.id)
            && entry.key == key
        {
            let patch = entry.patch.clone();
            if is_blur && entry.smoothing != Some(scale) && self.pending.get(&object.id) != Some(&(key, Some(scale))) {
                self.schedule(object, key, Some(scale), source, canvas_size, handle, 60);
            }
            return Some(patch);
        }
        let pixels_per_point = source.width as f64 / canvas_size[0].max(1.0);
        let rect = key.rect;
        if rect.width * rect.height * pixels_per_point * pixels_per_point <= SYNCHRONOUS_PIXEL_LIMIT
            && let Some(patch) = censor::patch(object, source, canvas_size, None)
        {
            self.entries.insert(object.id, Entry { key, patch: pixels(&patch), smoothing: None });
            if is_blur {
                self.schedule(object, key, Some(scale), source, canvas_size, handle, 60);
            } else {
                self.pending.remove(&object.id);
            }
            return self.entries.get(&object.id).map(|e| e.patch.clone());
        }
        if self.pending.get(&object.id).map(|p| p.0) != Some(key) {
            self.schedule(object, key, is_blur.then_some(scale), source, canvas_size, handle, 16);
        }
        // The last patch, stretched over the area meanwhile (never what's underneath).
        self.entries.get(&object.id).map(|e| Patch { rect, ..e.patch.clone() })
    }

    #[allow(clippy::too_many_arguments)]
    fn schedule(&mut self, object: &AnnotationObject, key: CensorKey, smoothing: Option<f64>, source: &Bitmap, canvas_size: [f64; 2], handle: &AppHandle<Clicke>, delay_ms: u64) {
        self.pending.insert(object.id, (key, smoothing));
        let (object, source, handle) = (object.clone(), source.clone(), handle.clone());
        let _ = rune::task::spawn_after("annotate-patch", Duration::from_millis(delay_ms), move || {
            let id = object.id;
            let still_wanted = move |s: &Clicke| s.annotate.session.as_ref().is_some_and(|x| x.patches.borrow().pending.get(&id) == Some(&(key, smoothing)));
            let patch = censor::patch(&object, &source, canvas_size, smoothing);
            handle.update(move |s, _| {
                if !still_wanted(s) {
                    return;
                }
                let Some(session) = &s.annotate.session else { return };
                let mut patches = session.patches.borrow_mut();
                patches.pending.remove(&object.id);
                if let Some(patch) = patch {
                    patches.entries.insert(object.id, Entry { key, patch: pixels(&patch), smoothing });
                }
            });
        });
    }

    /// Forgets the areas that are gone.
    pub fn prune(&mut self, ids: &HashSet<AnnotationId>) {
        self.entries.retain(|id, _| ids.contains(id));
        self.pending.retain(|id, _| ids.contains(id));
    }
}
