//! Annotations over the whole image (`AnnotationCanvasOverlay.swift`, `AnnotationOverlayRenderer`):
//! the document's overlay drawn over the composition, on the Studio's canvas and in every
//! export, by the renderer the annotation canvas uses, so they look the same everywhere. The
//! templates' words arrive as one.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use clicke_core::annotate::censor;
use clicke_core::annotate::object::{AnnotationId, AnnotationKind};
use clicke_core::document::modes::ModeId;
use clicke_core::document::overlay::{CanvasOverlay, OverlayFrame, Placement};
use clicke_core::document::{CanvasGeometry, CanvasItem, Document};
use rune::{El, Pixels, Tx, el};

use super::render::{self, Paint, Patch};
use crate::app::Clicke;
use crate::editor::canvas::pixels_of;
use crate::editor::render::Overlay;
use crate::templates::TemplateAnnotations;

/// Annotate's overlay of the document shown on the Studio's canvas (`geometry` and `items` as
/// drawn), at `zoom` view points per canvas point on a `device_scale` screen. `None` without one.
pub fn view(doc: &Document, geometry: &CanvasGeometry, items: &[CanvasItem], zoom: f64, device_scale: f64) -> Option<El> {
    let overlay = doc.overlay(ModeId::ANNOTATE).filter(|o| !o.objects.is_empty())?;
    let placement = overlay.placement(&OverlayFrame::new(geometry, items));
    let pixels = zoom * placement.scale * device_scale;
    // Hidden areas and the magnifiers' pixels, made once per overlay and size.
    thread_local! {
        static SAMPLED: RefCell<Option<(Key, Sampled)>> = const { RefCell::new(None) };
    }
    let key = Key::of(overlay, pixels);
    let sampled = SAMPLED.with(|cell| {
        let mut cell = cell.borrow_mut();
        match &*cell {
            Some((k, sampled)) if *k == key => sampled.clone(),
            _ => {
                let sampled = Sampled::of(overlay, pixels);
                *cell = Some((key, sampled.clone()));
                sampled
            }
        }
    });
    Some(placed(overlay, placement, geometry.canvas_size, zoom, device_scale, &sampled))
}

/// What exports draw over the composition (`ExportInput::overlay`): Annotate's overlay of
/// `doc`, or `None`.
pub fn export(doc: &Document) -> Option<Overlay> {
    let overlay = doc.overlay(ModeId::ANNOTATE).filter(|o| !o.objects.is_empty())?.clone();
    let placement = overlay.placement(&OverlayFrame::of(doc));
    let canvas_size = doc.geometry().canvas_size;
    Some(Arc::new(move |zoom| {
        super::install_text_engine();
        let sampled = Sampled::of(&overlay, zoom * placement.scale);
        placed(&overlay, placement, canvas_size, zoom, 1.0, &sampled)
    }))
}

/// The overlay's objects on a canvas of `canvas_size` points drawn at `zoom`, clipped to it.
fn placed(overlay: &CanvasOverlay, placement: Placement, canvas_size: [f64; 2], zoom: f64, device_scale: f64, sampled: &Sampled) -> El {
    let z = zoom * placement.scale;
    // Magnifiers read the composition the annotations were applied over; the rest is drawn over
    // the composition as it is now.
    let content = render::compose(&Paint {
        objects: &overlay.objects,
        canvas_size: overlay.canvas_size,
        zoom: z,
        device_scale,
        base: sampled.base.as_ref(),
        draws_base: false,
        patches: &sampled.patches,
    });
    el().size((canvas_size[0] * zoom) as f32, (canvas_size[1] * zoom) as f32)
        .clip_rounded(0.0)
        .inert()
        .child(content.absolute((placement.offset[0] * zoom) as f32, (placement.offset[1] * zoom) as f32))
}

/// Identifies what [`Sampled`] was made from.
#[derive(Clone, Copy, PartialEq)]
struct Key {
    objects: usize,
    backdrop: usize,
    pixels: u64,
}

impl Key {
    fn of(overlay: &CanvasOverlay, pixels: f64) -> Key {
        Key {
            objects: Arc::as_ptr(&overlay.objects) as usize,
            backdrop: overlay.backdrop.as_ref().map_or(0, |b| Arc::as_ptr(b) as usize),
            pixels: ((pixels * 100.0).round() as u64),
        }
    }
}

/// The pixels the overlay reads under it: the hidden areas' patches, and the composition it was
/// applied over (magnifiers). Without a backdrop, hidden areas draw gray (never what's under).
#[derive(Clone, Default)]
struct Sampled {
    patches: Arc<HashMap<AnnotationId, Patch>>,
    base: Option<Pixels>,
}

impl Sampled {
    /// At `pixels` device pixels per overlay point.
    fn of(overlay: &CanvasOverlay, pixels: f64) -> Sampled {
        let Some(backdrop) = &overlay.backdrop else { return Sampled::default() };
        let patches = overlay
            .objects
            .iter()
            .filter(|o| o.kind == AnnotationKind::Censor)
            .filter_map(|o| censor::patch(o, backdrop, overlay.canvas_size, Some(pixels)).map(|p| (o.id, super::patches::pixels(&p))))
            .collect();
        Sampled { patches: Arc::new(patches), base: Some(pixels_of(backdrop)) }
    }
}

// MARK: - Templates

/// `s.templates.annotations_hook`: a template's words and marks become the image's annotations
/// (`ScreenshotTemplates.textOverlays`), replacing Annotate's overlay (none: it goes away),
/// editable in Annotate on the whole image. Part of the template's undo step when it's applied
/// in the same transaction.
pub fn take_template_annotations(s: &mut Clicke, annotations: TemplateAnnotations, tx: &mut Tx) {
    let overlay = CanvasOverlay::document_from_json(&annotations.document)
        .filter(|document| !document.objects.is_empty())
        .map(|document| CanvasOverlay::annotations(document.objects, document.canvas_size, annotations.content_scale));
    let Some(session) = &mut s.editor.session else { return };
    session.change(|doc, _| doc.set_overlay(ModeId::ANNOTATE, overlay));
    crate::editor::document_changed(s, tx);
}
