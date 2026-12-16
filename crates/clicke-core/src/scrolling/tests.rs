//! Scrolling capture: finding the offset between frames and stitching them, on synthetic pages
//! (port of `ScrollStitcherTests.swift`, plus edge cases).

use super::test_support::{FrameExtras, SyntheticDocument, first_different_row, same};
use super::*;
use crate::capture_settings::AutoScrollSpeed;
use crate::image::Bitmap;

const FRAME_HEIGHT: usize = 300;

fn document() -> SyntheticDocument {
    SyntheticDocument::new(400, 2400, 7)
}

fn signature(image: &Bitmap) -> ScrollSignature {
    ScrollSignature::of(image, 40).expect("a signature")
}

fn extras(header: usize, footer: usize) -> FrameExtras {
    FrameExtras { header, footer, ..FrameExtras::default() }
}

fn thumb() -> FrameExtras {
    FrameExtras { thumb: true, ..FrameExtras::default() }
}

fn noisy(noise: usize, seed: u64) -> FrameExtras {
    FrameExtras { noise, seed, ..FrameExtras::default() }
}

// MARK: Matching

#[test]
fn known_offsets_are_found() {
    let document = document();
    for offset in [7i64, 40, 128, 213, -64, -190] {
        let previous = signature(&document.frame(1000, FRAME_HEIGHT));
        let current = signature(&document.frame((1000 + offset) as usize, FRAME_HEIGHT));
        assert_eq!(match_frames(&previous, &current, None).kind, MatchKind::Moved(offset), "offset {offset}");
    }
}

#[test]
fn offsets_survive_noise() {
    let document = document();
    for offset in [24usize, 150] {
        let previous = signature(&document.frame_with(600, FRAME_HEIGHT, noisy(4, 1)));
        let current = signature(&document.frame_with(600 + offset, FRAME_HEIGHT, noisy(4, 2)));
        assert_eq!(match_frames(&previous, &current, None).kind, MatchKind::Moved(offset as i64));
    }
}

#[test]
fn sticky_bands_are_found_and_left_out() {
    let document = document();
    let previous = signature(&document.frame_with(400, FRAME_HEIGHT, extras(44, 30)));
    let current = signature(&document.frame_with(490, FRAME_HEIGHT, extras(44, 30)));
    let found = match_frames(&previous, &current, None);
    assert_eq!(found.kind, MatchKind::Moved(90));
    assert!(found.top_static >= 44);
    assert!(found.bottom_static >= 30);
}

#[test]
fn identical_frames_are_unchanged() {
    let document = document();
    let frame = signature(&document.frame(800, FRAME_HEIGHT));
    assert_eq!(match_frames(&frame, &frame, None).kind, MatchKind::Unchanged);
    let noisy = signature(&document.frame_with(800, FRAME_HEIGHT, noisy(3, 9)));
    assert_eq!(match_frames(&frame, &noisy, None).kind, MatchKind::Unchanged);
}

#[test]
fn frames_without_overlap_are_unmatched() {
    let document = document();
    let previous = signature(&document.frame(0, FRAME_HEIGHT));
    let current = signature(&document.frame(1500, FRAME_HEIGHT));
    assert_eq!(match_frames(&previous, &current, None).kind, MatchKind::Unmatched);
}

#[test]
fn a_change_in_place_is_not_a_scroll() {
    // A caret blinking, a small animation: a thin band changes, nothing moves.
    let document = document();
    let frame = document.frame(700, FRAME_HEIGHT);
    let mut changed = frame.rgba.to_vec();
    for y in 140..150 {
        for x in 100..104 {
            let i = (y * 400 + x) * 4;
            changed[i..i + 3].copy_from_slice(&[0, 0, 0]);
        }
    }
    let changed = Bitmap::new(400, FRAME_HEIGHT as u32, 1.0, changed).unwrap();
    assert_eq!(match_frames(&signature(&frame), &signature(&changed), None).kind, MatchKind::Unchanged);
}

#[test]
fn frames_of_other_sizes_are_never_matched() {
    let document = document();
    let previous = signature(&document.frame(0, FRAME_HEIGHT));
    let current = signature(&document.frame(40, 200));
    assert_eq!(match_frames(&previous, &current, None).kind, MatchKind::Unmatched);
    let tiny = ScrollSignature::new(1, 4, vec![0.0; 4]);
    assert_eq!(match_frames(&tiny, &tiny, None).kind, MatchKind::Unmatched);
}

