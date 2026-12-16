//! Applying a template (`ScreenshotTemplates.apply`): what's sensitive hidden in the layer's
//! pixels first (an undo step of its own, as Redact's), then the composition: its canvas, its
//! layers and its marks, as one undo step. A background the template draws is drawn at full
//! size and kept as a file; a macOS wallpaper is used where macOS keeps it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use clicke_core::document::{CanvasGeometry, CanvasItem, LayerImage, geometry::reference_item};
use clicke_core::style::{BackgroundImage, CanvasStyle, ExportFormat};
use clicke_core::templates::{Composition, ScreenshotAnalysis, Template, background_file_name};
use rune::Tx;

use super::annotations::{self, TemplateAnnotations};
use super::{backgrounds_folder, close, previews, run, target};
use crate::app::Clicke;
use crate::editor;

/// What applying needs, gathered on the UI thread.
struct Job {
    template: Template,
    base: CanvasItem,
    config: CanvasStyle,
    analysis: ScreenshotAnalysis,
    hides_sensitive: bool,
    app_french: bool,
    folder: PathBuf,
}

/// What the worker made: the layer's new pixels (what's sensitive hidden), the composition,
/// with its background file written.
struct Made {
    hidden: Option<Arc<LayerImage>>,
    composition: Option<Composition>,
}

/// Applies `template` to the open document, then closes the gallery.
pub fn apply(s: &mut Clicke, template: Template, tx: &mut Tx) {
    let Some(base) = target(s).cloned() else { return };
    let Some(config) = s.editor.session.as_ref().map(|session| session.doc.config.clone()) else { return };
    let folder = backgrounds_folder(s);
    let Some(gallery) = &mut s.templates.gallery else { return };
    if gallery.applying.is_some() {
        return;
    }
    let Some(analysis) = gallery.current() else { return };
    gallery.applying = Some(template);
    let source = gallery.source;
    let job = Job { template, base, config, analysis, hides_sensitive: gallery.hides_sensitive, app_french: crate::i18n::uses_french(), folder };
    run(s, "clicke-templates-apply", move || make(job), move |s, made, tx| {
        let still = s.templates.gallery.as_ref().is_some_and(|g| g.source == source);
        if still {
            land(s, made, tx);
        }
        close(s);
    }, tx);
}

/// Composes the template on the layer (its sensitive parts hidden), and writes the background
/// it draws.
fn make(job: Job) -> Made {
    let mut base = job.base;
    let hidden = if job.hides_sensitive { previews::hidden(&base, &job.analysis).map(|image| Arc::new(LayerImage::new(image))) } else { None };
    if let Some(image) = &hidden {
        base.image = image.clone();
    }
    let mut composition = previews::composition(job.template, &base, &job.config, &job.analysis, job.app_french);
    if composition.wallpaper.is_none() {
        // No macOS wallpaper here: a background drawn for it, kept as a file.
        let Some(path) = write_background(&composition, job.template, &job.folder) else { return Made { hidden, composition: None } };
        composition.config.background_image = BackgroundImage::file_path(&path.to_string_lossy());
    }
    Made { hidden, composition: Some(composition) }
}

/// Draws `composition`'s background at the canvas's pixel size into a new PNG of `folder`.
fn write_background(composition: &Composition, template: Template, folder: &Path) -> Option<PathBuf> {
    let geometry = composition.geometry();
    let (w, h) = ((geometry.pixel_size[0].round() as u32).max(1), (geometry.pixel_size[1].round() as u32).max(1));
    let image = composition.background.render(w, h);
    std::fs::create_dir_all(folder).ok()?;
    let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64) ^ (std::process::id() as u64) << 32;
    let path = folder.join(background_file_name(template, splitmix(unique)));
    clicke_mac::imageio::write(&image, ExportFormat::Png, 1.0, &path).ok()?;
    Some(path)
}

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Puts what was made in the document, unless the layer changed meanwhile.
fn land(s: &mut Clicke, made: Made, tx: &mut Tx) {
    let Some(base) = target(s).cloned() else { return };
    let Some(composition) = made.composition else { return };
    let Some(session) = &mut s.editor.session else { return };
    // What's sensitive first, in the layer's pixels: an undo step of its own.
    if let Some(image) = &made.hidden {
        session.apply(|doc, _| {
            if let Some(item) = doc.item_mut(base.id) {
                item.image = image.clone();
            }
        });
        editor::assets::make_previews(vec![image.clone()], editor::worker_handle(s));
    }
    let Some(session) = &mut s.editor.session else { return };
    let marks = composition.marks.clone();
    let geometry = composition.geometry();
    // The template and its words are one undo step (Swift's one `applyDocumentChange`).
    session.commit();
    session.change(|doc, selected| {
        doc.config = composition.config.clone();
        doc.items = composition.items.clone();
        *selected = composition.items.first().map(|i| i.id);
    });
    // Its words replace the image's annotations (none: they go away).
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let annotations = TemplateAnnotations { document: annotations::document(&marks, geometry.canvas_size, seed), content_scale: content_scale(&geometry, &composition.items) };
    if let Some(hook) = s.templates.annotations_hook {
        hook(s, annotations, tx);
    }
    editor::document_changed(s, tx);
}

/// Canvas points per layer point of the largest layer, its own scale left out
/// (`CanvasOverlayFrame.contentScale`).
fn content_scale(geometry: &CanvasGeometry, items: &[CanvasItem]) -> f64 {
    reference_item(items).map_or(1.0, |reference| geometry.layer_scale(reference) / (reference.scale.max(1.0) / 100.0))
}
