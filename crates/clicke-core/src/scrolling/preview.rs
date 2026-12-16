//! The live preview of a scrolling capture (port of `ScrollPreview` and the stitcher's preview).
//!
//! As the image grows, only the pieces at its ends change; the rows in between stay the same
//! bitmaps (finished chunks), so an update costs a strip rather than the whole image, to make and
//! to show.

use std::ops::Range;
use std::sync::Arc;

use super::stitcher::{ScrollStitcher, Stored, compose};
use crate::image::Bitmap;

/// Preview rows a chunk holds before the next one starts.
pub const PREVIEW_CHUNK_HEIGHT: usize = 512;

/// One bitmap of the preview.
#[derive(Clone, Debug)]
pub struct PreviewPiece {
    /// Stable while the piece is shown, and in display order (top first).
    pub id: i64,
    pub image: Bitmap,
}

/// Bitmaps stacked top to bottom, all as wide.
#[derive(Clone, Debug, Default)]
pub struct ScrollPreview {
    pub pieces: Vec<PreviewPiece>,
}

impl ScrollPreview {
    /// In pixels.
    pub fn width(&self) -> usize {
        self.pieces.first().map_or(0, |p| p.image.width as usize)
    }

    /// In pixels.
    pub fn height(&self) -> usize {
        self.pieces.iter().map(|p| p.image.height as usize).sum()
    }
}

/// Strip previews kept together, so the preview has few pieces.
#[derive(Clone, Default)]
pub(super) struct PreviewChunk {
    /// Nearest the first frame first.
    strips: Vec<Bitmap>,
    height: usize,
    /// The strips composed; `None` until made, and again when a strip is added.
    image: Option<Bitmap>,
}

impl PreviewChunk {
    /// Adds a strip's preview to the chunk being filled, or starts the next chunk.
    pub(super) fn append(preview: Option<Bitmap>, chunks: &mut Vec<PreviewChunk>) {
        let Some(preview) = preview else { return };
        let full = chunks.last().is_none_or(|last| last.height + preview.height as usize > PREVIEW_CHUNK_HEIGHT && !last.strips.is_empty());
        if full {
            chunks.push(PreviewChunk::default());
        }
        if let Some(last) = chunks.last_mut() {
            last.height += preview.height as usize;
            last.strips.push(preview);
            last.image = None;
        }
    }

    /// The chunk's bitmap, composed if it isn't yet.
    fn composed(&mut self, upwards: bool, width: usize, scale: f64) -> Option<Bitmap> {
        if let Some(image) = &self.image {
            return Some(image.clone());
        }
        let mut pieces: Vec<(&Bitmap, Range<usize>)> = self.strips.iter().map(|s| (s, 0..s.height as usize)).collect();
        if upwards {
            pieces.reverse();
        }
        self.image = compose(&pieces, width, self.height, scale);
        self.image.clone()
    }
}

/// A header, center or footer piece and what it was cut from.
pub(super) struct EdgePiece {
    source: Arc<[u8]>,
    rows: Range<usize>,
    width: usize,
    image: Bitmap,
}

impl ScrollStitcher {
    /// The preview as it is now. Only what changed since the last call is drawn again: the chunk
    /// being filled at each end, a new header or footer. The rest are the same bitmaps.
    pub fn make_preview(&mut self) -> Option<ScrollPreview> {
        let first = self.first.clone()?;
        if self.frame_width == 0 {
            return None;
        }
        let ratio = self.preview_image_width() as f64 / self.frame_width as f64;
        let width = (((self.frame_width - self.cropped_right_columns) as f64 * ratio).round() as usize).max(1);
        if self.preview_cropped_columns != self.cropped_right_columns {
            // The scrollbar was found: every chunk is made again, without it.
            self.preview_cropped_columns = self.cropped_right_columns;
            for chunk in self.top_chunks.iter_mut().chain(self.bottom_chunks.iter_mut()) {
                chunk.image = None;
            }
        }
        let scale = first.preview.as_ref().map_or(1.0, |p| p.scale);
        let height = self.frame_height;
        let mut pieces = Vec::new();
        let (Some(bands), Some((top, top_band)), Some((bottom, bottom_band))) =
            (self.first_bands, self.top_frame.clone(), self.bottom_frame.clone())
        else {
            // Nothing scrolled yet: the first frame.
            pieces.extend(self.edge_piece(0, &first, 0..height, width));
            return Some(ScrollPreview { pieces });
        };
        pieces.extend(self.edge_piece(i64::MIN, &top, 0..top_band, width));
        // Above the first frame, the farthest chunk first; its strips are stacked upwards.
        for index in (0..self.top_chunks.len()).rev() {
            if let Some(image) = self.top_chunks[index].composed(true, width, scale) {
                pieces.push(PreviewPiece { id: -(index as i64 + 1), image });
            }
        }
        pieces.extend(self.edge_piece(0, &first, bands.0..height - bands.1, width));
        for index in 0..self.bottom_chunks.len() {
            if let Some(image) = self.bottom_chunks[index].composed(false, width, scale) {
                pieces.push(PreviewPiece { id: index as i64 + 1, image });
            }
        }
        pieces.extend(self.edge_piece(i64::MAX, &bottom, height - bottom_band..height, width));
        Some(ScrollPreview { pieces })
    }