#[test]
fn tall_frames_use_the_coarse_pass() {
    // 900 rows: rows are averaged by 5 first, then refined.
    let document = document();
    for offset in [37usize, 333] {
        let previous = signature(&document.frame(200, 900));
        let current = signature(&document.frame(200 + offset, 900));
        assert_eq!(match_frames(&previous, &current, Some(30)).kind, MatchKind::Moved(offset as i64));
    }
}

#[test]
fn repetitive_content_prefers_the_expected_movement() {
    // Stripes every 20 rows moved by 45 match at 5, 25, 45, 65…: the movement predicted wins,
    // else the smallest.
    let stripes = |shift: usize| {
        let mut rgba = vec![255u8; 200 * 240 * 4];
        for y in 0..240 {
            if (y + shift) % 20 < 6 {
                for x in 0..200 {
                    let i = (y * 200 + x) * 4;
                    rgba[i..i + 3].copy_from_slice(&[30, 30, 30]);
                }
            }
        }
        Bitmap::new(200, 240, 1.0, rgba).unwrap()
    };
    let previous = ScrollSignature::of(&stripes(0), 0).unwrap();
    let current = ScrollSignature::of(&stripes(45), 0).unwrap();
    assert_eq!(match_frames(&previous, &current, Some(45)).kind, MatchKind::Moved(45));
    // Sharp stripes also match one row off (the trimmed mean ignores the edges).
    let near = |predicted: Option<i64>, expected: i64| match match_frames(&previous, &current, predicted).kind {
        MatchKind::Moved(offset) => (offset - expected).abs() <= 1,
        _ => false,
    };
    assert!(near(Some(66), 65));
    assert!(near(None, 5));
}

#[test]
fn trimmed_means_ignore_the_worst_rows() {
    assert_eq!(trimmed_mean(&[]), f32::INFINITY);
    let mut values = vec![1.0f32; 17];
    values.extend([100.0, 200.0, 300.0]);
    assert_eq!(trimmed_mean(&values), 1.0);
}

// MARK: Stitching

#[test]
fn scrolling_down_rebuilds_the_page() {
    let document = document();
    let mut stitcher = ScrollStitcher::new(30_000, 100, 40);
    let events: Vec<Event> = [0, 0, 120, 260, 260, 390, 530, 640].iter().map(|p| stitcher.add(&document.frame(*p, FRAME_HEIGHT))).collect();
    assert_eq!(events[0], Event::First);
    assert_eq!(events[1], Event::Unchanged);
    assert_eq!(events[2], Event::Grew(120));
    assert_eq!(events[4], Event::Unchanged);
    let result = stitcher.make_image().expect("an image");
    let expected = document.image(0..640 + FRAME_HEIGHT);
    assert_eq!(stitcher.height(), expected.height as usize);
    assert!(same(&result, &expected), "first difference at row {:?}", first_different_row(&result, &expected));
    let preview = stitcher.make_preview().expect("a preview");
    assert_eq!(preview.width(), 100);
    // Each piece is rounded on its own.
    assert!(preview.height().abs_diff(expected.height as usize / 4) <= 3 + preview.pieces.len());
}

#[test]
fn a_sticky_header_and_footer_appear_once() {
    let document = document();
    let mut stitcher = ScrollStitcher::new(30_000, 100, 40);
    let (header, footer) = (40, 24);
    for position in [300, 380, 500, 610] {
        stitcher.add(&document.frame_with(position, FRAME_HEIGHT, extras(header, footer)));
    }
    let result = stitcher.make_image().expect("an image");
    // Header, the page from under the header of the first frame to above the footer of the
    // last one, then the footer.
    let first = document.frame_with(300, FRAME_HEIGHT, extras(header, footer));
    let last = document.frame_with(610, FRAME_HEIGHT, extras(header, footer));
    assert_eq!(result.height as usize, header + (610 + FRAME_HEIGHT - footer) - (300 + header) + footer);
    let h = (FRAME_HEIGHT - footer) as u32;
    assert!(same(&result.cropped([0, 0, 400, h]).unwrap(), &first.cropped([0, 0, 400, h]).unwrap()));
    // The last frame without its header.
    let h = (FRAME_HEIGHT - header) as u32;
    assert!(same(&result.cropped([0, result.height - h, 400, h]).unwrap(), &last.cropped([0, header as u32, 400, h]).unwrap()));
    // The middle is the page itself (no header or footer repeated).
    let middle = result.cropped([0, (FRAME_HEIGHT - footer) as u32, 400, 100]).unwrap();
    let top = 300 + FRAME_HEIGHT - footer;
    assert!(same(&middle, &document.image(top..top + 100)));
}

