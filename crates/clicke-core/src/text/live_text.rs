//! Live Text's selectable layer (the Studio's Select Text mode, in place of VisionKit's
//! `ImageAnalysisOverlayView`): the recognized lines as one text with a box per character, in
//! image pixels, for an invisible selectable text laid over the image.
//!
//! Vision gives a box per line and per word; a character's box is its share of its word's box
//! (or of the line's, for a word Vision gave no box), and a space spans the gap between words.

use super::{Rect, TextDocument, TextLine};

/// The text of an image as a selectable layer: `text` with one `[x, y, w, h]` box per `char`
/// (image pixels, top-left origin; `[0.0; 4]`: no box, like the line breaks).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveTextLayout {
    pub text: String,
    pub rects: Vec<[f32; 4]>,
    /// The byte range of each line in `text`, in reading order.
    pub lines: Vec<std::ops::Range<usize>>,
}

impl LiveTextLayout {
    /// The layer of a document's lines (in its reading order), one per text line.
    pub fn new(document: &TextDocument) -> LiveTextLayout {
        let mut out = LiveTextLayout::default();
        for line in document.lines.iter().filter(|l| !l.text().trim().is_empty()) {
            if !out.text.is_empty() {
                out.text.push('\n');
                out.rects.push([0.0; 4]);
            }
            let start = out.text.len();
            out.text.push_str(line.text());
            out.rects.extend(char_boxes(line));
            out.lines.push(start..out.text.len());
        }
        out
    }

    pub fn is_empty(&self) -> bool { self.text.is_empty() }
}

