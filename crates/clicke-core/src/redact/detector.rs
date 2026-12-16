//! Finds sensitive text (emails, phone numbers, keys…) in recognized text, as "Find Sensitive
//! Text" does (`SensitiveTextDetector.swift`): every reading of every line through the patterns,
//! private key blocks over several lines, merging and padding. Recognized text is never logged.
//!
//! Clické 2.0 located a match in a line with Vision's own per-range boxes; here every match is
//! located with [`RecognizedTextGeometry`] (word boxes), as Swift's `matches(in:)` already did.

use std::sync::Mutex;

use crate::cancel::Cancel;
use crate::text::recognition::{RecognitionError, TextRecognizer};
use crate::text::{RecognitionTiling, Rect, TextDocument, TextLayout, TextLine, TextRecognitionOptions};

use super::geometry::RecognizedTextGeometry;
use super::kind::SensitiveTextKind;
use super::patterns::SensitiveTextPatterns;

/// A piece of sensitive text found in an image.
#[derive(Clone, Debug, PartialEq)]
pub struct SensitiveTextMatch {
    pub kind: SensitiveTextKind,
    /// Padded bounding box of the text, image pixels, top-left origin.
    pub rect: Rect,
    /// The matched text, as read by each candidate (and pass) that matched it. Memory only.
    pub texts: Vec<String>,
}

/// A line of recognized text, for private key blocks (Swift `SensitiveTextDetector.Line`).
#[derive(Clone, Debug, PartialEq)]
pub struct KeyLine {
    /// The recognition candidates, most likely first.
    pub candidates: Vec<String>,
    /// Unpadded bounding box, image pixels, top-left origin.
    pub rect: Rect,
}

impl From<&TextLine> for KeyLine {
    fn from(line: &TextLine) -> Self { KeyLine { candidates: line.candidates.iter().map(|c| c.string.clone()).collect(), rect: line.rect } }
}

/// How large images are read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tiling {
    /// The whole image and overlapping tiles at once, as Clické 2.0 does: text recognition
    /// misses or misreads small text when it processes a full Retina capture at once.
    Always,
    /// The whole image, then tiles only if its text is small: quicker.
    WhenTextIsSmall,
}

/// What one recognition of an image found.
#[derive(Clone, Debug, PartialEq)]
pub struct Recognition {
    pub matches: Vec<SensitiveTextMatch>,
    /// The text read, when it was asked for: three candidates per line, word boxes, reading order.
    pub document: Option<TextDocument>,
}

/// Finds sensitive text.
pub struct SensitiveTextDetector;

impl SensitiveTextDetector {
    /// Recognition candidates checked per line, so a misread top candidate doesn't hide a match.
    pub const CANDIDATES_PER_LINE: usize = 3;
    /// Recognition passes run at the same time.
    pub const MAXIMUM_CONCURRENT_PASSES: usize = 3;

    /// How Clické 2.0 reads an area: accurate, no language correction, three candidates, Vision's
    /// default language (English), one area at a time.
    pub fn pass_options() -> TextRecognitionOptions {
        TextRecognitionOptions {
            languages: vec!["en-US".to_owned()],
            candidates_per_line: SensitiveTextDetector::CANDIDATES_PER_LINE,
            tiles_large_images: false,
            includes_word_boxes: true,
            ..TextRecognitionOptions::detection()
        }
    }

    /// Recognizes the text of `recognizer`'s image and returns the areas that look sensitive.
    pub fn detect(recognizer: &dyn TextRecognizer, cancel: &Cancel) -> Result<Vec<SensitiveTextMatch>, RecognitionError> {
        Ok(SensitiveTextDetector::recognize(recognizer, Tiling::Always, false, cancel)?.matches)
    }