#[test]
fn scrolling_up_adds_above() {
    let document = document();
    let mut stitcher = ScrollStitcher::new(30_000, 100, 40);
    let events: Vec<Event> = [900, 760, 610, 700].iter().map(|p| stitcher.add(&document.frame(*p, FRAME_HEIGHT))).collect();
    assert_eq!(events, [Event::First, Event::Grew(140), Event::Grew(150), Event::Moved]);
    let result = stitcher.make_image().expect("an image");
    let expected = document.image(610..900 + FRAME_HEIGHT);
    assert!(same(&result, &expected), "first difference at row {:?}", first_different_row(&result, &expected));
}

#[test]
fn too_fast_is_reported_and_recovers_when_scrolling_back() {
    let document = document();
    let mut stitcher = ScrollStitcher::new(30_000, 100, 40);
    assert_eq!(stitcher.add(&document.frame(0, FRAME_HEIGHT)), Event::First);
    assert_eq!(stitcher.add(&document.frame(700, FRAME_HEIGHT)), Event::TooFast);
    assert_eq!(stitcher.add(&document.frame(200, FRAME_HEIGHT)), Event::Grew(200));
    assert!(same(&stitcher.make_image().unwrap(), &document.image(0..200 + FRAME_HEIGHT)));
}

#[test]
fn the_height_is_capped() {
    let document = document();
    let mut stitcher = ScrollStitcher::new(500, 100, 40);
    assert_eq!(stitcher.add(&document.frame(0, FRAME_HEIGHT)), Event::First);
    assert_eq!(stitcher.add(&document.frame(150, FRAME_HEIGHT)), Event::Grew(150));
    assert_eq!(stitcher.add(&document.frame(300, FRAME_HEIGHT)), Event::LimitReached);
    assert_eq!(stitcher.height(), 500);
    assert_eq!(stitcher.add(&document.frame(400, FRAME_HEIGHT)), Event::LimitReached);
    assert_eq!(stitcher.make_image().map(|i| i.height), Some(500));
}

#[test]
fn the_scrollbar_is_cut_off() {
    let document = document();
    let mut stitcher = ScrollStitcher::new(30_000, 100, 40);
    for position in [0, 140, 280, 420] {
        stitcher.add(&document.frame_with(position, FRAME_HEIGHT, thumb()));
    }
    let cropped = stitcher.cropped_right_columns();
    assert!(cropped > 0 && cropped <= 16, "{cropped}");
    let result = stitcher.make_image().expect("an image");
    assert_eq!(result.width as usize, 400 - cropped);
    assert_eq!(result.height as usize, 420 + FRAME_HEIGHT);
    // Without its right edge, the result is the page.
    let page = document.image(0..420 + FRAME_HEIGHT).cropped([0, 0, result.width, result.height]).unwrap();
    assert!(same(&result, &page));
}

#[test]
fn frames_of_another_size_are_ignored() {
    let document = document();
    let mut stitcher = ScrollStitcher::new(30_000, 100, 40);
    stitcher.add(&document.frame(0, FRAME_HEIGHT));
    assert_eq!(stitcher.add(&document.frame(100, 200)), Event::Unchanged);
    assert_eq!(stitcher.add(&document.frame(100, FRAME_HEIGHT)), Event::Grew(100));
}

#[test]
fn a_single_frame_is_the_image() {
    let document = document();
    let mut stitcher = ScrollStitcher::default();
    assert!(!stitcher.has_frames());
    assert!(stitcher.make_image().is_none());
    assert!(stitcher.make_preview().is_none());
    stitcher.add(&document.frame(50, FRAME_HEIGHT));
    assert!(stitcher.has_frames() && !stitcher.has_scrolled());
    assert!(same(&stitcher.make_image().unwrap(), &document.image(50..50 + FRAME_HEIGHT)));
}

// MARK: Preview

/// The pieces of `preview` stacked into one image.
fn stacked(preview: &ScrollPreview) -> Bitmap {
    let pieces: Vec<(&Bitmap, std::ops::Range<usize>)> = preview.pieces.iter().map(|p| (&p.image, 0..p.image.height as usize)).collect();
    compose(&pieces, preview.width(), preview.height(), 1.0).expect("a stack")
}

