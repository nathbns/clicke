//! Recognized text: the model every text feature shares (Capture Text, redaction, the privacy
//! check, the history's search), and the pure logic around it: reading order, paragraphs,
//! tiling and the rereads of the text tools. Recognition itself is in `clicke_mac::vision`.
//!
//! Coordinates are image pixels with a top-left origin, as `f64`. Recognized text is never logged.

pub mod layout;
pub mod live_text;
pub mod paragraphs;
pub mod reading_order;
pub mod recognition;

pub use layout::{RecognitionTiling, TextLayout};

/// A rectangle in image pixels, top-left origin (y grows downwards).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Rect { Rect { x, y, w, h } }

    pub fn min_x(&self) -> f64 { self.x.min(self.x + self.w) }
    pub fn min_y(&self) -> f64 { self.y.min(self.y + self.h) }
    pub fn max_x(&self) -> f64 { self.x.max(self.x + self.w) }
    pub fn max_y(&self) -> f64 { self.y.max(self.y + self.h) }
    pub fn mid_x(&self) -> f64 { (self.min_x() + self.max_x()) / 2.0 }
    pub fn mid_y(&self) -> f64 { (self.min_y() + self.max_y()) / 2.0 }
    pub fn width(&self) -> f64 { self.w.abs() }
    pub fn height(&self) -> f64 { self.h.abs() }
    pub fn area(&self) -> f64 { self.width() * self.height() }

    /// The same rectangle with a positive width and height (CGRect's `standardized`).
    pub fn standardized(&self) -> Rect { Rect::new(self.min_x(), self.min_y(), self.width(), self.height()) }

    /// No area (CGRect's `isEmpty`).
    pub fn is_empty(&self) -> bool { self.w == 0.0 || self.h == 0.0 }

    /// Whether the rectangles share some area (touching edges don't count, as `CGRect.intersects`).
    pub fn intersects(&self, other: &Rect) -> bool { self.intersection(other).is_some() }

    /// The shared part, `None` when they don't overlap (CGRect's `isNull` result). Rectangles that
    /// only touch give `None`, like `CGRect.intersection` gives a null rect for them.
    pub fn intersection(&self, other: &Rect) -> Option<Rect> {
        let x0 = self.min_x().max(other.min_x());
        let y0 = self.min_y().max(other.min_y());
        let x1 = self.max_x().min(other.max_x());
        let y1 = self.max_y().min(other.max_y());
        (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
    }

    /// The smallest rectangle containing both.
    pub fn union(&self, other: &Rect) -> Rect {
        let x0 = self.min_x().min(other.min_x());
        let y0 = self.min_y().min(other.min_y());
        let x1 = self.max_x().max(other.max_x());
        let y1 = self.max_y().max(other.max_y());
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    /// Grown by `-dx`/`-dy` on each side (CGRect's `insetBy`; negative values grow it).
    pub fn inset(&self, dx: f64, dy: f64) -> Rect {
        let r = self.standardized();
        Rect::new(r.x + dx, r.y + dy, r.w - 2.0 * dx, r.h - 2.0 * dy)
    }

    pub fn offset(&self, dx: f64, dy: f64) -> Rect { Rect::new(self.x + dx, self.y + dy, self.w, self.h) }

    /// Each value scaled (CGAffineTransform(scaleX: s, y: s)).
    pub fn scaled(&self, s: f64) -> Rect { Rect::new(self.x * s, self.y * s, self.w * s, self.h * s) }

    /// The smallest whole-pixel rectangle containing this one (CGRect's `integral`).
    pub fn integral(&self) -> Rect {
        let x0 = self.min_x().floor();
        let y0 = self.min_y().floor();
        let x1 = self.max_x().ceil();
        let y1 = self.max_y().ceil();
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    pub fn contains_point(&self, x: f64, y: f64) -> bool {
        x >= self.min_x() && x < self.max_x() && y >= self.min_y() && y < self.max_y()
    }
}

/// One reading of a line of text.
#[derive(Clone, Debug, PartialEq)]
pub struct RecognizedText {
    pub string: String,
    /// 0…1, as reported by Vision.
    pub confidence: f32,
}

/// A word of the most likely reading, with its box.
#[derive(Clone, Debug, PartialEq)]
pub struct TextWord {
    pub string: String,
    /// Pixels of the whole image, top-left origin.
    pub rect: Rect,
}

/// A line of recognized text.
#[derive(Clone, Debug, PartialEq)]
pub struct TextLine {
    /// Readings, most likely first (at least one).
    pub candidates: Vec<RecognizedText>,
    /// Pixels of the whole image, top-left origin.
    pub rect: Rect,
    /// Words of the first candidate, when `TextRecognitionOptions::includes_word_boxes` is set.
    pub words: Vec<TextWord>,
}

impl TextLine {
    /// A line with one reading and no word boxes (tests, demos).
    pub fn new(text: impl Into<String>, confidence: f32, rect: Rect) -> TextLine {
        TextLine { candidates: vec![RecognizedText { string: text.into(), confidence }], rect, words: Vec::new() }
    }

    /// The most likely reading ("" without any).
    pub fn text(&self) -> &str { self.candidates.first().map_or("", |c| c.string.as_str()) }

    /// The confidence of the most likely reading, `None` without any.
    pub fn confidence(&self) -> Option<f32> { self.candidates.first().map(|c| c.confidence) }

    /// The same line in the coordinates of the image a crop at (`dx`, `dy`) was taken from.
    pub fn offset(&self, dx: f64, dy: f64) -> TextLine {
        TextLine {
            candidates: self.candidates.clone(),
            rect: self.rect.offset(dx, dy),
            words: self.words.iter().map(|w| TextWord { string: w.string.clone(), rect: w.rect.offset(dx, dy) }).collect(),
        }
    }
}

/// The text of an image, lines in reading order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextDocument {
    /// Pixels (width, height).
    pub image_size: (f64, f64),
    pub lines: Vec<TextLine>,
}

impl TextDocument {
    /// No line has visible text.
    pub fn is_empty(&self) -> bool { self.lines.iter().all(|l| l.text().trim().is_empty()) }

    /// Lines joined in reading order; lines on the same row are separated by a tab.
    pub fn plain_text(&self) -> String {
        TextLayout::rows(&self.lines)
            .iter()
            .map(|row| row.iter().map(|l| l.text()).collect::<Vec<_>>().join("\t"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// How an image is read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RecognitionProfile {
    /// Natural language: language correction on.
    #[default]
    Prose,
    /// Source code, logs, identifiers: no language correction (it "fixes" identifiers).
    Code,
    /// Finding sensitive data: no correction, several candidates per line.
    Detection,
}

/// How to read an image.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TextRecognitionOptions {
    pub profile: RecognitionProfile,
    /// BCP 47 codes, most likely first. Empty = detect automatically.
    pub languages: Vec<String>,
    /// Readings kept per line (1…3).
    pub candidates_per_line: usize,
    /// Reads large images (≥ 2,000 px) in overlapping tiles as well, since Vision misses small
    /// text on full Retina captures.
    pub tiles_large_images: bool,
    pub includes_word_boxes: bool,
}

impl Default for TextRecognitionOptions {
    fn default() -> Self { TextRecognitionOptions::prose() }
}

impl TextRecognitionOptions {
    pub fn prose() -> TextRecognitionOptions {
        TextRecognitionOptions { profile: RecognitionProfile::Prose, languages: Vec::new(), candidates_per_line: 1, tiles_large_images: true, includes_word_boxes: false }
    }

    pub fn code() -> TextRecognitionOptions {
        TextRecognitionOptions { profile: RecognitionProfile::Code, includes_word_boxes: true, ..TextRecognitionOptions::prose() }
    }

    pub fn detection() -> TextRecognitionOptions {
        TextRecognitionOptions { profile: RecognitionProfile::Detection, candidates_per_line: 3, includes_word_boxes: true, ..TextRecognitionOptions::prose() }
    }

    /// Language correction is on for prose only.
    pub fn uses_language_correction(&self) -> bool { self.profile == RecognitionProfile::Prose }
}
