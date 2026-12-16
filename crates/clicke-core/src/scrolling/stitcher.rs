//! Builds one tall image from the frames of a scrolling capture (port of `ScrollStitcher`).
//!
//! Frames are positioned relative to the first one (`position`: how far its content scrolled).
//! Only new rows are kept (as their own small bitmaps): below what's covered when scrolling down,
//! above it when scrolling up. The header comes from the top-most frame and the footer from the
//! bottom-most one, so a sticky bar appears once. The scrollbar strip is cut off when found.

use std::collections::HashMap;
use std::ops::Range;

use super::matcher::{self, MatchKind};
use super::preview::{EdgePiece, PreviewChunk, scaled};
use super::signature::{EdgeColumns, ScrollSignature};
use crate::image::Bitmap;

/// What the last frame did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    First,
    Unchanged,
    /// New rows were added at the bottom (or the top).
    Grew(usize),
    /// It moved within what's already captured (scrolled back up).
    Moved,
    /// It moved too much to be placed: scroll back a little.
    TooFast,
    /// The image reached the maximum height.
    LimitReached,
}

/// A stored frame or strip, with its preview-sized copy.
#[derive(Clone)]
pub(super) struct Stored {
    pub image: Bitmap,
    pub preview: Option<Bitmap>,
}

/// Builds the image from frames added one after the other. Not shared between threads: the
/// app runs it on its capture thread.
pub struct ScrollStitcher {
    pub maximum_height: usize,
    /// Width of the live preview, in pixels.
    pub preview_width: usize,
    /// Pixel columns at the right edge that may hold a scrollbar.
    pub scrollbar_zone: usize,

    pub(super) frame_width: usize,
    pub(super) frame_height: usize,
    reference: Option<(ScrollSignature, i64)>,
    last_offset: Option<i64>,
    last_edge: Option<EdgeColumns>,

    pub(super) first: Option<Stored>,
    pub(super) first_bands: Option<(usize, usize)>,
    /// The frame that extended the top last (its header is the result's) and its top band.
    pub(super) top_frame: Option<(Stored, usize)>,
    /// The frame that extended the bottom last (its footer is the result's) and its bottom band.
    pub(super) bottom_frame: Option<(Stored, usize)>,
    top_strips: Vec<Stored>,
    bottom_strips: Vec<Stored>,
    /// The preview of the strips, in chunks: nearest the first frame first.
    pub(super) top_chunks: Vec<PreviewChunk>,
    pub(super) bottom_chunks: Vec<PreviewChunk>,
    /// The scrollbar columns the composed chunks leave out.
    pub(super) preview_cropped_columns: usize,
    /// The last header, center and footer pieces, by piece id (made again only when they change).
    pub(super) edge_pieces: HashMap<i64, EdgePiece>,
    /// Covered content, in document rows (the first frame shows rows `0..frame_height`).
    covered_top: i64,
    covered_bottom: i64,
    /// Columns cut off on the right (a scrollbar), once seen.
    pub(super) cropped_right_columns: usize,
}

impl Default for ScrollStitcher {
    fn default() -> Self {
        ScrollStitcher::new(super::MAXIMUM_HEIGHT, 360, 40)
    }
}

impl ScrollStitcher {
    pub fn new(maximum_height: usize, preview_width: usize, scrollbar_zone: usize) -> ScrollStitcher {
        ScrollStitcher {
            maximum_height,
            preview_width,
            scrollbar_zone,
            frame_width: 0,
            frame_height: 0,
            reference: None,
            last_offset: None,
            last_edge: None,
            first: None,
            first_bands: None,
            top_frame: None,
            bottom_frame: None,
            top_strips: Vec::new(),
            bottom_strips: Vec::new(),
            top_chunks: Vec::new(),
            bottom_chunks: Vec::new(),
            preview_cropped_columns: 0,
            edge_pieces: HashMap::new(),
            covered_top: 0,
            covered_bottom: 0,
            cropped_right_columns: 0,
        }
    }

    /// Whether a frame has been added.
    pub fn has_frames(&self) -> bool {
        self.first.is_some()
    }

    /// Whether it has more than one frame's worth of content.
    pub fn has_scrolled(&self) -> bool {
        self.first_bands.is_some()
    }

