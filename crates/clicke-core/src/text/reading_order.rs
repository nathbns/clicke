//! Orders boxes of text the way a person reads a page: columns left to right, each column top to
//! bottom, and the cells of a table row by row.
//!
//! Recursive XY-cut: a set of boxes is split at a vertical gutter that no box crosses (columns),
//! or else at the widest horizontal gap (bands), until each part is a single column or a grid.
//! Boxes that share rows and are short (table cells, form labels and values) are read row by row
//! rather than column by column.

use std::collections::HashSet;

use super::Rect;

/// A column or a grid of items, rows top to bottom, items in a row left to right.
#[derive(Clone, Debug, PartialEq)]
pub struct Region<T> {
    pub rows: Vec<Vec<T>>,
}

/// Splits `items` into regions in reading order. `rect` gives an item's box (any space with y
/// growing downwards); `words` its number of words (short items in aligned rows form a grid).
pub fn regions<T: Clone>(items: &[T], rect: impl Fn(&T) -> Rect, words: impl Fn(&T) -> usize) -> Vec<Region<T>> {
    if items.is_empty() {
        return Vec::new();
    }
    let boxes: Vec<Box_> = items.iter().enumerate().map(|(index, item)| Box_ { index, rect: rect(item).standardized(), words: words(item) }).collect();
    let mut heights: Vec<f64> = boxes.iter().map(|b| b.rect.height()).collect();
    heights.sort_by(f64::total_cmp);
    let mut cutter = Cutter { typical_height: heights[heights.len() / 2].max(1.0), budget: 20_000 };
    cutter
        .cut(boxes)
        .into_iter()
        .map(|region| Region { rows: region.into_iter().map(|row| row.into_iter().map(|b| items[b.index].clone()).collect()).collect() })
        .collect()
}

/// Groups items whose vertical extents overlap by more than half of the smaller one, top to
/// bottom, each row left to right.
pub fn rows<T: Clone>(items: &[T], rect: impl Fn(&T) -> Rect) -> Vec<Vec<T>> {
    let boxes: Vec<Box_> = items.iter().enumerate().map(|(index, item)| Box_ { index, rect: rect(item).standardized(), words: 0 }).collect();
    rows_of(boxes).into_iter().map(|row| row.into_iter().map(|b| items[b.index].clone()).collect()).collect()
}

/// How much of the shorter box's height two boxes share (0…1).
pub fn vertical_overlap(a: &Rect, b: &Rect) -> f64 {
    let overlap = a.max_y().min(b.max_y()) - a.min_y().max(b.min_y());
    let smaller = a.height().min(b.height());
    if smaller > 0.0 { overlap.max(0.0) / smaller } else { 0.0 }
}

#[derive(Clone, Copy, Debug)]
struct Box_ {
    index: usize,
    rect: Rect,
    words: usize,
}

type Rows = Vec<Vec<Box_>>;

fn rows_of(mut boxes: Vec<Box_>) -> Rows {
    boxes.sort_by(|a, b| a.rect.mid_y().total_cmp(&b.rect.mid_y()));
    let mut rows: Vec<(Vec<Box_>, Rect)> = Vec::new();
    for b in boxes {
        if let Some((row, span)) = rows.last_mut()
            && vertical_overlap(span, &b.rect) > 0.5
            && (span.mid_y() - b.rect.mid_y()).abs() < span.height().max(b.rect.height()) / 2.0
        {
            row.push(b);
            *span = span.union(&b.rect);
        } else {
            rows.push((vec![b], b.rect));
        }
    }
    rows.into_iter()
        .map(|(mut row, _)| {
            row.sort_by(|a, b| a.rect.min_x().total_cmp(&b.rect.min_x()));
            row
        })
        .collect()
}

/// Words of a "short" cell or label (prose lines have more).
const SHORT_WORDS: usize = 3;

struct Cutter {
    /// Median height of a box: the unit of every threshold.
    typical_height: f64,
    /// Guards against pathological recursion on huge inputs.
    budget: i32,
}

impl Cutter {
    /// A gutter must be at least this wide to separate columns.
    fn minimum_gutter(&self) -> f64 { (0.8 * self.typical_height).max(6.0) }

    fn cut(&mut self, boxes: Vec<Box_>) -> Vec<Rows> {
        self.budget -= 1;
        if boxes.len() <= 1 || self.budget <= 0 {
            return vec![rows_of(boxes)];
        }

        // 1. Columns: a vertical gutter crossing the whole set.
        if let Some((mid_x, width)) = widest_vertical_gap(&boxes)
            && width >= self.minimum_gutter()
        {
            let (left, right): (Vec<Box_>, Vec<Box_>) = boxes.iter().partition(|b| b.rect.mid_x() < mid_x);
            if !left.is_empty() && !right.is_empty() && !looks_like_grid(&left, &right) {
                let mut regions = self.cut(left);
                regions.extend(self.cut(right));
                return regions;
            }
        }

        let rows = rows_of(boxes.clone());
        // 2. A single column: nothing shares a row.
        if rows.iter().all(|r| r.len() == 1) {
            return vec![rows];
        }

        // 3. Bands: split at the widest horizontal gap.
        if let Some(gap) = widest_horizontal_gap(&boxes) {
            let (top, bottom): (Vec<Box_>, Vec<Box_>) = boxes.iter().partition(|b| b.rect.mid_y() < gap);
            if !top.is_empty() && !bottom.is_empty() {
                let top = self.cut(top);
                let bottom = self.cut(bottom);
                return self.merge(top, bottom);
            }
        }

        // 4. A grid (or overlapping boxes): read row by row.
        vec![rows]
    }

