//! The templates' backgrounds (`TemplateBackgrounds` in `ScreenshotTemplates.swift` and
//! `TemplateLook.swift`), from the screenshot's two main hues, and how bright a background is
//! under a text (`MacWallpapers.Sampled`).
//!
//! A background is described like a generated wallpaper's `Spec`, but owned (its colors come
//! from the capture). [`Background::spec`] makes the renderer's `Spec` of it: each different
//! background is made once and kept for the app's life (the renderer takes `'static` specs).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use super::palette::LookColor;
use super::rect::Rect;
use crate::image::Bitmap;
use crate::wallpaper::render::{Purpose, render};
use crate::wallpaper::{Band, Blob, GeneratedWallpaper, Group, MeshPoint, Spec, Spotlight};

/// A soft disc of color.
#[derive(Clone, Debug, PartialEq)]
pub struct BlobSpec {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub color: String,
    pub opacity: f32,
    pub glows: bool,
}

/// A color of a mesh gradient.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshSpec {
    pub x: f32,
    pub y: f32,
    pub color: String,
    pub radius: f32,
}

/// A soft cone of light.
#[derive(Clone, Debug, PartialEq)]
pub struct SpotlightSpec {
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub spread: f32,
    pub reach: f32,
    pub color: String,
    pub intensity: f32,
}

/// A ribbon of light.
#[derive(Clone, Debug, PartialEq)]
pub struct BandSpec {
    pub y: f32,
    pub amplitude: f32,
    pub frequency: f32,
    pub phase: f32,
    pub thickness: f32,
    pub color: String,
    pub opacity: f32,
    pub streaks: f32,
    pub tilt: f32,
}

/// A template's background (`GeneratedWallpaper.Spec`, owned).
#[derive(Clone, Debug, PartialEq)]
pub struct Background {
    pub base: Vec<String>,
    pub angle: f32,
    pub mesh: Vec<MeshSpec>,
    pub vibrance: f32,
    pub blobs: Vec<BlobSpec>,
    pub bands: Vec<BandSpec>,
    pub spotlights: Vec<SpotlightSpec>,
    pub warp: f32,
    pub warp_phase: f32,
    pub vignette: f32,
    pub grain: f32,
}

impl Default for Background {
    fn default() -> Background {
        let d = Spec::DEFAULT;
        Background {
            base: d.base.iter().map(|s| s.to_string()).collect(),
            angle: d.angle,
            mesh: Vec::new(),
            vibrance: d.vibrance,
            blobs: Vec::new(),
            bands: Vec::new(),
            spotlights: Vec::new(),
            warp: d.warp,
            warp_phase: d.warp_phase,
            vignette: d.vignette,
            grain: d.grain,
        }
    }
}

fn hex(color: LookColor, saturation: f64, brightness: f64) -> String { color.with(saturation, brightness).hex() }

fn blob(x: f32, y: f32, radius: f32, color: String, opacity: f32, glows: bool) -> BlobSpec { BlobSpec { x, y, radius, color, opacity, glows } }

/// Each made spec, by its description.
static SPECS: LazyLock<Mutex<HashMap<String, Spec>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn leak_str(s: &str) -> &'static str { Box::leak(s.to_owned().into_boxed_str()) }

fn leak<T>(items: Vec<T>) -> &'static [T] { Box::leak(items.into_boxed_slice()) }

impl Background {
    pub fn deep(first: LookColor, second: LookColor) -> Background {
        Background {
            base: vec![hex(first, 0.75, 0.09), hex(first, 0.7, 0.17)],
            blobs: vec![blob(0.16, 0.1, 0.5, hex(first, 0.85, 0.85), 0.42, true), blob(0.9, 0.95, 0.55, hex(second, 0.8, 0.8), 0.36, true)],
            vignette: 0.35,
            grain: 3.0,
            ..Background::default()
        }
    }

    pub fn spotlight(first: LookColor, second: LookColor) -> Background {
        Background {
            base: vec![hex(second, 0.6, 0.05), hex(first, 0.7, 0.13)],
            spotlights: vec![SpotlightSpec { x: 0.5, y: -0.25, angle: 0.0, spread: 18.0, reach: 1.4, color: hex(first, 0.2, 1.0), intensity: 0.26 }],
            bands: vec![BandSpec {
                y: 0.84,
                amplitude: 0.05,
                frequency: 0.7,
                phase: 0.2,
                thickness: 0.09,
                color: hex(first, 0.8, 0.9),
                opacity: 0.5,
                streaks: 0.3,
                tilt: -0.1,
            }],
            vignette: 0.42,
            grain: 3.0,
            ..Background::default()
        }
    }

