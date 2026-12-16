//! Reading the capture for the templates (`ScreenshotAnalysis.of`, `CaptureReader.read`): its
//! colors, where the eye goes (Vision's saliency), its text (read once), what's personal on it
//! and its language, then the analysis `clicke_core` makes of them. Blocking: off the UI
//! thread.

use clicke_core::cancel::Cancel;
use clicke_core::image::Bitmap;
use clicke_core::redact::SensitiveTextDetector;
use clicke_core::templates::analysis::Reading;
use clicke_core::templates::palette::ScreenshotPalette;
use clicke_core::templates::{Rect, ScreenshotAnalysis, reader};
use clicke_core::text::TextRecognitionOptions;
use clicke_mac::vision::{self, VisionImage};

/// The analysis of `image` (a layer's visible pixels).
pub fn analyze(image: &Bitmap, cancel: &Cancel) -> ScreenshotAnalysis {
    let palette = ScreenshotPalette::of(image);
    let size = [image.width as f64, image.height as f64];
    let aspect = size[0] / size[1].max(1.0);
    let Some(vision_image) = VisionImage::new(image) else {
        let sheet = reader::read(image, &[], &[], &[], false);
        return ScreenshotAnalysis::of(palette, &Reading::default(), sheet, aspect);
    };
    let salient = |attention: bool| -> Vec<Rect> { vision::salient_parts(&vision_image, attention, cancel).unwrap_or_default().into_iter().map(Rect::from_array).collect() };
    let (attention, objects) = (salient(true), salient(false));
    let document = vision::recognize_text(&vision_image, &TextRecognitionOptions::prose(), cancel).ok();
    let pixel_lines: Vec<(String, Rect)> = document
        .map(|d| d.lines.iter().map(|line| (line.text().to_string(), Rect::new(line.rect.x, line.rect.y, line.rect.w, line.rect.h))).collect())
        .unwrap_or_default();
    let sensitive: Vec<(Rect, bool)> = SensitiveTextDetector::detect(&vision_image, cancel)
        .unwrap_or_default()
        .into_iter()
        .map(|m| (Rect::new(m.rect.x, m.rect.y, m.rect.w, m.rect.h), m.kind.prefers_solid_fill()))
        .collect();
    let words: String = pixel_lines.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join("\n");
    let is_french = clicke_mac::natural_language::dominant_language(&words).is_some_and(|l| l.starts_with("fr"));
    let sheet = reader::read(image, &pixel_lines, &objects, &sensitive, is_french);
    let unit_lines: Vec<(String, Rect)> = pixel_lines.into_iter().map(|(t, r)| (t, r.unit_in(size))).collect();
    ScreenshotAnalysis::of(palette, &Reading { lines: unit_lines, attention, objects }, sheet, aspect)
}