    /// `rows` (full resolution) of a stored frame at preview size, cut from its preview; the same
    /// bitmap as last time when nothing changed. `None` for no rows (no sticky header, say).
    fn edge_piece(&mut self, id: i64, stored: &Stored, rows: Range<usize>, width: usize) -> Option<PreviewPiece> {
        let Some(preview) = stored.preview.as_ref().filter(|_| !rows.is_empty()) else {
            self.edge_pieces.remove(&id);
            return None;
        };
        if let Some(cached) = self.edge_pieces.get(&id)
            && Arc::ptr_eq(&cached.source, &preview.rgba)
            && cached.rows == rows
            && cached.width == width
        {
            return Some(PreviewPiece { id, image: cached.image.clone() });
        }
        let ratio = preview.height as f64 / stored.image.height as f64;
        let lower = (rows.start as f64 * ratio).round() as u32;
        let upper = ((rows.end as f64 * ratio).round() as u32).max(lower + 1).min(preview.height);
        let image = (upper > lower).then(|| preview.cropped([0, lower, (width as u32).min(preview.width), upper - lower])).flatten();
        let Some(image) = image else {
            self.edge_pieces.remove(&id);
            return None;
        };
        self.edge_pieces.insert(id, EdgePiece { source: preview.rgba.clone(), rows, width, image: image.clone() });
        Some(PreviewPiece { id, image })
    }
}

/// `image` scaled to `width` pixels (area averaging), its height in proportion; the image itself
/// at its own width.
pub fn scaled(image: &Bitmap, width: usize) -> Option<Bitmap> {
    if image.width == 0 || width == 0 {
        return None;
    }
    if width == image.width as usize {
        return Some(image.clone());
    }
    let (source_width, source_height) = (image.width as usize, image.height as usize);
    let height = ((source_height as f64 * width as f64 / source_width as f64).round() as usize).max(1);
    let columns = weights(source_width, width);
    let rows = weights(source_height, height);
    // Horizontally first (premultiplied), then vertically.
    let mut across = vec![0f32; source_height * width * 4];
    for y in 0..source_height {
        let row = &image.rgba[y * source_width * 4..(y + 1) * source_width * 4];
        for (x, taps) in columns.iter().enumerate() {
            let mut acc = [0f32; 4];
            for &(i, w) in taps {
                let px = &row[i * 4..i * 4 + 4];
                let a = px[3] as f32 * w;
                acc[0] += px[0] as f32 * a;
                acc[1] += px[1] as f32 * a;
                acc[2] += px[2] as f32 * a;
                acc[3] += a;
            }
            across[(y * width + x) * 4..(y * width + x) * 4 + 4].copy_from_slice(&acc);
        }
    }
    let mut out = vec![0u8; width * height * 4];
    for (y, taps) in rows.iter().enumerate() {
        for x in 0..width {
            let mut acc = [0f32; 4];
            for &(i, w) in taps {
                let px = &across[(i * width + x) * 4..(i * width + x) * 4 + 4];
                for c in 0..4 {
                    acc[c] += px[c] * w;
                }
            }
            let o = (y * width + x) * 4;
            if acc[3] > 0.0 {
                for c in 0..3 {
                    out[o + c] = (acc[c] / acc[3]).round().clamp(0.0, 255.0) as u8;
                }
                out[o + 3] = acc[3].round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Bitmap::new(width as u32, height as u32, image.scale * width as f64 / source_width as f64, out)
}

/// For each of `target` cells, the source cells it covers and their weights (summing to 1).
fn weights(source: usize, target: usize) -> Vec<Vec<(usize, f32)>> {
    let step = source as f64 / target as f64;
    (0..target)
        .map(|cell| {
            let (start, end) = (cell as f64 * step, (cell as f64 + 1.0) * step);
            let mut taps = Vec::new();
            let mut i = start.floor() as usize;
            while (i as f64) < end && i < source {
                let w = ((i + 1) as f64).min(end) - (i as f64).max(start);
                if w > 0.0 {
                    taps.push((i, w));
                }
                i += 1;
            }
            let total: f64 = taps.iter().map(|(_, w)| w).sum();
            taps.into_iter().map(|(i, w)| (i, (w / total.max(f64::MIN_POSITIVE)) as f32)).collect()
        })
        .collect()
}
