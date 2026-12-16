//! Pixel work on [`Bitmap`]s that has no GPU or platform equivalent to lean on: the layers'
//! preview copies (`ImageLoadingService.downsampleSync`), and the canvas background drawn
//! aspect-fill and blurred (`CanvasBackgroundView`'s `.blur(radius:opaque:)`).
//!
//! Synchronous: call it off the UI thread for large images (rows run on every core).

use crate::image::Bitmap;

/// Runs `f(row, row_slice)` over the rows of `out` (`row_len` values per row) on every core.
pub fn par_rows<T: Send>(out: &mut [T], row_len: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let rows = out.len() / row_len.max(1);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(rows.max(1));
    let per = rows.div_ceil(threads.max(1)).max(1);
    std::thread::scope(|scope| {
        for (band, chunk) in out.chunks_mut(per * row_len.max(1)).enumerate() {
            let f = &f;
            scope.spawn(move || {
                for (i, row) in chunk.chunks_mut(row_len.max(1)).enumerate() {
                    f(band * per + i, row);
                }
            });
        }
    });
}

/// A copy of `image` whose longest side is at most `max_side` (area averaging, straight alpha
/// weighted by coverage), or `None` if it's already that small. The copy keeps the point size.
pub fn downsample(image: &Bitmap, max_side: u32) -> Option<Bitmap> {
    let longest = image.width.max(image.height);
    if longest <= max_side || max_side == 0 {
        return None;
    }
    let factor = max_side as f64 / longest as f64;
    let w = ((image.width as f64 * factor).round() as u32).max(1);
    let h = ((image.height as f64 * factor).round() as u32).max(1);
    let out = resample_area(image, [0.0, 0.0, image.width as f64, image.height as f64], w, h, false);
    Bitmap::new(w, h, image.scale * w as f64 / image.width as f64, out)
}

/// `image` drawn aspect-fill into `width × height` pixels (centered, overflow cropped), over
/// white (an image with transparent areas looks the same on the canvas as in the opaque export).
pub fn cover(image: &Bitmap, width: u32, height: u32) -> Bitmap {
    let (iw, ih) = (image.width as f64, image.height as f64);
    let scale = (width as f64 / iw).max(height as f64 / ih);
    let (sw, sh) = (width as f64 / scale, height as f64 / scale);
    let source = [(iw - sw) / 2.0, (ih - sh) / 2.0, sw, sh];
    let out = resample_area(image, source, width, height, true);
    Bitmap::new(width, height, 1.0, out).expect("sizes match")
}

/// The background for a canvas of `width × height` pixels whose blur is `sigma` pixels (a
/// Gaussian standard deviation, edges extended like an opaque blur): `image` aspect-fill and
/// blurred, at a lower resolution when the blur allows it (a blurred picture has no detail to
/// lose; draw it stretched to the canvas). Without blur, [`cover`].
pub fn blurred_cover(image: &Bitmap, width: u32, height: u32, sigma: f64) -> Bitmap {
    if sigma <= 0.25 {
        return cover(image, width, height);
    }
    // Work at a size where the blur is about 3 px: plenty for a smooth result once enlarged.
    let factor = (sigma / 3.0).max(1.0);
    let w = ((width as f64 / factor).round() as u32).max(1);
    let h = ((height as f64 / factor).round() as u32).max(1);
    let small = cover(image, w, h);
    let mut rgba = small.rgba.to_vec();
    gaussian_blur(&mut rgba, w as usize, h as usize, sigma / factor);
    Bitmap::new(w, h, 1.0, rgba).expect("sizes match")
}

