//! Finding the vertical offset between two frames of the same area (port of `ScrollMatcher` and
//! `ScrollFrameMatch`).
//!
//! Rows that don't move at the top and bottom (sticky headers and footers) are found first and
//! left out; then every offset is tried on a coarse version (rows averaged), and the best ones are
//! refined at full resolution, scored by a trimmed mean of row differences (robust to a part that
//! changes on its own, like a video or a caret).

use std::collections::BTreeMap;
use std::ops::Range;

use super::signature::ScrollSignature;

/// How a new frame relates to the previous one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchKind {
    /// Nothing scrolled (identical, or a small change in place: a caret, an animation).
    Unchanged,
    /// The content moved up by this many pixels (scrolled down; negative: scrolled up).
    Moved(i64),
    /// It moved, but too far to find the overlap (scrolled too fast).
    Unmatched,
}

/// A match and the sticky bands it found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameMatch {
    pub kind: MatchKind,
    /// Rows at the top that didn't move (a sticky header).
    pub top_static: usize,
    /// Rows at the bottom that didn't move (a sticky footer).
    pub bottom_static: usize,
}

impl FrameMatch {
    fn new(kind: MatchKind, top_static: usize, bottom_static: usize) -> FrameMatch {
        FrameMatch { kind, top_static, bottom_static }
    }
}

/// Mean absolute difference (0…255) under which two rows are the same.
pub const SAME_ROW_THRESHOLD: f32 = 1.5;
/// Under this, a frame didn't change.
pub const UNCHANGED_THRESHOLD: f32 = 1.0;
/// A match must be at least this good…
pub const MATCH_THRESHOLD: f32 = 3.5;
/// …and clearly better than not moving at all.
pub const IMPROVEMENT_RATIO: f32 = 0.6;
/// Coarse rows the first pass works on, at most.
pub const COARSE_ROW_TARGET: usize = 160;
/// Share of the worst rows ignored by the score.
pub const TRIMMED_SHARE: f32 = 0.15;

