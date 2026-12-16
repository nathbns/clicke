//! Synthetic "documents" (lines of words of different grays) and the frames a scrolling capture
//! would grab from them (port of the Swift tests' `SyntheticDocument`).

use std::ops::Range;

use crate::image::Bitmap;

/// A reproducible generator (tests must not depend on luck).
pub struct SeededRandom(u64);

impl SeededRandom {
    pub fn new(seed: u64) -> SeededRandom {
        SeededRandom(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    /// 0..upper.
    pub fn next(&mut self, upper: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % upper.max(1) as u64) as usize
    }
}

/// A page of text lines and pictures, RGBA, top row first.
pub struct SyntheticDocument {
    pub width: usize,
    pixels: Vec<u8>,
}

/// What else a frame shows over the page.
#[derive(Clone, Copy, Default)]
pub struct FrameExtras {
    pub header: usize,
    pub footer: usize,
    /// An overlay scrollbar's thumb, moving much slower than the content.
    pub thumb: bool,
    pub noise: usize,
    pub seed: u64,
}

impl SyntheticDocument {
    pub fn new(width: usize, height: usize, seed: u64) -> SyntheticDocument {
        let mut document = SyntheticDocument { width, pixels: vec![255; width * height * 4] };
        let mut random = SeededRandom::new(seed);
        let line_height = 12;
        for line_top in (0..height).step_by(line_height) {
            // Some lines are a picture: a gradient block.
            if random.next(100) < 12 {
                let left = 6 + random.next(width / 3);
                let right = (width - 6).min(left + width / 3 + random.next(width / 3));
                let base = random.next(160);
                for y in line_top..(line_top + line_height).min(height) {
                    for x in left..right {
                        document.set(x, y, (base + (x - left) / 3 + (y - line_top) * 4).min(255) as u8);
                    }
                }
                continue;
            }
            let mut x = 6 + random.next(20);
            while x < width - 6 {
                let word = 5 + random.next(28);
                let tone = random.next(140);
                for y in line_top + 2..(line_top + line_height - 2).min(height) {
                    for column in x..(x + word).min(width - 6) {
                        // Rows of a word differ a little, like glyphs.
                        document.set(column, y, (tone + (column * 7 + y * 13) % 40) as u8);
                    }
                }
                x += word + 4 + random.next(10);
            }
        }
        document
    }

    fn set(&mut self, x: usize, y: usize, gray: u8) {
        let i = (y * self.width + x) * 4;
        self.pixels[i..i + 4].copy_from_slice(&[gray, gray, gray, 255]);
    }

    /// Rows `range` as an image.
    pub fn image(&self, range: Range<usize>) -> Bitmap {
        let rows = self.pixels[range.start * self.width * 4..range.end * self.width * 4].to_vec();
        Bitmap::new(self.width as u32, range.len() as u32, 1.0, rows).expect("a bitmap")
    }

    /// What the screen shows when scrolled to `position`: `height` rows.
    pub fn frame(&self, position: usize, height: usize) -> Bitmap {
        self.frame_with(position, height, FrameExtras::default())
    }

    /// What the screen shows when scrolled to `position`, with a sticky header and footer on top,
    /// a scrollbar thumb, and some noise.
    pub fn frame_with(&self, position: usize, height: usize, extras: FrameExtras) -> Bitmap {
        let width = self.width;
        let mut rows = self.pixels[position * width * 4..(position + height) * width * 4].to_vec();
        let mut fill = |y: usize, x: usize, value: u8| {
            let i = (y * width + x) * 4;
            rows[i] = value;
            rows[i + 1] = value / 2;
            rows[i + 2] = 255 - value;
        };
        for y in 0..extras.header {
            for x in 0..width {
                fill(y, x, if x % 50 < 25 { 40 } else { 90 });
            }
        }
        for y in height - extras.footer..height {
            for x in 0..width {
                fill(y, x, if x % 30 < 10 { 200 } else { 140 });
            }
        }
        if extras.thumb {
            let top = extras.header + 10 + position / 12;
            for y in top..(top + 50).min(height - extras.footer) {
                for x in width - 11..width - 4 {
                    fill(y, x, 60);
                }
            }
        }
        if extras.noise > 0 {
            let mut random = SeededRandom::new(extras.seed);
            for (i, value) in rows.iter_mut().enumerate() {
                if i % 4 != 3 {
                    let delta = random.next(extras.noise * 2 + 1) as i32 - extras.noise as i32;
                    *value = (*value as i32 + delta).clamp(0, 255) as u8;
                }
            }
        }
        Bitmap::new(width as u32, height as u32, 1.0, rows).expect("a bitmap")
    }
}

/// The first row where two images differ, for messages.
pub fn first_different_row(a: &Bitmap, b: &Bitmap) -> Option<usize> {
    let row = a.width as usize * 4;
    (0..a.height.min(b.height) as usize).find(|r| a.rgba.get(r * row..(r + 1) * row) != b.rgba.get(r * row..(r + 1) * row))
}

/// Whether the two images have the same size and pixels.
pub fn same(a: &Bitmap, b: &Bitmap) -> bool {
    a.width == b.width && a.height == b.height && a.rgba == b.rgba
}