/// Resamples the `source` rect of `image` to `width × height` with area averaging (a box filter
/// the size of an output pixel, so shrinking never aliases; enlarging is bilinear).
fn resample_area(image: &Bitmap, source: [f64; 4], width: u32, height: u32, flatten_on_white: bool) -> Vec<u8> {
    let (iw, ih) = (image.width as usize, image.height as usize);
    let sx = source[2] / width as f64;
    let sy = source[3] / height as f64;
    let src = &image.rgba;
    let mut out = vec![0u8; width as usize * height as usize * 4];
    par_rows(&mut out, width as usize * 4, |y, row| {
        let y0 = source[1] + y as f64 * sy;
        let y1 = y0 + sy;
        for x in 0..width as usize {
            let x0 = source[0] + x as f64 * sx;
            let x1 = x0 + sx;
            let mut acc = [0.0f64; 4];
            if sx <= 1.0 && sy <= 1.0 {
                // Enlarging: bilinear at the pixel center.
                let cx = ((x0 + x1) / 2.0 - 0.5).clamp(0.0, iw as f64 - 1.0);
                let cy = ((y0 + y1) / 2.0 - 0.5).clamp(0.0, ih as f64 - 1.0);
                let (px, py) = (cx.floor() as usize, cy.floor() as usize);
                let (tx, ty) = (cx - px as f64, cy - py as f64);
                for (dx, dy, w) in [(0, 0, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)] {
                    let i = ((py + dy).min(ih - 1) * iw + (px + dx).min(iw - 1)) * 4;
                    let a = src[i + 3] as f64 * w;
                    acc[0] += src[i] as f64 * a;
                    acc[1] += src[i + 1] as f64 * a;
                    acc[2] += src[i + 2] as f64 * a;
                    acc[3] += a;
                }
            } else {
                let (ys, ye) = (y0.floor().max(0.0) as usize, (y1.ceil() as usize).min(ih));
                let (xs, xe) = (x0.floor().max(0.0) as usize, (x1.ceil() as usize).min(iw));
                let mut total = 0.0;
                for py in ys..ye.max(ys + 1).min(ih) {
                    let wy = ((py + 1) as f64).min(y1) - (py as f64).max(y0);
                    if wy <= 0.0 {
                        continue;
                    }
                    for px in xs..xe.max(xs + 1).min(iw) {
                        let wx = ((px + 1) as f64).min(x1) - (px as f64).max(x0);
                        if wx <= 0.0 {
                            continue;
                        }
                        let w = wx * wy;
                        let i = (py * iw + px) * 4;
                        let a = src[i + 3] as f64 * w;
                        acc[0] += src[i] as f64 * a;
                        acc[1] += src[i + 1] as f64 * a;
                        acc[2] += src[i + 2] as f64 * a;
                        acc[3] += a;
                        total += w;
                    }
                }
                if total > 0.0 {
                    acc[3] /= total;
                    let n = total;
                    acc[0] /= n;
                    acc[1] /= n;
                    acc[2] /= n;
                }
            }
            // `acc[0..3]` are color × alpha (premultiplied, 0…255²), `acc[3]` the alpha (0…255).
            let o = x * 4;
            let alpha = acc[3];
            if flatten_on_white {
                for c in 0..3 {
                    row[o + c] = (acc[c] / 255.0 + (255.0 - alpha)).round().clamp(0.0, 255.0) as u8;
                }
                row[o + 3] = 255;
            } else if alpha > 0.0 {
                for c in 0..3 {
                    row[o + c] = (acc[c] / alpha).round().clamp(0.0, 255.0) as u8;
                }
                row[o + 3] = alpha.round().clamp(0.0, 255.0) as u8;
            }
        }
    });
    out
}

/// Box sizes whose three passes approximate a Gaussian of `sigma` (Kovesi's method).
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

/// Gaussian blur of opaque RGBA pixels in place (three box blurs, edges extended).
pub fn gaussian_blur(rgba: &mut [u8], width: usize, height: usize, sigma: f64) {
    if sigma <= 0.0 || width == 0 || height == 0 {
        return;
    }
    for size in boxes_for_gauss(sigma) {
        let r = (size - 1) / 2;
        if r == 0 {
            continue;
        }
        box_blur_rows(rgba, width, r);
        let mut transposed = transpose(rgba, width, height);
        box_blur_rows(&mut transposed, height, r);
        rgba.copy_from_slice(&transpose(&transposed, height, width));
    }
}

/// A horizontal box blur of radius `r` on every row, edges extended.
fn box_blur_rows(rgba: &mut [u8], width: usize, r: usize) {
    let window = (2 * r + 1) as u32;
    par_rows(rgba, width * 4, |_, row| {
        let src = row.to_vec();
        let at = |x: isize, c: usize| src[(x.clamp(0, width as isize - 1) as usize) * 4 + c] as u32;
        for c in 0..3 {
            let mut sum: u32 = (-(r as isize)..=r as isize).map(|x| at(x, c)).sum();
            for x in 0..width {
                row[x * 4 + c] = ((sum + window / 2) / window) as u8;
                sum += at(x as isize + r as isize + 1, c);
                sum -= at(x as isize - r as isize, c);
            }
        }
    });
}

