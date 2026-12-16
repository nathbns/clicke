//! Vision on generated images: text drawn with Core Text, read back on device.

use clicke_core::cancel::Cancel;
use clicke_core::image::Bitmap;
use clicke_core::text::TextRecognitionOptions;

use super::*;

fn render(size: (usize, usize), runs: &[(&str, f64, f64, f64)]) -> Bitmap { crate::text_image::render(size, runs).expect("bitmap") }

#[test]
fn reads_generated_text() {
    let bitmap = render((640, 160), &[("Rapport trimestriel", 20.0, 20.0, 28.0), ("The quick brown fox jumps over the lazy dog.", 20.0, 90.0, 22.0)]);
    let image = VisionImage::new(&bitmap).expect("image");
    let document = match recognize_for_tools(&image, &TextRecognitionOptions::prose(), &Cancel::never()) {
        Ok(document) => document,
        // Some test hosts have no text recognition model: nothing to check there.
        Err(VisionError::Failed(reason)) => return eprintln!("text recognition unavailable: {reason}"),
        Err(VisionError::Cancelled) => unreachable!(),
    };
    let text = document.plain_text();
    assert!(text.contains("Rapport trimestriel"), "read {:?}", text.len());
    assert!(text.contains("quick brown fox"));
    assert_eq!(document.lines.len(), 2);
    // Top-left pixels: the title is above the second line, inside the image.
    assert!(document.lines[0].rect.max_y() <= document.lines[1].rect.min_y());
    assert!(document.lines.iter().all(|l| l.rect.min_x() >= 0.0 && l.rect.max_x() <= 640.0));
}

#[test]
fn word_boxes_follow_the_words() {
    let bitmap = render((480, 80), &[("Bonjour tout le monde", 20.0, 20.0, 30.0)]);
    let image = VisionImage::new(&bitmap).expect("image");
    let Ok(lines) = recognize_text_in(&image, Rect::new(0.0, 0.0, 480.0, 80.0), &TextRecognitionOptions::detection(), &Cancel::never()) else { return };
    let line = lines.first().expect("a line");
    assert!(line.candidates.len() <= 3);
    let words: Vec<&str> = line.words.iter().map(|w| w.string.as_str()).collect();
    assert_eq!(words, ["Bonjour", "tout", "le", "monde"]);
    assert!(line.words.windows(2).all(|w| w[0].rect.min_x() < w[1].rect.min_x()));
}

#[test]
fn cancelled_requests_stop_early() {
    let bitmap = render((200, 60), &[("Annuler", 10.0, 10.0, 20.0)]);
    let image = VisionImage::new(&bitmap).expect("image");
    let cancel = Cancel::new();
    cancel.cancel();
    assert_eq!(recognize_text(&image, &TextRecognitionOptions::prose(), &cancel), Err(VisionError::Cancelled));
}

#[test]
fn blank_images_have_no_codes() {
    let white = Bitmap::new(120, 120, 1.0, vec![255u8; 120 * 120 * 4]).expect("bitmap");
    let image = VisionImage::new(&white).expect("image");
    match codes(&image, &Cancel::never()) {
        Ok(found) => assert!(found.is_empty()),
        Err(VisionError::Failed(reason)) => eprintln!("barcode detection unavailable: {reason}"),
        Err(VisionError::Cancelled) => unreachable!(),
    }
}

#[test]
fn symbology_names() {
    use clicke_core::codes::symbology_name;
    assert_eq!(symbology_name("VNBarcodeSymbologyQR"), "QR Code");
    assert_eq!(symbology_name("VNBarcodeSymbologyEAN13"), "EAN-13");
    assert_eq!(symbology_name("VNBarcodeSymbologyCode39FullASCIIChecksum"), "Code 39");
    assert_eq!(symbology_name("Something new"), "Barcode");
}
