//! Paragraphs, list items and table rows of recognized text, in reading order (pure,
//! deterministic), and the text's statistics.

use std::sync::LazyLock;

use regex::Regex;

use super::{Rect, TextDocument, TextLine, reading_order};

/// How line breaks of recognized text are kept in plain text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum LineBreakStyle {
    /// Wrapped lines joined into paragraphs, hyphenation undone, lists and short lines kept.
    #[default]
    Smart,
    /// Every recognized line on its own line.
    AsShown,
    /// Everything on one line.
    SingleLine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParagraphKind {
    Paragraph,
    /// Starts with a bullet, a dash, a number or a checkbox.
    ListItem,
    /// Several boxes side by side: table cells, or a label and its value. Cells are joined with
    /// tabs.
    Row,
}

/// A paragraph, list item or table row of recognized text.
#[derive(Clone, Debug, PartialEq)]
pub struct TextParagraph {
    pub kind: ParagraphKind,
    /// Lines top to bottom (cells left to right for a row).
    pub lines: Vec<TextLine>,
    /// Follows a visible gap or starts another column: separated by a blank line in plain text.
    pub starts_block: bool,
}

impl TextParagraph {
    /// Pixels of the image, top-left origin.
    pub fn rect(&self) -> Rect { self.lines.iter().skip(1).fold(self.lines.first().map_or(Rect::default(), |l| l.rect), |r, l| r.union(&l.rect)) }

    /// The text with `style`'s line breaks (rows always join their cells with tabs).
    pub fn text(&self, style: LineBreakStyle) -> String {
        let texts = || self.lines.iter().map(|l| l.text()).collect::<Vec<_>>();
        match (self.kind, style) {
            (ParagraphKind::Row, LineBreakStyle::SingleLine) => texts().join(" "),
            (ParagraphKind::Row, _) => texts().join("\t"),
            (_, LineBreakStyle::AsShown) => texts().join("\n"),
            (_, LineBreakStyle::Smart) => TextParagraphAssembler::joined(&self.lines, false),
            (_, LineBreakStyle::SingleLine) => TextParagraphAssembler::joined(&self.lines, true),
        }
    }
}

/// The paragraphs of an image's text, in reading order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextParagraphs {
    pub paragraphs: Vec<TextParagraph>,
}

impl TextParagraphs {
    pub fn new(paragraphs: Vec<TextParagraph>) -> TextParagraphs { TextParagraphs { paragraphs } }

    /// Recognizes paragraphs, lists and rows in `document`.
    pub fn of(document: &TextDocument) -> TextParagraphs { TextParagraphs { paragraphs: TextParagraphAssembler::paragraphs(&document.lines) } }

    pub fn is_empty(&self) -> bool { self.paragraphs.is_empty() }

    /// Plain text: blocks separated by a blank line, list items and rows by a line break.
    pub fn text(&self, style: LineBreakStyle) -> String {
        if style == LineBreakStyle::SingleLine {
            return self.paragraphs.iter().map(|p| p.text(style)).collect::<Vec<_>>().join(" ");
        }
        let mut result = String::new();
        for (index, paragraph) in self.paragraphs.iter().enumerate() {
            if index > 0 {
                result.push_str(if paragraph.starts_block { "\n\n" } else { "\n" });
            }
            result.push_str(&paragraph.text(style));
        }
        result
    }

    /// Words of the text (characters for Chinese, Japanese and Korean, which don't use spaces).
    pub fn word_count(&self) -> (usize, bool) { TextStatistics::word_count(&self.text(LineBreakStyle::SingleLine)) }
}

/// Builds paragraphs from recognized lines.
pub struct TextParagraphAssembler;

static LIST_MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?:[•◦▪▫‣⁃●○■□►▸–—*·-]|\d{1,3}[.)]|[a-z]\)|\(\d{1,3}\)|[☐☑☒✓✔✗])\s+").expect("list marker pattern"));

impl TextParagraphAssembler {
    /// Lines under this confidence are dropped, unless that leaves nothing.
    pub const MINIMUM_CONFIDENCE: f32 = 0.3;

