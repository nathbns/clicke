//! Templates ("Modèles", `clické/Pro/Templates`): the gallery of ready-made compositions of the
//! user's image, opened from the Studio's toolbar, and the art director that picks them and
//! writes their words (Apple Intelligence, Ollama or Claude, through `clicke-ai`).
//!
//! The gallery reads the capture once ([`reading`]), shows each template it suits rendered with
//! the capture itself ([`previews`], off the UI thread, cached per step), asks the director for
//! ideas ([`director`]), and applies the one chosen as one undo step ([`apply`]). Every capture
//! still opens with the default look: a template only applies when the user picks it.

mod annotations;
mod apply;
mod director;
pub mod draw;
mod gallery;
mod previews;
mod reading;
mod scenes;
#[cfg(test)]
mod tests;
mod wallpapers;

use std::collections::HashMap;
use std::path::PathBuf;

use clicke_ai::Engine;
use clicke_ai::ollama::OllamaModel;
use clicke_core::cancel::Cancel;
use clicke_core::document::{CanvasItem, LayerCrop};
use clicke_core::image::Bitmap;
use clicke_core::templates::{ScreenshotAnalysis, Template, TemplatePlan};
use rune::{Pixels, Tx};

pub use annotations::TemplateAnnotations;
pub use gallery::{toolbar_button, view};
pub use scenes::SCENES;

use crate::app::Clicke;
use crate::editor;

/// The templates' state (`s.templates`).
#[derive(Default)]
pub struct Templates {
    /// The gallery, while it's open.
    pub gallery: Option<Gallery>,
    /// Annotate's hook: receives an applied template's words and marks as the image's
    /// annotations (Swift's Annotate overlay payload; no objects when it has none), in the
    /// template's undo step. Set at startup (`annotate::overlay::take_template_annotations`).
    pub annotations_hook: Option<fn(&mut Clicke, TemplateAnnotations, &mut Tx)>,
    /// Where the drawn backgrounds are written; `None`: the app's support folder (tests set a
    /// temporary one).
    pub backgrounds_folder: Option<PathBuf>,
}

/// The gallery's state (`TemplateGalleryView`'s).
pub struct Gallery {
    /// The layer it composes, and its pixels when it opened.
    pub item_id: u64,
    source: (u64, LayerCrop),
    pub analysis: Option<ScreenshotAnalysis>,
    /// The art director's ideas, once they came.
    pub plan: Option<TemplatePlan>,
    /// Bumped with each new plan (the previews' cache key).
    plan_version: u64,
    pub is_directing: bool,
    pub director_error: Option<String>,
    /// Who can come up with ideas here, looked up when the gallery opens.
    pub engines: Vec<Engine>,
    /// The Ollama model asked, the best installed one (when Ollama runs).
    pub ollama_model: Option<OllamaModel>,
    pub previews: Vec<Tile>,
    /// "Other Styles" and "Other Ideas" turn it.
    pub step: i64,
    pub is_loading: bool,
    pub applying: Option<Template>,
    /// Offered, on by default, when the capture shows something personal.
    pub hides_sensitive: bool,
    /// The previews asked last (an older answer is dropped).
    generation: u64,
    cache: HashMap<(i64, u64, bool), Vec<Tile>>,
    cancel: Cancel,
}

/// A tile: a template and its preview.
#[derive(Clone)]
pub struct Tile {
    pub template: Template,
    pub pixels: Pixels,
    pub size: [u32; 2],
}

impl Tile {
    fn new(template: Template, image: &Bitmap) -> Tile { Tile { template, pixels: editor::canvas::pixels_of(image), size: [image.width, image.height] } }
}

impl Gallery {
    fn new(item: &CanvasItem) -> Gallery {
        Gallery {
            item_id: item.id,
            source: (item.image.id, item.crop),
            analysis: None,
            plan: None,
            plan_version: 0,
            is_directing: false,
            director_error: None,
            engines: Vec::new(),
            ollama_model: None,
            previews: Vec::new(),
            step: 0,
            is_loading: true,
            applying: None,
            hides_sensitive: true,
            generation: 0,
            cache: HashMap::new(),
            cancel: Cancel::new(),
        }
    }

