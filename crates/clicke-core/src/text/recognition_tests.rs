//! When the text tools read parts of an image again (pure decisions), and the whole flow on a
//! fake recognizer.

use std::sync::Mutex;

use super::*;

fn line(text: &str, x: f64, y: f64, w: f64, h: f64, confidence: f32) -> TextLine { TextLine::new(text, confidence, Rect::new(x, y, w, h)) }

fn document(size: (f64, f64), lines: Vec<TextLine>) -> TextDocument { TextDocument { image_size: size, lines } }

#[test]
fn confident_covered_text_is_not_read_again() {
    let doc = document((1000.0, 400.0), vec![
        line("Rapport trimestriel", 20.0, 20.0, 400.0, 40.0, 1.0),
        line("Les ventes ont progressé", 20.0, 100.0, 600.0, 30.0, 1.0),
    ]);
    let detected = [Rect::new(22.0, 24.0, 396.0, 34.0), Rect::new(21.0, 102.0, 590.0, 26.0)];
    assert!(ToolTextRecognition::areas_to_reread(&doc, &detected).is_empty());
}

#[test]
fn merged_box_and_missed_lines_become_one_area() {
    // Vision read two lines as one tall, uncertain box; the detector sees both lines.
    let doc = document((1100.0, 400.0), vec![
        line("Rapport trimestriel", 35.0, 35.0, 513.0, 70.0, 1.0),
        line("Le ves ont presse de la pour", 23.0, 128.0, 1056.0, 105.0, 0.3),
    ]);
    let detected = [Rect::new(43.0, 45.0, 485.0, 52.0), Rect::new(42.0, 146.0, 1022.0, 31.0), Rect::new(41.0, 188.0, 854.0, 31.0)];
    let areas = ToolTextRecognition::areas_to_reread(&doc, &detected);
    assert_eq!(areas.len(), 1);
    assert!(areas[0].contains_point(500.0, 160.0) && areas[0].contains_point(500.0, 200.0));
}

#[test]
fn skipped_line_is_read_again() {
    let doc = document((800.0, 300.0), vec![line("Rapport trimestriel", 30.0, 34.0, 372.0, 40.0, 1.0)]);
    let detected = [Rect::new(32.0, 33.0, 364.0, 39.0), Rect::new(32.0, 110.0, 765.0, 24.0)];
    assert_eq!(ToolTextRecognition::areas_to_reread(&doc, &detected), vec![Rect::new(32.0, 110.0, 765.0, 24.0)]);
}

#[test]
fn only_large_images_with_tiny_text_are_tiled() {
    let tiny = document((5120.0, 2880.0), vec![line("a b c", 0.0, 0.0, 100.0, 10.0, 1.0)]);
    let normal = document((5120.0, 2880.0), vec![line("a b c", 0.0, 0.0, 100.0, 24.0, 1.0)]);
    assert!(ToolTextRecognition::needs_tiles(&tiny));
    assert!(!ToolTextRecognition::needs_tiles(&normal));
    assert!(!ToolTextRecognition::needs_tiles(&document((1600.0, 900.0), tiny.lines.clone())));
}

#[test]
fn rereads_are_capped() {
    let lines: Vec<TextLine> = (0..20).map(|i| line("?", 0.0, i as f64 * 100.0, 50.0, 20.0, 0.3)).collect();
    assert_eq!(ToolTextRecognition::areas_to_reread(&document((500.0, 2000.0), lines), &[]).len(), ToolTextRecognition::MAXIMUM_REREADS);
}

#[test]
fn a_reread_must_be_as_confident_and_cover_as_much() {
    let old = line("Le ves", 0.0, 0.0, 100.0, 20.0, 0.5);
    let better = line("Les ventes", 0.0, 0.0, 100.0, 20.0, 1.0);
    let shorter = line("Le", 0.0, 0.0, 30.0, 20.0, 0.5);
    let longer = line("Le ves ont", 0.0, 0.0, 100.0, 20.0, 0.5);
    assert!(ToolTextRecognition::improves(&[&old], std::slice::from_ref(&better)));
    assert!(!ToolTextRecognition::improves(&[&better], std::slice::from_ref(&old)));
    assert!(!ToolTextRecognition::improves(&[&old], std::slice::from_ref(&shorter)));
    assert!(ToolTextRecognition::improves(&[&old], std::slice::from_ref(&longer)));
    assert!(ToolTextRecognition::improves(&[], std::slice::from_ref(&old)), "a missed line is always taken");
}

#[test]
fn crops_that_are_almost_the_whole_image_are_skipped() {
    let bounds = Rect::new(0.0, 0.0, 1000.0, 400.0);
    let crop = ToolTextRecognition::reread_crop(Rect::new(32.0, 110.0, 300.0, 24.0), bounds).unwrap();
    // A 12 px margin above and below, 24 px on the sides, in whole pixels.
    assert_eq!(crop, Rect::new(8.0, 98.0, 348.0, 48.0));
    assert_eq!(ToolTextRecognition::reread_crop(Rect::new(0.0, 0.0, 990.0, 380.0), bounds), None);
}

/// Reads fixed lines; rereads of a crop return `reread` lines (in whole-image pixels).
struct Fake {
    size: (f64, f64),
    first: Vec<TextLine>,
    detected: Vec<Rect>,
    reread: Vec<TextLine>,
    calls: Mutex<Vec<Rect>>,
}

impl TextRecognizer for Fake {
    fn size(&self) -> (f64, f64) { self.size }

    fn recognize(&self, area: Rect, _: &TextRecognitionOptions, cancel: &Cancel) -> Result<Vec<TextLine>, RecognitionError> {
        cancel.check()?;
        self.calls.lock().unwrap().push(area);
        let whole = Rect::new(0.0, 0.0, self.size.0, self.size.1);
        Ok(if area == whole { self.first.clone() } else { self.reread.iter().filter(|l| area.contains_point(l.rect.mid_x(), l.rect.mid_y())).cloned().collect() })
    }

    fn text_rectangles(&self, _: &Cancel) -> Result<Vec<Rect>, RecognitionError> { Ok(self.detected.clone()) }
}

#[test]
fn a_skipped_line_is_added_in_reading_order() {
    let fake = Fake {
        size: (800.0, 300.0),
        first: vec![line("Rapport trimestriel", 30.0, 34.0, 372.0, 40.0, 1.0)],
        detected: vec![Rect::new(32.0, 33.0, 364.0, 39.0), Rect::new(32.0, 110.0, 400.0, 24.0)],
        reread: vec![line("Les ventes ont progressé", 32.0, 110.0, 400.0, 24.0, 1.0)],
        calls: Mutex::new(Vec::new()),
    };
    let doc = ToolTextRecognition::recognize(&fake, &TextRecognitionOptions::prose(), &Cancel::never()).unwrap();
    assert_eq!(doc.plain_text(), "Rapport trimestriel\nLes ventes ont progressé");
    assert_eq!(fake.calls.lock().unwrap().len(), 2, "one pass, then one reread");
}

#[test]
fn cancelling_stops_the_recognition() {
    let fake = Fake { size: (800.0, 300.0), first: Vec::new(), detected: Vec::new(), reread: Vec::new(), calls: Mutex::new(Vec::new()) };
    let cancel = Cancel::new();
    cancel.cancel();
    assert_eq!(ToolTextRecognition::recognize(&fake, &TextRecognitionOptions::prose(), &cancel), Err(RecognitionError::Cancelled));
}
