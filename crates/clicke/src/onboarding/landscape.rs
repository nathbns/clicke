//! The macOS landscapes behind the welcome guide (`OnboardingLandscape`): a few of the Mac's
//! own wallpapers, the photographic ones first, decoded off the main thread at 1600 pixels. Until
//! they're ready (or on a Mac without any), a dusk gradient stands in.
//!
//! Not ported yet: wallpapers from app extensions and the downloaded `.madesktop` assets; the
//! ones installed in Desktop Pictures (and its `.wallpapers` bundles) are found.

use std::path::{Path, PathBuf};

use clicke_core::image::Bitmap;
use rune::{Color, El, Pixels, SurfaceFit, el};

/// How many landscapes the guide cycles through.
const COUNT: usize = 5;
/// The longest side they're decoded at.
const MAX_SIDE: u32 = 1600;
const PREFERRED: [&str; 18] = [
    "Big Sur", "Catalina Sunset", "Big Sur Coastline", "Catalina Coast", "Big Sur Mountains", "Catalina", "Big Sur Waters Edge",
    "Catalina Shoreline", "Big Sur Road", "Catalina Evening", "Sonoma Horizon", "Ventura", "Monterey", "Mojave", "High Sierra",
    "Sierra", "El Capitan", "Yosemite",
];
const FOLDERS: [&str; 2] = ["/System/Library/Desktop Pictures", "/Library/Desktop Pictures"];

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "heic" | "jpg" | "jpeg" | "png" | "tiff" | "tif"))
}

fn sorted_entries(folder: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(folder).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    entries.sort();
    entries
}

/// The wallpapers installed on this Mac, by name.
fn discover() -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    let mut push = |name: String, path: PathBuf| {
        if !found.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name)) {
            found.push((name, path));
        }
    };
    for folder in FOLDERS.map(Path::new) {
        for path in sorted_entries(folder) {
            let hidden = path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.'));
            if !hidden && is_image(&path) && let Some(name) = path.file_stem().and_then(|n| n.to_str()) {
                push(name.to_string(), path.clone());
            }
        }
        // Wallpapers in their own hidden folder, next to their videos and thumbnails.
        for bundle in sorted_entries(&folder.join(".wallpapers")) {
            let Some(name) = bundle.file_name().and_then(|n| n.to_str()).map(str::to_string) else { continue };
            let still = sorted_entries(&bundle)
                .into_iter()
                .find(|f| is_image(f) && !f.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.to_lowercase().contains("thumbnail")));
            if let Some(still) = still {
                push(name, still);
            }
        }
    }
    found
}

/// The files to show: the preferred landscapes first, then the others.
pub fn pick(wallpapers: &[(String, PathBuf)]) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = PREFERRED.iter().filter_map(|want| wallpapers.iter().find(|(n, _)| n == want).map(|(_, p)| p.clone())).collect();
    for (_, path) in wallpapers {
        if !paths.contains(path) {
            paths.push(path.clone());
        }
    }
    paths.truncate(COUNT);
    paths
}

/// An image no longer than `max` on its long side (box filter).
pub fn downscale(bitmap: &Bitmap, max: u32) -> (u32, u32, Vec<u8>) {
    let (w, h) = (bitmap.width, bitmap.height);
    let long = w.max(h).max(1);
    if long <= max {
        return (w, h, bitmap.rgba.to_vec());
    }
    let (nw, nh) = (((w as u64 * max as u64) / long as u64).max(1) as u32, ((h as u64 * max as u64) / long as u64).max(1) as u32);
    let mut out = vec![0u8; (nw * nh * 4) as usize];
    for y in 0..nh {
        let (y0, y1) = ((y as u64 * h as u64 / nh as u64) as u32, (((y + 1) as u64 * h as u64 / nh as u64) as u32).max((y as u64 * h as u64 / nh as u64) as u32 + 1));
        for x in 0..nw {
            let (x0, x1) = ((x as u64 * w as u64 / nw as u64) as u32, (((x + 1) as u64 * w as u64 / nw as u64) as u32).max((x as u64 * w as u64 / nw as u64) as u32 + 1));
            let mut sum = [0u32; 4];
            for sy in y0..y1.min(h) {
                for sx in x0..x1.min(w) {
                    let i = ((sy * w + sx) * 4) as usize;
                    for c in 0..4 {
                        sum[c] += u32::from(bitmap.rgba[i + c]);
                    }
                }
            }
            let n = ((y1.min(h) - y0) * (x1.min(w) - x0)).max(1);
            let o = ((y * nw + x) * 4) as usize;
            for c in 0..4 {
                out[o + c] = (sum[c] / n) as u8;
            }
        }
    }
    (nw, nh, out)
}

/// Finds and decodes the landscapes (blocking: call off the main thread).
pub fn load() -> Vec<Pixels> {
    pick(&discover())
        .into_iter()
        .filter_map(|path| clicke_mac::imageio::decode_file(&path).ok())
        .map(|bitmap| {
            let (w, h, rgba) = downscale(&bitmap, MAX_SIDE);
            Pixels::from_rgba(w, h, rgba)
        })
        .collect()
}

/// Starts loading them, once; the guide redraws when they arrive.
pub fn load_if_needed(s: &mut crate::app::Clicke) {
    let o = &mut s.onboarding;
    if o.landscapes_requested || cfg!(test) {
        return;
    }
    o.landscapes_requested = true;
    let Some(handle) = s.handle.clone() else { return };
    let _ = rune::task::spawn("clicke onboarding landscapes", move || {
        let images = load();
        handle.update(move |s, tx| {
            s.onboarding.landscapes = images;
            // The first picture fades in.
            tx.animated();
        });
    });
}

/// The fallback: a dusk gradient (top to bottom).
pub fn fallback() -> El {
    el().linear_gradient(std::f32::consts::PI, [
        (0.0, Color::srgb_u8(41, 56, 97)),
        (0.5, Color::srgb_u8(115, 107, 140)),
        (1.0, Color::srgb_u8(219, 158, 122)),
    ])
}

/// A landscape filling `size`, cropped like `.fill`.
pub fn view(image: Option<&Pixels>, size: (f32, f32)) -> El {
    let base = match image {
        Some(pixels) => el().pixels_fit(pixels, SurfaceFit::Fill),
        None => fallback(),
    };
    base.size(size.0, size.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferred_landscapes_come_first() {
        let found = vec![
            ("Tahoe Day".to_string(), PathBuf::from("/t.heic")),
            ("Sonoma Horizon".to_string(), PathBuf::from("/s.heic")),
            ("Big Sur".to_string(), PathBuf::from("/b.heic")),
        ];
        assert_eq!(pick(&found), vec![PathBuf::from("/b.heic"), PathBuf::from("/s.heic"), PathBuf::from("/t.heic")]);
    }

    #[test]
    fn downscales_by_averaging() {
        let bitmap = Bitmap::new(4, 2, 1.0, vec![255u8; 32]).expect("bitmap");
        let (w, h, rgba) = downscale(&bitmap, 2);
        assert_eq!((w, h), (2, 1));
        assert!(rgba.iter().all(|&v| v == 255));
        let small = Bitmap::new(1, 1, 1.0, vec![1u8, 2, 3, 4]).expect("bitmap");
        assert_eq!(downscale(&small, 2), (1, 1, vec![1, 2, 3, 4]));
    }
}
