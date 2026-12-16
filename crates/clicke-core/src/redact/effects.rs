//! Bakes redaction regions into pixels (`ImageRedactor.swift`), in pure Rust on [`Bitmap`]s:
//! the final render at full resolution, and the live preview's patches, rendered from a
//! downscaled working copy.
//!
//! Region rectangles are in the full-resolution pixels of the source image, top-left origin.
//! Everything here is synchronous and thread-safe: run it off the UI thread for large images.
//! Patches replace pixels outright (no blending), so nothing underneath shows through
//! transparency. Effects only sample the region's own pixels (edges extended), never the pixels
//! around it.
//!
//! Not ported yet: a solid region's label ("EMAIL 1"): no caller sets one today, and drawing it
//! needs Core Text.

use crate::image::Bitmap;
use crate::raster::{downsample, par_rows};
use crate::text::Rect;

use super::region::{RedactionRegion, RedactionStyle};

// MARK: - Effect parameters

/// Pixelation block size, in pixels of the image being rendered.
///
/// - `rect`: the region, in pixels of the image being rendered;
/// - `scale`: rendered pixels per source pixel (1 for the final render).
pub fn block_size(rect: &Rect, strength: f64, pixels_per_point: f64, scale: f64) -> f64 {
    let strength = strength.clamp(0.0, 1.0);
    // At least 10 px and 4–12 pt, so text glyphs collapse into a few blocks…
    let minimum = (10f64).max((4.0 + 8.0 * strength) * pixels_per_point) * scale;
    // …and 1.5–3 % of the region's short side, so large areas stay coarse too.
    let relative = rect.width().min(rect.height()) * (0.015 + 0.015 * strength);
    minimum.max(relative).max(1.0)
}

/// Gaussian blur sigma, in pixels of the image being rendered.
pub fn blur_radius(rect: &Rect, strength: f64, pixels_per_point: f64, scale: f64) -> f64 {
    let strength = strength.clamp(0.0, 1.0);
    // 4–13 pt: well past the stroke width of UI text even at the lowest setting.
    let minimum = (4.0 + 9.0 * strength) * pixels_per_point * scale;
    let relative = rect.width().min(rect.height()) * (0.04 + 0.08 * strength);
    let maximum = 150.0 * pixels_per_point * scale;
    minimum.max(relative).min(maximum).max(1.0)
}

/// `rect` made integral (expanded outward) and clamped to an image of `size` pixels, as
/// `[x, y, w, h]`; `None` when nothing is left.
pub fn pixel_rect(rect: &Rect, size: [u32; 2]) -> Option<[u32; 4]> {
    let bounds = Rect::new(0.0, 0.0, size[0] as f64, size[1] as f64);
    let clamped = rect.standardized().integral().intersection(&bounds)?;
    (clamped.w >= 1.0 && clamped.h >= 1.0).then(|| [clamped.x as u32, clamped.y as u32, clamped.w as u32, clamped.h as u32])
}

// MARK: - Final render

/// A copy of `image` with `regions` baked into its pixels, at full resolution: effects first,
/// then solid fills. Pixels outside the regions are copied untouched. `None` if the result
/// can't be made (the caller keeps the image as it was and says so: never a copy that hides
/// nothing).
pub fn redact(image: &Bitmap, regions: &[RedactionRegion], pixels_per_point: f64) -> Option<Bitmap> {
    let size = [image.width, image.height];
    let mut out = image.rgba.to_vec();
    for region in RedactionRegion::compositing_order(regions) {
        let Some(rect) = pixel_rect(&region.rect, size) else { continue };
        match region.style {
            RedactionStyle::Solid => fill(&mut out, image.width, rect, region.fill.rgba()),
            style => {
                // Effects read the original pixels, never another region's result.
                let patch = render_patch(style, region.strength, rect, image, pixels_per_point, 1.0);
                match patch {
                    Some(patch) => paste(&mut out, image.width, rect, &patch),
                    // Never left readable.
                    None => fill(&mut out, image.width, rect, [0, 0, 0, 255]),
                }
            }
        }
    }
    Bitmap::new(image.width, image.height, image.scale, out)
}