/// One box per `char` of the line's text.
pub fn char_boxes(line: &TextLine) -> Vec<[f32; 4]> {
    let text = line.text();
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    if n == 0 {
        return Vec::new();
    }
    // The words (runs of non-whitespace), as char ranges.
    let mut tokens: Vec<(usize, usize)> = Vec::new();
    let mut start = None;
    for (i, c) in chars.iter().enumerate() {
        match (c.is_whitespace(), start) {
            (false, None) => start = Some(i),
            (true, Some(s)) => {
                tokens.push((s, i));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        tokens.push((s, n));
    }
    // Each word's box: Vision's, matched in order, else its share of the line.
    let line_rect = line.rect.standardized();
    let mut words = line.words.iter().peekable();
    let token_rects: Vec<Rect> = tokens
        .iter()
        .map(|&(s, e)| {
            let token: String = chars[s..e].iter().collect();
            match words.peek() {
                Some(word) if word.string == token => {
                    let rect = word.rect.standardized();
                    words.next();
                    rect
                }
                _ => Rect::new(line_rect.x + line_rect.w * s as f64 / n as f64, line_rect.y, line_rect.w * (e - s) as f64 / n as f64, line_rect.h),
            }
        })
        .collect();
    let mut boxes = vec![[0.0f32; 4]; n];
    for (&(s, e), rect) in tokens.iter().zip(&token_rects) {
        let width = rect.w / (e - s) as f64;
        for (k, slot) in boxes[s..e].iter_mut().enumerate() {
            *slot = [(rect.x + width * k as f64) as f32, rect.y as f32, width as f32, rect.h as f32];
        }
    }
    // Spaces between two words span the gap between them, at the line's height.
    for pair in tokens.windows(2).zip(token_rects.windows(2)) {
        let ([(_, gap_start), (gap_end, _)], [left, right]) = (pair.0, pair.1) else { continue };
        let (x0, x1) = (left.max_x(), right.min_x());
        if x1 <= x0 {
            continue;
        }
        let count = (gap_end - gap_start) as f64;
        for (k, slot) in boxes[*gap_start..*gap_end].iter_mut().enumerate() {
            let w = (x1 - x0) / count;
            *slot = [(x0 + w * k as f64) as f32, line_rect.y as f32, w as f32, line_rect.h as f32];
        }
    }
    boxes
}

/// The web addresses and email addresses in `text`, as byte ranges with the URL they open
/// ("https://…", "http://" added before "www.", "mailto:" before an email address).
/// Phone numbers and postal addresses come from the system's data detector.
pub fn web_links(text: &str) -> Vec<(std::ops::Range<usize>, String)> {
    let mut out = Vec::new();
    let mut start = None;
    // Tokens: runs of characters that aren't spaces or brackets.
    let breaks = |c: char| c.is_whitespace() || matches!(c, '(' | ')' | '<' | '>' | '[' | ']' | '{' | '}' | '"' | '“' | '”' | '«' | '»');
    let mut tokens = Vec::new();
    for (i, c) in text.char_indices() {
        match (breaks(c), start) {
            (false, None) => start = Some(i),
            (true, Some(s)) => {
                tokens.push(s..i);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        tokens.push(s..text.len());
    }
    for range in tokens {
        // Trailing punctuation ends a sentence, not the address.
        let token = text[range.clone()].trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '’']);
        let end = range.start + token.len();
        let lower = token.to_ascii_lowercase();
        let url = if (lower.starts_with("https://") || lower.starts_with("http://")) && token.len() > lower.find("//").unwrap_or(0) + 3 {
            Some(token.to_string())
        } else if lower.starts_with("www.") && token[4..].contains('.') {
            Some(format!("http://{token}"))
        } else if is_email(token) {
            Some(format!("mailto:{token}"))
        } else {
            None
        };
        if let Some(url) = url {
            out.push((range.start..end, url));
        }
    }
    out
}

/// "name@example.com": one @, a dot in the domain, letters around it.
fn is_email(token: &str) -> bool {
    let Some((name, domain)) = token.split_once('@') else { return false };
    let valid = |c: char| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '+');
    !name.is_empty()
        && !domain.contains('@')
        && name.chars().all(valid)
        && domain.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-'))
        && domain.split('.').filter(|p| !p.is_empty()).count() >= 2
        && !domain.starts_with('.')
        && !domain.ends_with('.')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::TextWord;

    fn line(text: &str, rect: Rect, words: &[(&str, Rect)]) -> TextLine {
        let mut line = TextLine::new(text, 1.0, rect);
        line.words = words.iter().map(|(s, r)| TextWord { string: s.to_string(), rect: *r }).collect();
        line
    }

    #[test]
    fn characters_share_their_word_box_and_spaces_span_the_gap() {
        let l = line("ab cd", Rect::new(0.0, 10.0, 100.0, 20.0), &[("ab", Rect::new(0.0, 10.0, 40.0, 20.0)), ("cd", Rect::new(60.0, 12.0, 40.0, 18.0))]);
        let boxes = char_boxes(&l);
        assert_eq!(boxes.len(), 5);
        assert_eq!(boxes[0], [0.0, 10.0, 20.0, 20.0]);
        assert_eq!(boxes[1], [20.0, 10.0, 20.0, 20.0]);
        assert_eq!(boxes[2], [40.0, 10.0, 20.0, 20.0], "the space fills the gap");
        assert_eq!(boxes[3], [60.0, 12.0, 20.0, 18.0]);
    }

    #[test]
    fn words_without_boxes_take_their_share_of_the_line() {
        let l = line("abcd", Rect::new(10.0, 0.0, 40.0, 8.0), &[]);
        let boxes = char_boxes(&l);
        assert_eq!(boxes, vec![[10.0, 0.0, 10.0, 8.0], [20.0, 0.0, 10.0, 8.0], [30.0, 0.0, 10.0, 8.0], [40.0, 0.0, 10.0, 8.0]]);
        // A word Vision read differently than the line falls back to the line too.
        let l = line("ab cd", Rect::new(0.0, 0.0, 50.0, 10.0), &[("xx", Rect::new(0.0, 0.0, 5.0, 5.0)), ("cd", Rect::new(30.0, 0.0, 20.0, 10.0))]);
        let boxes = char_boxes(&l);
        assert_eq!(boxes[0], [0.0, 0.0, 10.0, 10.0]);
        assert_eq!(boxes[3], [30.0, 0.0, 10.0, 10.0]);
    }

    #[test]
    fn lines_join_with_breaks_without_boxes() {
        let doc = TextDocument {
            image_size: (100.0, 100.0),
            lines: vec![
                TextLine::new("Hi", 1.0, Rect::new(0.0, 0.0, 20.0, 10.0)),
                TextLine::new("  ", 1.0, Rect::new(0.0, 20.0, 20.0, 10.0)),
                TextLine::new("Yo", 1.0, Rect::new(0.0, 40.0, 20.0, 10.0)),
            ],
        };
        let layout = LiveTextLayout::new(&doc);
        assert_eq!(layout.text, "Hi\nYo");
        assert_eq!(layout.rects.len(), layout.text.chars().count());
        assert_eq!(layout.rects[2], [0.0; 4]);
        assert_eq!(layout.lines, vec![0..2, 3..5]);
        assert!(LiveTextLayout::new(&TextDocument::default()).is_empty());
    }

    #[test]
    fn finds_web_and_email_addresses() {
        let text = "See https://clicke.app/help, or www.example.org. Mail hello@clicke.app!";
        let links = web_links(text);
        assert_eq!(links.len(), 3);
        assert_eq!(&text[links[0].0.clone()], "https://clicke.app/help");
        assert_eq!(links[0].1, "https://clicke.app/help");
        assert_eq!(&text[links[1].0.clone()], "www.example.org");
        assert_eq!(links[1].1, "http://www.example.org");
        assert_eq!(links[2].1, "mailto:hello@clicke.app");
        assert!(web_links("no links here, a@b, www., https://").is_empty());
    }
}