    /// Recognizes the text once (with `Always`, the areas `detect` finds), and also returns that
    /// text when `includes_text`, so other detectors don't read the image again.
    pub fn recognize(recognizer: &dyn TextRecognizer, tiling: Tiling, includes_text: bool, cancel: &Cancel) -> Result<Recognition, RecognitionError> {
        let image_size = recognizer.size();
        let areas = RecognitionTiling::areas(image_size);
        let options = SensitiveTextDetector::pass_options();
        let mut passes = match tiling {
            Tiling::Always => scan(recognizer, &areas, &options, cancel)?,
            Tiling::WhenTextIsSmall => {
                let mut passes = scan(recognizer, &areas[..areas.len().min(1)], &options, cancel)?;
                let lines: Vec<TextLine> = passes.iter().flatten().cloned().collect();
                if areas.len() > 1 && RecognitionTiling::needs_tiles(&lines, image_size) {
                    passes.extend(scan(recognizer, &areas[1..], &options, cancel)?);
                }
                passes
            }
        };
        let mut found = Vec::new();
        for lines in &passes {
            found.extend(raw_matches(lines, image_size));
        }
        let matches = SensitiveTextDetector::merged(found);
        let document = includes_text.then(|| TextDocument {
            image_size,
            lines: TextLayout::reading_order(TextLayout::deduplicated(passes.drain(..).flatten().collect())),
        });
        Ok(Recognition { matches, document })
    }

    /// The sensitive areas of text already recognized (ideally with the detection options:
    /// several candidates per line and word boxes). A value inside a longer word ("KEY=sk-…")
    /// gets its part of the word, widened by a character.
    pub fn matches(document: &TextDocument) -> Vec<SensitiveTextMatch> {
        SensitiveTextDetector::merged(raw_matches(&document.lines, document.image_size))
    }

    /// Areas covering whole private key blocks, from the `BEGIN` line to the `END` line, with
    /// the height of the line that opened (or closed) each. When one end isn't visible (cut off
    /// by the image), the block extends over the adjacent lines that look like key data.
    pub fn private_key_blocks(lines: &[KeyLine]) -> Vec<(Rect, f64)> {
        let mut sorted: Vec<&KeyLine> = lines.iter().collect();
        sorted.sort_by(|a, b| a.rect.min_y().total_cmp(&b.rect.min_y()));
        let mut blocks: Vec<(Rect, f64)> = Vec::new();

        for (index, line) in sorted.iter().enumerate() {
            let is_header = line.candidates.iter().any(|c| SensitiveTextPatterns::is_private_key_header(c));
            let is_footer = !is_header && line.candidates.iter().any(|c| SensitiveTextPatterns::is_private_key_footer(c));
            if !is_header && !is_footer {
                continue;
            }
            // Lines below a header, or above a footer, in reading order.
            let following: Vec<&KeyLine> = if is_header { sorted[index + 1..].to_vec() } else { sorted[..index].iter().rev().copied().collect() };
            let mut block = line.rect;
            for next in following {
                let gap = if is_header { next.rect.min_y() - block.max_y() } else { block.min_y() - next.rect.max_y() };
                // Skip lines beside the block (other columns, same row).
                if gap <= -line.rect.height() / 2.0 || !is_in_same_column(&next.rect, &line.rect) {
                    continue;
                }
                if gap > line.rect.height() * 2.5 {
                    break;
                }
                let closes = next.candidates.iter().any(|c| {
                    if is_header { SensitiveTextPatterns::is_private_key_footer(c) } else { SensitiveTextPatterns::is_private_key_header(c) }
                });
                if !closes && !next.candidates.iter().any(|c| SensitiveTextPatterns::is_private_key_body(c)) {
                    break;
                }
                block = block.union(&next.rect);
                if closes {
                    break;
                }
            }
            // A header and its footer both produce the same block; keep one.
            if !blocks.iter().any(|(rect, _)| contains(rect, &block) || contains(&block, rect)) {
                blocks.push((block, line.rect.height()));
            }
        }
        blocks
    }

    /// Merges matches found more than once (by overlapping tiles, or by several candidates of a
    /// line), keeping the union of their areas. Secret kinds win, so they get a solid fill.
    pub fn merged(matches: Vec<SensitiveTextMatch>) -> Vec<SensitiveTextMatch> {
        let mut pending = matches;
        pending.sort_by(|a, b| b.rect.area().total_cmp(&a.rect.area()));
        let mut pending = std::collections::VecDeque::from(pending);
        let mut result = Vec::new();
        while let Some(mut current) = pending.pop_front() {
            let mut absorbed = true;
            // A union can reach more matches, so repeat until nothing overlaps.
            while absorbed {
                absorbed = false;
                pending.retain(|other| {
                    if TextLayout::overlap_ratio(&current.rect, &other.rect) < 0.5 {
                        return true;
                    }
                    let kind = if current.kind.needs_solid_fill() || !other.kind.needs_solid_fill() { current.kind } else { other.kind };
                    let mut texts = current.texts.clone();
                    texts.extend(other.texts.iter().filter(|t| !current.texts.contains(t)).cloned());
                    current = SensitiveTextMatch { kind, rect: current.rect.union(&other.rect), texts };
                    absorbed = true;
                    false
                });
            }
            result.push(current);
        }
        result.sort_by(|a, b| (a.rect.min_y(), a.rect.min_x()).partial_cmp(&(b.rect.min_y(), b.rect.min_x())).unwrap_or(std::cmp::Ordering::Equal));
        result
    }