    pub fn vivid(first: LookColor, second: LookColor) -> Background {
        let mesh = |x: f32, y: f32, color: String| MeshSpec { x, y, color, radius: 0.45 };
        Background {
            mesh: vec![
                mesh(0.05, 0.05, hex(first, 0.85, 0.95)),
                mesh(0.95, 0.1, hex(second, 0.85, 0.95)),
                mesh(0.1, 0.95, hex(second.turned(30.0), 0.8, 0.85)),
                mesh(0.9, 0.92, hex(first.turned(-30.0), 0.9, 0.7)),
            ],
            vibrance: 0.6,
            warp: 0.1,
            warp_phase: 0.3,
            grain: 2.5,
            ..Background::default()
        }
    }

    /// Dark on the left (for the words), a glow of the screenshot's color behind it on the right.
    pub fn hero_glow(first: LookColor, second: LookColor) -> Background {
        Background {
            base: vec![hex(first, 0.7, 0.06), hex(first, 0.75, 0.12)],
            angle: 90.0,
            blobs: vec![blob(0.78, 0.42, 0.62, hex(first, 0.85, 0.85), 0.5, true), blob(0.18, 1.05, 0.5, hex(second, 0.8, 0.75), 0.28, true)],
            vignette: 0.3,
            grain: 3.0,
            ..Background::default()
        }
    }

    pub fn paper(first: LookColor, second: LookColor) -> Background {
        Background {
            base: vec![hex(first, 0.05, 0.98), hex(second, 0.07, 0.95)],
            angle: 135.0,
            blobs: vec![blob(0.1, 0.12, 0.6, hex(first, 0.26, 1.0), 0.55, false), blob(0.92, 0.88, 0.6, hex(second, 0.22, 1.0), 0.5, false)],
            grain: 2.0,
            ..Background::default()
        }
    }

    /// One color from the screenshot's, in `mood`'s light, barely graded.
    pub fn flat(color: LookColor, mood: super::director::Mood) -> Background {
        use super::director::Mood;
        let (saturation, brightness): (f64, f64) = match mood {
            Mood::Dark => (0.55, 0.13),
            Mood::Light => (0.07, 0.95),
            Mood::Vivid => (0.72, 0.78),
            Mood::Calm => (0.28, 0.72),
        };
        Background {
            base: vec![hex(color, saturation, (brightness + 0.04).min(1.0)), hex(color, saturation, (brightness - 0.04).max(0.0))],
            angle: 160.0,
            grain: 2.0,
            ..Background::default()
        }
    }

    /// The renderer's spec of it (made once per different background).
    pub fn spec(&self) -> Spec {
        let key = format!("{self:?}");
        let mut specs = SPECS.lock().unwrap_or_else(|e| e.into_inner());
        *specs.entry(key).or_insert_with(|| self.make_spec())
    }

    fn make_spec(&self) -> Spec {
        Spec {
            base: leak(self.base.iter().map(|s| leak_str(s)).collect()),
            angle: self.angle,
            mesh: leak(self.mesh.iter().map(|m| MeshPoint { x: m.x, y: m.y, color: leak_str(&m.color), radius: m.radius }).collect()),
            vibrance: self.vibrance,
            blobs: leak(self.blobs.iter().map(|b| Blob { x: b.x, y: b.y, radius: b.radius, color: leak_str(&b.color), opacity: b.opacity, glows: b.glows }).collect()),
            waves: &[],
            bands: leak(
                self.bands
                    .iter()
                    .map(|b| Band {
                        y: b.y,
                        amplitude: b.amplitude,
                        frequency: b.frequency,
                        phase: b.phase,
                        thickness: b.thickness,
                        color: leak_str(&b.color),
                        opacity: b.opacity,
                        streaks: b.streaks,
                        tilt: b.tilt,
                        ..Band::DEFAULT
                    })
                    .collect(),
            ),
            spotlights: leak(
                self.spotlights
                    .iter()
                    .map(|s| Spotlight { x: s.x, y: s.y, angle: s.angle, spread: s.spread, reach: s.reach, color: leak_str(&s.color), intensity: s.intensity })
                    .collect(),
            ),
            warp: self.warp,
            warp_scale: Spec::DEFAULT.warp_scale,
            warp_phase: self.warp_phase,
            vignette: self.vignette,
            grain: self.grain,
        }
    }