    /// Columns cut off on the right (a scrollbar), once seen.
    pub fn cropped_right_columns(&self) -> usize {
        self.cropped_right_columns
    }

    /// The height of the result so far, in pixels.
    pub fn height(&self) -> usize {
        if self.first.is_none() {
            return 0;
        }
        match (&self.top_frame, &self.bottom_frame) {
            (Some((_, top)), Some((_, bottom))) => *top + (self.covered_bottom - self.covered_top) as usize + *bottom,
            _ => self.frame_height,
        }
    }

    // MARK: Adding frames

    pub fn add(&mut self, frame: &Bitmap) -> Event {
        if self.height() >= self.maximum_height {
            return Event::LimitReached;
        }
        let Some(signature) = ScrollSignature::of(frame, self.scrollbar_zone) else { return Event::Unchanged };
        let Some((reference, reference_position)) = &self.reference else {
            self.frame_width = frame.width as usize;
            self.frame_height = frame.height as usize;
            self.first = Some(self.store(frame.clone()));
            self.covered_top = 0;
            self.covered_bottom = self.frame_height as i64;
            self.reference = Some((signature, 0));
            return Event::First;
        };
        if frame.width as usize != self.frame_width || frame.height as usize != self.frame_height {
            return Event::Unchanged;
        }
        let found = matcher::match_frames(reference, &signature, self.last_offset);
        match found.kind {
            MatchKind::Unchanged => Event::Unchanged,
            MatchKind::Unmatched => Event::TooFast,
            MatchKind::Moved(offset) => {
                self.last_offset = Some(offset);
                let position = reference_position + offset;
                self.reference = Some((signature, position));
                let bands = (found.top_static, found.bottom_static);
                self.detect_scrollbar(frame, offset, bands);
                self.place(frame, position, bands)
            }
        }
    }

    /// Adds the new rows of `frame` (at `position`) to the result.
    fn place(&mut self, frame: &Bitmap, position: i64, bands: (usize, usize)) -> Event {
        let Some(first) = self.first.clone() else { return Event::Unchanged };
        if self.first_bands.is_none() {
            // The first movement tells which rows of the first frame are sticky.
            self.first_bands = Some(bands);
            self.covered_top = bands.0 as i64;
            self.covered_bottom = (self.frame_height - bands.1) as i64;
            self.top_frame = Some((first.clone(), bands.0));
            self.bottom_frame = Some((first, bands.1));
        }
        let body_top = position + bands.0 as i64;
        let body_bottom = position + (self.frame_height - bands.1) as i64;
        let mut grown = 0;
        if body_bottom > self.covered_bottom {
            let budget = self.maximum_height as i64 - self.height() as i64;
            if budget <= 0 {
                return Event::LimitReached;
            }
            let count = (body_bottom - self.covered_bottom).min(budget);
            let start = self.covered_bottom - position;
            if let Some(strip) = self.copy_rows(frame, start..start + count) {
                PreviewChunk::append(strip.preview.clone(), &mut self.bottom_chunks);
                self.bottom_strips.push(strip);
                self.covered_bottom += count;
                self.bottom_frame = Some((self.store(frame.clone()), bands.1));
                grown += count as usize;
            }
        }
        if body_top < self.covered_top {
            let budget = self.maximum_height as i64 - self.height() as i64;
            if budget <= 0 {
                return if grown > 0 { Event::Grew(grown) } else { Event::LimitReached };
            }
            let count = (self.covered_top - body_top).min(budget);
            let end = self.covered_top - position;
            if let Some(strip) = self.copy_rows(frame, end - count..end) {
                PreviewChunk::append(strip.preview.clone(), &mut self.top_chunks);
                self.top_strips.push(strip);
                self.covered_top -= count;
                self.top_frame = Some((self.store(frame.clone()), bands.0));
                grown += count as usize;
            }
        }
        if grown > 0 {
            return if self.height() >= self.maximum_height { Event::LimitReached } else { Event::Grew(grown) };
        }
        Event::Moved
    }

