//! Text recognition as the text tools use it:
//! - one pass over the whole image (fast, and no line read twice), then overlapping tiles only
//!   when the text turns out too small for one pass;
//! - areas where Vision wasn't sure, or where its text detector sees text that wasn't read, are
//!   read again on their own.
//!
//! Measured on an M4 Pro: a full Retina screen (3024 × 1964 px) takes 0.9 s in one pass and 4.3 s
//! with tiles; one pass still read every line of 11 pt text on a 5K screen. Depending on the
//! composition of the whole image, Vision sometimes merges two tightly spaced lines into one box
//! and reads nonsense (with a low confidence), or skips a line: reading that area alone fixes it.
//! The text-rectangle detector that finds those areas takes 2–25 ms.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{RecognitionTiling, Rect, TextDocument, TextLayout, TextLine, TextRecognitionOptions};
use crate::cancel::{Cancel, Cancelled};

/// What one area read: its lines, or why it couldn't be read.
type AreaResult = Result<Vec<TextLine>, RecognitionError>;

/// Why recognition stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecognitionError {
    Cancelled,
    /// A description that never contains recognized text.
    Failed(String),
}

impl From<Cancelled> for RecognitionError {
    fn from(_: Cancelled) -> Self { RecognitionError::Cancelled }
}

impl std::fmt::Display for RecognitionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RecognitionError::Cancelled => f.write_str("cancelled"),
            RecognitionError::Failed(reason) => write!(f, "text recognition failed: {reason}"),
        }
    }
}

impl std::error::Error for RecognitionError {}

/// Reads the text of one image: Vision in the app, fakes in tests.
pub trait TextRecognizer: Sync {
    /// Pixels (width, height).
    fn size(&self) -> (f64, f64);

    /// The lines of `area` (pixels of the image), read as an image of its own with `options`
    /// (tiles when it's large and `options.tiles_large_images`), in pixels of the whole image,
    /// deduplicated and in reading order.
    fn recognize(&self, area: Rect, options: &TextRecognitionOptions, cancel: &Cancel) -> Result<Vec<TextLine>, RecognitionError>;

    /// Boxes where Vision's text detector sees text (pixels of the whole image).
    fn text_rectangles(&self, cancel: &Cancel) -> Result<Vec<Rect>, RecognitionError>;
}

/// The text tools' recognition (see the module docs).
pub struct ToolTextRecognition;

impl ToolTextRecognition {
    /// Lines under this confidence are read again (Vision's accurate level reports 1, 0.5 or 0.3).
    pub const UNCERTAIN_CONFIDENCE: f32 = 0.75;
    /// At most this many areas are read again (icons can look like text).
    pub const MAXIMUM_REREADS: usize = 12;
    /// Rereads run at once.
    const PARALLEL_REREADS: usize = 2;

    pub fn recognize(recognizer: &dyn TextRecognizer, options: &TextRecognitionOptions, cancel: &Cancel) -> Result<TextDocument, RecognitionError> {
        let size = recognizer.size();
        let whole = Rect::new(0.0, 0.0, size.0, size.1);
        let one_pass = TextRecognitionOptions { tiles_large_images: false, ..options.clone() };
        let mut lines = recognizer.recognize(whole, &one_pass, cancel)?;
        if options.tiles_large_images && RecognitionTiling::needs_tiles(&lines, size) {
            cancel.check()?;
            lines = recognizer.recognize(whole, options, cancel)?;
        }
        cancel.check()?;
        let detected = recognizer.text_rectangles(cancel).unwrap_or_default();
        cancel.check()?;
        let document = TextDocument { image_size: size, lines };
        let areas = Self::areas_to_reread(&document, &detected);
        Self::rereading(&areas, document, recognizer, &one_pass, cancel)
    }

    /// Whether a large image's text is tiny (or wasn't found at all).
    pub fn needs_tiles(document: &TextDocument) -> bool { RecognitionTiling::needs_tiles(&document.lines, document.image_size) }

    fn confidence(line: &TextLine) -> f32 { line.confidence().unwrap_or(1.0) }

    /// Boxes of uncertain lines, and detected text no confident line covers, merged where they
    /// overlap (a merged box and the two lines it hides become one area).
    pub fn areas_to_reread(document: &TextDocument, detected: &[Rect]) -> Vec<Rect> {
        let confident: Vec<&TextLine> = document.lines.iter().filter(|l| Self::confidence(l) >= Self::UNCERTAIN_CONFIDENCE).collect();
        let mut areas: Vec<Rect> = document.lines.iter().filter(|l| Self::confidence(l) < Self::UNCERTAIN_CONFIDENCE).map(|l| l.rect).collect();
        for rect in detected.iter().filter(|r| r.width() > 0.0 && r.height() > 0.0) {
            let covered: f64 = confident.iter().filter_map(|l| l.rect.intersection(rect)).map(|i| i.area()).sum();
            if covered < 0.6 * rect.area() {
                areas.push(*rect);
            }
        }
        areas.sort_by(|a, b| a.min_y().total_cmp(&b.min_y()));
        let mut merged: Vec<Rect> = Vec::new();
        for area in areas {
            match merged.iter_mut().find(|m| m.intersects(&area)) {
                Some(m) => *m = m.union(&area),
                None => merged.push(area),
            }
        }
        merged.truncate(Self::MAXIMUM_REREADS);
        merged
    }