    /// The analysis the previews show: the director's ideas when they came, in the step's
    /// colors (`current()`).
    pub fn current(&self) -> Option<ScreenshotAnalysis> {
        let analysis = self.analysis.as_ref()?;
        let mut shown = self.plan.as_ref().map_or_else(|| analysis.clone(), |plan| analysis.directed(plan));
        shown.palette = analysis.palette.shifted(self.step);
        shown.wallpaper_step = self.step;
        Some(shown)
    }

    /// How many details the capture shows that are personal.
    pub fn sensitive_count(&self) -> usize { self.analysis.as_ref().and_then(|a| a.sheet.as_ref()).map_or(0, |s| s.sensitive.len()) }

    pub fn is_busy(&self) -> bool { self.is_loading || self.applying.is_some() }
}

/// The layer the gallery composes: the selected one, else the front-most.
fn target(s: &Clicke) -> Option<&CanvasItem> {
    let session = s.editor.session.as_ref()?;
    match &s.templates.gallery {
        Some(g) => session.doc.item(g.item_id),
        None => session.target_item(),
    }
}

/// The layer's visible pixels (what's read and shown to the director).
fn visible_pixels(item: &CanvasItem) -> Bitmap { item.image.cropped(&item.crop) }

/// Runs `work` off the UI thread and lands its result with `land`; in place when headless
/// (scenes, tests).
fn run<T: Send + 'static>(s: &mut Clicke, name: &'static str, work: impl FnOnce() -> T + Send + 'static, land: impl FnOnce(&mut Clicke, T, &mut Tx) + Send + 'static, tx: &mut Tx) {
    match editor::worker_handle(s).cloned() {
        Some(handle) => {
            let _ = rune::task::spawn(name, move || {
                let result = work();
                handle.update(move |s, tx| land(s, result, tx));
            });
        }
        None => land(s, work(), tx),
    }
}

// MARK: - Opening and closing

/// Opens the gallery on the selected layer (the Templates button).
pub fn open(s: &mut Clicke, tx: &mut Tx) {
    if s.templates.gallery.is_some() && target_changed(s) {
        close(s);
    }
    if s.templates.gallery.is_some() || editor::modes::is_finishing(s) {
        return;
    }
    let Some(item) = target(s) else { return };
    s.templates.gallery = Some(Gallery::new(item));
    if editor::worker_handle(s).is_none() {
        // Without the app running (scenes, tests), no model is asked, nor looked for.
        load(s, tx);
        return;
    }
    run(s, "clicke-templates-engines", director::available_engines, |s, (engines, model), tx| {
        let Some(gallery) = &mut s.templates.gallery else { return };
        gallery.engines = engines;
        gallery.ollama_model = model;
        load(s, tx);
    }, tx);
}

/// Closes the gallery (Cancel, Escape, or once a template is applied).
pub fn close(s: &mut Clicke) {
    if let Some(gallery) = s.templates.gallery.take() {
        gallery.cancel.cancel();
    }
}

/// The gallery's layer is gone or its pixels changed: what was read no longer applies.
pub(crate) fn target_changed(s: &Clicke) -> bool {
    let Some(gallery) = &s.templates.gallery else { return true };
    target(s).is_none_or(|item| (item.image.id, item.crop) != gallery.source)
}

// MARK: - Loading

/// Reads the capture (once), then shows the previews of what's current (`load()`).
pub fn load(s: &mut Clicke, tx: &mut Tx) {
    if target_changed(s) {
        close(s);
        return;
    }
    let Some((image, crop)) = target(s).map(|item| (item.image.clone(), item.crop)) else { return };
    let Some(gallery) = &mut s.templates.gallery else { return };
    gallery.is_loading = gallery.previews.is_empty();
    if gallery.analysis.is_some() {
        show_previews(s, tx);
        return;
    }
    let cancel = gallery.cancel.clone();
    let source = gallery.source;
    run(s, "clicke-templates-reading", move || reading::analyze(&image.cropped(&crop), &cancel), move |s, analysis, tx| {
        let Some(gallery) = &mut s.templates.gallery else { return };
        if gallery.source != source {
            return;
        }
        gallery.analysis = Some(analysis);
        if gallery.plan.is_none() && !gallery.is_directing {
            director::direct(s, Vec::new(), tx);
        }
        show_previews(s, tx);
    }, tx);
}

