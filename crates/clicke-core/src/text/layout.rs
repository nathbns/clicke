//! Tiling of large images and the reading order of lines read in several passes.

use super::{Rect, TextLine};

/// Splits large images into overlapping tiles and converts Vision coordinates.
pub struct RecognitionTiling;

impl RecognitionTiling {
    /// Images at least this large (pixels, either side) are also read in tiles.
    pub const THRESHOLD: f64 = 2000.0;
    pub const TILE_SIDE: f64 = 1600.0;
    pub const MINIMUM_OVERLAP: f64 = 400.0;
    /// Median line height (pixels) under which the text of a large image is small: read whole,
    /// it's missed or misread, so the image is read in tiles too.
    pub const SMALL_TEXT_HEIGHT: f64 = 14.0;

    /// The whole image, plus overlapping tiles for large images (pixels, top-left origin).
    pub fn areas(size: (f64, f64)) -> Vec<Rect> {
        let whole = Rect::new(0.0, 0.0, size.0, size.1);
        if size.0.max(size.1) < Self::THRESHOLD {
            return vec![whole];
        }
        let width = Self::TILE_SIDE.min(size.0);
        let height = Self::TILE_SIDE.min(size.1);
        let mut areas = vec![whole];
        for y in Self::origins(size.1) {
            for x in Self::origins(size.0) {
                areas.push(Rect::new(x, y, width, height));
            }
        }
        areas
    }

    /// Whether a large image read whole should be read in tiles too: its text is small, or none
    /// was found.
    pub fn needs_tiles(lines: &[TextLine], image_size: (f64, f64)) -> bool {
        if image_size.0.max(image_size.1) < Self::THRESHOLD {
            return false;
        }
        let mut heights: Vec<f64> = lines.iter().map(|l| l.rect.height()).collect();
        if heights.is_empty() {
            return true;
        }
        heights.sort_by(f64::total_cmp);
        heights[heights.len() / 2] < Self::SMALL_TEXT_HEIGHT
    }

    fn origins(length: f64) -> Vec<f64> {
        if length <= Self::TILE_SIDE {
            return vec![0.0];
        }
        let count = ((length - Self::MINIMUM_OVERLAP) / (Self::TILE_SIDE - Self::MINIMUM_OVERLAP)).ceil() as usize;
        let step = (length - Self::TILE_SIDE) / (count - 1) as f64;
        (0..count).map(|i| (i as f64 * step).round()).collect()
    }

    /// A normalized Vision box (`[x, y, w, h]`, bottom-left origin) relative to `area`, as pixels
    /// of the whole image (top-left origin).
    pub fn pixel_rect_from_normalized(box_: [f64; 4], area: Rect) -> Rect {
        let [x, y, w, h] = box_;
        Rect::new(area.min_x() + x * area.width(), area.min_y() + (1.0 - (y + h)) * area.height(), w * area.width(), h * area.height())
    }
}

/// Reading order and duplicate removal for lines read in several passes.
pub struct TextLayout;

impl TextLayout {
    /// Lines found by more than one pass (whole image and tiles): keeps the most confident of
    /// lines that mostly overlap. Equally confident: the wider line wins, so a whole line beats
    /// the fragment a tile cut.
    pub fn deduplicated(lines: Vec<TextLine>) -> Vec<TextLine> {
        let mut by_confidence = lines;
        by_confidence.sort_by(|a, b| {
            let (ca, cb) = (a.confidence().unwrap_or(0.0), b.confidence().unwrap_or(0.0));
            if ca != cb { cb.total_cmp(&ca) } else { b.rect.width().total_cmp(&a.rect.width()) }
        });
        let mut kept: Vec<TextLine> = Vec::with_capacity(by_confidence.len());
        for line in by_confidence {
            if !kept.iter().any(|k| Self::overlap_ratio(&k.rect, &line.rect) > 0.6) {
                kept.push(line);
            }
        }
        kept
    }

    /// Top to bottom, then left to right within a row.
    pub fn reading_order(lines: Vec<TextLine>) -> Vec<TextLine> {
        let order: Vec<Vec<usize>> = Self::row_indices(&lines);
        let mut slots: Vec<Option<TextLine>> = lines.into_iter().map(Some).collect();
        order.into_iter().flatten().filter_map(|i| slots[i].take()).collect()
    }

    /// Groups lines whose vertical centers fall within half a line height of each other.
    pub fn rows(lines: &[TextLine]) -> Vec<Vec<&TextLine>> {
        Self::row_indices(lines).into_iter().map(|row| row.into_iter().map(|i| &lines[i]).collect()).collect()
    }

