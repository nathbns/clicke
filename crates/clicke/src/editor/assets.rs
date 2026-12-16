//! The bitmaps the canvas draws besides the layers: the background image at the size the
//! canvas shows it (the background half of `ScreenshotEditorViewModel` and
//! `ImageLoadingService.swift`), the checkerboard, and the layers' previews.
//!
//! Decoding, rendering and blurring run off the UI thread. The view asks for what it needs
//! ([`Background::wanted`]) and draws what's ready; finished work comes back through the app
//! handle. Headless runs (scenes, tests) have no handle: they load in place.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;

use clicke_core::document::LayerImage;
use clicke_core::image::Bitmap;
use clicke_core::raster;
use clicke_core::style::{BackgroundImage as ImageSource, BackgroundType, CanvasStyle};
use clicke_core::wallpaper::GeneratedWallpaper;
use clicke_core::wallpaper::render::{Purpose, render};
use rune::{AppHandle, Pixels};

use super::canvas::{BackgroundImage, pixels_of};
use crate::app::Clicke;

/// Where a background image comes from, resolved.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// A background drawn by Clické (preset id).
    Generated(String),
    /// An image file (a wallpaper, the desktop picture, a user's image).
    File(PathBuf),
}

/// A background bitmap: its source drawn `size` pixels large, blurred by `sigma` pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub source: Source,
    pub size: [u32; 2],
    pub sigma: f64,
    /// The dark image of a dynamic wallpaper.
    pub dark: bool,
}

/// The source of the canvas's background image, if it has one. `desktop` resolves the desktop
/// picture (main thread).
pub fn source(config: &CanvasStyle, desktop: impl FnOnce() -> Option<PathBuf>) -> Option<Source> {
    if config.background_type != BackgroundType::Image {
        return None;
    }
    match &config.background_image {
        ImageSource::Generated(id) => {
            let preset = GeneratedWallpaper::preset(id).unwrap_or_else(GeneratedWallpaper::default_preset);
            Some(Source::Generated(preset.id.to_string()))
        }
        ImageSource::DesktopWallpaper => desktop().map(Source::File),
        ImageSource::File(_) => config.background_image.path().map(|p| Source::File(PathBuf::from(p))),
    }
}

/// Decodes (or renders) and blurs a background. Synchronous: off the UI thread. A generated
/// wallpaper is drawn at exactly `size`; a file is decoded just large enough to cover it.
pub fn load(request: &Request) -> Option<BackgroundData> {
    let [w, h] = request.size;
    if w == 0 || h == 0 {
        return None;
    }
    let decoded = match &request.source {
        Source::Generated(id) => {
            let preset = GeneratedWallpaper::preset(id).unwrap_or_else(GeneratedWallpaper::default_preset);
            render(preset, w, h, Purpose::Background)
        }
        Source::File(path) => clicke_mac::wallpaper::load_background(path, [w as f64, h as f64], request.dark)?,
    };
    if request.sigma > 0.25 {
        return Some(BackgroundData { bitmap: raster::blurred_cover(&decoded, w, h, request.sigma), is_prepared: true });
    }
    let is_prepared = matches!(request.source, Source::Generated(_));
    Some(BackgroundData { bitmap: decoded, is_prepared })
}

/// A loaded background, before it becomes a GPU image.
#[derive(Clone)]
pub struct BackgroundData {
    pub bitmap: Bitmap,
    pub is_prepared: bool,
}

impl BackgroundData {
    pub fn image(&self) -> BackgroundImage { BackgroundImage { pixels: pixels_of(&self.bitmap), is_prepared: self.is_prepared } }
}

/// Decoded-size steps, so resizing the window doesn't re-decode at every tick.
const BUCKETS: [u32; 8] = [512, 1024, 1536, 2048, 3072, 4096, 6144, 8192];

/// The background the canvas needs when it shows a `canvas`-point canvas at `zoom`, on a
/// `device_scale` display.
pub fn preview_request(source: Source, canvas: [f64; 2], blur: f64, zoom: f64, device_scale: f64, dark: bool) -> Request {
    let longest_side = canvas[0].max(canvas[1]).max(1.0);
    let longest = longest_side * zoom.max(0.1) * device_scale;
    let bucket = BUCKETS.iter().copied().find(|b| *b as f64 >= longest).unwrap_or(8192);
    let per_point = bucket as f64 / longest_side;
    let size = [(canvas[0] * per_point).round().max(1.0) as u32, (canvas[1] * per_point).round().max(1.0) as u32];
    // Half-pixel steps of blur, so the same blur at the same size is the same request.
    let sigma = (blur.max(0.0) * per_point * 2.0).round() / 2.0;
    Request { source, size, sigma, dark }
}