    pub fn paragraphs(lines: &[TextLine]) -> Vec<TextParagraph> {
        let readable: Vec<TextLine> = lines.iter().filter(|l| !l.text().trim().is_empty()).cloned().collect();
        let confident: Vec<TextLine> = readable.iter().filter(|l| l.confidence().unwrap_or(0.0) >= Self::MINIMUM_CONFIDENCE).cloned().collect();
        let kept = if confident.is_empty() { readable } else { confident };
        reading_order::regions(&kept, |l| l.rect, |l| TextStatistics::whitespace_words(l.text()))
            .into_iter()
            .flat_map(|region| Self::paragraphs_in_region(region.rows))
            .collect()
    }

    /// Paragraphs of one column (or grid), rows top to bottom.
    fn paragraphs_in_region(rows: Vec<Vec<TextLine>>) -> Vec<TextParagraph> {
        let mut heights: Vec<f64> = rows.iter().flatten().map(|l| l.rect.height()).collect();
        if heights.is_empty() {
            return Vec::new();
        }
        heights.sort_by(f64::total_cmp);
        let typical_height = heights[heights.len() / 2].max(1.0);
        let spans: Vec<Rect> = rows.iter().map(|row| row.iter().skip(1).fold(row[0].rect, |r, l| r.union(&l.rect))).collect();
        let mut pitches: Vec<f64> = spans.windows(2).map(|w| w[1].mid_y() - w[0].mid_y()).filter(|p| *p > 0.0 && *p < 3.0 * typical_height).collect();
        pitches.sort_by(f64::total_cmp);
        let typical_pitch = if pitches.is_empty() { 1.3 * typical_height } else { pitches[pitches.len() / 2] };

        let mut paragraphs: Vec<TextParagraph> = Vec::new();
        for (index, row) in rows.into_iter().enumerate() {
            let gap_before = index > 0 && spans[index].mid_y() - spans[index - 1].mid_y() > (1.5 * typical_pitch).max(typical_pitch + 0.5 * typical_height);
            let starts_block = index == 0 || gap_before;
            if row.len() != 1 {
                paragraphs.push(TextParagraph { kind: ParagraphKind::Row, lines: row, starts_block });
                continue;
            }
            let line = row.into_iter().next().expect("one line");
            let is_list_item = Self::list_marker_length(line.text()).is_some();
            if !gap_before
                && !is_list_item
                && let Some(last) = paragraphs.last_mut()
                && last.kind != ParagraphKind::Row
                && Self::continues(last, &line, typical_height)
            {
                last.lines.push(line);
            } else {
                let kind = if is_list_item { ParagraphKind::ListItem } else { ParagraphKind::Paragraph };
                paragraphs.push(TextParagraph { kind, lines: vec![line], starts_block });
            }
        }
        paragraphs
    }

    /// Whether `line` is the next line of `paragraph` rather than a new one.
    fn continues(paragraph: &TextParagraph, line: &TextLine, typical_height: f64) -> bool {
        let Some(previous) = paragraph.lines.last() else { return false };
        // A change of text size: a heading and its body. The width of a character tells the font
        // size best: Vision's line heights vary a lot with accents and descenders (up to 1.6× for
        // the same font), so heights only count when the lines are too short to measure.
        if let (Some(a), Some(b)) = (TextStatistics::character_advance(previous, 8), TextStatistics::character_advance(line, 8)) {
            if a.max(b) / a.min(b) > 1.35 {
                return false;
            }
        } else {
            let ratio = previous.rect.height().max(line.rect.height()) / previous.rect.height().min(line.rect.height()).max(1.0);
            if ratio > 1.8 {
                return false;
            }
        }

        let tolerance = 0.8 * typical_height;
        let first = &paragraph.lines[0];
        match paragraph.kind {
            // Continuation lines are indented under the item's text, past the marker.
            ParagraphKind::ListItem => line.rect.min_x() > first.rect.min_x() + 0.3 * typical_height && line.rect.min_x() < first.rect.min_x() + 6.0 * typical_height,
            ParagraphKind::Paragraph => {
                (line.rect.min_x() - previous.rect.min_x()).abs() <= tolerance
                    // Centered text (dialogs, titles).
                    || (line.rect.mid_x() - previous.rect.mid_x()).abs() <= tolerance
                    // A first-line indent: the second line starts further left.
                    || (paragraph.lines.len() == 1 && line.rect.min_x() < previous.rect.min_x() && previous.rect.min_x() - line.rect.min_x() < 4.0 * typical_height)
            }
            ParagraphKind::Row => false,
        }
    }

