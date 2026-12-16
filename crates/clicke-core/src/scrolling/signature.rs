//! Frames reduced for matching (port of `ScrollSignature` and `EdgeColumns`).

use crate::image::Bitmap;

/// The gray level of an RGBA pixel (0…255), over black where it's transparent.
fn gray(px: &[u8; 4]) -> f32 {
    let luma = 0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32;
    luma * px[3] as f32 / 255.0
}

/// A frame reduced for matching: one row per pixel row (full vertical precision), a few columns
/// (each the average of a band of pixels), grayscale. Scrolling is vertical, so rows are what
/// must line up; averaging columns removes noise and makes the comparison cheap.
#[derive(Clone, Debug, PartialEq)]
pub struct ScrollSignature {
    pub columns: usize,
    pub rows: usize,
    /// `rows × columns`, top row first, 0…255.
    pub values: Vec<f32>,
}

impl ScrollSignature {
    pub const COLUMN_COUNT: usize = 48;

    pub fn new(columns: usize, rows: usize, values: Vec<f32>) -> ScrollSignature {
        assert_eq!(values.len(), columns * rows, "a signature has rows × columns values");
        ScrollSignature { columns, rows, values }
    }

    /// The signature of `image`, without its `excluded_right_columns` rightmost pixel columns
    /// (where the scrollbar is; at most half the image).
    pub fn of(image: &Bitmap, excluded_right_columns: usize) -> Option<ScrollSignature> {
        let width = image.width as usize;
        let rows = image.height as usize;
        let used = width - excluded_right_columns.min(width / 2);
        if used == 0 || rows == 0 {
            return None;
        }
        let columns = Self::COLUMN_COUNT.min(used);
        // Each column is the average of its band of pixels; rows keep their full resolution.
        let bands: Vec<(usize, usize)> = (0..columns).map(|c| (c * used / columns, (c + 1) * used / columns)).collect();
        let mut values = Vec::with_capacity(columns * rows);
        for row in image.rgba.chunks_exact(width * 4) {
            for &(start, end) in &bands {
                let sum: f32 = row[start * 4..end * 4].as_chunks::<4>().0.iter().map(gray).sum();
                values.push(sum / (end - start) as f32);
            }
        }
        Some(ScrollSignature { columns, rows, values })
    }

    /// Rows averaged by groups of `factor` (the coarse pass of the search).
    pub fn downsampled(&self, factor: usize) -> ScrollSignature {
        if factor <= 1 {
            return self.clone();
        }
        let rows = self.rows / factor;
        let mut values = vec![0.0f32; rows * self.columns];
        for row in 0..rows {
            for column in 0..self.columns {
                let sum: f32 = (0..factor).map(|o| self.values[(row * factor + o) * self.columns + column]).sum();
                values[row * self.columns + column] = sum / factor as f32;
            }
        }
        ScrollSignature { columns: self.columns, rows, values }
    }

    /// The values of `row`.
    pub(super) fn row(&self, row: usize) -> &[f32] {
        &self.values[row * self.columns..(row + 1) * self.columns]
    }
}

/// The rightmost pixel columns of a frame at full resolution, grayscale, to spot a scrollbar.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeColumns {
    pub width: usize,
    pub rows: usize,
    pub values: Vec<f32>,
}

impl EdgeColumns {
    /// The `width` rightmost columns of `image`; `None` when the image isn't wider than that.
    pub fn of(image: &Bitmap, width: usize) -> Option<EdgeColumns> {
        let image_width = image.width as usize;
        if width == 0 || image_width <= width {
            return None;
        }
        let rows = image.height as usize;
        let mut values = Vec::with_capacity(width * rows);
        for row in image.rgba.chunks_exact(image_width * 4) {
            values.extend(row[(image_width - width) * 4..].as_chunks::<4>().0.iter().map(|px| gray(px).round()));
        }
        Some(EdgeColumns { width, rows, values })
    }

    /// Columns that still differ from `previous` once aligned by `offset` (the content followed
    /// it), over `range` (the rows that scroll).
    pub fn columns_not_following(&self, previous: &EdgeColumns, offset: i64, range: std::ops::Range<usize>) -> Vec<usize> {
        if previous.width != self.width || previous.rows != self.rows {
            return Vec::new();
        }
        let (lower, upper) = (range.start as i64, range.end as i64);
        let start = lower.max(lower - offset).max(0);
        let end = upper.min(upper - offset).min(self.rows as i64);
        if end - start <= 16 {
            return Vec::new();
        }
        let means: Vec<f32> = (0..self.width)
            .map(|column| {
                let sum: f32 = (start..end)
                    .map(|row| (previous.values[(row + offset) as usize * self.width + column] - self.values[row as usize * self.width + column]).abs())
                    .sum();
                sum / (end - start) as f32
            })
            .collect();
        let mut sorted = means.clone();
        sorted.sort_by(f32::total_cmp);
        let typical = sorted[self.width / 4];
        (0..self.width).filter(|&c| means[c] > (typical * 4.0).max(6.0)).collect()
    }
}
