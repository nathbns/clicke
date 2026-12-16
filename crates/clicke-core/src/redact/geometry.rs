//! Where characters of recognized text sit in the image (`RecognizedTextGeometry.swift`).
//!
//! Text recognition gives the box of each line and of the words of its most likely reading.
//! Other readings have no boxes of their own: their characters are aligned with the most likely
//! reading (they usually differ by a few characters), or placed proportionally along the line.
//! Offsets count `char`s (Swift counted `Character`s).

use std::ops::Range;

use crate::text::{Rect, TextLine};

use super::chars::char_range;

/// A word of the most likely reading, as character offsets into it.
#[derive(Clone, Debug, PartialEq)]
pub struct WordSpan {
    pub offsets: Range<usize>,
    pub rect: Rect,
}

/// How the characters of one reading correspond to another: a common prefix and suffix, and a
/// proportional middle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alignment {
    pub source_length: usize,
    pub target_length: usize,
    pub prefix: usize,
    pub suffix: usize,
}

impl Alignment {
    pub fn map_range(&self, offsets: &Range<usize>) -> Range<usize> {
        let lower = self.map(offsets.start);
        let upper = self.map(offsets.end).max(lower);
        lower..upper
    }

    pub fn map(&self, offset: usize) -> usize {
        let (offset, source, target, prefix, suffix) =
            (offset as i64, self.source_length as i64, self.target_length as i64, self.prefix as i64, self.suffix as i64);
        let mapped = if offset <= prefix {
            offset
        } else if offset >= source - suffix {
            target - (source - offset)
        } else {
            let source_middle = (source - prefix - suffix).max(1);
            let target_middle = (target - prefix - suffix).max(0);
            prefix + ((offset - prefix) as f64 * target_middle as f64 / source_middle as f64).round() as i64
        };
        mapped.max(0) as usize
    }

    /// Whether both ends fall in the common prefix or suffix, so they map exactly.
    pub fn is_exact(&self, offsets: &Range<usize>) -> bool {
        [offsets.start, offsets.end].iter().all(|&o| o <= self.prefix || o as i64 >= self.source_length as i64 - self.suffix as i64)
    }
}

/// Where characters of recognized text sit.
pub struct RecognizedTextGeometry;

impl RecognizedTextGeometry {
    /// The box of `range` (bytes) of candidate `candidate_index` of `line` (unpadded, image
    /// pixels, top-left origin). Approximate placements are widened by about one character on
    /// each side, since hiding a little more is safer than missing an edge.
    pub fn rect(range: &Range<usize>, candidate_index: usize, line: &TextLine) -> Rect {
        let candidate = match line.candidates.len() {
            0 => line.text(),
            count => line.candidates[candidate_index.min(count - 1)].string.as_str(),
        };
        let range = range.start.min(candidate.len())..range.end.min(candidate.len());
        RecognizedTextGeometry::rect_for_offsets(&char_range(candidate, &range), candidate, line)
    }

    /// The box of the characters at `offsets` of `candidate`, one of `line`'s readings.
    pub fn rect_for_offsets(offsets: &Range<usize>, candidate: &str, line: &TextLine) -> Rect {
        let top = line.text();
        if top.is_empty() || offsets.is_empty() {
            return line.rect;
        }
        let mut exact = true;
        let mut mapped = offsets.clone();
        if candidate != top {
            let alignment = RecognizedTextGeometry::align(candidate, top);
            mapped = alignment.map_range(offsets);
            exact = alignment.is_exact(offsets);
        }
        let characters: Vec<char> = top.chars().collect();
        let mut lower = mapped.start.min(characters.len());
        let mut upper = mapped.end.max(lower).min(characters.len());
        if lower == upper {
            // The reading has characters the top one doesn't: keep at least one.
            if upper < characters.len() {
                upper += 1;
            } else {
                lower -= 1;
            }
        }

        let spans = RecognizedTextGeometry::word_spans(line);
        let mut bounds: Option<Rect> = None;
        let mut covered_by_words = true;
        let mut offset = lower;
        while offset < upper {
            if let Some(span) = spans.iter().find(|s| s.offsets.contains(&offset)) {
                let start = span.offsets.start.max(lower);
                let end = span.offsets.end.min(upper);
                bounds = Some(union(bounds, slice(span, start, end)));
                offset = end;
            } else {
                if !characters[offset].is_whitespace() {
                    covered_by_words = false;
                }
                offset += 1;
            }
        }
        if !covered_by_words || bounds.is_none() {
            bounds = Some(union(bounds, proportional_slice(line, lower, upper, characters.len())));
        }
        if !exact {
            let character_width = line.rect.width() / characters.len().max(1) as f64;
            bounds = bounds.and_then(|b| b.inset(-character_width, 0.0).intersection(&line.rect.inset(-character_width, 0.0)));
        }
        bounds.unwrap_or(line.rect)
    }