/// One region's effect on `source`'s pixels inside `rect` (integral, inside `source`), the size
/// of `rect`. `None` for the solid style (a fill, not an effect).
pub fn render_patch(style: RedactionStyle, strength: f64, rect: [u32; 4], source: &Bitmap, pixels_per_point: f64, scale: f64) -> Option<Bitmap> {
    if style == RedactionStyle::Solid || rect[2] == 0 || rect[3] == 0 {
        return None;
    }
    let pixels = source.cropped(rect)?;
    let area = Rect::new(rect[0] as f64, rect[1] as f64, rect[2] as f64, rect[3] as f64);
    let (w, h) = (pixels.width as usize, pixels.height as usize);
    let mut premultiplied = premultiply(&pixels.rgba);
    match style {
        RedactionStyle::Pixelate => pixelate(&mut premultiplied, w, h, block_size(&area, strength, pixels_per_point, scale)),
        RedactionStyle::Blur => gaussian(&mut premultiplied, w, h, blur_radius(&area, strength, pixels_per_point, scale)),
        RedactionStyle::Solid => return None,
    }
    Bitmap::new(pixels.width, pixels.height, source.scale, unpremultiply(&premultiplied))
}

fn fill(out: &mut [u8], width: u32, rect: [u32; 4], rgba: [u8; 4]) {
    for y in rect[1]..rect[1] + rect[3] {
        let start = ((y as usize) * width as usize + rect[0] as usize) * 4;
        for px in out[start..start + rect[2] as usize * 4].chunks_exact_mut(4) {
            px.copy_from_slice(&rgba);
        }
    }
}

fn paste(out: &mut [u8], width: u32, rect: [u32; 4], patch: &Bitmap) {
    let row = rect[2] as usize * 4;
    for (i, y) in (rect[1]..rect[1] + rect[3]).enumerate() {
        let start = ((y as usize) * width as usize + rect[0] as usize) * 4;
        out[start..start + row].copy_from_slice(&patch.rgba[i * row..(i + 1) * row]);
    }
}

// MARK: - Pixelate

/// Each block of `block` pixels (the grid aligned with the top-left corner) takes the mean color
/// of the pixels it covers, like a classic mosaic.
fn pixelate(buf: &mut [f32], w: usize, h: usize, block: f64) {
    let column_block: Vec<usize> = (0..w).map(|x| (x as f64 / block) as usize).collect();
    let row_block: Vec<usize> = (0..h).map(|y| (y as f64 / block) as usize).collect();
    let columns = column_block.last().map_or(0, |b| b + 1);
    let rows = row_block.last().map_or(0, |b| b + 1);
    let mut sums = vec![[0f64; 5]; columns * rows];
    for y in 0..h {
        let by = row_block[y] * columns;
        for x in 0..w {
            let px = &buf[(y * w + x) * 4..(y * w + x) * 4 + 4];
            let sum = &mut sums[by + column_block[x]];
            for c in 0..4 {
                sum[c] += px[c] as f64;
            }
            sum[4] += 1.0;
        }
    }
    for y in 0..h {
        let by = row_block[y] * columns;
        for x in 0..w {
            let sum = &sums[by + column_block[x]];
            let px = &mut buf[(y * w + x) * 4..(y * w + x) * 4 + 4];
            for c in 0..4 {
                px[c] = (sum[c] / sum[4].max(1.0)) as f32;
            }
        }
    }
}

// MARK: - Blur

/// A gaussian blur of `sigma` pixels (three box blurs), edges extended: the pixels outside are
/// never sampled.
fn gaussian(buf: &mut [f32], w: usize, h: usize, sigma: f64) {
    if sigma <= 0.0 || w == 0 || h == 0 {
        return;
    }
    for size in boxes_for_gauss(sigma) {
        let r = (size - 1) / 2;
        if r == 0 {
            continue;
        }
        box_rows(buf, w, r);
        let mut transposed = transpose(buf, w, h);
        box_rows(&mut transposed, h, r);
        buf.copy_from_slice(&transpose(&transposed, h, w));
    }
}

/// The widths of three box blurs approximating a gaussian of `sigma` (odd, at least 1).
fn boxes_for_gauss(sigma: f64) -> [usize; 3] {
    let n = 3.0;
    let ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
    let mut wl = ideal.floor() as i64;
    if wl % 2 == 0 {
        wl -= 1;
    }
    let wu = wl + 2;
    let m_ideal = (12.0 * sigma * sigma - n * (wl * wl) as f64 - 4.0 * n * wl as f64 - 3.0 * n) / (-4.0 * wl as f64 - 4.0);
    let m = m_ideal.round() as i64;
    let size = |i: i64| (if i < m { wl } else { wu }).max(1) as usize;
    [size(0), size(1), size(2)]
}

