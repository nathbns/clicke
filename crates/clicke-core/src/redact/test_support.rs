//! Text documents with known geometry for tests (Swift `SyntheticText`): every character is
//! `character_width` wide.

use std::sync::Mutex;

use crate::cancel::Cancel;
use crate::text::recognition::{RecognitionError, TextRecognizer};
use crate::text::{RecognizedText, Rect, TextDocument, TextLine, TextRecognitionOptions, TextWord};

pub(crate) struct LineSpec<'a> {
    pub x: f64,
    pub y: f64,
    pub character_width: f64,
    pub height: f64,
    pub alternatives: &'a [&'a str],
    pub word_boxes: bool,
}

impl Default for LineSpec<'_> {
    fn default() -> Self { LineSpec { x: 10.0, y: 0.0, character_width: 10.0, height: 20.0, alternatives: &[], word_boxes: true } }
}

/// A line of `text` at `spec`, with a box per whitespace-separated word.
pub(crate) fn line_with(text: &str, spec: LineSpec<'_>) -> TextLine {
    let characters: Vec<char> = text.chars().collect();
    let mut words = Vec::new();
    if spec.word_boxes {
        let mut offset = 0;
        while offset < characters.len() {
            let Some(start) = (offset..characters.len()).find(|&i| !characters[i].is_whitespace()) else { break };
            let end = (start..characters.len()).find(|&i| characters[i].is_whitespace()).unwrap_or(characters.len());
            words.push(TextWord {
                string: characters[start..end].iter().collect(),
                rect: Rect::new(spec.x + start as f64 * spec.character_width, spec.y, (end - start) as f64 * spec.character_width, spec.height),
            });
            offset = end;
        }
    }
    TextLine {
        candidates: std::iter::once(text)
            .chain(spec.alternatives.iter().copied())
            .map(|s| RecognizedText { string: s.to_owned(), confidence: 1.0 })
            .collect(),
        rect: Rect::new(spec.x, spec.y, characters.len() as f64 * spec.character_width, spec.height),
        words,
    }
}

/// A line at (10, `y`), characters 10 px wide, 20 px tall.
pub(crate) fn line(text: &str, y: f64) -> TextLine { line_with(text, LineSpec { y, ..LineSpec::default() }) }

/// Lines 30 px apart, from y = 20, in an image 2,000 px wide.
pub(crate) fn document(lines: &[&str]) -> TextDocument {
    TextDocument {
        image_size: (2000.0, lines.len() as f64 * 30.0 + 40.0),
        lines: lines.iter().enumerate().map(|(index, text)| line(text, 20.0 + index as f64 * 30.0)).collect(),
    }
}

/// The rect of characters `offsets` of a line made by `line` with default metrics.
pub(crate) fn rect_of(offsets: std::ops::Range<usize>, line_y: f64) -> Rect { rect_at(offsets, line_y, 10.0) }

pub(crate) fn rect_at(offsets: std::ops::Range<usize>, line_y: f64, x: f64) -> Rect {
    Rect::new(x + offsets.start as f64 * 10.0, line_y, offsets.len() as f64 * 10.0, 20.0)
}

/// CGRect's `contains(_:)` for a rectangle.
pub(crate) fn contains(outer: &Rect, inner: &Rect) -> bool {
    inner.min_x() >= outer.min_x() && inner.max_x() <= outer.max_x() && inner.min_y() >= outer.min_y() && inner.max_y() <= outer.max_y()
}

/// A recognizer returning fixed lines for the whole image, recording how it was asked to read.
pub(crate) struct FakeRecognizer {
    pub(crate) size: (f64, f64),
    pub(crate) lines: Vec<TextLine>,
    pub(crate) calls: Mutex<Vec<(Rect, TextRecognitionOptions)>>,
}

impl FakeRecognizer {
    pub(crate) fn new(size: (f64, f64), lines: Vec<TextLine>) -> FakeRecognizer { FakeRecognizer { size, lines, calls: Mutex::new(Vec::new()) } }
}

impl TextRecognizer for FakeRecognizer {
    fn size(&self) -> (f64, f64) { self.size }

    fn recognize(&self, area: Rect, options: &TextRecognitionOptions, _: &Cancel) -> Result<Vec<TextLine>, RecognitionError> {
        self.calls.lock().unwrap().push((area, options.clone()));
        Ok(self.lines.iter().filter(|l| area.intersects(&l.rect)).cloned().collect())
    }

    fn text_rectangles(&self, _: &Cancel) -> Result<Vec<Rect>, RecognitionError> { Ok(Vec::new()) }
}
