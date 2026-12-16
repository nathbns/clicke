//! Several detectors on one image, with its text recognized once (`SensitiveContent.swift`):
//! the detector interface, the free core detector, scanning and merging of proposals.

use std::thread::ScopedJoinHandle;

use crate::cancel::{Cancel, Cancelled};
use crate::text::recognition::{RecognitionError, TextRecognizer};
use crate::text::{RecognitionTiling, Rect, TextDocument, TextRecognitionOptions};

use super::detector::{SensitiveTextDetector, SensitiveTextMatch, Tiling};
use super::kind::{RedactionKind, RedactionProposal};

/// Why a detector couldn't check an image. Descriptions never contain recognized text.
#[derive(Clone, Debug, PartialEq)]
pub enum DetectionError {
    Cancelled,
    /// A platform service failed (Vision, data detectors…).
    Failed(String),
    /// The custom rules couldn't check the image (they fail closed).
    CustomRules(crate::privacy::rules::CustomRuleFailure),
}

impl From<Cancelled> for DetectionError {
    fn from(_: Cancelled) -> Self { DetectionError::Cancelled }
}

impl From<RecognitionError> for DetectionError {
    fn from(error: RecognitionError) -> Self {
        match error {
            RecognitionError::Cancelled => DetectionError::Cancelled,
            RecognitionError::Failed(reason) => DetectionError::Failed(reason),
        }
    }
}

impl std::fmt::Display for DetectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DetectionError::Cancelled => f.write_str("cancelled"),
            DetectionError::Failed(reason) => write!(f, "detection failed: {reason}"),
            DetectionError::CustomRules(failure) => f.write_str(&failure.description()),
        }
    }
}

impl std::error::Error for DetectionError {}

/// Finds content to redact in an image `I` (the platform's image, which also reads its text).
/// Implementations are blocking, run off the main thread and never log what they find.
pub trait SensitiveContentDetecting<I: ?Sized>: Sync {
    /// Stable identifier ("core.text", "pro.faces"…).
    fn id(&self) -> &str;

    /// The paid feature that unlocks this detector (`"pro.smartRedaction"`), `None` when free.
    fn required_feature(&self) -> Option<&str> { None }

    /// Whether `detect` reads the text. Image-only detectors (faces, codes) return `false`, so
    /// they run while the text is being recognized.
    fn uses_text(&self) -> bool { true }

    /// Whether the scanner reads the text with Clické 2.0's own recognition for this detector
    /// (`CoreSensitiveTextDetector::uses_own_recognition`).
    fn uses_own_recognition(&self) -> bool { false }

    /// - `text`: the image's text when the caller already recognized it (detection options).
    fn detect(&self, image: &I, text: Option<&TextDocument>, cancel: &Cancel) -> Result<Vec<RedactionProposal>, DetectionError>;
}

/// The free detector shipped with Clické 2.0 (emails, phone numbers, cards, keys…). Without
/// text it recognizes the image itself as Clické 2.0 did; with text it matches the same
/// patterns on the given lines (all their candidates).
#[derive(Clone, Copy, Debug)]
pub struct CoreSensitiveTextDetector {
    /// Whether the scanner reads the image with Clické 2.0's recognition and shares that text
    /// with the other detectors, so a scan finds at least what "Find Sensitive Text" finds. Off
    /// when the text comes from the scanner's recognizer instead (tests with known text).
    pub uses_own_recognition: bool,
}

impl Default for CoreSensitiveTextDetector {
    fn default() -> Self { CoreSensitiveTextDetector { uses_own_recognition: true } }
}

impl CoreSensitiveTextDetector {
    pub const IDENTIFIER: &'static str = "core.text";

    /// The proposals of Clické 2.0's matches.
    pub fn proposals(matches: &[SensitiveTextMatch]) -> Vec<RedactionProposal> {
        matches
            .iter()
            .map(|m| RedactionProposal {
                matched_text: m.texts.first().cloned(),
                other_readings: m.texts.iter().skip(1).cloned().collect(),
                ..RedactionProposal::new(RedactionKind::from(m.kind), m.rect).with_detector(Self::IDENTIFIER)
            })
            .collect()
    }
}

impl<I: TextRecognizer> SensitiveContentDetecting<I> for CoreSensitiveTextDetector {
    fn id(&self) -> &str { Self::IDENTIFIER }

    fn uses_own_recognition(&self) -> bool { self.uses_own_recognition }

    fn detect(&self, image: &I, text: Option<&TextDocument>, cancel: &Cancel) -> Result<Vec<RedactionProposal>, DetectionError> {
        let matches = match text {
            Some(text) => {
                cancel.check()?;
                SensitiveTextDetector::matches(text)
            }
            None => SensitiveTextDetector::detect(image, cancel)?,
        };
        Ok(Self::proposals(&matches))
    }
}

