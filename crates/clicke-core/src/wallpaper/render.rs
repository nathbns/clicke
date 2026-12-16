//! Renders [`GeneratedWallpaper`]s into bitmaps of any size (`GeneratedWallpaperRenderer.swift`).
//!
//! The picture is smooth, so its colors are computed on a grid of at most
//! [`field_long_side`] pixels on the long side (for the target's aspect ratio) and enlarged with
//! a cubic B-spline, which keeps it perfectly smooth. Then a fixed noise pattern adds the grain
//! and hides the banding of 8-bit gradients. Every length is a fraction of the canvas, and the
//! grain is defined at a reference size, so the canvas preview, a 4K export and a grid thumbnail
//! show the same picture at different sharpness. Synchronous and deterministic: call it off the
//! UI thread (rows are computed in parallel).
//!
//! The Swift app's grain came from Core Image's `CIRandomGenerator`; this one is a hash of the
//! pixel position with the same distribution and strength (the pattern differs).

use std::f32::consts::PI;

use crate::image::Bitmap;
use crate::raster::par_rows;

use super::{GeneratedWallpaper, Spec, Wave};

/// Largest bitmap rendered (longest side), like the largest canvas preview bucket.
pub const MAX_PIXEL_SIZE: u32 = 16_384;

/// Long side at which `Spec::grain` is measured: smaller renders get finer, weaker grain (as if
/// the reference image were scaled down), larger ones get larger grains.
pub const GRAIN_REFERENCE_LONG_SIDE: f32 = 2048.0;

/// What the bitmap is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// A background (canvas preview or export): the grain is exactly what the export shows at that size.
    Background,
    /// A grid thumbnail: the grain stays visible, so grainy presets look grainy even when tiny.
    Thumbnail,
}

/// Renders `wallpaper` at exactly `width × height` pixels (clamped), opaque, sRGB, scale 1.
pub fn render(wallpaper: &GeneratedWallpaper, width: u32, height: u32, purpose: Purpose) -> Bitmap {
    let width = width.clamp(1, MAX_PIXEL_SIZE);
    let height = height.clamp(1, MAX_PIXEL_SIZE);
    let (fw, fh) = field_size(width, height, field_long_side(&wallpaper.spec));
    let field = evaluate_field(&wallpaper.spec, fw, fh);
    let grain = grain_levels(wallpaper.spec.grain, width.max(height), purpose);
    let rgba = enlarge(&field, fw, fh, width, height, grain);
    Bitmap::new(width, height, 1.0, rgba).expect("sizes match")
}

/// Long side of the color field: smooth presets need little; the edges of waves need more.
pub fn field_long_side(spec: &Spec) -> u32 { if spec.waves.is_empty() { 512 } else { 1536 } }

/// Size of the color field for a target of `width × height` pixels (never larger than the target).
pub fn field_size(width: u32, height: u32, long_side: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= long_side {
        return (width, height);
    }
    let factor = long_side as f64 / longest as f64;
    (((width as f64 * factor).round() as u32).max(2), ((height as f64 * factor).round() as u32).max(2))
}

/// Grain amplitude (8-bit levels) and noise scale for a render whose long side is `long_side`.
/// Never below a dither of one level, which hides the banding of smooth 8-bit gradients.
pub fn grain_levels(grain: f32, long_side: u32, purpose: Purpose) -> (f32, f32) {
    let ratio = long_side as f32 / GRAIN_REFERENCE_LONG_SIDE;
    // Scaled down by `ratio`, random noise keeps `ratio` of its amplitude (averaging); scaled
    // up, the noise pattern is enlarged instead (larger grains, same look).
    let fade = match purpose {
        Purpose::Background => ratio.min(1.0),
        Purpose::Thumbnail => ratio.clamp(0.45, 1.0),
    };
    ((fade * grain).max(grain.min(1.2)), ratio.max(1.0))
}

/// The wallpaper's colors on a `width × height` grid: RGB floats, gamma-encoded sRGB.
pub fn evaluate_field(spec: &Spec, width: u32, height: u32) -> Vec<f32> {
    let field = Field::new(spec, width, height);
    let mut pixels = vec![0.0f32; width as usize * height as usize * 3];
    par_rows(&mut pixels, width as usize * 3, |row, out| field.render_row(row, out));
    pixels
}