/// Shows the previews of the current analysis, from the cache or rendered.
fn show_previews(s: &mut Clicke, tx: &mut Tx) {
    let Some(item) = target(s).cloned() else { return };
    let Some(session) = &s.editor.session else { return };
    let config = session.doc.config.clone();
    let Some(gallery) = &mut s.templates.gallery else { return };
    let Some(analysis) = gallery.current() else { return };
    let key = (gallery.step, gallery.plan_version, gallery.hides_sensitive);
    if let Some(tiles) = gallery.cache.get(&key) {
        gallery.previews = tiles.clone();
        gallery.is_loading = false;
        return;
    }
    gallery.generation += 1;
    let generation = gallery.generation;
    let job = previews::Job { base: item, config, analysis, hides_sensitive: gallery.hides_sensitive, app_french: crate::i18n::uses_french(), dark: clicke_mac::wallpaper::system_is_dark() };
    run(s, "clicke-templates-previews", move || previews::render(job), move |s, rendered, _tx| {
        let Some(gallery) = &mut s.templates.gallery else { return };
        let tiles: Vec<Tile> = rendered.iter().map(|p| Tile::new(p.template, &p.image)).collect();
        gallery.cache.insert(key, tiles.clone());
        if gallery.generation == generation {
            gallery.previews = tiles;
            gallery.is_loading = false;
        }
    }, tx);
}

// MARK: - The gallery's controls

/// "Other Styles": other wallpapers, colors and frames.
pub fn other_styles(s: &mut Clicke, tx: &mut Tx) {
    let Some(gallery) = &mut s.templates.gallery else { return };
    if gallery.is_busy() {
        return;
    }
    gallery.step += 1;
    load(s, tx);
}

/// "Other Ideas": other templates, other words, and other styles.
pub fn other_ideas(s: &mut Clicke, tx: &mut Tx) {
    let Some(gallery) = &mut s.templates.gallery else { return };
    if gallery.is_busy() || gallery.is_directing {
        return;
    }
    gallery.step += 1;
    let avoiding: Vec<Template> = gallery.previews.iter().take(3).map(|t| t.template).collect();
    director::direct(s, avoiding, tx);
}

/// The "Hide sensitive details" checkbox.
pub fn toggle_hides_sensitive(s: &mut Clicke, tx: &mut Tx) {
    let Some(gallery) = &mut s.templates.gallery else { return };
    if gallery.is_busy() {
        return;
    }
    gallery.hides_sensitive = !gallery.hides_sensitive;
    load(s, tx);
}

/// A tile was clicked: the template applies (one undo step), then the gallery closes.
pub fn choose(s: &mut Clicke, template: Template, tx: &mut Tx) { apply::apply(s, template, tx) }

/// The engine chosen in the "Ideas" picker (`TemplatesDirector`).
pub fn choose_engine(s: &mut Clicke, engine: Engine, tx: &mut Tx) {
    clicke_mac::prefs::set_string(director::ENGINE_KEY, engine.raw());
    director::direct(s, Vec::new(), tx);
}

/// Where the drawn backgrounds are kept: `~/Library/Application Support/<domain>/Templates`.
fn backgrounds_folder(s: &Clicke) -> PathBuf {
    if let Some(folder) = &s.templates.backgrounds_folder {
        return folder.clone();
    }
    let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("/tmp"), PathBuf::from);
    home.join("Library/Application Support").join(clicke_mac::prefs::domain()).join(clicke_core::templates::BACKGROUNDS_FOLDER)
}
