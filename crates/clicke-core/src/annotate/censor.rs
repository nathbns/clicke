//! Pixelated and blurred areas (`AnnotationCensor.swift`).
//!
//! Both effects keep nothing but the average color of coarse blocks (at least 8 points; 6 under
//! the blur), on a grid with a random phase, then nudged by strong seeded noise and shuffled
//! among their neighbors: the pixels underneath aren't in the image any more, and no block shows
//! the color of what was at its place. The canvas and the export, made from images of different
//! resolutions, look the same.

use crate::image::Bitmap;

use super::geometry::{Point, Rect};
use super::object::{AnnotationKind, AnnotationObject};
use super::style::CensorMode;

/// What a pixelated or blurred area shows, ready to draw.
#[derive(Clone, Debug)]
pub struct CensorPatch {
    /// One pixel per block (straight alpha).
    pub grid: Bitmap,
    /// Where `grid` (and `smoothed`) are drawn, in image points. It may overhang the area: the
    /// renderer clips to the area.
    pub rect: Rect,
    pub mode: CensorMode,
    /// The blur, smoothed (`None` for pixelation, or until it's ready on screen: the grid is
    /// then drawn with smooth interpolation).
    pub smoothed: Option<Bitmap>,
}

/// Identifies a patch: it's made again only when one of these changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CensorKey {
    pub rect: Rect,
    pub mode: CensorMode,
    pub size: f64,
    pub seed: u64,
}

pub fn key(object: &AnnotationObject) -> Option<CensorKey> {
    if object.kind != AnnotationKind::Censor {
        return None;
    }
    Some(CensorKey { rect: object.rect()?, mode: object.style.censor_mode, size: object.style.size, seed: object.seed })
}

/// Smallest pixelation block side, in points: about a letter of UI text.
pub const MINIMUM_BLOCK_SIZE: f64 = 8.0;
/// Smallest block side under the blur, in points.
pub const MINIMUM_BLUR_BLOCK_SIZE: f64 = 6.0;
/// Luminance noise added to each block (0…1).
pub const NOISE_AMPLITUDE: f64 = 0.1;
/// How far, in blocks, one shuffle step moves a block's color: along the text, and across.
pub const SHUFFLE_REACH: (i64, i64) = (3, 1);
/// Shuffle steps.
pub const SHUFFLE_PASSES: usize = 2;

/// Block side, in points, whatever the size chosen.
pub fn block_size(object: &AnnotationObject) -> f64 {
    match object.style.censor_mode {
        CensorMode::Pixelate => object.style.size.max(MINIMUM_BLOCK_SIZE),
        // Finer blocks, then a strong blur over them.
        CensorMode::Blur => (object.style.size * 0.55).max(MINIMUM_BLUR_BLOCK_SIZE),
    }
}

/// The patch of a hidden area. `source` is the image under the annotations, filling
/// `canvas_size` points; `smoothing_scale` is the pixels per point of the smoothed blur (`None`:
/// grid only).
pub fn patch(object: &AnnotationObject, source: &Bitmap, canvas_size: [f64; 2], smoothing_scale: Option<f64>) -> Option<CensorPatch> {
    if object.kind != AnnotationKind::Censor {
        return None;
    }
    let canvas = Rect::new(0.0, 0.0, canvas_size[0], canvas_size[1]);
    let area = object.rect()?.standardized().intersection(canvas);
    if area.is_null() || area.width < 0.5 || area.height < 0.5 {
        return None;
    }
    let block = block_size(object);
    // A random phase per area, so the grid never lines up with the text it hides.
    let mut random = SeededRandom::new(object.seed);
    let phase = Point::new(random.next_unit() * block, random.next_unit() * block);
    let origin = Point::new(area.min_x() - phase.x, area.min_y() - phase.y);
    let columns = (((area.max_x() - origin.x) / block).ceil() as usize).max(1);
    let rows = (((area.max_y() - origin.y) / block).ceil() as usize).max(1);
    let grid_rect = Rect::new(origin.x, origin.y, columns as f64 * block, rows as f64 * block);
    let grid = averaged_grid(source, canvas_size, grid_rect, columns, rows, object.seed, NOISE_AMPLITUDE)?;
    let smoothed = match (object.style.censor_mode, smoothing_scale) {
        (CensorMode::Blur, Some(scale)) => smoothed_blur(&grid, grid_rect, block, scale),
        _ => None,
    };
    Some(CensorPatch { grid, rect: grid_rect, mode: object.style.censor_mode, smoothed })
}