/// What a scan found.
#[derive(Clone, Debug, PartialEq)]
pub struct SensitiveContentScan {
    /// Merged proposals of every detector, in reading order.
    pub proposals: Vec<RedactionProposal>,
    /// The text recognized for the detectors (detection options), if any detector needed it.
    pub text: Option<TextDocument>,
}

/// How thoroughly an image is read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SensitiveContentScanOptions {
    /// Reads a large image in tiles only when its text is small, instead of always: quicker, for
    /// a check of every new capture, but small text a whole-image pass misreads can be missed.
    pub tiles_only_small_text: bool,
}

impl SensitiveContentScanOptions {
    /// Everything "Find Sensitive Text" reads.
    pub const FULL: SensitiveContentScanOptions = SensitiveContentScanOptions { tiles_only_small_text: false };
    /// A quicker check.
    pub const QUICK: SensitiveContentScanOptions = SensitiveContentScanOptions { tiles_only_small_text: true };
}

/// Runs several detectors on one image, recognizing its text only once.
pub struct SensitiveContentScanner;

type Handle<'scope> = ScopedJoinHandle<'scope, Result<Vec<RedactionProposal>, DetectionError>>;

impl SensitiveContentScanner {
    /// Recognizes the text (unless `known_text` is given) and runs every detector on it, image-only
    /// detectors in parallel with text recognition. Blocking.
    ///
    /// With a core detector using its own recognition, the text is read once the way Clické 2.0
    /// reads it: the core detector gets exactly the areas "Find Sensitive Text" finds (and also
    /// matches the shared lines), and the other detectors read the same text. Otherwise `image`
    /// reads it with the detection options.
    ///
    /// Any detector failing fails the whole scan (the first in detector order): a partial result
    /// could hide nothing where the user expects something hidden.
    pub fn scan<I: TextRecognizer>(
        image: &I,
        detectors: &[&dyn SensitiveContentDetecting<I>],
        known_text: Option<TextDocument>,
        options: SensitiveContentScanOptions,
        cancel: &Cancel,
    ) -> Result<SensitiveContentScan, DetectionError> {
        let needs_text = detectors.iter().any(|d| d.uses_text());
        let core = detectors.iter().position(|d| d.uses_own_recognition());

        std::thread::scope(|scope| {
            let mut handles: Vec<(usize, Handle<'_>)> = Vec::new();
            for (index, detector) in detectors.iter().enumerate().filter(|(_, d)| !d.uses_text()) {
                let detector = *detector;
                handles.push((index, scope.spawn(move || detector.detect(image, None, cancel))));
            }

            let mut found: Vec<(usize, Result<Vec<RedactionProposal>, DetectionError>)> = Vec::new();
            let mut text = known_text;
            let read: Result<(), DetectionError> = (|| {
                if let Some(core) = core {
                    let tiling = if options.tiles_only_small_text { Tiling::WhenTextIsSmall } else { Tiling::Always };
                    let recognition = SensitiveTextDetector::recognize(image, tiling, text.is_none(), cancel)?;
                    if text.is_none() {
                        text = recognition.document;
                    }
                    // Ordered with the core detector's results on the shared lines.
                    found.push((core, Ok(CoreSensitiveTextDetector::proposals(&recognition.matches))));
                } else if needs_text && text.is_none() {
                    text = Some(SensitiveContentScanner::recognize(image, options, cancel)?);
                }
                Ok(())
            })();
            if let Err(error) = read {
                join_all(handles);
                return Err(error);
            }

            // The text detectors borrow the text: they run in a scope of their own.
            let shared = text.as_ref();
            let text_results: Vec<(usize, Result<Vec<RedactionProposal>, DetectionError>)> = std::thread::scope(|inner| {
                let text_handles: Vec<_> = detectors
                    .iter()
                    .enumerate()
                    .filter(|(_, d)| d.uses_text())
                    .map(|(index, detector)| {
                        let detector = *detector;
                        (index, inner.spawn(move || detector.detect(image, shared, cancel)))
                    })
                    .collect();
                text_handles.into_iter().map(|(index, handle)| (index, handle.join().unwrap_or_else(|_| Err(stopped())))).collect()
            });
            found.extend(text_results);
            for (index, handle) in handles {
                found.push((index, handle.join().unwrap_or_else(|_| Err(stopped()))));
            }
            // Detector order sets the priority when merging (the core detector first).
            found.sort_by_key(|(index, _)| *index);
            let mut ordered = Vec::new();
            for (_, result) in found {
                ordered.extend(result?);
            }
            Ok(SensitiveContentScan { proposals: SensitiveContentScanner::merged(ordered), text })
        })
    }

    /// The text of `image` for detection: with tiles, or (quick) whole first and with tiles only
    /// when its text is small.
    fn recognize<I: TextRecognizer>(image: &I, options: SensitiveContentScanOptions, cancel: &Cancel) -> Result<TextDocument, RecognitionError> {
        let size = image.size();
        let whole = Rect::new(0.0, 0.0, size.0, size.1);
        let detection = TextRecognitionOptions::detection();
        if !options.tiles_only_small_text {
            return Ok(TextDocument { image_size: size, lines: image.recognize(whole, &detection, cancel)? });
        }
        let once = TextRecognitionOptions { tiles_large_images: false, ..detection.clone() };
        let lines = image.recognize(whole, &once, cancel)?;
        if !RecognitionTiling::needs_tiles(&lines, size) {
            return Ok(TextDocument { image_size: size, lines });
        }
        cancel.check()?;
        Ok(TextDocument { image_size: size, lines: image.recognize(whole, &detection, cancel)? })
    }

    /// Merges proposals found more than once (by several detectors or readings):
    /// - proposals of the same kind that overlap by half are combined into their union;
    /// - a proposal almost entirely inside another one (of any kind) is absorbed by it.
    ///
    /// Merged proposals keep every reading and the strictest fill. Earlier proposals win.
    pub fn merged(proposals: Vec<RedactionProposal>) -> Vec<RedactionProposal> {
        let mut result: Vec<RedactionProposal> = Vec::new();
        for proposal in proposals {
            let mut current = proposal;
            // A union can reach more proposals, so repeat until nothing overlaps.
            while let Some(index) = result.iter().position(|kept| should_merge(kept, &current)) {
                current = combine(result.remove(index), current);
            }
            result.push(current);
        }
        result.sort_by(|a, b| (a.rect.min_y(), a.rect.min_x()).partial_cmp(&(b.rect.min_y(), b.rect.min_x())).unwrap_or(std::cmp::Ordering::Equal));
        result
    }

    /// The detectors the user may use: free ones, and paid ones whose feature `is_unlocked` accepts.
    pub fn unlocked<'a, I: ?Sized>(
        detectors: &[&'a dyn SensitiveContentDetecting<I>],
        is_unlocked: impl Fn(&str) -> bool,
    ) -> Vec<&'a dyn SensitiveContentDetecting<I>> {
        detectors.iter().copied().filter(|d| d.required_feature().is_none_or(&is_unlocked)).collect()
    }