    /// The generated wallpaper drawing it.
    pub fn wallpaper(&self) -> GeneratedWallpaper { GeneratedWallpaper { id: "template", group: Group::Mesh, spec: self.spec() } }

    /// Drawn `width × height` pixels large (a background: its grain as the export has it).
    pub fn render(&self, width: u32, height: u32) -> Bitmap { render(&self.wallpaper(), width, height, Purpose::Background) }

    /// Drawn small, for a preview (its grain stays visible).
    pub fn render_thumbnail(&self, width: u32, height: u32) -> Bitmap { render(&self.wallpaper(), width, height, Purpose::Thumbnail) }

    /// How bright it is under each region (0…1 of a canvas of `aspect`), from a small copy.
    pub fn brightness(&self, aspect: f64) -> Sampled {
        let width = 96.0;
        let height = (width / aspect.max(0.1)).round().max(8.0);
        Sampled::of(&self.render_thumbnail(width as u32, height as u32))
    }
}

/// A background's pixels, small, top row first (`MacWallpapers.Sampled`).
#[derive(Clone, Debug, PartialEq)]
pub struct Sampled {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}

impl Sampled {
    /// `image`'s pixels (keep it small).
    pub fn of(image: &Bitmap) -> Sampled { Sampled { width: image.width as usize, height: image.height as usize, rgba: image.rgba.to_vec() } }

    /// How bright it is under `region` (0…1 of a canvas of `aspect`, width / height, that it
    /// fills, centered).
    pub fn brightness(&self, region: Rect, aspect: f64) -> Option<f64> {
        if self.width == 0 || self.height == 0 {
            return None;
        }
        let (w, h) = (self.width as f64, self.height as f64);
        let image_aspect = w / h.max(1.0);
        let mut visible = Rect::UNIT;
        if image_aspect > aspect {
            visible.w = aspect / image_aspect;
            visible.x = (1.0 - visible.w) / 2.0;
        } else {
            visible.h = image_aspect / aspect;
            visible.y = (1.0 - visible.h) / 2.0;
        }
        let x0 = ((visible.min_x() + region.min_x() * visible.w) * w) as i64;
        let x1 = ((visible.min_x() + region.max_x() * visible.w) * w) as i64;
        let y0 = ((visible.min_y() + region.min_y() * visible.h) * h) as i64;
        let y1 = ((visible.min_y() + region.max_y() * visible.h) * h) as i64;
        let (mut total, mut count) = (0.0, 0usize);
        let y_end = (self.height as i64 - 1).min(0.max(y0).max(y1));
        let x_end = (self.width as i64 - 1).min(0.max(x0).max(x1));
        for y in y0.max(0)..=y_end {
            for x in x0.max(0)..=x_end {
                let o = (y as usize * self.width + x as usize) * 4;
                total += 0.2126 * self.rgba[o] as f64 + 0.7152 * self.rgba[o + 1] as f64 + 0.0722 * self.rgba[o + 2] as f64;
                count += 1;
            }
        }
        (count > 0).then(|| total / count as f64 / 255.0)
    }

    /// The mean brightness (`MacWallpapers.average`).
    pub fn average(&self) -> f64 { self.brightness(Rect::UNIT, self.width as f64 / self.height.max(1) as f64).unwrap_or(0.5) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_background_is_made_once_and_drawn() {
        let first = LookColor::new(0.6, 0.6, 0.8);
        let deep = Background::deep(first, first.turned(40.0));
        let a = deep.spec();
        let b = Background::deep(first, first.turned(40.0)).spec();
        assert!(std::ptr::eq(a.base, b.base), "the same background is made once");
        let image = deep.render(32, 18);
        assert_eq!((image.width, image.height), (32, 18));
        let dark = deep.brightness(16.0 / 9.0).brightness(Rect::UNIT, 16.0 / 9.0).unwrap();
        let light = Background::paper(first, first).brightness(16.0 / 9.0).brightness(Rect::UNIT, 16.0 / 9.0).unwrap();
        assert!(dark < 0.4 && light > 0.8, "{dark} {light}");
    }
}
