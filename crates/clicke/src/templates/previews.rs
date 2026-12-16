//! The gallery's tiles (`ScreenshotTemplates.previews`): the user's capture composed with each
//! template it suits, rendered small by the export renderer, its marks drawn over it. Blocking:
//! off the UI thread. Never a decorative picture: always the capture itself.

use std::path::PathBuf;
use std::sync::Arc;

use clicke_core::document::{CanvasItem, LayerImage};
use clicke_core::image::Bitmap;
use clicke_core::style::CanvasStyle;
use clicke_core::templates::sensitive;
use clicke_core::templates::{Composition, Context, Rect, ScreenshotAnalysis, Template, WallpaperChoice};

use super::{draw, wallpapers};
use crate::editor::assets::{self, Request};
use crate::editor::render::{self, ExportInput};

/// The longest side of a tile's image, in pixels.
pub const MAX_PIXEL_SIZE: f64 = 720.0;

/// What a set of previews is made from (gathered on the UI thread).
#[derive(Clone)]
pub struct Job {
    /// The screenshot layer.
    pub base: CanvasItem,
    pub config: CanvasStyle,
    /// The analysis shown: the director's ideas, the step's colors.
    pub analysis: ScreenshotAnalysis,
    pub hides_sensitive: bool,
    pub app_french: bool,
    /// Picks a dynamic wallpaper's dark image.
    pub dark: bool,
}

/// One tile.
#[derive(Clone)]
pub struct Preview {
    pub template: Template,
    pub image: Arc<Bitmap>,
}

/// `base` with what's sensitive on it hidden (`SensitiveBlur.hidden`), or `None` when nothing
/// is.
pub fn hidden(base: &CanvasItem, analysis: &ScreenshotAnalysis) -> Option<Bitmap> {
    let sheet = analysis.sheet.as_ref()?;
    let full = &base.image.full;
    let visible = Rect::from_array(base.crop.pixel_rect(base.image.pixel_size()));
    sensitive::hidden(full, sheet, visible, base.image.point_size()[0])
}

/// The compositions of every recommended template, each on its wallpaper (when its look has
/// one).
pub fn compositions(base: &CanvasItem, config: &CanvasStyle, analysis: &ScreenshotAnalysis, app_french: bool) -> Vec<(Template, Composition)> {
    let templates = Template::recommended(analysis);
    let choices: Vec<WallpaperChoice> = wallpapers::choices(analysis, templates.len());
    let measure = draw::CoreTextMeasure;
    let cx = Context { measure: &measure, app_french };
    templates.into_iter().enumerate().map(|(i, t)| (t, t.compose(base, config, analysis, choices.get(i), &cx))).collect()
}

/// `template`'s composition, on the wallpaper its tile has (the first one when it has none).
pub fn composition(template: Template, base: &CanvasItem, config: &CanvasStyle, analysis: &ScreenshotAnalysis, app_french: bool) -> Composition {
    let templates = Template::recommended(analysis);
    let choices: Vec<WallpaperChoice> = wallpapers::choices(analysis, templates.len());
    let index = templates.iter().position(|t| *t == template).unwrap_or(0);
    let measure = draw::CoreTextMeasure;
    template.compose(base, config, analysis, choices.get(index), &Context { measure: &measure, app_french })
}

/// Renders the tiles.
pub fn render(job: Job) -> Vec<Preview> {
    let mut base = job.base.clone();
    // Shown with what's sensitive hidden, as it will be.
    if job.hides_sensitive
        && let Some(image) = hidden(&base, &job.analysis)
    {
        base.image = Arc::new(LayerImage::new(image));
    }
    compositions(&base, &job.config, &job.analysis, job.app_french)
        .into_iter()
        .filter_map(|(template, composition)| {
            let image = render::render_scaled(input(composition, job.dark, MAX_PIXEL_SIZE), MAX_PIXEL_SIZE).ok()?;
            Some(Preview { template, image: Arc::new(image) })
        })
        .collect()
}

/// What the renderer draws for `composition`: its wallpaper (blurred as its canvas says) or
/// its own background drawn at the preview's size, and its marks.
pub fn input(composition: Composition, dark: bool, max_pixel_size: f64) -> ExportInput {
    let geometry = composition.geometry();
    let canvas = geometry.canvas_size;
    let (background, prepared_background) = match &composition.wallpaper {
        Some(path) => {
            let request = Request {
                source: assets::Source::File(PathBuf::from(path)),
                size: [geometry.pixel_size[0] as u32, geometry.pixel_size[1] as u32],
                sigma: composition.config.effects.blur.max(0.0) * geometry.pixel_scale,
                dark,
            };
            (Some(request), None)
        }
        None => {
            let scale = (max_pixel_size / canvas[0].max(canvas[1]).max(1.0)).min(geometry.pixel_scale);
            let (w, h) = (((canvas[0] * scale).round() as u32).max(1), ((canvas[1] * scale).round() as u32).max(1));
            (None, Some(Arc::new(composition.background.render_thumbnail(w, h))))
        }
    };
    let overlay = (!composition.marks.is_empty()).then(|| draw::overlay(composition.marks.clone(), canvas));
    ExportInput { config: composition.config, items: composition.items, background, prepared_background, overlay }
}
