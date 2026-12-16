//! A capture's colors (`ScreenshotPalette.swift`): its two or three main hues, the most present
//! and vivid first, and whether it's dark. The templates' backgrounds are built from them.

use crate::color::Rgba;
use crate::image::Bitmap;

/// A color as hue, saturation and brightness (0…1 each, hue in turns).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LookColor {
    pub hue: f64,
    pub saturation: f64,
    pub brightness: f64,
}

impl LookColor {
    pub const fn new(hue: f64, saturation: f64, brightness: f64) -> LookColor { LookColor { hue, saturation, brightness } }

    /// The color of sRGB components (0…1).
    pub fn from_rgb(red: f64, green: f64, blue: f64) -> LookColor {
        let high = red.max(green).max(blue);
        let low = red.min(green).min(blue);
        let delta = high - low;
        let mut hue = 0.0;
        if delta > 0.0 {
            hue = if high == red {
                ((green - blue) / delta) % 6.0
            } else if high == green {
                (blue - red) / delta + 2.0
            } else {
                (red - green) / delta + 4.0
            };
            hue /= 6.0;
            if hue < 0.0 {
                hue += 1.0;
            }
        }
        LookColor::new(hue, if high == 0.0 { 0.0 } else { delta / high }, high)
    }

    /// The same hue, at this saturation and brightness.
    pub fn with(self, saturation: f64, brightness: f64) -> LookColor { LookColor { saturation, brightness, ..self } }

    /// The hue turned by `degrees`.
    pub fn turned(self, degrees: f64) -> LookColor {
        let moved = self.hue + degrees / 360.0;
        // Swift's `truncatingRemainder` keeps the sign; one turn more when it went below 0.
        let hue = (moved % 1.0) + if moved < 0.0 { 1.0 } else { 0.0 };
        LookColor { hue, ..self }
    }

    /// The sRGB components.
    pub fn rgb(self) -> (f64, f64, f64) {
        let h = ((self.hue % 1.0) + 1.0) % 1.0 * 6.0;
        let s = self.saturation.clamp(0.0, 1.0);
        let v = self.brightness.clamp(0.0, 1.0);
        let sector = (h as i64) % 6;
        let f = h - h.trunc();
        let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
        match sector {
            0 => (v, t, p),
            1 => (q, v, p),
            2 => (p, v, t),
            3 => (p, q, v),
            4 => (t, p, v),
            _ => (v, p, q),
        }
    }

    /// "rrggbb".
    pub fn hex(self) -> String {
        let (r, g, b) = self.rgb();
        let c = |v: f64| (v * 255.0).round() as i64;
        format!("{:02x}{:02x}{:02x}", c(r), c(g), c(b))
    }

    pub fn rgba(self) -> Rgba {
        let (r, g, b) = self.rgb();
        Rgba::new(r, g, b, 1.0)
    }
}

/// The colors of a screenshot that a look builds its background from.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenshotPalette {
    /// Never empty: two or three hues far enough apart.
    pub accents: Vec<LookColor>,
    pub is_dark: bool,
}

impl ScreenshotPalette {
    /// A gray interface gets Clické's indigo and violet.
    pub fn fallback() -> ScreenshotPalette {
        ScreenshotPalette { accents: vec![LookColor::new(0.64, 0.65, 0.85), LookColor::new(0.8, 0.55, 0.85)], is_dark: false }
    }

    /// The first accent.
    pub fn first(&self) -> LookColor { self.accents[0] }

    /// The second accent, or the first turned 40°.
    pub fn second(&self) -> LookColor { self.accents.get(1).copied().unwrap_or_else(|| self.first().turned(40.0)) }

    /// The last accent.
    pub fn last(&self) -> LookColor { *self.accents.last().unwrap_or(&self.accents[0]) }

    /// The palette with its accents in another order (other colors for the same looks).
    pub fn shifted(&self, step: i64) -> ScreenshotPalette {
        let count = self.accents.len() as i64;
        if count < 2 || step % count == 0 {
            return self.clone();
        }
        let offset = step.rem_euclid(count) as usize;
        let mut accents = self.accents[offset..].to_vec();
        accents.extend_from_slice(&self.accents[..offset]);
        ScreenshotPalette { accents, is_dark: self.is_dark }
    }

