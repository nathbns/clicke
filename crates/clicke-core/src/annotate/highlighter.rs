//! "Highlighter sized to the text" (`HighlighterSnap.swift`): a roughly straight, horizontal
//! highlighter stroke across a line of text becomes a clean band over exactly the words it
//! crosses, as tall as the text.

use super::geometry::{self, Point, Rect};

/// A line of text found in the image, in image points (origin at the top left).
#[derive(Clone, Debug, PartialEq)]
pub struct TextLine {
    pub rect: Rect,
    /// Its words' boxes, left to right (may be empty).
    pub words: Vec<Rect>,
}

/// The snapped stroke and its marker height, or `None` when the stroke isn't a highlight of a
/// line of text (drawn freehand, vertical, or over no text).
pub fn snap(points: &[Point], size: f64, lines: &[TextLine]) -> Option<(Vec<Point>, f64)> {
    if points.len() < 2 || lines.is_empty() {
        return None;
    }
    let bounds = geometry::bounds(points);
    // A highlight is drawn along a line: wide, and not much taller than the marker.
    if !(bounds.width >= size.max(8.0) && bounds.height <= (size * 1.5).max(bounds.width * 0.08)) {
        return None;
    }
    let middle = bounds.mid_y();
    let overlap = |a: Rect, b: Rect| (a.max_x().min(b.max_x()) - a.min_x().max(b.min_x())).max(0.0);
    // The line whose band holds the stroke, overlapping it horizontally the most.
    let line = lines
        .iter()
        .filter(|l| {
            l.rect.min_y() - l.rect.height * 0.25 <= middle
                && middle <= l.rect.max_y() + l.rect.height * 0.25
                && l.rect.max_x() > bounds.min_x()
                && l.rect.min_x() < bounds.max_x()
        })
        .fold(None::<&TextLine>, |best, l| match best {
            Some(b) if overlap(b.rect, bounds) >= overlap(l.rect, bounds) => Some(b),
            _ => Some(l),
        })?;

    // Whole words: from the first word the stroke touches to the last.
    let mut start = bounds.min_x().max(line.rect.min_x());
    let mut end = bounds.max_x().min(line.rect.max_x());
    let touched: Vec<&Rect> = line.words.iter().filter(|w| w.max_x() > bounds.min_x() && w.min_x() < bounds.max_x()).collect();
    if let (Some(first), Some(last)) = (touched.first(), touched.last()) {
        start = first.min_x().min(start);
        end = last.max_x().max(end);
    }
    if end - start < 2.0 {
        return None;
    }
    let padding = line.rect.height * 0.12;
    let height = line.rect.height + padding * 2.0;
    let y = line.rect.mid_y();
    Some((vec![Point::new(start - padding * 0.6, y), Point::new(end + padding * 0.6, y)], height))
}

/// Text lines from recognized text (pixels) to image points.
pub fn lines(document: &crate::text::TextDocument, pixels_per_point: [f64; 2]) -> Vec<TextLine> {
    let points = |r: &crate::text::Rect| {
        Rect::new(r.min_x() / pixels_per_point[0], r.min_y() / pixels_per_point[1], r.w.abs() / pixels_per_point[0], r.h.abs() / pixels_per_point[1])
    };
    document
        .lines
        .iter()
        .map(|line| {
            let mut words: Vec<Rect> = line.words.iter().map(|w| points(&w.rect)).collect();
            words.sort_by(|a, b| a.min_x().total_cmp(&b.min_x()));
            TextLine { rect: points(&line.rect), words }
        })
        .collect()
}