    /// The paid feature that would unlock more detectors, if some are locked.
    pub fn locked_feature<'a, I: ?Sized>(detectors: &[&'a dyn SensitiveContentDetecting<I>], is_unlocked: impl Fn(&str) -> bool) -> Option<&'a str> {
        detectors.iter().filter_map(|d| d.required_feature()).find(|f| !is_unlocked(f))
    }
}

/// A detector thread that panicked.
fn stopped() -> DetectionError { DetectionError::Failed("a detector stopped unexpectedly".into()) }

fn join_all(handles: Vec<(usize, Handle<'_>)>) {
    for (_, handle) in handles {
        let _ = handle.join();
    }
}

fn should_merge(a: &RedactionProposal, b: &RedactionProposal) -> bool {
    let Some(intersection) = a.rect.intersection(&b.rect) else { return false };
    let shared = intersection.width() * intersection.height();
    let smaller = (a.rect.width() * a.rect.height()).min(b.rect.width() * b.rect.height());
    if smaller <= 0.0 {
        return false;
    }
    let ratio = shared / smaller;
    if a.kind == b.kind { ratio >= 0.5 } else { ratio >= 0.9 }
}

/// `kept` (found first) combined with `other`. Across kinds, the larger area names the result.
fn combine(kept: RedactionProposal, other: RedactionProposal) -> RedactionProposal {
    let keeps_kind = kept.kind == other.kind || kept.rect.area() >= other.rect.area();
    let is_secret = kept.needs_solid_fill() || other.needs_solid_fill();
    let rect = kept.rect.union(&other.rect);
    let confidence = kept.confidence.max(other.confidence);
    let (primary, secondary) = if keeps_kind { (kept, other) } else { (other, kept) };
    let mut readings = primary.readings();
    for reading in secondary.readings() {
        if !readings.contains(&reading) {
            readings.push(reading);
        }
    }
    let mut readings = readings.into_iter();
    RedactionProposal {
        kind: primary.kind,
        rect,
        confidence,
        matched_text: readings.next(),
        other_readings: readings.collect(),
        is_secret: is_secret && !primary.kind.needs_solid_fill(),
        detector_id: primary.detector_id,
    }
}

#[cfg(test)]
#[path = "scan_tests.rs"]
mod tests;