    /// The words of the most likely reading that have a box, as offsets into it.
    pub fn word_spans(line: &TextLine) -> Vec<WordSpan> {
        if line.words.is_empty() {
            return Vec::new();
        }
        let characters: Vec<char> = line.text().chars().collect();
        let mut spans = Vec::new();
        let mut words = line.words.iter().peekable();
        let mut offset = 0;
        while offset < characters.len() && words.peek().is_some() {
            let Some(start) = (offset..characters.len()).find(|&i| !characters[i].is_whitespace()) else { break };
            let end = (start..characters.len()).find(|&i| characters[i].is_whitespace()).unwrap_or(characters.len());
            let token: String = characters[start..end].iter().collect();
            // Words whose box couldn't be computed were skipped: pair by text, in order.
            if let Some(next) = words.peek().filter(|w| w.string == token) {
                spans.push(WordSpan { offsets: start..end, rect: next.rect });
                words.next();
            }
            offset = end;
        }
        spans
    }

    /// Common prefix and suffix of two readings, in characters.
    pub fn align(source: &str, target: &str) -> Alignment {
        let a: Vec<char> = source.chars().collect();
        let b: Vec<char> = target.chars().collect();
        let mut prefix = 0;
        while prefix < a.len() && prefix < b.len() && a[prefix] == b[prefix] {
            prefix += 1;
        }
        let mut suffix = 0;
        while suffix < a.len() - prefix && suffix < b.len() - prefix && a[a.len() - 1 - suffix] == b[b.len() - 1 - suffix] {
            suffix += 1;
        }
        Alignment { source_length: a.len(), target_length: b.len(), prefix, suffix }
    }
}

/// CGRect's union, where `None` is the null rectangle.
fn union(a: Option<Rect>, b: Rect) -> Rect { a.map_or(b, |a| a.union(&b)) }

/// The part of a word's box holding the characters `lower..upper` (offsets into the line),
/// widened by one character at a cut, since glyph widths vary ("KEY=" is wider than "sk-").
fn slice(span: &WordSpan, lower: usize, upper: usize) -> Rect {
    let count = span.offsets.len() as f64;
    if count <= 0.0 || (lower <= span.offsets.start && upper >= span.offsets.end) {
        return span.rect;
    }
    let width = span.rect.width() / count;
    let mut min_x = span.rect.min_x() + (lower - span.offsets.start) as f64 * width;
    let mut max_x = span.rect.min_x() + (upper - span.offsets.start) as f64 * width;
    if lower > span.offsets.start {
        min_x -= width;
    }
    if upper < span.offsets.end {
        max_x += width;
    }
    let left = min_x.max(span.rect.min_x());
    Rect::new(left, span.rect.min_y(), max_x.min(span.rect.max_x()) - left, span.rect.height())
}

fn proportional_slice(line: &TextLine, lower: usize, upper: usize, length: usize) -> Rect {
    let width = line.rect.width() / length.max(1) as f64;
    Rect::new(
        line.rect.min_x() + lower as f64 * width,
        line.rect.min_y(),
        (upper.saturating_sub(lower)).max(1) as f64 * width,
        line.rect.height(),
    )
}

#[cfg(test)]
#[path = "geometry_tests.rs"]
mod tests;