    /// A scrollbar shows as columns at the right edge that don't follow the content: once the
    /// frames are aligned, they still differ while the rest matches.
    fn detect_scrollbar(&mut self, frame: &Bitmap, offset: i64, bands: (usize, usize)) {
        if self.scrollbar_zone == 0 || self.cropped_right_columns != 0 || frame.width as usize <= self.scrollbar_zone * 4 {
            return;
        }
        let edge = EdgeColumns::of(frame, self.scrollbar_zone);
        let previous = std::mem::replace(&mut self.last_edge, edge);
        let (Some(edge), Some(previous)) = (&self.last_edge, previous) else { return };
        let moving = edge.columns_not_following(&previous, offset, bands.0..self.frame_height - bands.1);
        if let Some(band) = scrollbar_band(&moving, self.scrollbar_zone) {
            self.cropped_right_columns = self.scrollbar_zone - band.start;
        }
    }

    // MARK: Result

    /// The pieces of the result, top to bottom: rows of stored images.
    fn parts(&self) -> Vec<(&Bitmap, Range<usize>)> {
        let Some(first) = &self.first else { return Vec::new() };
        let (Some(bands), Some((top, top_band)), Some((bottom, bottom_band))) = (self.first_bands, &self.top_frame, &self.bottom_frame) else {
            return vec![(&first.image, 0..self.frame_height)];
        };
        let mut parts = Vec::new();
        if *top_band > 0 {
            parts.push((&top.image, 0..*top_band));
        }
        parts.extend(self.top_strips.iter().rev().map(|s| (&s.image, 0..s.image.height as usize)));
        parts.push((&first.image, bands.0..self.frame_height - bands.1));
        parts.extend(self.bottom_strips.iter().map(|s| (&s.image, 0..s.image.height as usize)));
        if *bottom_band > 0 {
            parts.push((&bottom.image, self.frame_height - bottom_band..self.frame_height));
        }
        parts
    }

    /// The full-resolution result, at the frames' scale.
    pub fn make_image(&self) -> Option<Bitmap> {
        let first = self.first.as_ref()?;
        let parts = self.parts();
        let height = parts.iter().map(|(_, rows)| rows.len()).sum();
        compose(&parts, self.frame_width - self.cropped_right_columns, height, first.image.scale)
    }

    // MARK: Bitmaps

    /// Width of the preview bitmaps: the preview width, never more than the frames (no upscaling).
    pub(super) fn preview_image_width(&self) -> usize {
        self.preview_width.min(self.frame_width).max(1)
    }

    fn store(&self, image: Bitmap) -> Stored {
        let preview = scaled(&image, self.preview_image_width());
        Stored { image, preview }
    }

    fn copy_rows(&self, image: &Bitmap, rows: Range<i64>) -> Option<Stored> {
        let start = rows.start.max(0);
        let end = rows.end.min(image.height as i64);
        if end <= start {
            return None;
        }
        let copy = image.cropped([0, start as u32, image.width, (end - start) as u32])?;
        Some(self.store(copy))
    }
}

/// The run of `columns` (indices in the right zone) that looks like a scrollbar: contiguous, a
/// few pixels wide, near the right edge. With a little margin on the left of the thumb.
pub fn scrollbar_band(columns: &[usize], zone_width: usize) -> Option<Range<usize>> {
    let last = *columns.iter().max()?;
    if last + 12 < zone_width {
        return None;
    }
    let mut lower = last;
    loop {
        if lower >= 1 && columns.contains(&(lower - 1)) {
            lower -= 1;
        } else if lower >= 2 && columns.contains(&(lower - 2)) {
            lower -= 2;
        } else {
            break;
        }
    }
    let width = last + 1 - lower;
    if !(3..=34).contains(&width) {
        return None;
    }
    Some(lower.saturating_sub(2)..zone_width)
}

/// Stacks `pieces` (rows of images, top first) into one bitmap `width` wide.
pub fn compose(pieces: &[(&Bitmap, Range<usize>)], width: usize, height: usize, scale: f64) -> Option<Bitmap> {
    if width == 0 || height == 0 {
        return None;
    }
    let mut out = vec![0u8; width * height * 4];
    let mut top = 0;
    for (image, rows) in pieces {
        let image_width = image.width as usize;
        if rows.end > image.height as usize || top + rows.len() > height {
            continue;
        }
        let copied = width.min(image_width) * 4;
        for row in rows.clone() {
            let source = row * image_width * 4;
            let target = top * width * 4;
            out[target..target + copied].copy_from_slice(&image.rgba[source..source + copied]);
            top += 1;
        }
    }
    Bitmap::new(width as u32, height as u32, scale, out)
}