fn transpose(rgba: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut out = vec![0u8; rgba.len()];
    par_rows(&mut out, height * 4, |x, row| {
        for y in 0..height {
            let s = (y * width + x) * 4;
            row[y * 4..y * 4 + 4].copy_from_slice(&rgba[s..s + 4]);
        }
    });
    out
}

/// The tile shown behind transparent backgrounds (never exported): squares of `cell` pixels,
/// light (`1.0`/`0.89` white) or dark (`0.24`/`0.18`), a 2 × 2 squares tile.
pub fn checkerboard_tile(cell: u32, dark: bool) -> Bitmap {
    let (light, shade) = if dark { (0.24, 0.18) } else { (1.0, 0.89) };
    let size = cell * 2;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let v = if (x / cell + y / cell).is_multiple_of(2) { light } else { shade };
            let g = (v * 255.0f64).round() as u8;
            rgba.extend_from_slice(&[g, g, g, 255]);
        }
    }
    Bitmap::new(size, size, 1.0, rgba).expect("sizes match")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, px: [u8; 4]) -> Bitmap { Bitmap::new(w, h, 2.0, px.repeat((w * h) as usize)).unwrap() }

    #[test]
    fn downsample_keeps_colors_and_point_size() {
        let img = solid(4000, 1000, [10, 200, 30, 255]);
        let small = downsample(&img, 2048).unwrap();
        assert_eq!((small.width, small.height), (2048, 512));
        assert_eq!(small.pixel(100, 100), [10, 200, 30, 255]);
        assert!((small.point_size()[0] - img.point_size()[0]).abs() < 1e-6);
        assert!(downsample(&img, 4000).is_none());
    }

    #[test]
    fn cover_fills_and_flattens_on_white() {
        // Left half red, right half transparent.
        let mut px = Vec::new();
        for _y in 0..10 {
            for x in 0..20 {
                px.extend_from_slice(if x < 10 { &[255, 0, 0, 255] } else { &[0, 0, 0, 0] });
            }
        }
        let img = Bitmap::new(20, 10, 1.0, px).unwrap();
        // A square canvas crops the sides: the middle stays, and transparency turns white.
        let c = cover(&img, 10, 10);
        assert_eq!(c.pixel(1, 5), [255, 0, 0, 255]);
        assert_eq!(c.pixel(8, 5), [255, 255, 255, 255]);
        let big = cover(&img, 40, 20);
        assert_eq!(big.pixel(2, 10), [255, 0, 0, 255]);
    }

    #[test]
    fn blur_spreads_edges_but_keeps_flat_areas() {
        let mut px = Vec::new();
        for _y in 0..64 {
            for x in 0..64 {
                px.extend_from_slice(if x < 32 { &[0, 0, 0, 255] } else { &[255, 255, 255, 255] });
            }
        }
        let img = Bitmap::new(64, 64, 1.0, px).unwrap();
        let b = blurred_cover(&img, 64, 64, 2.0);
        assert_eq!((b.width, b.height), (64, 64));
        assert_eq!(b.pixel(2, 30)[0], 0);
        assert_eq!(b.pixel(62, 30)[0], 255);
        let mid = b.pixel(32, 30)[0];
        assert!(mid > 60 && mid < 200, "{mid}");
        // A large blur works at a lower resolution.
        let large = blurred_cover(&img, 64, 64, 30.0);
        assert!(large.width < 64);
        assert_eq!(boxes_for_gauss(3.0).len(), 3);
    }

    #[test]
    fn checkerboard() {
        let t = checkerboard_tile(16, false);
        assert_eq!((t.width, t.height), (32, 32));
        assert_eq!(t.pixel(0, 0), [255, 255, 255, 255]);
        assert_eq!(t.pixel(16, 0), [227, 227, 227, 255]);
        assert_eq!(checkerboard_tile(16, true).pixel(0, 0), [61, 61, 61, 255]);
    }
}