    /// The main hues of `image`: its colored pixels grouped by hue, the most present and vivid
    /// first, read on a 64 × 64 copy.
    pub fn of(image: &Bitmap) -> ScreenshotPalette {
        const SIDE: u32 = 64;
        const BINS: usize = 24;
        let pixels = resampled(image, SIDE, SIDE);
        let mut weights = [0.0f64; BINS];
        // x, y (the hue's vector), saturation, brightness, weight.
        let mut sums = [[0.0f64; 5]; BINS];
        let (mut luminance, mut counted) = (0.0, 0.0);
        for px in pixels.as_chunks::<4>().0 {
            let alpha = px[3] / 255.0;
            if alpha <= 0.5 {
                continue;
            }
            let (red, green, blue) = (px[0] / 255.0, px[1] / 255.0, px[2] / 255.0);
            luminance += 0.2126 * red + 0.7152 * green + 0.0722 * blue;
            counted += 1.0;
            let color = LookColor::from_rgb(red, green, blue);
            if color.saturation < 0.22 || color.brightness < 0.2 {
                continue;
            }
            let bin = ((color.hue * BINS as f64) as usize).min(BINS - 1);
            let weight = color.saturation * (0.4 + 0.6 * color.brightness);
            weights[bin] += weight;
            let angle = color.hue * 2.0 * std::f64::consts::PI;
            let sum = &mut sums[bin];
            sum[0] += angle.cos() * weight;
            sum[1] += angle.sin() * weight;
            sum[2] += color.saturation * weight;
            sum[3] += color.brightness * weight;
            sum[4] += weight;
        }
        let is_dark = counted > 0.0 && luminance / counted < 0.45;
        let total: f64 = weights.iter().sum();
        // A few colored pixels don't make a palette.
        if total <= 0.6 {
            return ScreenshotPalette { is_dark, ..ScreenshotPalette::fallback() };
        }
        let color = |bin: usize| {
            let sum = sums[bin];
            let mut hue = sum[1].atan2(sum[0]) / (2.0 * std::f64::consts::PI);
            if hue < 0.0 {
                hue += 1.0;
            }
            LookColor::new(hue, sum[2] / sum[4], sum[3] / sum[4])
        };
        let distance = |a: f64, b: f64| {
            let d = (a - b).abs();
            d.min(1.0 - d)
        };
        let mut ranked: Vec<usize> = (0..BINS).filter(|&b| weights[b] > 0.0).collect();
        ranked.sort_by(|&a, &b| weights[b].total_cmp(&weights[a]));
        let mut accents = vec![color(ranked[0])];
        // Others far enough in hue to make a two-color background.
        for &bin in &ranked[1..] {
            if weights[bin] < total * 0.04 {
                continue;
            }
            let candidate = color(bin);
            if accents.iter().all(|a| distance(a.hue, candidate.hue) >= 0.1) {
                accents.push(candidate);
            }
            if accents.len() == 3 {
                break;
            }
        }
        if accents.len() == 1 {
            accents.push(accents[0].turned(40.0));
        }
        ScreenshotPalette { accents, is_dark }
    }
}

/// `image` drawn into `width × height` (stretched, area averaged), as straight RGBA floats
/// (0…255): what drawing it into a small bitmap context gives.
pub fn resampled(image: &Bitmap, width: u32, height: u32) -> Vec<f64> {
    let (iw, ih) = (image.width as usize, image.height as usize);
    let (w, h) = (width as usize, height as usize);
    let mut out = vec![0.0f64; w * h * 4];
    let (sx, sy) = (iw as f64 / w as f64, ih as f64 / h as f64);
    for y in 0..h {
        let (y0, y1) = (y as f64 * sy, (y + 1) as f64 * sy);
        for x in 0..w {
            let (x0, x1) = (x as f64 * sx, (x + 1) as f64 * sx);
            let mut acc = [0.0f64; 4];
            let mut area = 0.0;
            let mut py = y0.floor() as usize;
            while (py as f64) < y1 && py < ih {
                let cover_y = (y1.min(py as f64 + 1.0) - y0.max(py as f64)).max(0.0);
                let mut px = x0.floor() as usize;
                while (px as f64) < x1 && px < iw {
                    let cover = cover_y * (x1.min(px as f64 + 1.0) - x0.max(px as f64)).max(0.0);
                    let i = (py * iw + px) * 4;
                    let a = image.rgba[i + 3] as f64;
                    // Premultiplied while averaging, so transparent pixels don't darken edges.
                    acc[0] += image.rgba[i] as f64 * a / 255.0 * cover;
                    acc[1] += image.rgba[i + 1] as f64 * a / 255.0 * cover;
                    acc[2] += image.rgba[i + 2] as f64 * a / 255.0 * cover;
                    acc[3] += a * cover;
                    area += cover;
                    px += 1;
                }
                py += 1;
            }
            let o = (y * w + x) * 4;
            if area > 0.0 && acc[3] > 0.0 {
                let alpha = acc[3] / area;
                out[o] = acc[0] / area * 255.0 / alpha;
                out[o + 1] = acc[1] / area * 255.0 / alpha;
                out[o + 2] = acc[2] / area * 255.0 / alpha;
                out[o + 3] = alpha;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_convert_both_ways() {
        let orange = LookColor::from_rgb(1.0, 0.5, 0.0);
        assert!(["ff7f00", "ff8000"].contains(&orange.hex().as_str()), "{}", orange.hex());
        assert_eq!(LookColor::new(0.5, 1.0, 1.0).hex(), "00ffff");
        assert!((LookColor::new(0.1, 1.0, 1.0).turned(-72.0).hue - 0.9).abs() < 1e-9);
        assert!((LookColor::new(0.9, 1.0, 1.0).turned(72.0).hue - 0.1).abs() < 1e-9);
    }

    /// Half orange, half blue: its two accents, the most present first.
    #[test]
    fn the_palette_takes_the_captures_hues() {
        let (w, h) = (100u32, 60u32);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..h {
            for x in 0..w {
                rgba.extend_from_slice(if x < 60 { &[255, 140, 26, 255] } else { &[26, 77, 230, 255] });
            }
        }
        let palette = ScreenshotPalette::of(&Bitmap::new(w, h, 1.0, rgba).unwrap());
        assert!((palette.accents[0].hue - 0.08).abs() < 0.04, "{:?}", palette.accents);
        assert!((palette.accents[1].hue - 0.62).abs() < 0.05, "{:?}", palette.accents);
        assert!(!palette.is_dark);
    }

    #[test]
    fn a_gray_capture_gets_the_fallback_and_shifting_turns_the_accents() {
        let gray = Bitmap::new(8, 8, 1.0, vec![40u8; 256].into_iter().enumerate().map(|(i, v)| if i % 4 == 3 { 255 } else { v }).collect::<Vec<_>>()).unwrap();
        let palette = ScreenshotPalette::of(&gray);
        assert!(palette.is_dark);
        assert_eq!(palette.accents, ScreenshotPalette::fallback().accents);
        let shifted = palette.shifted(1);
        assert_eq!(shifted.accents[0], palette.accents[1]);
        assert_eq!(palette.shifted(2), palette);
        assert_eq!(palette.shifted(-1).accents[0], palette.accents[1]);
    }
}