/// The canvas's background image: what's shown, and what's loading.
#[derive(Default)]
pub struct Background {
    shown: Option<(Request, BackgroundImage)>,
    pending: Option<Request>,
    /// A request that couldn't be loaded (not retried every frame).
    failed: Option<Request>,
}

impl Background {
    /// The image to draw for `wanted` (a smaller or differently blurred version of the same
    /// source until the right one arrives), and starts loading `wanted` if it isn't there.
    pub fn wanted(cell: &RefCell<Background>, wanted: &Request, handle: Option<&AppHandle<Clicke>>) -> Option<BackgroundImage> {
        let mut this = cell.borrow_mut();
        let ready = this.shown.as_ref().is_some_and(|(r, _)| r == wanted);
        if !ready && this.pending.as_ref() != Some(wanted) && this.failed.as_ref() != Some(wanted) {
            match handle {
                Some(handle) => {
                    this.pending = Some(wanted.clone());
                    let handle = handle.clone();
                    let request = wanted.clone();
                    let _ = rune::task::spawn("clicke-background", move || {
                        let data = load(&request);
                        handle.update(move |s, _| s.editor.background.borrow_mut().finish(request, data));
                    });
                }
                None => {
                    let data = load(wanted);
                    this.finish_in_place(wanted.clone(), data);
                }
            }
        }
        this.shown.as_ref().filter(|(r, _)| r.source == wanted.source && r.dark == wanted.dark).map(|(_, image)| image.clone())
    }

    fn finish(&mut self, request: Request, data: Option<BackgroundData>) {
        let current = self.pending.as_ref() == Some(&request);
        if current {
            self.pending = None;
        }
        // A result for a background that's no longer wanted is dropped.
        let useful = current || self.pending.as_ref().is_none_or(|p| p.source == request.source && p.dark == request.dark);
        if useful {
            self.finish_in_place(request, data);
        }
    }

    fn finish_in_place(&mut self, request: Request, data: Option<BackgroundData>) {
        match data {
            Some(data) => self.shown = Some((request, data.image())),
            None => self.failed = Some(request),
        }
    }

    /// Releases the image (the editor closed).
    pub fn clear(&mut self) { *self = Background::default(); }

    /// The image the canvas shows now, drawn aspect-fill (for the inspector's close-ups).
    pub fn current(&self) -> Option<BackgroundImage> { self.shown.as_ref().map(|(_, image)| BackgroundImage { pixels: image.pixels.clone(), is_prepared: false }) }
}

/// The checkerboard tiles behind transparent backgrounds, light and dark (8-point squares, drawn
/// at 2 pixels per point like the Swift app's).
#[derive(Default)]
pub struct Checkerboard {
    tiles: RefCell<[Option<Pixels>; 2]>,
}

impl Checkerboard {
    pub fn tile(&self, dark: bool) -> Pixels {
        let mut tiles = self.tiles.borrow_mut();
        tiles[dark as usize].get_or_insert_with(|| pixels_of(&raster::checkerboard_tile(16, dark))).clone()
    }
}

/// Makes the preview of a large layer (at most 2048 pixels), off the UI thread when there's a
/// handle, so the canvas doesn't draw a huge bitmap at a fraction of its size.
pub fn make_previews(images: Vec<Arc<LayerImage>>, handle: Option<&AppHandle<Clicke>>) {
    let images: Vec<Arc<LayerImage>> = images.into_iter().filter(|i| i.needs_preview() && i.preview().is_none()).collect();
    if images.is_empty() {
        return;
    }
    let work = move || {
        for image in &images {
            if let Some(preview) = raster::downsample(&image.full, LayerImage::PREVIEW_MAX_PIXEL_SIZE) {
                image.set_preview(preview);
            }
        }
    };
    match handle {
        Some(handle) => {
            let handle = handle.clone();
            let _ = rune::task::spawn("clicke-previews", move || {
                work();
                // Redraw with the previews.
                handle.update(|_, _| {});
            });
        }
        None => work(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_requests_use_size_steps() {
        let source = Source::Generated("twilight".into());
        let r = preview_request(source.clone(), [1600.0, 900.0], 0.0, 0.5, 2.0, false);
        assert_eq!(r.size, [2048, 1152]);
        assert_eq!(r.sigma, 0.0);
        let r = preview_request(source, [1600.0, 900.0], 10.0, 0.5, 2.0, false);
        assert_eq!(r.sigma, 13.0);
    }

    #[test]
    fn generated_backgrounds_load_at_the_exact_size() {
        let request = Request { source: Source::Generated("ocean".into()), size: [64, 36], sigma: 0.0, dark: false };
        let data = load(&request).unwrap();
        assert_eq!((data.bitmap.width, data.bitmap.height), (64, 36));
        assert!(data.is_prepared);
        let blurred = load(&Request { sigma: 4.0, ..request }).unwrap();
        assert!(blurred.is_prepared);
    }
}