/// A horizontal box blur of radius `r` on every row (4 channels), edges extended.
fn box_rows(buf: &mut [f32], w: usize, r: usize) {
    let window = (2 * r + 1) as f64;
    par_rows(buf, w * 4, |_, row| {
        let src = row.to_vec();
        let at = |x: isize, c: usize| src[(x.clamp(0, w as isize - 1) as usize) * 4 + c] as f64;
        for c in 0..4 {
            let mut sum: f64 = (-(r as isize)..=r as isize).map(|x| at(x, c)).sum();
            for x in 0..w {
                row[x * 4 + c] = (sum / window) as f32;
                sum += at(x as isize + r as isize + 1, c);
                sum -= at(x as isize - r as isize, c);
            }
        }
    });
}

fn transpose(buf: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0f32; buf.len()];
    par_rows(&mut out, h * 4, |x, row| {
        for y in 0..h {
            let s = (y * w + x) * 4;
            row[y * 4..y * 4 + 4].copy_from_slice(&buf[s..s + 4]);
        }
    });
    out
}

// MARK: - Alpha

/// Straight RGBA bytes as premultiplied floats (0…255), so transparent pixels don't bleed.
fn premultiply(rgba: &[u8]) -> Vec<f32> {
    let mut out = Vec::with_capacity(rgba.len());
    for px in rgba.chunks_exact(4) {
        let a = px[3] as f32 / 255.0;
        out.extend_from_slice(&[px[0] as f32 * a, px[1] as f32 * a, px[2] as f32 * a, px[3] as f32]);
    }
    out
}

fn unpremultiply(buf: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(buf.len());
    for px in buf.chunks_exact(4) {
        let a = px[3].clamp(0.0, 255.0);
        let k = if a > 0.0 { 255.0 / a } else { 0.0 };
        let channel = |v: f32| (v * k).round().clamp(0.0, 255.0) as u8;
        out.extend_from_slice(&[channel(px[0]), channel(px[1]), channel(px[2]), a.round() as u8]);
    }
    out
}

// MARK: - Preview

/// Longest side of the copy that is displayed and used for the live preview.
pub const PREVIEW_MAX_DIMENSION: u32 = 2560;

/// A downscaled copy of the source image, displayed and used to render the live preview quickly.
#[derive(Clone, Debug)]
pub struct WorkingCopy {
    pub image: Bitmap,
    /// Working-copy pixels per source pixel (at most 1).
    pub scale: f64,
    /// Source pixels per point, so effects look the same at any display resolution.
    pub pixels_per_point: f64,
}

impl WorkingCopy {
    /// `image` downscaled so its longest side fits in `max_dimension` pixels (the image itself
    /// when it already does).
    pub fn new(image: &Bitmap, max_dimension: u32, pixels_per_point: f64) -> WorkingCopy {
        match downsample(image, max_dimension) {
            Some(small) => {
                let scale = small.width as f64 / image.width as f64;
                WorkingCopy { image: small, scale, pixels_per_point }
            }
            None => WorkingCopy { image: image.clone(), scale: 1.0, pixels_per_point },
        }
    }

    pub fn size(&self) -> [u32; 2] { [self.image.width, self.image.height] }
}

/// What a preview patch shows. A patch is reused as long as its key is the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatchKey {
    /// In working-copy pixels (integral, inside the copy).
    pub rect: [u32; 4],
    pub style: RedactionStyle,
    pub strength: f64,
}

impl PatchKey {
    /// The key of `region`'s patch, or `None` when it needs none (solid, or outside the image).
    pub fn of(region: &RedactionRegion, copy: &WorkingCopy) -> Option<PatchKey> {
        if region.style == RedactionStyle::Solid {
            return None;
        }
        let rect = pixel_rect(&region.rect.scaled(copy.scale), copy.size())?;
        Some(PatchKey { rect, style: region.style, strength: region.strength })
    }
}

/// The rendered preview of one region's effect.
#[derive(Clone, Debug)]
pub struct PreviewPatch {
    pub id: u64,
    pub key: PatchKey,
    pub image: Bitmap,
    /// Where `image` goes, in source pixels.
    pub source_rect: Rect,
}

/// Renders the requested patches (`(region id, key)`) from the working copy.
pub fn render_preview_patches(requests: &[(u64, PatchKey)], copy: &WorkingCopy) -> Vec<PreviewPatch> {
    requests
        .iter()
        .filter_map(|&(id, key)| {
            let image = render_patch(key.style, key.strength, key.rect, &copy.image, copy.pixels_per_point, copy.scale)?;
            let r = key.rect;
            let source_rect = Rect::new(r[0] as f64 / copy.scale, r[1] as f64 / copy.scale, r[2] as f64 / copy.scale, r[3] as f64 / copy.scale);
            Some(PreviewPatch { id, key, image, source_rect })
        })
        .collect()
}

#[cfg(test)]
#[path = "effects_tests.rs"]
mod tests;