    /// `rect` with a margin around text of `line_height`, made integral and clamped to the image.
    pub fn padded(rect: Rect, line_height: f64, image_size: (f64, f64)) -> Option<Rect> {
        let padding = (line_height * 0.2).max(3.0);
        let padded = rect.inset(-padding, -padding).integral().intersection(&Rect::new(0.0, 0.0, image_size.0, image_size.1))?;
        (padded.width() >= 1.0 && padded.height() >= 1.0).then_some(padded)
    }
}

/// Every candidate of every line through the patterns, and the private key blocks, unmerged.
fn raw_matches(lines: &[TextLine], image_size: (f64, f64)) -> Vec<SensitiveTextMatch> {
    let mut matches = Vec::new();
    for line in lines {
        for (index, candidate) in line.candidates.iter().enumerate() {
            for found in SensitiveTextPatterns::matches(&candidate.string) {
                let bounds = RecognizedTextGeometry::rect(&found.range, index, line);
                if let Some(rect) = SensitiveTextDetector::padded(bounds, bounds.height(), image_size) {
                    matches.push(SensitiveTextMatch { kind: found.kind, rect, texts: vec![candidate.string[found.range].to_owned()] });
                }
            }
        }
    }
    let key_lines: Vec<KeyLine> = lines.iter().map(KeyLine::from).collect();
    for (block, line_height) in SensitiveTextDetector::private_key_blocks(&key_lines) {
        if let Some(rect) = SensitiveTextDetector::padded(block, line_height, image_size) {
            matches.push(SensitiveTextMatch { kind: SensitiveTextKind::AccessToken, rect, texts: Vec::new() });
        }
    }
    matches
}

/// Reads `areas`, a few at a time; the lines of each area, in the areas' order.
fn scan(recognizer: &dyn TextRecognizer, areas: &[Rect], options: &TextRecognitionOptions, cancel: &Cancel) -> Result<Vec<Vec<TextLine>>, RecognitionError> {
    parallel_map(areas, SensitiveTextDetector::MAXIMUM_CONCURRENT_PASSES, |area| {
        cancel.check()?;
        recognizer.recognize(*area, options, cancel)
    })
}

/// Runs `work` on each item with up to `width` threads; results in the items' order. The first
/// error (in the items' order) is returned once every started item has finished.
pub(crate) fn parallel_map<T: Sync, R: Send, E: Send>(items: &[T], width: usize, work: impl Fn(&T) -> Result<R, E> + Sync) -> Result<Vec<R>, E> {
    if items.len() <= 1 || width <= 1 {
        return items.iter().map(&work).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failed = std::sync::atomic::AtomicBool::new(false);
    let results: Mutex<Vec<Option<Result<R, E>>>> = Mutex::new(items.iter().map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..width.min(items.len()) {
            scope.spawn(|| {
                while !failed.load(std::sync::atomic::Ordering::Relaxed) {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(item) = items.get(index) else { break };
                    let result = work(item);
                    if result.is_err() {
                        failed.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    results.lock().unwrap_or_else(|e| e.into_inner())[index] = Some(result);
                }
            });
        }
    });
    let mut values = Vec::with_capacity(items.len());
    for result in results.into_inner().unwrap_or_else(|e| e.into_inner()).into_iter().flatten() {
        values.push(result?);
    }
    Ok(values)
}

/// Whether `rect` is left-aligned with `reference`, like the lines of a block of text.
fn is_in_same_column(rect: &Rect, reference: &Rect) -> bool { (rect.min_x() - reference.min_x()).abs() <= reference.height() * 3.0 }

/// CGRect's `contains(_:)` for a rectangle.
fn contains(outer: &Rect, inner: &Rect) -> bool {
    inner.min_x() >= outer.min_x() && inner.max_x() <= outer.max_x() && inner.min_y() >= outer.min_y() && inner.max_y() <= outer.max_y()
}

#[cfg(test)]
#[path = "detector_tests.rs"]
mod tests;