    /// Keeps consecutive grid bands in one region, so a table split by a wider row gap stays one
    /// table.
    fn merge(&self, mut top: Vec<Rows>, bottom: Vec<Rows>) -> Vec<Rows> {
        let joins = match (top.last(), bottom.first()) {
            (Some(last), Some(first)) => is_grid(last) && is_grid(first) && self.columns_match(last, first),
            _ => false,
        };
        let mut bottom = bottom.into_iter();
        if joins && let (Some(last), Some(first)) = (top.last_mut(), bottom.next()) {
            last.extend(first);
        }
        top.extend(bottom);
        top
    }

    fn columns_match(&self, a: &Rows, b: &Rows) -> bool {
        let lefts = |region: &Rows| -> HashSet<i64> { region.iter().flatten().map(|b| (b.rect.min_x() / self.typical_height).round() as i64).collect() };
        !lefts(a).is_disjoint(&lefts(b))
    }
}

fn is_grid(region: &Rows) -> bool { region.iter().any(|r| r.len() > 1) }

/// Boxes in rows aligned across the gutter: table cells or "label: value" pairs, read row by row.
/// Two columns of prose (long lines) stay columns even when their lines align.
fn looks_like_grid(left: &[Box_], right: &[Box_]) -> bool {
    fn aligned_fraction(boxes: &[Box_], other: &[Box_]) -> f64 {
        let aligned = boxes.iter().filter(|b| other.iter().any(|o| vertical_overlap(&o.rect, &b.rect) > 0.5)).count();
        aligned as f64 / boxes.len() as f64
    }
    fn is_short(boxes: &[Box_]) -> bool {
        let mut counts: Vec<usize> = boxes.iter().map(|b| b.words).collect();
        counts.sort_unstable();
        counts[counts.len() / 2] <= SHORT_WORDS
    }
    let left_aligned = aligned_fraction(left, right);
    let right_aligned = aligned_fraction(right, left);
    if left_aligned.max(right_aligned) < 0.6 {
        return false;
    }
    if is_short(left) && is_short(right) {
        return true;
    }
    // A column of short labels next to long cells: a table only if nearly every row pairs up (a
    // sidebar next to a page of text doesn't).
    left_aligned.min(right_aligned) >= 0.8 && (is_short(left) || is_short(right))
}

/// The middle and width of the widest x-range inside the set that no box covers.
fn widest_vertical_gap(boxes: &[Box_]) -> Option<(f64, f64)> {
    let mut spans: Vec<(f64, f64)> = boxes.iter().map(|b| (b.rect.min_x(), b.rect.max_x())).collect();
    widest_gap(&mut spans)
}

/// The middle of the widest y-range inside the set that no box covers.
fn widest_horizontal_gap(boxes: &[Box_]) -> Option<f64> {
    // Boxes from OCR overlap a little vertically: shrink them so tight lines still split.
    let mut spans: Vec<(f64, f64)> = boxes
        .iter()
        .map(|b| {
            let inset = b.rect.height() * 0.15;
            (b.rect.min_y() + inset, b.rect.max_y() - inset)
        })
        .collect();
    widest_gap(&mut spans).map(|(mid, _)| mid)
}

fn widest_gap(spans: &mut [(f64, f64)]) -> Option<(f64, f64)> {
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut best: Option<(f64, f64)> = None;
    let mut reach = spans.first()?.1;
    for &(start, end) in spans.iter().skip(1) {
        if start > reach {
            let size = start - reach;
            if size > best.map_or(0.0, |b| b.1) {
                best = Some(((reach + start) / 2.0, size));
            }
        }
        reach = reach.max(end);
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f64, y: f64, w: f64, h: f64) -> Rect { Rect::new(x, y, w, h) }

    #[test]
    fn two_columns_are_separate_regions() {
        let items = [r(0.0, 0.0, 300.0, 20.0), r(400.0, 0.0, 280.0, 20.0), r(0.0, 28.0, 300.0, 20.0), r(400.0, 28.0, 280.0, 20.0)];
        let found = regions(&items, |r| *r, |_| 6);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].rows, vec![vec![items[0]], vec![items[2]]]);
    }

    #[test]
    fn short_aligned_cells_are_one_grid() {
        let items = [r(0.0, 0.0, 80.0, 20.0), r(200.0, 0.0, 80.0, 20.0), r(0.0, 30.0, 80.0, 20.0), r(200.0, 30.0, 80.0, 20.0)];
        let found = regions(&items, |r| *r, |_| 1);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].rows.len(), 2);
        assert_eq!(found[0].rows[0], vec![items[0], items[1]]);
    }

    #[test]
    fn rows_group_overlapping_boxes() {
        let items = [r(100.0, 2.0, 50.0, 20.0), r(0.0, 0.0, 50.0, 20.0), r(0.0, 40.0, 50.0, 20.0)];
        assert_eq!(rows(&items, |r| *r), vec![vec![items[1], items[0]], vec![items[2]]]);
    }
}
