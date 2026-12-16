//! The macOS wallpapers behind the templates (`MacWallpapers.swift`): the ones macOS installed,
//! each measured once (its main color, how bright it is, a small copy to read it under a
//! text), read where macOS keeps them and never copied. Choosing them is `clicke_core`'s.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use clicke_core::image::Bitmap;
use clicke_core::raster;
use clicke_core::templates::background::Sampled;
use clicke_core::templates::palette::ScreenshotPalette;
use clicke_core::templates::wallpapers::{Candidate, matching};
use clicke_core::templates::{ScreenshotAnalysis, WallpaperChoice};

/// Every wallpaper of this Mac, measured (the first call reads them all: off the UI thread).
pub fn all() -> &'static [Candidate] {
    static ALL: OnceLock<Vec<Candidate>> = OnceLock::new();
    ALL.get_or_init(|| {
        clicke_mac::wallpaper::discover(&clicke_mac::wallpaper::Locations::standard())
            .into_iter()
            .filter_map(|wallpaper| {
                let small = small(wallpaper.thumbnail.as_deref().unwrap_or(&wallpaper.image), 64)?;
                let color = ScreenshotPalette::of(&small).first();
                let brightness = Sampled::of(&small).average();
                Some(Candidate { path: wallpaper.image.to_string_lossy().into_owned(), color, brightness })
            })
            .collect()
    })
}

/// The wallpapers for `count` templates of `analysis`, in its colors, its step and the
/// director's mood (`ScreenshotTemplates.wallpapers`), each with its small copy.
pub fn choices(analysis: &ScreenshotAnalysis, count: usize) -> Vec<WallpaperChoice> {
    let mood = analysis.plan.as_ref().and_then(|p| p.mood);
    matching(all(), &analysis.palette, count, analysis.wallpaper_step, mood)
        .into_iter()
        .map(|c| WallpaperChoice { sampled: sampled(&c.path), path: c.path, brightness: c.brightness })
        .collect()
}

/// A wallpaper's pixels at 96 points, kept for the next texts.
fn sampled(path: &str) -> Option<Sampled> {
    static SAMPLES: OnceLock<Mutex<HashMap<String, Option<Sampled>>>> = OnceLock::new();
    let samples = SAMPLES.get_or_init(Mutex::default);
    if let Some(found) = samples.lock().ok().and_then(|s| s.get(path).cloned()) {
        return found;
    }
    let made = small(Path::new(path), 96).map(|image| Sampled::of(&image));
    if let Ok(mut samples) = samples.lock() {
        samples.insert(path.to_owned(), made.clone());
    }
    made
}

/// `path`'s image at most `max` pixels on its longer side (a dynamic wallpaper's light image).
fn small(path: &Path, max: u32) -> Option<Bitmap> {
    let decoded = clicke_mac::wallpaper::load_background(path, [max as f64, max as f64], false)?;
    raster::downsample(&decoded, max).or(Some(decoded))
}