#[test]
fn the_preview_is_the_result_in_pieces() {
    // At the frames' width, the preview is the result itself.
    let document = document();
    let mut stitcher = ScrollStitcher::new(30_000, 400, 40);
    for position in [300, 420, 540, 660, 780, 900, 1020] {
        stitcher.add(&document.frame_with(position, FRAME_HEIGHT, extras(40, 24)));
    }
    let preview = stitcher.make_preview().expect("a preview");
    let ids: Vec<i64> = preview.pieces.iter().map(|p| p.id).collect();
    let mut sorted = ids.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(ids, sorted);
    assert_eq!((ids.first(), ids.last()), (Some(&i64::MIN), Some(&i64::MAX)));
    assert!(same(&stacked(&preview), &stitcher.make_image().unwrap()));
}

#[test]
fn scrolling_up_adds_pieces_above() {
    let document = document();
    let mut stitcher = ScrollStitcher::new(30_000, 400, 40);
    for position in [1500, 1380, 1260, 1140, 1020] {
        stitcher.add(&document.frame(position, FRAME_HEIGHT));
    }
    let preview = stitcher.make_preview().expect("a preview");
    assert!(preview.pieces.iter().any(|p| p.id < 0 && p.id != i64::MIN));
    assert!(same(&stacked(&preview), &stitcher.make_image().unwrap()));
}

#[test]
fn only_the_pieces_at_the_ends_are_made_again() {
    let document = document();
    let mut stitcher = ScrollStitcher::new(30_000, 400, 40);
    let mut previews = Vec::new();
    for position in (0..=2040).step_by(120) {
        stitcher.add(&document.frame(position, FRAME_HEIGHT));
        previews.push(stitcher.make_preview().expect("a preview"));
    }
    let before = &previews[previews.len() - 2];
    let last = &previews[previews.len() - 1];
    let piece = |preview: &ScrollPreview, id: i64| preview.pieces.iter().find(|p| p.id == id).map(|p| p.image.rgba.clone()).unwrap();
    // Below the first frame, the chunks before the one being filled are finished: the same
    // bitmaps from one preview to the next.
    let mut finished: Vec<i64> = before.pieces.iter().map(|p| p.id).filter(|id| *id > 0 && *id != i64::MAX).collect();
    finished.pop();
    assert!(finished.len() >= 2);
    for id in finished {
        assert!(std::sync::Arc::ptr_eq(&piece(before, id), &piece(last, id)), "chunk {id}");
    }
    // The first frame's piece too.
    assert!(std::sync::Arc::ptr_eq(&piece(before, 0), &piece(last, 0)));
    assert!(last.pieces.iter().all(|p| p.image.height as usize <= PREVIEW_CHUNK_HEIGHT + FRAME_HEIGHT));
    assert!(same(&stacked(last), &stitcher.make_image().unwrap()));
}

#[test]
fn the_preview_is_never_wider_than_the_frames() {
    let document = document();
    let mut stitcher = ScrollStitcher::new(30_000, 1000, 40);
    stitcher.add(&document.frame(0, FRAME_HEIGHT));
    stitcher.add(&document.frame(90, FRAME_HEIGHT));
    let preview = stitcher.make_preview().expect("a preview");
    assert_eq!((preview.width(), preview.height()), (400, 390));
}

#[test]
fn the_preview_leaves_the_scrollbar_out() {
    let document = document();
    let mut stitcher = ScrollStitcher::new(30_000, 400, 40);
    for position in [0, 140, 280, 420] {
        stitcher.add(&document.frame_with(position, FRAME_HEIGHT, thumb()));
    }
    let preview = stitcher.make_preview().expect("a preview");
    assert!(stitcher.cropped_right_columns() > 0);
    assert!(preview.pieces.iter().all(|p| p.image.width as usize == 400 - stitcher.cropped_right_columns()));
}

#[test]
fn scaling_averages_areas() {
    // Two columns, black and white: half as wide is gray.
    let rgba: Vec<u8> = (0..4).flat_map(|i| if i % 2 == 0 { [0, 0, 0, 255] } else { [255, 255, 255, 255] }).collect();
    let image = Bitmap::new(2, 2, 2.0, rgba).unwrap();
    let half = scaled(&image, 1).unwrap();
    assert_eq!((half.width, half.height, half.scale), (1, 1, 1.0));
    assert_eq!(half.pixel(0, 0), [128, 128, 128, 255]);
    assert!(std::sync::Arc::ptr_eq(&scaled(&image, 2).unwrap().rgba, &image.rgba));
}

