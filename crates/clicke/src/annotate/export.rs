//! Bakes the annotations into the image at its full pixel resolution (`AnnotationExporter.swift`):
//! the canvas's renderer ([`render::compose`]) laid out one point per pixel, offscreen.

use std::collections::HashMap;

use clicke_core::annotate::censor;
use clicke_core::annotate::object::{AnnotationId, AnnotationKind, AnnotationObject};
use clicke_core::image::Bitmap;
use rune::{Cx, El, Pixels};

use super::render::{self, Paint, Patch};
use crate::editor::canvas::pixels_of;
use crate::editor::render::{ExportError, render_view};

/// What the export draws.
struct Scene {
    objects: Vec<AnnotationObject>,
    canvas_size: [f64; 2],
    /// Pixels per image point.
    zoom: f64,
    base: Pixels,
    patches: HashMap<AnnotationId, Patch>,
}

fn view(s: &Scene, _: &mut Cx<Scene>) -> El {
    render::compose(&Paint { objects: &s.objects, canvas_size: s.canvas_size, zoom: s.zoom, device_scale: 1.0, base: Some(&s.base), draws_base: true, patches: &s.patches })
}

/// The annotated image, as large as `base` and at its pixel density. Blocking (hidden areas are
/// pixelated here, then the GPU draws): off the UI thread.
pub fn render(base: &Bitmap, objects: &[AnnotationObject]) -> Result<Bitmap, ExportError> {
    if objects.is_empty() {
        return Ok(base.clone());
    }
    super::install_text_engine();
    let canvas_size = base.point_size();
    let zoom = base.scale;
    let (base, objects) = (base.clone(), objects.to_vec());
    let size = [base.width, base.height];
    let scale = base.scale;
    let make = move || {
        let patches = objects
            .iter()
            .filter(|o| o.kind == AnnotationKind::Censor)
            .filter_map(|o| censor::patch(o, &base, canvas_size, Some(zoom)).map(|p| (o.id, super::patches::pixels(&p))))
            .collect();
        Scene { objects, canvas_size, zoom, base: pixels_of(&base), patches }
    };
    let mut image = render_view(make, view, size)?;
    image.scale = scale;
    Ok(image)
}