/// One pixel per block: the average of the pixels it covers, plus noise, shuffled.
pub fn averaged_grid(source: &Bitmap, canvas_size: [f64; 2], grid_rect: Rect, columns: usize, rows: usize, seed: u64, noise: f64) -> Option<Bitmap> {
    let canvas = Rect::new(0.0, 0.0, canvas_size[0], canvas_size[1]);
    if grid_rect.intersection(canvas).is_null() {
        return None;
    }
    let scale_x = source.width as f64 / canvas_size[0].max(1.0);
    let scale_y = source.height as f64 / canvas_size[1].max(1.0);
    // A few samples per block and axis, each the average of the source pixels under it.
    let block_pixels = grid_rect.width / columns as f64 * scale_x;
    let samples = (block_pixels.floor() as usize).clamp(1, 4);
    let (width, height) = (columns * samples, rows * samples);
    let sample_w = grid_rect.width / width as f64;
    let sample_h = grid_rect.height / height as f64;

    let mut output = vec![0u8; columns * rows * 4];
    for row in 0..rows {
        for column in 0..columns {
            let (mut red, mut green, mut blue, mut alpha, mut inside) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0usize);
            for sy in 0..samples {
                let y = row * samples + sy;
                let point_y = grid_rect.min_y() + (y as f64 + 0.5) * sample_h;
                for sx in 0..samples {
                    let x = column * samples + sx;
                    let point_x = grid_rect.min_x() + (x as f64 + 0.5) * sample_w;
                    if !canvas.contains(Point::new(point_x, point_y)) {
                        continue;
                    }
                    let cell = Rect::new(point_x - sample_w / 2.0, point_y - sample_h / 2.0, sample_w, sample_h);
                    let [r, g, b, a] = area_average(source, Rect::new(cell.x * scale_x, cell.y * scale_y, cell.width * scale_x, cell.height * scale_y));
                    red += r;
                    green += g;
                    blue += b;
                    alpha += a;
                    inside += 1;
                }
            }
            if inside == 0 || alpha <= 0.0 {
                continue;
            }
            // Unpremultiplied average color, and average coverage.
            let (mut r, mut g, mut b) = (red / alpha, green / alpha, blue / alpha);
            let a = alpha / inside as f64;
            let mut random = SeededRandom::new(
                seed.wrapping_add((row as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_add((column as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)),
            );
            let shift = (random.next_unit() * 2.0 - 1.0) * noise;
            r = (r + shift + (random.next_unit() * 2.0 - 1.0) * noise * 0.3).clamp(0.0, 1.0);
            g = (g + shift + (random.next_unit() * 2.0 - 1.0) * noise * 0.3).clamp(0.0, 1.0);
            b = (b + shift + (random.next_unit() * 2.0 - 1.0) * noise * 0.3).clamp(0.0, 1.0);
            let offset = (row * columns + column) * 4;
            output[offset] = (r * 255.0).round() as u8;
            output[offset + 1] = (g * 255.0).round() as u8;
            output[offset + 2] = (b * 255.0).round() as u8;
            output[offset + 3] = (a * 255.0).round() as u8;
        }
    }
    shuffle(&mut output, columns, rows, seed);
    Bitmap::new(columns as u32, rows as u32, 1.0, output)
}

/// The coverage-weighted average of the pixels under `rect` (source pixels), premultiplied, as
/// fractions: `[r·a, g·a, b·a, a]`. At least the nearest pixel.
fn area_average(source: &Bitmap, rect: Rect) -> [f64; 4] {
    let (w, h) = (source.width as i64, source.height as i64);
    let x0 = (rect.min_x().floor() as i64).clamp(0, w - 1);
    let y0 = (rect.min_y().floor() as i64).clamp(0, h - 1);
    let x1 = (rect.max_x().ceil() as i64).clamp(x0 + 1, w);
    let y1 = (rect.max_y().ceil() as i64).clamp(y0 + 1, h);
    let (mut sum, mut weight) = ([0.0f64; 4], 0.0f64);
    for y in y0..y1 {
        let wy = ((y + 1) as f64).min(rect.max_y()) - (y as f64).max(rect.min_y());
        let wy = if wy > 0.0 { wy } else { 1e-6 };
        for x in x0..x1 {
            let wx = ((x + 1) as f64).min(rect.max_x()) - (x as f64).max(rect.min_x());
            let wgt = wy * if wx > 0.0 { wx } else { 1e-6 };
            let i = ((y * w + x) * 4) as usize;
            let px = &source.rgba[i..i + 4];
            let a = px[3] as f64 / 255.0;
            sum[0] += px[0] as f64 / 255.0 * a * wgt;
            sum[1] += px[1] as f64 / 255.0 * a * wgt;
            sum[2] += px[2] as f64 / 255.0 * a * wgt;
            sum[3] += a * wgt;
            weight += wgt;
        }
    }
    if weight <= 0.0 {
        return [0.0; 4];
    }
    sum.map(|v| v / weight)
}

/// Swaps each block's color with a random neighbor's (`SHUFFLE_REACH`), `SHUFFLE_PASSES` times,
/// from the seed. Blocks without a color (outside the image) stay where they are.
pub fn shuffle(pixels: &mut [u8], columns: usize, rows: usize, seed: u64) {
    if columns == 0 || rows == 0 || pixels.len() < columns * rows * 4 {
        return;
    }
    // Its own stream: the noise and the grid's phase use the seed too.
    let mut random = SeededRandom::new(seed ^ 0xD1B5_4A32_D192_ED03);
    for _ in 0..SHUFFLE_PASSES {
        for row in 0..rows {
            for column in 0..columns {
                let block = row * columns + column;
                let other_row = (row as i64 + random.next_int(-SHUFFLE_REACH.1, SHUFFLE_REACH.1)).clamp(0, rows as i64 - 1) as usize;
                let other_column = (column as i64 + random.next_int(-SHUFFLE_REACH.0, SHUFFLE_REACH.0)).clamp(0, columns as i64 - 1) as usize;
                let other = other_row * columns + other_column;
                if other == block || pixels[block * 4 + 3] == 0 || pixels[other * 4 + 3] == 0 {
                    continue;
                }
                for channel in 0..4 {
                    pixels.swap(block * 4 + channel, other * 4 + channel);
                }
            }
        }
    }
}

/// The grid scaled up smoothly and blurred, at `scale` pixels per point (straight alpha).
pub fn smoothed_blur(grid: &Bitmap, grid_rect: Rect, block: f64, scale: f64) -> Option<Bitmap> {
    let scale = scale.clamp(0.25, 4.0);
    let (width, height) = (grid_rect.width * scale, grid_rect.height * scale);
    if width < 1.0 || height < 1.0 || width * height > 40_000_000.0 {
        return None;
    }
    let block_pixels = block * scale;
    let (w, h) = (width.ceil() as usize, height.ceil() as usize);
    let (gw, gh) = (grid.width as usize, grid.height as usize);
    // Premultiplied grid, then linear interpolation between block centers, edges extended.
    let premultiplied: Vec<[f32; 4]> = grid
        .rgba
        .chunks_exact(4)
        .map(|p| {
            let a = p[3] as f32 / 255.0;
            [p[0] as f32 / 255.0 * a, p[1] as f32 / 255.0 * a, p[2] as f32 / 255.0 * a, a]
        })
        .collect();
    let at = |x: isize, y: isize| premultiplied[(y.clamp(0, gh as isize - 1) as usize) * gw + x.clamp(0, gw as isize - 1) as usize];
    let mut image = vec![[0f32; 4]; w * h];
    for (py, row) in image.chunks_mut(w).enumerate() {
        let gy = (py as f64 + 0.5) / block_pixels - 0.5;
        let (y0, ty) = (gy.floor() as isize, (gy - gy.floor()) as f32);
        for (px, out) in row.iter_mut().enumerate() {
            let gx = (px as f64 + 0.5) / block_pixels - 0.5;
            let (x0, tx) = (gx.floor() as isize, (gx - gx.floor()) as f32);
            let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
            for i in 0..4 {
                let top = a[i] + (b[i] - a[i]) * tx;
                let bottom = c[i] + (d[i] - c[i]) * tx;
                out[i] = top + (bottom - top) * ty;
            }
        }
    }
    blur(&mut image, w, h, block_pixels * 0.9);
    let mut rgba = vec![0u8; w * h * 4];
    for (out, p) in rgba.chunks_exact_mut(4).zip(&image) {
        let a = p[3].clamp(0.0, 1.0);
        let un = |v: f32| if a > 0.0 { (v / a).clamp(0.0, 1.0) } else { 0.0 };
        out.copy_from_slice(&[(un(p[0]) * 255.0).round() as u8, (un(p[1]) * 255.0).round() as u8, (un(p[2]) * 255.0).round() as u8, (a * 255.0).round() as u8]);
    }
    Bitmap::new(w as u32, h as u32, scale, rgba)
}

/// A Gaussian blur of `sigma` pixels (three box blurs per axis, edges extended).
fn blur(image: &mut [[f32; 4]], width: usize, height: usize, sigma: f64) {
    if sigma <= 0.0 {
        return;
    }
    let ideal = (12.0 * sigma * sigma / 3.0 + 1.0).sqrt();
    let mut wl = ideal.floor() as i64;
    if wl % 2 == 0 {
        wl -= 1;
    }
    let wu = wl + 2;
    let m = ((12.0 * sigma * sigma - 3.0 * (wl * wl) as f64 - 12.0 * wl as f64 - 9.0) / (-4.0 * wl as f64 - 4.0)).round() as i64;
    for pass in 0..3 {
        let size = if pass < m { wl } else { wu }.max(1) as usize;
        let r = (size - 1) / 2;
        if r == 0 {
            continue;
        }
        box_pass(image, width, height, r, true);
        box_pass(image, width, height, r, false);
    }
}

fn box_pass(image: &mut [[f32; 4]], width: usize, height: usize, r: usize, horizontal: bool) {
    let (lines, length) = if horizontal { (height, width) } else { (width, height) };
    let index = |line: usize, i: usize| if horizontal { line * width + i } else { i * width + line };
    let window = (2 * r + 1) as f32;
    let mut source = vec![[0f32; 4]; length];
    for line in 0..lines {
        for (i, s) in source.iter_mut().enumerate() {
            *s = image[index(line, i)];
        }
        let at = |i: isize| source[i.clamp(0, length as isize - 1) as usize];
        let mut sum = [0f32; 4];
        for i in -(r as isize)..=r as isize {
            let p = at(i);
            for c in 0..4 {
                sum[c] += p[c];
            }
        }
        for i in 0..length {
            image[index(line, i)] = sum.map(|v| v / window);
            let (add, sub) = (at(i as isize + r as isize + 1), at(i as isize - r as isize));
            for c in 0..4 {
                sum[c] += add[c] - sub[c];
            }
        }
    }
}

// MARK: - Seeded Random

/// SplitMix64: fast, deterministic, good enough to scatter noise.
#[derive(Clone, Debug)]
pub struct SeededRandom {
    state: u64,
}

impl SeededRandom {
    pub fn new(seed: u64) -> SeededRandom { SeededRandom { state: seed } }

    pub fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A value in 0..<1.
    pub fn next_unit(&mut self) -> f64 { (self.next() >> 11) as f64 / (1u64 << 53) as f64 }

    /// A value in `low...high`.
    pub fn next_int(&mut self, low: i64, high: i64) -> i64 { low + (self.next() % (high - low + 1) as u64) as i64 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotate::test_support as s;

    fn checkerboard(width: u32, height: u32) -> Bitmap {
        let mut rgba = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let v = if (x + y) % 2 == 0 { 0 } else { 255 };
                rgba.extend_from_slice(&[v, v, v, 255]);
            }
        }
        Bitmap::new(width, height, 1.0, rgba).unwrap()
    }

    fn censor(rect: Rect, mode: CensorMode, seed: u64) -> AnnotationObject {
        let mut object = s::boxed(AnnotationKind::Censor, rect);
        object.style.censor_mode = mode;
        object.style.size = 12.0;
        object.seed = seed;
        object
    }

    #[test]
    fn blocks_hold_averages_not_the_detail() {
        let image = checkerboard(64, 64);
        for mode in [CensorMode::Pixelate, CensorMode::Blur] {
            let patch = patch(&censor(Rect::new(8.0, 8.0, 40.0, 40.0), mode, 7), &image, [64.0, 64.0], Some(1.0)).unwrap();
            // Every block is near the checkerboard's middle gray, give or take the noise.
            for px in patch.grid.rgba.chunks_exact(4) {
                assert!((px[0] as i32 - 128).abs() < 50, "{px:?}");
                assert_eq!(px[3], 255);
            }
            assert!(patch.rect.min_x() <= 8.0 && patch.rect.max_x() >= 48.0);
            assert_eq!(patch.smoothed.is_some(), mode == CensorMode::Blur);
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_patch() {
        let image = checkerboard(64, 64);
        let a = patch(&censor(Rect::new(0.0, 0.0, 50.0, 30.0), CensorMode::Pixelate, 1), &image, [64.0, 64.0], None).unwrap();
        let b = patch(&censor(Rect::new(0.0, 0.0, 50.0, 30.0), CensorMode::Pixelate, 1), &image, [64.0, 64.0], None).unwrap();
        let c = patch(&censor(Rect::new(0.0, 0.0, 50.0, 30.0), CensorMode::Pixelate, 2), &image, [64.0, 64.0], None).unwrap();
        assert_eq!(a.grid.rgba, b.grid.rgba);
        assert_ne!(a.grid.rgba, c.grid.rgba);
        assert_eq!(a.rect, b.rect);
    }

    #[test]
    fn blocks_are_shuffled_among_their_neighbors() {
        // A gradient: without shuffling, each block would be darker than the next.
        let mut pixels: Vec<u8> = (0..20).flat_map(|i| [i * 10, i * 10, i * 10, 255]).collect();
        let original = pixels.clone();
        shuffle(&mut pixels, 20, 1, 99);
        assert_ne!(pixels, original);
        let mut sorted: Vec<u8> = pixels.chunks(4).map(|p| p[0]).collect();
        sorted.sort();
        assert_eq!(sorted, original.chunks(4).map(|p| p[0]).collect::<Vec<_>>());
    }

    #[test]
    fn seeded_random_matches_splitmix64() {
        let mut random = SeededRandom::new(0);
        assert_eq!(random.next(), 0xE220_A839_7B1D_CDAF);
        let mut random = SeededRandom::new(42);
        let unit = random.next_unit();
        assert!((0.0..1.0).contains(&unit));
        assert!((0..100).all(|_| (-3..=3).contains(&random.next_int(-3, 3))));
    }

    #[test]
    fn small_blocks_are_never_used() {
        let mut object = censor(Rect::new(0.0, 0.0, 10.0, 10.0), CensorMode::Pixelate, 1);
        object.style.size = 2.0;
        assert_eq!(block_size(&object), MINIMUM_BLOCK_SIZE);
        object.style.censor_mode = CensorMode::Blur;
        assert_eq!(block_size(&object), MINIMUM_BLUR_BLOCK_SIZE);
    }
}