    fn rereading(areas: &[Rect], document: TextDocument, recognizer: &dyn TextRecognizer, options: &TextRecognitionOptions, cancel: &Cancel) -> Result<TextDocument, RecognitionError> {
        if areas.is_empty() {
            return Ok(document);
        }
        let size = document.image_size;
        let bounds = Rect::new(0.0, 0.0, size.0, size.1);
        let rereads = Self::reread_all(areas, bounds, recognizer, options, cancel)?;
        let mut lines = document.lines;
        for (area, found) in rereads {
            let zone = area.inset(-4.0, -4.0);
            let inside = |l: &TextLine| zone.contains_point(l.rect.mid_x(), l.rect.mid_y());
            let replaced: Vec<&TextLine> = lines.iter().filter(|l| inside(l)).collect();
            if !Self::improves(&replaced, &found) {
                continue;
            }
            lines.retain(|l| !inside(l));
            lines.extend(found);
        }
        Ok(TextDocument { image_size: size, lines: TextLayout::reading_order(TextLayout::deduplicated(lines)) })
    }

    /// Keep the first reading unless the new one is at least as confident and covers as much.
    pub fn improves(replaced: &[&TextLine], found: &[TextLine]) -> bool {
        fn average(values: impl Iterator<Item = f32>, n: usize) -> f32 { if n == 0 { 0.0 } else { values.sum::<f32>() / n as f32 } }
        let old_confidence = average(replaced.iter().map(|l| l.confidence().unwrap_or(0.0)), replaced.len());
        let new_confidence = average(found.iter().map(|l| l.confidence().unwrap_or(0.0)), found.len());
        let old_length: usize = replaced.iter().map(|l| l.text().chars().count()).sum();
        let new_length: usize = found.iter().map(|l| l.text().chars().count()).sum();
        new_confidence >= old_confidence && (new_confidence > old_confidence || new_length > old_length)
    }

    /// The areas read again, a couple at a time; areas that found nothing are left out.
    fn reread_all(areas: &[Rect], bounds: Rect, recognizer: &dyn TextRecognizer, options: &TextRecognitionOptions, cancel: &Cancel) -> Result<Vec<(Rect, Vec<TextLine>)>, RecognitionError> {
        let next = AtomicUsize::new(0);
        let results: Mutex<Vec<Option<AreaResult>>> = Mutex::new(areas.iter().map(|_| None).collect());
        std::thread::scope(|scope| {
            for _ in 0..Self::PARALLEL_REREADS.min(areas.len()) {
                scope.spawn(|| {
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(area) = areas.get(index) else { break };
                        let result = Self::reread(*area, bounds, recognizer, options, cancel);
                        results.lock().unwrap_or_else(|e| e.into_inner())[index] = Some(result);
                    }
                });
            }
        });
        let results = results.into_inner().unwrap_or_else(|e| e.into_inner());
        let mut rereads = Vec::new();
        for (area, result) in areas.iter().zip(results) {
            match result {
                Some(Ok(lines)) if !lines.is_empty() => rereads.push((*area, lines)),
                Some(Err(error)) => return Err(error),
                _ => {}
            }
        }
        Ok(rereads)
    }

    /// The lines read in a crop around `area` whose centers fall inside it.
    fn reread(area: Rect, bounds: Rect, recognizer: &dyn TextRecognizer, options: &TextRecognitionOptions, cancel: &Cancel) -> Result<Vec<TextLine>, RecognitionError> {
        let Some(crop) = Self::reread_crop(area, bounds) else { return Ok(Vec::new()) };
        let zone = area.inset(-4.0, -4.0);
        Ok(recognizer.recognize(crop, options, cancel)?.into_iter().filter(|l| zone.contains_point(l.rect.mid_x(), l.rect.mid_y())).collect())
    }

    /// The crop read again around `area`, `None` when it would be (almost) the whole image, which
    /// would give the same result.
    pub fn reread_crop(area: Rect, bounds: Rect) -> Option<Rect> {
        let margin = (area.height().min(60.0) * 0.5).max(8.0);
        let crop = area.inset(-2.0 * margin, -margin).integral().intersection(&bounds)?;
        (crop.area() < 0.8 * bounds.area()).then_some(crop)
    }
}

#[cfg(test)]
#[path = "recognition_tests.rs"]
mod tests;