    /// Joins the lines of a paragraph: a line that reaches the right edge wrapped, so it's joined
    /// to the next with a space (or without its hyphen); a short line keeps its line break.
    pub fn joined(lines: &[TextLine], force_join: bool) -> String {
        let Some(first) = lines.first() else { return String::new() };
        let mut result = first.text().to_string();
        let widest = lines.iter().map(|l| l.rect.width()).fold(0.0, f64::max);
        for pair in lines.windows(2) {
            let (previous, line) = (&pair[0], &pair[1]);
            let wraps = force_join || (previous.rect.width() >= 0.75 * widest && previous.text().chars().count() >= 12);
            if !wraps {
                result.push('\n');
                result.push_str(line.text());
            } else if let Some(joined) = Self::dehyphenated_join(&result, line.text()) {
                result = joined;
            } else {
                result.push(' ');
                result.push_str(line.text());
            }
        }
        result
    }

    /// "exem-" + "ple" → "exemple", when the next line starts with a lowercase letter.
    pub fn dehyphenated_join(text: &str, next: &str) -> Option<String> {
        let mut chars = text.chars().rev();
        let last = chars.next()?;
        let before = chars.next()?;
        let first_next = next.chars().next()?;
        if !matches!(last, '-' | '‐' | '\u{00AD}') || !before.is_alphabetic() || !first_next.is_lowercase() {
            return None;
        }
        Some(format!("{}{next}", &text[..text.len() - last.len_utf8()]))
    }

    /// Characters of a list marker and its space at the start of `text` ("• ", "1. ", "a) ",
    /// "☐ "), or `None`.
    pub fn list_marker_length(text: &str) -> Option<usize> { LIST_MARKER.find(text).map(|m| text[..m.end()].chars().count()) }
}

pub struct TextStatistics;

impl TextStatistics {
    /// Words of `text`, or characters when it's mostly Chinese, Japanese or Korean, which don't
    /// separate words with spaces. A word is a run of letters and digits (apostrophes, hyphens
    /// and dots inside a word don't split it).
    pub fn word_count(text: &str) -> (usize, bool) {
        let letters = text.chars().filter(|c| c.is_alphanumeric());
        let (all, cjk) = letters.fold((0usize, 0usize), |(all, cjk), c| (all + 1, cjk + usize::from(is_cjk(c))));
        if all > 0 && cjk * 2 > all {
            return (all, true);
        }
        let mut count = 0;
        let mut in_word = false;
        let chars: Vec<char> = text.chars().collect();
        for (i, c) in chars.iter().enumerate() {
            let next = chars.get(i + 1);
            let joins = in_word
                && match c {
                    '\'' | '’' | '-' => next.is_some_and(|n| n.is_alphanumeric()),
                    // 1,5 and 3.14
                    '.' | ',' => i > 0 && chars[i - 1].is_ascii_digit() && next.is_some_and(char::is_ascii_digit),
                    _ => false,
                };
            if c.is_alphanumeric() || joins {
                if !in_word {
                    count += 1;
                }
                in_word = true;
            } else {
                in_word = false;
            }
        }
        (count, false)
    }

    /// Average width of a character of `line` (a proxy for its font size), for lines long enough
    /// to average out narrow and wide letters.
    pub fn character_advance(line: &TextLine, minimum_characters: usize) -> Option<f64> {
        let count = line.text().chars().count();
        (count >= minimum_characters && line.rect.width() > 0.0).then(|| line.rect.width() / count as f64)
    }

    /// Space-separated words (cheap, for layout decisions).
    pub fn whitespace_words(text: &str) -> usize { text.split_whitespace().count() }
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF   // Hiragana, Katakana
        | 0x3400..=0x4DBF // CJK Extension A
        | 0x4E00..=0x9FFF // CJK Unified Ideographs
        | 0xAC00..=0xD7AF // Hangul syllables
        | 0x1100..=0x11FF // Hangul Jamo
        | 0xF900..=0xFAFF // CJK Compatibility Ideographs
        | 0x20000..=0x2FFFF)
}

#[cfg(test)]
#[path = "paragraphs_tests.rs"]
mod tests;