// MARK: Engine

#[test]
fn the_engine_makes_the_preview_when_asked_and_changed() {
    let document = document();
    let mut engine = StitchingEngine::new(30_000, 100, 40);
    assert!(!engine.has_frames());
    let first = engine.add(&document.frame(0, FRAME_HEIGHT), false);
    assert_eq!(first.event, Event::First);
    assert!(first.preview.is_none());
    let grew = engine.add(&document.frame(120, FRAME_HEIGHT), false);
    assert_eq!(grew.event, Event::Grew(120));
    assert!(grew.preview.is_none());
    // Due now: this frame changed nothing, but the preview catches up with the last ones.
    let due = engine.add(&document.frame(120, FRAME_HEIGHT), true);
    assert_eq!(due.event, Event::Unchanged);
    assert!(due.preview.is_some());
    assert_eq!(due.height, 420);
    // Nothing changed since.
    assert!(engine.add(&document.frame(120, FRAME_HEIGHT), true).preview.is_none());
}

#[test]
fn the_engine_lets_the_frames_go_once_the_image_is_made() {
    let document = document();
    let mut engine = StitchingEngine::new(30_000, 100, 40);
    engine.add(&document.frame(0, FRAME_HEIGHT), true);
    engine.add(&document.frame(150, FRAME_HEIGHT), true);
    assert!(engine.has_frames());
    assert_eq!(engine.finish().map(|i| i.height), Some(450));
    assert!(!engine.has_frames());
    assert!(engine.finish().is_none());
}

#[test]
fn scrollbar_bands_must_touch_the_right_edge() {
    assert_eq!(scrollbar_band(&[30, 31, 32, 33, 34, 35], 40), Some(28..40));
    assert_eq!(scrollbar_band(&[2, 3, 4, 5], 40), None);
    assert_eq!(scrollbar_band(&[38], 40), None);
    assert_eq!(scrollbar_band(&[], 40), None);
}

// MARK: Session rules

#[test]
fn the_shortcut_starts_finishes_or_waits() {
    assert_eq!(decision(false, false, false), StartDecision::Start);
    assert_eq!(decision(false, true, false), StartDecision::FinishCurrent);
    assert_eq!(decision(true, false, false), StartDecision::Ignore);
    assert_eq!(decision(false, false, true), StartDecision::Ignore);
    assert_eq!(decision(false, true, true), StartDecision::FinishCurrent);
}

#[test]
fn auto_scroll_steps_overlap() {
    for speed in [AutoScrollSpeed::Slow, AutoScrollSpeed::Medium, AutoScrollSpeed::Fast] {
        // Consecutive frames must share enough rows to be matched.
        assert!(speed.step_fraction() > 0.0 && speed.step_fraction() <= 0.65);
    }
    assert_eq!(auto_scroll_step(600.0, AutoScrollSpeed::Medium), 270);
    assert_eq!(auto_scroll_step(30.0, AutoScrollSpeed::Slow), 20);
}

#[test]
fn the_panel_goes_beside_the_area() {
    let visible = Rect::new(0.0, 0.0, 1512.0, 945.0);
    let size = Size::new(268.0, 460.0);
    // Room on the right.
    assert_eq!(panel_origin(&Rect::new(200.0, 100.0, 600.0, 700.0), size, &visible), Point::new(816.0, 340.0));
    // Not on the right: on the left.
    assert_eq!(panel_origin(&Rect::new(900.0, 100.0, 500.0, 700.0), size, &visible), Point::new(616.0, 340.0));
    // Nowhere: over the right edge of the screen, kept on it vertically.
    assert_eq!(panel_origin(&Rect::new(100.0, 20.0, 1300.0, 200.0), size, &visible), Point::new(1236.0, 8.0));
}

#[test]
fn panel_messages_and_heights() {
    assert!(PanelState::TooFast.is_warning() && !PanelState::Scrolling.is_warning());
    assert_eq!(PanelState::default().message(), "Scroll down slowly. The image grows as you scroll.");
    assert_eq!(PanelState::LimitReached.symbol(), "arrow.down.to.line");
    assert_eq!(grouped_number(12480, false), "12,480");
    assert_eq!(grouped_number(1_234_567, true), "1\u{202f}234\u{202f}567");
    assert_eq!(grouped_number(980, false), "980");
}
