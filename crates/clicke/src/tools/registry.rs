//! The tools of this build and what runs them. Later waves add theirs here (a descriptor in
//! `clicke_core::tools` and a runner below).

use clicke_core::cancel::Cancel;
use clicke_core::image::Bitmap;
use clicke_core::text::TextRecognitionOptions;
use clicke_core::text::paragraphs::TextParagraphs;
use clicke_core::tools::{self, ToolDescriptor};
use clicke_mac::vision::{self, VisionImage};
use rune::Tx;

use super::results::{Outcome, ToolError, capture_text_result};
use crate::app::Clicke;
use crate::i18n::tr;

/// Runs a tool on an image, off the UI thread. Blocking; checks `cancel` between steps.
pub type Runner = fn(&Bitmap, &Cancel) -> Result<Outcome, ToolError>;

/// Starts a tool that takes no image (a scrolling capture), on the UI thread.
pub type Starter = fn(&mut Clicke, &mut Tx);

/// Shows a tool's image itself, on the UI thread (a pin). The `bool`: the image was just
/// captured for it.
pub type Presenter = fn(&mut Clicke, Bitmap, bool, &mut Tx);

/// The tools of this build, in menu order.
pub fn descriptors() -> Vec<ToolDescriptor> { tools::descriptors() }

pub fn descriptor(id: &str) -> Option<ToolDescriptor> { descriptors().into_iter().find(|d| d.id == id) }

pub fn runner(id: &str) -> Option<Runner> {
    match id {
        "text.capture" => Some(capture_text),
        "text.scanCodes" => Some(super::codes::scan),
        _ => None,
    }
}

pub fn starter(id: &str) -> Option<Starter> {
    match id {
        "capture.scrolling" => Some(crate::scrolling::start_or_finish),
        "capture.previousArea" => Some(crate::capture::capture_previous_area),
        _ => None,
    }
}

pub fn presenter(id: &str) -> Option<Presenter> {
    match id {
        "pin.image" => Some(crate::pin::present),
        "annotate.image" => Some(crate::annotate::present),
        _ => None,
    }
}

/// Capture Text: the text of the image as paragraphs, copied right away. Reads columns before
/// moving right, joins wrapped lines and keeps lists and short lines as shown. Everything runs on
/// this Mac; recognized text is never logged.
pub fn capture_text(image: &Bitmap, cancel: &Cancel) -> Result<Outcome, ToolError> {
    let image = VisionImage::new(image).ok_or(ToolError::Unexpected)?;
    let document = vision::recognize_for_tools(&image, &TextRecognitionOptions::prose(), cancel)?;
    cancel.check().map_err(|_| ToolError::Cancelled)?;
    capture_text_result(&TextParagraphs::of(&document)).map(Outcome::Text).ok_or_else(|| ToolError::NothingFound(tr("No Text Found")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_text_reads_a_generated_page() {
        let runs = [
            ("Rapport trimestriel", 40.0, 30.0, 30.0),
            ("Les ventes ont progressé ce trimestre,", 40.0, 90.0, 22.0),
            ("portées par la nouvelle gamme.", 40.0, 122.0, 22.0),
        ];
        let image = clicke_mac::text_image::render((820, 180), &runs).expect("an image");
        let result = match capture_text(&image, &Cancel::never()) {
            Ok(Outcome::Text(result)) => result,
            // Some test hosts have no text recognition model.
            Err(ToolError::Unexpected) => return eprintln!("text recognition unavailable"),
            other => panic!("unexpected {other:?}"),
        };
        assert!(result.copies_immediately);
        assert!(result.primary.text.contains("Rapport trimestriel"));
        // The two lines of the sentence are one paragraph; "Lines as Shown" keeps them apart.
        assert!(result.primary.text.contains("trimestre, portées"), "{:?}", result.primary.text.len());
        assert!(result.alternatives.iter().any(|a| a.text.contains("trimestre,\nportées")));
    }

    #[test]
    fn a_blank_image_has_no_text_and_no_code() {
        let image = clicke_mac::text_image::render((200, 100), &[]).expect("an image");
        match capture_text(&image, &Cancel::never()) {
            Err(ToolError::NothingFound(message)) => assert_eq!(message, "No Text Found"),
            Err(ToolError::Unexpected) => {}
            other => panic!("unexpected {other:?}"),
        }
        match super::super::codes::scan(&image, &Cancel::never()) {
            Err(ToolError::NothingFound(message)) => assert_eq!(message, "No Code Found"),
            Err(ToolError::Unexpected) => {}
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn a_cancelled_run_reports_cancelled() {
        let image = clicke_mac::text_image::render((200, 60), &[("Annuler", 10.0, 10.0, 20.0)]).expect("an image");
        let cancel = Cancel::new();
        cancel.cancel();
        assert_eq!(capture_text(&image, &cancel), Err(ToolError::Cancelled));
    }

    #[test]
    fn every_tool_has_a_runner() {
        for d in descriptors() {
            assert!(runner(d.id).is_some() || starter(d.id).is_some() || presenter(d.id).is_some(), "{}", d.id);
        }
        assert!(runner("text.translate").is_none());
    }
}