/// How `current` moved since `previous`. `predicted_offset` (the last movement) is tried too, and
/// wins among equally good offsets (repetitive content).
pub fn match_frames(previous: &ScrollSignature, current: &ScrollSignature, predicted_offset: Option<i64>) -> FrameMatch {
    if previous.rows != current.rows || previous.columns != current.columns || previous.rows < 8 {
        return FrameMatch::new(MatchKind::Unmatched, 0, 0);
    }
    let rows = previous.rows;
    let zero = row_differences(previous, current, 0, 0..rows);
    let zero_score = trimmed_mean(&zero);
    if zero_score < UNCHANGED_THRESHOLD && zero.iter().copied().fold(0.0, f32::max) < 12.0 {
        return FrameMatch::new(MatchKind::Unchanged, 0, 0);
    }

    // Sticky bands: rows that match without moving, from each end.
    let cap = rows * 2 / 5;
    let top = zero.iter().take_while(|d| **d < SAME_ROW_THRESHOLD).count().min(cap);
    let bottom = zero.iter().rev().take_while(|d| **d < SAME_ROW_THRESHOLD).count().min(cap);
    let (body_start, body_end) = (top, rows - bottom);
    let body_height = body_end as i64 - body_start as i64;
    let minimum_body = 24.max(rows / 6) as i64;
    if body_height < minimum_body {
        // Only a thin strip changed: something animating in place.
        return FrameMatch::new(MatchKind::Unchanged, top, bottom);
    }
    let minimum_overlap = 12.max(body_height / 5);
    let max_offset = body_height - minimum_overlap;
    if max_offset < 1 {
        return FrameMatch::new(MatchKind::Unmatched, top, bottom);
    }

    // Coarse pass.
    let factor = 1.max(rows / COARSE_ROW_TARGET);
    let candidates: Vec<i64> = if factor > 1 {
        let coarse_previous = previous.downsampled(factor);
        let coarse_current = current.downsampled(factor);
        let coarse_start = body_start.div_ceil(factor);
        let coarse_end = body_end / factor;
        let coarse_max = max_offset / factor as i64;
        let mut scores: Vec<(i64, f32)> = Vec::new();
        if coarse_end > coarse_start + 2 && coarse_max >= 1 {
            for offset in (-coarse_max..=coarse_max).filter(|o| *o != 0) {
                let differences = row_differences(&coarse_previous, &coarse_current, offset, coarse_start..coarse_end);
                if differences.len() >= 2 {
                    scores.push((offset, trimmed_mean(&differences)));
                }
            }
        }
        let mut candidates: Vec<i64> = local_minima(&scores, 4).into_iter().map(|o| o * factor as i64).collect();
        if let Some(predicted) = predicted_offset.filter(|p| *p != 0) {
            candidates.push(predicted);
        }
        candidates
    } else {
        (-max_offset..=max_offset).filter(|o| *o != 0).collect()
    };

    // Fine pass around the candidates.
    let mut fine_scores: BTreeMap<i64, f32> = BTreeMap::new();
    let mut best: Option<(i64, f32)> = None;
    let radius = if factor > 1 { factor as i64 + 1 } else { 0 };
    for candidate in candidates {
        for offset in candidate - radius..=candidate + radius {
            if offset == 0 || offset.abs() > max_offset || fine_scores.contains_key(&offset) {
                continue;
            }
            let differences = row_differences(previous, current, offset, body_start..body_end);
            if (differences.len() as i64) < minimum_overlap / 2 {
                continue;
            }
            let score = trimmed_mean(&differences);
            fine_scores.insert(offset, score);
            if best.is_none_or(|(_, b)| score < b) {
                best = Some((offset, score));
            }
        }
    }
    let Some(mut chosen) = best else {
        return FrameMatch::new(MatchKind::Unmatched, top, bottom);
    };
    // Repetitive content matches at several offsets: prefer the one closest to the expected
    // movement (or the smallest movement).
    let tolerance = chosen.1 * 1.1 + 0.25;
    let expected = predicted_offset.unwrap_or(0);
    let preferred = fine_scores
        .iter()
        .filter(|(_, score)| **score <= tolerance)
        .min_by(|a, b| (a.0 - expected).abs().cmp(&(b.0 - expected).abs()).then(a.1.total_cmp(b.1)));
    if let Some((offset, score)) = preferred {
        chosen = (*offset, *score);
    }

    let body_zero = trimmed_mean(&zero[body_start..body_end]);
    if chosen.1 <= MATCH_THRESHOLD && chosen.1 <= body_zero * IMPROVEMENT_RATIO {
        return FrameMatch::new(MatchKind::Moved(chosen.0), top, bottom);
    }
    if body_zero < MATCH_THRESHOLD * 2.0 {
        // It changed a little in place, but didn't scroll.
        return FrameMatch::new(MatchKind::Unchanged, top, bottom);
    }
    FrameMatch::new(MatchKind::Unmatched, top, bottom)
}

/// For each row `j` of `current` in `range` whose matching row `j + offset` of `previous` is
/// also in `range`: the mean absolute difference between the two rows.
pub fn row_differences(previous: &ScrollSignature, current: &ScrollSignature, offset: i64, range: Range<usize>) -> Vec<f32> {
    let (lower, upper) = (range.start as i64, range.end as i64);
    let start = lower.max(lower - offset);
    let end = upper.min(upper - offset);
    if end <= start {
        return Vec::new();
    }
    let columns = current.columns as f32;
    (start..end)
        .map(|row| {
            let a = previous.row((row + offset) as usize);
            let b = current.row(row as usize);
            a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>() / columns
        })
        .collect()
}

/// The mean without the worst `TRIMMED_SHARE` of the values (infinite for none).
pub fn trimmed_mean(values: &[f32]) -> f32 {
    if values.is_empty() {
        return f32::INFINITY;
    }
    let kept = 1.max((values.len() as f32 * (1.0 - TRIMMED_SHARE)).ceil() as usize).min(values.len());
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted[..kept].iter().sum::<f32>() / kept as f32
}

/// The offsets of the `count` best local minima of `scores` (all of them when there's none).
fn local_minima(scores: &[(i64, f32)], count: usize) -> Vec<i64> {
    let mut minima: Vec<(i64, f32)> = scores
        .iter()
        .enumerate()
        .filter(|(i, (_, score))| {
            let left = if *i > 0 { scores[i - 1].1 } else { f32::INFINITY };
            let right = scores.get(i + 1).map_or(f32::INFINITY, |s| s.1);
            *score <= left && *score <= right
        })
        .map(|(_, s)| *s)
        .collect();
    if minima.is_empty() {
        minima = scores.to_vec();
    }
    minima.sort_by(|a, b| a.1.total_cmp(&b.1));
    minima.into_iter().take(count).map(|(offset, _)| offset).collect()
}