    fn row_indices(lines: &[TextLine]) -> Vec<Vec<usize>> {
        let mut sorted: Vec<usize> = (0..lines.len()).collect();
        // Stable, as Swift's `sorted(by:)`.
        sorted.sort_by(|&a, &b| lines[a].rect.min_y().total_cmp(&lines[b].rect.min_y()));
        let mut rows: Vec<Vec<usize>> = Vec::new();
        for i in sorted {
            let line = &lines[i];
            let joins = rows.last().and_then(|r| r.last()).is_some_and(|&last| {
                let last = &lines[last];
                (last.rect.mid_y() - line.rect.mid_y()).abs() < last.rect.height().min(line.rect.height()) / 2.0
            });
            match rows.last_mut() {
                Some(row) if joins => row.push(i),
                _ => rows.push(vec![i]),
            }
        }
        for row in &mut rows {
            row.sort_by(|&a, &b| lines[a].rect.min_x().total_cmp(&lines[b].rect.min_x()));
        }
        rows
    }

    /// Area shared by `a` and `b`, relative to the smaller one.
    pub fn overlap_ratio(a: &Rect, b: &Rect) -> f64 {
        let Some(i) = a.intersection(b) else { return 0.0 };
        let smaller = a.area().min(b.area());
        if smaller > 0.0 { i.area() / smaller } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, confidence: f32, rect: Rect) -> TextLine { TextLine::new(text, confidence, rect) }

    #[test]
    fn small_images_are_read_whole() {
        assert_eq!(RecognitionTiling::areas((1500.0, 900.0)), vec![Rect::new(0.0, 0.0, 1500.0, 900.0)]);
    }

    #[test]
    fn large_images_get_overlapping_tiles() {
        let areas = RecognitionTiling::areas((3024.0, 1964.0));
        assert_eq!(areas[0], Rect::new(0.0, 0.0, 3024.0, 1964.0));
        // 3024 wide: ceil((3024 - 400) / 1200) = 3 columns; 1964 tall: 2 rows.
        assert_eq!(areas.len(), 1 + 3 * 2);
        assert_eq!(areas[1], Rect::new(0.0, 0.0, 1600.0, 1600.0));
        assert_eq!(areas.last().copied(), Some(Rect::new(1424.0, 364.0, 1600.0, 1600.0)));
        for tile in &areas[1..] {
            assert!(tile.max_x() <= 3024.0 && tile.max_y() <= 1964.0);
        }
    }

    #[test]
    fn normalized_boxes_flip_to_top_left_pixels() {
        let r = RecognitionTiling::pixel_rect_from_normalized([0.25, 0.5, 0.5, 0.25], Rect::new(100.0, 200.0, 400.0, 400.0));
        assert_eq!(r, Rect::new(200.0, 300.0, 200.0, 100.0));
    }

    #[test]
    fn needs_tiles_only_for_small_text_on_large_images() {
        let small = vec![line("a", 1.0, Rect::new(0.0, 0.0, 50.0, 10.0))];
        let big = vec![line("a", 1.0, Rect::new(0.0, 0.0, 50.0, 30.0))];
        assert!(!RecognitionTiling::needs_tiles(&small, (1000.0, 800.0)));
        assert!(RecognitionTiling::needs_tiles(&small, (3000.0, 2000.0)));
        assert!(!RecognitionTiling::needs_tiles(&big, (3000.0, 2000.0)));
        assert!(RecognitionTiling::needs_tiles(&[], (3000.0, 2000.0)));
    }

    #[test]
    fn duplicates_keep_the_confident_or_wider_line() {
        let whole = line("Hello world", 1.0, Rect::new(0.0, 0.0, 200.0, 20.0));
        let fragment = line("Hello wor", 1.0, Rect::new(0.0, 0.0, 160.0, 20.0));
        let unsure = line("He11o", 0.3, Rect::new(2.0, 0.0, 190.0, 20.0));
        let other = line("Other", 1.0, Rect::new(0.0, 40.0, 100.0, 20.0));
        let kept = TextLayout::deduplicated(vec![fragment, unsure, other.clone(), whole.clone()]);
        assert_eq!(kept.len(), 2);
        assert!(kept.contains(&whole) && kept.contains(&other));
    }

    #[test]
    fn rows_read_left_to_right() {
        let lines = vec![
            line("right", 1.0, Rect::new(300.0, 2.0, 80.0, 20.0)),
            line("second", 1.0, Rect::new(0.0, 40.0, 80.0, 20.0)),
            line("left", 1.0, Rect::new(0.0, 0.0, 80.0, 20.0)),
        ];
        let doc = crate::text::TextDocument { image_size: (400.0, 100.0), lines: TextLayout::reading_order(lines) };
        assert_eq!(doc.plain_text(), "left\tright\nsecond");
    }
}