/// The cubic B-spline (B = 1, C = 0): the smoothest cubic, no ringing, no visible grid.
fn bspline(t: f32) -> f32 {
    let t = t.abs();
    if t < 1.0 {
        (3.0 * t * t * t - 6.0 * t * t + 4.0) / 6.0
    } else if t < 2.0 {
        let u = 2.0 - t;
        u * u * u / 6.0
    } else {
        0.0
    }
}

/// For each output index, the 4 source indexes (clamped) and weights of the B-spline.
fn taps(source: u32, target: u32) -> Vec<([usize; 4], [f32; 4])> {
    let scale = target as f32 / source as f32;
    (0..target)
        .map(|i| {
            let s = (i as f32 + 0.5) / scale - 0.5;
            let base = s.floor();
            let mut idx = [0usize; 4];
            let mut w = [0.0f32; 4];
            for k in 0..4 {
                let p = base + k as f32 - 1.0;
                idx[k] = p.clamp(0.0, source as f32 - 1.0) as usize;
                w[k] = bspline(s - p);
            }
            let total: f32 = w.iter().sum();
            ([idx[0], idx[1], idx[2], idx[3]], w.map(|v| v / total))
        })
        .collect()
}

/// A noise value in 0…1 for an integer position (a 32-bit integer hash).
fn hash_noise(x: u32, y: u32, channel: u32) -> f32 {
    let mut h = x.wrapping_mul(0x8da6_b343) ^ y.wrapping_mul(0xd816_3841) ^ channel.wrapping_mul(0xcb1a_b31f) ^ 0x5EED_C11C;
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Two uniform noise channels summed, around 0 (`-1…1`, a soft triangular distribution), with
/// the pattern enlarged `scale` times (bilinear, like an enlarged noise image).
fn grain_noise(x: u32, y: u32, scale: f32) -> f32 {
    let sample = |ix: u32, iy: u32| hash_noise(ix, iy, 0) + hash_noise(ix, iy, 1) - 1.0;
    if scale <= 1.0 {
        return sample(x, y);
    }
    let fx = (x as f32 + 0.5) / scale - 0.5;
    let fy = (y as f32 + 0.5) / scale - 0.5;
    let (x0, y0) = (fx.floor().max(0.0), fy.floor().max(0.0));
    let (tx, ty) = ((fx - x0).clamp(0.0, 1.0), (fy - y0).clamp(0.0, 1.0));
    let (x0, y0) = (x0 as u32, y0 as u32);
    let top = sample(x0, y0) * (1.0 - tx) + sample(x0 + 1, y0) * tx;
    let bottom = sample(x0, y0 + 1) * (1.0 - tx) + sample(x0 + 1, y0 + 1) * tx;
    top * (1.0 - ty) + bottom * ty
}

/// Enlarges the field to the target size and adds the grain (in the gamma-encoded values, where
/// one level is one level), as RGBA8.
fn enlarge(field: &[f32], fw: u32, fh: u32, width: u32, height: u32, grain: (f32, f32)) -> Vec<u8> {
    let (amplitude, scale) = grain;
    // Enlarged noise is smoother: its amplitude is raised to keep the same strength.
    let compensation = if scale > 1.0 { 1.0 + 0.6 * (scale - 1.0).min(1.0) } else { 1.0 };
    let levels = amplitude / 255.0 * compensation;
    let x_taps = taps(fw, width);
    let y_taps = taps(fh, height);
    // Horizontal pass: field rows at the target width.
    let mut wide = vec![0.0f32; fh as usize * width as usize * 3];
    par_rows(&mut wide, width as usize * 3, |row, out| {
        let src = &field[row * fw as usize * 3..(row + 1) * fw as usize * 3];
        for (x, (idx, w)) in x_taps.iter().enumerate() {
            for c in 0..3 {
                out[x * 3 + c] = (0..4).map(|k| src[idx[k] * 3 + c] * w[k]).sum();
            }
        }
    });
    let mut rgba = vec![255u8; width as usize * height as usize * 4];
    par_rows(&mut rgba, width as usize * 4, |y, out| {
        let (idx, w) = &y_taps[y];
        let rows: [&[f32]; 4] = idx.map(|r| &wide[r * width as usize * 3..(r + 1) * width as usize * 3]);
        for x in 0..width as usize {
            let offset = if levels > 0.0 { levels * grain_noise(x as u32, y as u32, scale) } else { 0.0 };
            for c in 0..3 {
                let v: f32 = (0..4).map(|k| rows[k][x * 3 + c] * w[k]).sum::<f32>() + offset;
                out[x * 4 + c] = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    });
    rgba
}

// MARK: - Field

#[derive(Clone, Copy, Debug)]
struct Linear {
    r: f32,
    g: f32,
    b: f32,
}

impl Linear {
    fn hex(hex: &str) -> Linear {
        let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
        let decode = |byte: u32| {
            let c = byte as f32 / 255.0;
            if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        Linear { r: decode(v >> 16 & 0xFF), g: decode(v >> 8 & 0xFF), b: decode(v & 0xFF) }
    }

    /// Screen blend: adds light without ever exceeding white.
    fn screened(self, o: Linear, amount: f32) -> Linear {
        Linear { r: 1.0 - (1.0 - self.r) * (1.0 - o.r * amount), g: 1.0 - (1.0 - self.g) * (1.0 - o.g * amount), b: 1.0 - (1.0 - self.b) * (1.0 - o.b * amount) }
    }

    fn mixed(self, o: Linear, t: f32) -> Linear { Linear { r: self.r + (o.r - self.r) * t, g: self.g + (o.g - self.g) * t, b: self.b + (o.b - self.b) * t } }

    fn scaled(self, f: f32) -> Linear { Linear { r: self.r * f, g: self.g * f, b: self.b * f } }
}

/// Björn Ottosson's OKLab: a perceptual color space where mixes look even.
#[derive(Clone, Copy, Debug)]
struct OkLab {
    l: f32,
    a: f32,
    b: f32,
}

impl OkLab {
    fn from_linear(c: Linear) -> OkLab {
        let l0 = (0.412_221_47 * c.r + 0.536_332_54 * c.g + 0.051_445_995 * c.b).cbrt();
        let l1 = (0.211_903_5 * c.r + 0.680_699_5 * c.g + 0.107_396_96 * c.b).cbrt();
        let l2 = (0.088_302_46 * c.r + 0.281_718_84 * c.g + 0.629_978_7 * c.b).cbrt();
        OkLab {
            l: 0.210_454_26 * l0 + 0.793_617_8 * l1 - 0.004_072_047 * l2,
            a: 1.977_998_5 * l0 - 2.428_592_2 * l1 + 0.450_593_7 * l2,
            b: 0.025_904_037 * l0 + 0.782_771_77 * l1 - 0.808_675_77 * l2,
        }
    }

    fn hex(hex: &str) -> OkLab { OkLab::from_linear(Linear::hex(hex)) }

    fn linear(self) -> Linear {
        let l0 = self.l + 0.396_337_78 * self.a + 0.215_803_76 * self.b;
        let l1 = self.l - 0.105_561_346 * self.a - 0.063_854_17 * self.b;
        let l2 = self.l - 0.089_484_18 * self.a - 1.291_485_5 * self.b;
        let (c0, c1, c2) = (l0 * l0 * l0, l1 * l1 * l1, l2 * l2 * l2);
        Linear {
            r: 4.076_741_7 * c0 - 3.307_711_6 * c1 + 0.230_969_94 * c2,
            g: -1.268_438 * c0 + 2.609_757_4 * c1 - 0.341_319_4 * c2,
            b: -0.004_196_086_3 * c0 - 0.703_418_6 * c1 + 1.707_614_7 * c2,
        }
    }

    fn mixed(self, o: OkLab, amount: f32) -> OkLab {
        let t = amount.clamp(0.0, 1.0);
        OkLab { l: self.l + (o.l - self.l) * t, a: self.a + (o.a - self.a) * t, b: self.b + (o.b - self.b) * t }
    }
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Linear light → gamma-encoded sRGB.
fn encode(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

struct MeshPoint {
    x: f32,
    y: f32,
    inverse_radius_squared: f32,
    lab: OkLab,
    chroma: f32,
}

struct Blob {
    x: f32,
    y: f32,
    inverse_radius_squared: f32,
    opacity: f32,
    lab: OkLab,
    linear: Linear,
    glows: bool,
}

struct WaveLayer {
    spec: Wave,
    rim: OkLab,
    body: OkLab,
    highlight: Linear,
}

struct Band {
    spec: super::Band,
    lab: OkLab,
    linear: Linear,
}

struct Spotlight {
    x: f32,
    y: f32,
    dir_x: f32,
    dir_y: f32,
    inverse_spread: f32,
    inverse_reach_squared: f32,
    intensity: f32,
    linear: Linear,
}

/// A spec prepared for rendering on a grid: colors converted once, lengths in grid units.
///
/// Coordinates: `u, v` in 0–1 across the canvas (0,0 = top left). Distances are measured in units
/// of the canvas's geometric mean side (`ax`, `ay`), so round shapes stay round on any aspect ratio.
struct Field {
    spec: Spec,
    width: u32,
    height: u32,
    ax: f32,
    ay: f32,
    base_stops: Vec<OkLab>,
    direction: (f32, f32),
    half_extent: f32,
    mesh: Vec<MeshPoint>,
    blobs: Vec<Blob>,
    waves: Vec<WaveLayer>,
    bands: Vec<Band>,
    spotlights: Vec<Spotlight>,
    /// Half-width of a wave's antialiased edge: a fixed fraction of the canvas, at least a grid pixel.
    edge: f32,
}

impl Field {
    fn new(spec: &Spec, width: u32, height: u32) -> Field {
        let aspect = width as f32 / height.max(1) as f32;
        let ax = aspect.sqrt();
        let ay = 1.0 / ax;
        let radians = spec.angle * PI / 180.0;
        let direction = (radians.sin(), radians.cos());
        let pixel = (ax / width.max(1) as f32).max(ay / height.max(1) as f32);
        Field {
            spec: *spec,
            width,
            height,
            ax,
            ay,
            base_stops: spec.base.iter().map(|h| OkLab::hex(h)).collect(),
            direction,
            half_extent: 0.5 * (direction.0.abs() * ax + direction.1.abs() * ay),
            mesh: spec
                .mesh
                .iter()
                .map(|p| {
                    let lab = OkLab::hex(p.color);
                    MeshPoint { x: p.x, y: p.y, inverse_radius_squared: 1.0 / (p.radius * p.radius).max(1e-4), lab, chroma: (lab.a * lab.a + lab.b * lab.b).sqrt() }
                })
                .collect(),
            blobs: spec
                .blobs
                .iter()
                .map(|b| Blob {
                    x: b.x,
                    y: b.y,
                    inverse_radius_squared: 1.0 / (b.radius * b.radius).max(1e-4),
                    opacity: b.opacity,
                    lab: OkLab::hex(b.color),
                    linear: Linear::hex(b.color),
                    glows: b.glows,
                })
                .collect(),
            waves: spec.waves.iter().map(|w| WaveLayer { spec: *w, rim: OkLab::hex(w.rim), body: OkLab::hex(w.color), highlight: Linear::hex(w.highlight_color) }).collect(),
            bands: spec.bands.iter().map(|b| Band { spec: *b, lab: OkLab::hex(b.color), linear: Linear::hex(b.color) }).collect(),
            spotlights: spec
                .spotlights
                .iter()
                .map(|l| {
                    let r = l.angle * PI / 180.0;
                    Spotlight {
                        x: l.x,
                        y: l.y,
                        dir_x: r.sin(),
                        dir_y: r.cos(),
                        inverse_spread: 1.0 / (l.spread * PI / 180.0).max(1e-3),
                        inverse_reach_squared: 1.0 / (l.reach * l.reach).max(1e-4),
                        intensity: l.intensity,
                        linear: Linear::hex(l.color),
                    }
                })
                .collect(),
            edge: (0.9 * pixel).max(0.0012),
        }
    }

    /// Writes one row of RGB floats (gamma-encoded sRGB).
    fn render_row(&self, row: usize, out: &mut [f32]) {
        let v0 = (row as f32 + 0.5) / self.height as f32;
        for column in 0..self.width as usize {
            let u0 = (column as f32 + 0.5) / self.width as f32;
            let c = self.color(u0, v0);
            out[column * 3] = encode(c.r);
            out[column * 3 + 1] = encode(c.g);
            out[column * 3 + 2] = encode(c.b);
        }
    }

    fn color(&self, u0: f32, v0: f32) -> Linear {
        let (u, v) = self.warped(u0, v0);
        // Base: a mesh of colors, or a gradient, mixed in OKLab (no muddy midpoints).
        let mut lab = if self.mesh.is_empty() { self.linear_base(u, v) } else { self.mesh_base(u, v) };
        // Painted blobs and bands mix in OKLab; glowing ones add light afterwards.
        for blob in self.blobs.iter().filter(|b| !b.glows) {
            lab = lab.mixed(blob.lab, self.blob_weight(blob, u, v));
        }
        for band in self.bands.iter().filter(|b| !b.spec.glows) {
            lab = lab.mixed(band.lab, self.band_weight(&band.spec, u, v));
        }
        let mut color = lab.linear();
        for blob in self.blobs.iter().filter(|b| b.glows) {
            color = color.screened(blob.linear, self.blob_weight(blob, u, v));
        }
        for band in self.bands.iter().filter(|b| b.spec.glows) {
            color = color.screened(band.linear, self.band_weight(&band.spec, u, v));
        }
        // Waves are in front of the lights; spotlights light everything.
        for wave in &self.waves {
            color = self.composite(wave, color, u, v);
        }
        for light in &self.spotlights {
            color = color.screened(light.linear, self.intensity(light, u, v));
        }
        if self.spec.vignette > 0.0 {
            let dx = (u0 - 0.5) * 2.0 * self.ax;
            let dy = (v0 - 0.5) * 2.0 * self.ay;
            let distance = (dx * dx + dy * dy).sqrt() / (self.ax * self.ax + self.ay * self.ay).sqrt();
            color = color.scaled(1.0 - self.spec.vignette * smoothstep(0.3, 1.05, distance));
        }
        color
    }

    /// Gentle waves bend the whole field (two octaves of flow), so shapes look organic.
    fn warped(&self, u0: f32, v0: f32) -> (f32, f32) {
        let warp = self.spec.warp;
        if warp <= 0.0 {
            return (u0, v0);
        }
        let tau = 2.0 * PI;
        let f = self.spec.warp_scale;
        let phase = self.spec.warp_phase;
        let u1 = u0 + warp * (0.6 * (tau * (f * 0.9 * v0 + phase)).sin() + 0.25 * (tau * (f * 2.1 * v0 + f * 0.7 * u0 + 1.3 * phase + 0.17)).sin());
        let v1 = v0 + warp * (0.6 * (tau * (f * 1.1 * u0 + 0.37 + 1.7 * phase)).sin() + 0.25 * (tau * (f * 1.9 * u0 - f * 0.8 * v0 + 0.61 + 0.9 * phase)).sin());
        // A second pass on the bent coordinates: swirls rather than plain waves.
        let u2 = u1 + warp * 0.35 * (tau * (f * 1.3 * v1 + 0.53 + phase * 2.1)).sin();
        let v2 = v1 + warp * 0.35 * (tau * (f * 1.2 * u1 + 0.11 + phase * 1.4)).sin();
        (u2, v2)
    }

    fn linear_base(&self, u: f32, v: f32) -> OkLab {
        let projected = ((u - 0.5) * self.ax * self.direction.0 + (v - 0.5) * self.ay * self.direction.1) / (self.half_extent * 2.0).max(1e-4) + 0.5;
        gradient(&self.base_stops, projected)
    }

    /// Each point's color spreads around it; the colors blend with normalized Gaussian weights.
    /// `vibrance` restores the chroma lost where distant hues meet.
    fn mesh_base(&self, u: f32, v: f32) -> OkLab {
        // Weights relative to the nearest point's, so far from every point the nearest one still wins.
        let largest = self.mesh.iter().map(|p| self.exponent(p, u, v)).fold(f32::MIN, f32::max);
        let (mut total, mut l, mut a, mut b, mut chroma) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for p in &self.mesh {
            let w = (self.exponent(p, u, v) - largest).exp();
            total += w;
            l += w * p.lab.l;
            a += w * p.lab.a;
            b += w * p.lab.b;
            chroma += w * p.chroma;
        }
        let mut lab = OkLab { l: l / total, a: a / total, b: b / total };
        if self.spec.vibrance > 0.0 {
            let current = (lab.a * lab.a + lab.b * lab.b).sqrt();
            let target = chroma / total;
            let boost = (1.0 + self.spec.vibrance * (target / current.max(0.03) - 1.0)).clamp(1.0, 2.5);
            lab.a *= boost;
            lab.b *= boost;
        }
        lab
    }

    fn exponent(&self, p: &MeshPoint, u: f32, v: f32) -> f32 {
        let dx = (u - p.x) * self.ax;
        let dy = (v - p.y) * self.ay;
        -(dx * dx + dy * dy) * p.inverse_radius_squared
    }

    fn blob_weight(&self, b: &Blob, u: f32, v: f32) -> f32 {
        let dx = (u - b.x) * self.ax;
        let dy = (v - b.y) * self.ay;
        b.opacity * (-(dx * dx + dy * dy) * b.inverse_radius_squared).exp()
    }

    /// A layer under (or above) a wavy edge: its rim color at the edge, its body color deeper,
    /// a glassy highlight along the edge and a soft shadow cast on what's behind.
    fn composite(&self, wave: &WaveLayer, color: Linear, u: f32, v: f32) -> Linear {
        let w = &wave.spec;
        let tau = 2.0 * PI;
        let t1 = tau * (w.frequency * u + w.phase);
        let t2 = tau * (w.frequency * 2.3 * u + 1.7 * w.phase + 0.31);
        let edge_y = w.y + w.amplitude * (t1.sin() + w.harmonic * t2.sin()) + w.tilt * (u - 0.5);
        let slope = w.amplitude * tau * w.frequency * (t1.cos() + w.harmonic * 2.3 * t2.cos()) + w.tilt;
        // Distance to the edge along its normal (positive inside the layer), in geometric-mean units.
        let along = slope * self.ay / self.ax;
        let mut distance = (v - edge_y) * self.ay / (1.0 + along * along).sqrt();
        if !w.fills_below {
            distance = -distance;
        }
        let mut result = color;
        if w.shadow > 0.0 && distance < 0.0 {
            result = result.scaled(1.0 - w.shadow * (distance / w.shadow_size.max(1e-3)).exp());
        }
        let coverage = w.opacity * smoothstep(-self.edge, self.edge, distance);
        if coverage <= 0.0 {
            return result;
        }
        let depth = smoothstep(0.0, w.depth.max(1e-3), distance);
        let mut fill = wave.rim.mixed(wave.body, depth).linear();
        if w.highlight > 0.0 {
            let offset = (distance - w.highlight_width * 1.4) / w.highlight_width.max(1e-4);
            fill = fill.screened(wave.highlight, w.highlight * (-offset * offset).exp());
        }
        result.mixed(fill, coverage)
    }

    /// Opacity of a band at `(u, v)`: a soft ribbon along a sine wave, fading slower above (like a curtain).
    fn band_weight(&self, band: &super::Band, u: f32, v: f32) -> f32 {
        let tau = 2.0 * PI;
        let center = band.y + band.amplitude * (tau * (band.frequency * u + band.phase)).sin() + band.tilt * (u - 0.5);
        let mut distance = (v - center) * self.ay / band.thickness.max(1e-4);
        if band.streaks <= 0.0 {
            if distance < 0.0 {
                distance *= 0.45;
            }
            return band.opacity * (-distance * distance).exp();
        }
        // Rays: three incommensurate waves give irregular bright streaks rather than a regular
        // comb; they rise higher than the rest of the curtain.
        let s = 0.45 * (tau * (u * 9.0 + band.phase)).sin() + 0.3 * (tau * (u * 23.7 + 2.3 * band.phase + 0.21)).sin() + 0.25 * (tau * (u * 41.3 + 0.37)).sin();
        let ray = (0.5 + 0.5 * s).powi(3);
        if distance < 0.0 {
            distance *= 0.45 - 0.25 * band.streaks * ray;
        }
        band.opacity * (-distance * distance).exp() * (1.0 - band.streaks + band.streaks * 1.8 * ray).min(1.25)
    }

    /// A soft cone of light from `(x, y)`, brightest along its axis and near its source.
    fn intensity(&self, l: &Spotlight, u: f32, v: f32) -> f32 {
        let dx = (u - l.x) * self.ax;
        let dy = (v - l.y) * self.ay;
        let along = dx * l.dir_x + dy * l.dir_y;
        let across = dx * l.dir_y - dy * l.dir_x;
        if along <= 0.0 {
            return 0.0;
        }
        let angle = across.abs().atan2(along) * l.inverse_spread;
        let reach = (dx * dx + dy * dy) * l.inverse_reach_squared;
        l.intensity * (-angle * angle).exp() * (-reach).exp()
    }
}

fn gradient(stops: &[OkLab], position: f32) -> OkLab {
    match stops.len() {
        0 => return OkLab { l: 0.0, a: 0.0, b: 0.0 },
        1 => return stops[0],
        _ => {}
    }
    let t = position.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
    let index = (t as usize).min(stops.len() - 2);
    let local = t - index as f32;
    if stops.len() == 2 {
        // Smoothstep: no visible edge where the gradient meets the flat ends.
        return stops[0].mixed(stops[1], smoothstep(0.0, 1.0, local));
    }
    // A Catmull-Rom curve through the stops: no edge nor flat band at the inner stops.
    let p0 = stops[index.saturating_sub(1)];
    let p1 = stops[index];
    let p2 = stops[index + 1];
    let p3 = stops[(index + 2).min(stops.len() - 1)];
    let spline = |a: f32, b: f32, c: f32, d: f32| {
        let t2 = local * local;
        let t3 = t2 * local;
        0.5 * (2.0 * b + (c - a) * local + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (3.0 * b - a - 3.0 * c + d) * t3)
    };
    OkLab { l: spline(p0.l, p1.l, p2.l, p3.l), a: spline(p0.a, p1.a, p2.a, p3.a), b: spline(p0.b, p1.b, p2.b, p3.b) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_grain_levels() {
        assert_eq!(field_size(400, 300, 512), (400, 300));
        assert_eq!(field_size(4096, 2048, 512), (512, 256));
        let (amp, scale) = grain_levels(26.0, 1024, Purpose::Background);
        assert_eq!((amp, scale), (13.0, 1.0));
        assert_eq!(grain_levels(26.0, 320, Purpose::Thumbnail).0, 26.0 * 0.45);
        assert_eq!(grain_levels(2.0, 100, Purpose::Background).0, 1.2);
        assert_eq!(grain_levels(3.0, 4096, Purpose::Background), (3.0, 2.0));
    }

    #[test]
    fn renders_every_preset_deterministically() {
        for w in GeneratedWallpaper::all() {
            let a = render(w, 64, 40, Purpose::Thumbnail);
            assert_eq!((a.width, a.height), (64, 40));
            assert!(a.rgba.chunks_exact(4).all(|p| p[3] == 255));
            let b = render(w, 64, 40, Purpose::Thumbnail);
            assert_eq!(a.rgba, b.rgba, "{}", w.id);
        }
    }

    #[test]
    fn colors_follow_the_spec() {
        // Ember is a near-black base lit from below: dark at the top, bright at the bottom.
        let ember = GeneratedWallpaper::preset("ember").unwrap();
        let img = render(ember, 160, 100, Purpose::Background);
        let luma = |p: [u8; 4]| p[0] as u32 + p[1] as u32 + p[2] as u32;
        assert!(luma(img.pixel(80, 2)) < 90, "{:?}", img.pixel(80, 2));
        assert!(luma(img.pixel(72, 98)) > 300, "{:?}", img.pixel(72, 98));
        // Pearl is light everywhere.
        let pearl = render(GeneratedWallpaper::preset("pearl").unwrap(), 80, 50, Purpose::Background);
        assert!(pearl.rgba.chunks_exact(4).all(|p| p[0] > 180 && p[1] > 180 && p[2] > 180));
        // Enlarging keeps the picture: a 4× render's center matches the small one's.
        let small = render(ember, 160, 100, Purpose::Background);
        let large = render(ember, 1280, 800, Purpose::Background);
        let (s, l) = (small.pixel(80, 50), large.pixel(640, 400));
        for c in 0..3 {
            assert!((s[c] as i32 - l[c] as i32).abs() < 12, "{s:?} {l:?}");
        }
    }

    #[test]
    fn gradient_stops() {
        let stops = [OkLab::hex("000000"), OkLab::hex("ffffff")];
        assert!(gradient(&stops, 0.0).l.abs() < 1e-4);
        assert!((gradient(&stops, 1.0).l - 1.0).abs() < 1e-3);
        assert!((gradient(&stops, 0.5).l - 0.5).abs() < 1e-3);
    }
}
