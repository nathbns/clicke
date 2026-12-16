//! Vision, on device: text recognition, text rectangles, QR codes and barcodes, faces.
//!
//! Every request goes through one runner: at most [`MAXIMUM_CONCURRENT_REQUESTS`] Vision requests
//! run at once app-wide (Vision is memory-bound and gains nothing from more); the others wait,
//! cancellably, for their turn. A model the Neural Engine refuses (some unsigned or test builds)
//! runs again on the CPU. Blocking: call from a worker thread. Recognized text and code payloads
//! are never logged.

use std::sync::{Condvar, Mutex};
use std::time::Duration;

use clicke_core::cancel::Cancel;
use clicke_core::codes::ScannedCode;
use clicke_core::image::Bitmap;
use clicke_core::text::recognition::{RecognitionError, TextRecognizer, ToolTextRecognition};
use clicke_core::text::{RecognitionTiling, RecognizedText, Rect, TextDocument, TextLayout, TextLine, TextRecognitionOptions, TextWord};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, ClassType};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGImage;
use objc2_core_ml::{MLCPUComputeDevice, MLComputeDeviceProtocol};
use objc2_foundation::{NSArray, NSDictionary, NSRange, NSString};
use objc2_vision::{
    VNDetectBarcodesRequest, VNDetectFaceRectanglesRequest, VNDetectTextRectanglesRequest, VNGenerateAttentionBasedSaliencyImageRequest,
    VNGenerateObjectnessBasedSaliencyImageRequest, VNImageOption, VNImageRequestHandler, VNRecognizeTextRequest, VNRecognizedText, VNRequest,
    VNRequestTextRecognitionLevel, VNSaliencyImageObservation,
};

use crate::imageio;

/// Errors of Vision requests: `Cancelled`, or `Failed` with a description that never contains
/// recognized text.
pub type VisionError = RecognitionError;

/// Requests performed at once, app-wide.
pub const MAXIMUM_CONCURRENT_REQUESTS: usize = 2;

/// Recognition passes (whole image and tiles) started at once by one recognition; the runner
/// still caps the requests actually running.
const MAXIMUM_CONCURRENT_PASSES: usize = 3;

/// An image ready for Vision. Cheap to share between threads.
pub struct VisionImage {
    image: CFRetained<CGImage>,
    bitmap: Bitmap,
}

impl VisionImage {
    /// `None` when the bitmap can't be turned into a CGImage.
    pub fn new(bitmap: &Bitmap) -> Option<VisionImage> {
        Some(VisionImage { image: imageio::to_cg_image(bitmap)?, bitmap: bitmap.clone() })
    }

    /// Pixels (width, height).
    pub fn size(&self) -> (f64, f64) { (self.bitmap.width as f64, self.bitmap.height as f64) }

    fn whole(&self) -> Rect { Rect::new(0.0, 0.0, self.bitmap.width as f64, self.bitmap.height as f64) }

    /// The pixels of `area` (whole-image pixels, top-left origin; the CGImage space), or `None`
    /// when the area misses the image.
    fn pixels(&self, area: Rect) -> Option<CFRetained<CGImage>> {
        if area == self.whole() {
            return Some(self.image.clone());
        }
        let rect = CGRect { origin: CGPoint { x: area.x, y: area.y }, size: CGSize { width: area.w, height: area.h } };
        CGImage::with_image_in_rect(Some(&self.image), rect)
    }

    /// The image scaled up `factor` times, nearest neighbour (keeps the modules of a code sharp).
    fn upscaled(&self, factor: u32) -> Option<VisionImage> {
        let (w, h) = (self.bitmap.width, self.bitmap.height);
        let (nw, nh) = (w.checked_mul(factor)?, h.checked_mul(factor)?);
        let mut out = vec![0u8; nw as usize * nh as usize * 4];
        let src = &self.bitmap.rgba;
        for (y, row) in out.chunks_exact_mut(nw as usize * 4).enumerate() {
            let sy = y / factor as usize;
            for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let s = (sy * w as usize + x / factor as usize) * 4;
                px.copy_from_slice(&src[s..s + 4]);
            }
        }
        VisionImage::new(&Bitmap::new(nw, nh, self.bitmap.scale * factor as f64, out)?)
    }
}

// MARK: - Runner

/// A counting semaphore whose waits end when the work is cancelled.
struct Slots {
    available: Mutex<usize>,
    freed: Condvar,
}

static SLOTS: Slots = Slots { available: Mutex::new(MAXIMUM_CONCURRENT_REQUESTS), freed: Condvar::new() };

/// A slot, given back when dropped.
struct Slot;

impl Drop for Slot {
    fn drop(&mut self) {
        let mut available = SLOTS.available.lock().unwrap_or_else(|e| e.into_inner());
        *available += 1;
        drop(available);
        SLOTS.freed.notify_one();
    }
}

fn acquire(cancel: &Cancel) -> Result<Slot, VisionError> {
    let mut available = SLOTS.available.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        cancel.check()?;
        if *available > 0 {
            *available -= 1;
            return Ok(Slot);
        }
        available = SLOTS.freed.wait_timeout(available, Duration::from_millis(50)).unwrap_or_else(|e| e.into_inner()).0;
    }
}

/// Performs `request` on `pixels`; its results are then on the request.
fn perform(request: &VNRequest, pixels: &CGImage, cancel: &Cancel) -> Result<(), VisionError> {
    cancel.check()?;
    let _slot = acquire(cancel)?;
    let run = || {
        autoreleasepool(|_| {
            let options: Retained<NSDictionary<VNImageOption, AnyObject>> = NSDictionary::new();
            // SAFETY: a valid CGImage and an empty options dictionary of the declared types.
            let handler = unsafe { VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), pixels, &options) };
            handler.performRequests_error(&NSArray::from_slice(&[request])).map_err(|e| e.localizedDescription().to_string())
        })
    };
    match run() {
        Ok(()) => {}
        Err(_) if cancel.is_cancelled() => return Err(VisionError::Cancelled),
        // The Neural Engine can refuse a model (some unsigned or test builds): use the CPU.
        Err(error) => {
            if !use_cpu(request) {
                return Err(VisionError::Failed(error));
            }
            run().map_err(VisionError::Failed)?;
        }
    }
    cancel.check()?;
    Ok(())
}

/// Assigns the CPU to every compute stage of `request` that supports it. `false` when there's
/// nothing to change (the request already ran on the CPU).
fn use_cpu(request: &VNRequest) -> bool {
    // SAFETY: plain property reads and writes on a live request, from the thread performing it.
    unsafe {
        let Ok(stages) = request.supportedComputeStageDevicesAndReturnError() else { return false };
        let mut changed = false;
        for stage in stages.allKeys() {
            let Some(devices) = stages.objectForKey(&stage) else { continue };
            let Some(cpu) = devices.iter().find(|d| is_cpu(d)) else { continue };
            let current = request.computeDeviceForComputeStage(&stage);
            if current.as_deref().is_some_and(is_cpu) {
                continue;
            }
            request.setComputeDevice_forComputeStage(Some(&cpu), &stage);
            changed = true;
        }
        changed
    }
}

fn is_cpu(device: &ProtocolObject<dyn MLComputeDeviceProtocol>) -> bool {
    device.isKindOfClass(MLCPUComputeDevice::class())
}

fn rect_of(box_: CGRect) -> [f64; 4] { [box_.origin.x, box_.origin.y, box_.size.width, box_.size.height] }

// MARK: - Text

fn text_request(options: &TextRecognitionOptions) -> Retained<VNRecognizeTextRequest> {
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    request.setUsesLanguageCorrection(options.uses_language_correction());
    if options.languages.is_empty() {
        request.setAutomaticallyDetectsLanguage(true);
    } else {
        let languages: Vec<Retained<NSString>> = options.languages.iter().map(|l| NSString::from_str(l)).collect();
        request.setRecognitionLanguages(&NSArray::from_retained_slice(&languages));
    }
    request
}

/// One pass on `area` (pixels of the whole image); the lines come in whole-image pixels. An area
/// outside the image gives none.
pub fn recognize_text_in(image: &VisionImage, area: Rect, options: &TextRecognitionOptions, cancel: &Cancel) -> Result<Vec<TextLine>, VisionError> {
    let Some(pixels) = image.pixels(area) else { return Ok(Vec::new()) };
    let request = text_request(options);
    perform(&request, &pixels, cancel)?;
    let count = options.candidates_per_line.clamp(1, 3);
    let lines = autoreleasepool(|_| {
        let Some(results) = request.results() else { return Vec::new() };
        results
            .iter()
            .filter_map(|observation| {
                let candidates = observation.topCandidates(count);
                let best = candidates.firstObject()?;
                // SAFETY: a plain property read of a result.
                let box_ = unsafe { observation.boundingBox() };
                let mut line = TextLine {
                    candidates: candidates.iter().map(|c| RecognizedText { string: c.string().to_string(), confidence: c.confidence() }).collect(),
                    rect: RecognitionTiling::pixel_rect_from_normalized(rect_of(box_), area),
                    words: Vec::new(),
                };
                if options.includes_word_boxes {
                    line.words = words(&best, area);
                }
                Some(line)
            })
            .collect()
    });
    Ok(lines)
}

/// Boxes of the whitespace-separated words of `candidate`.
fn words(candidate: &VNRecognizedText, area: Rect) -> Vec<TextWord> {
    let string = candidate.string().to_string();
    let mut words = Vec::new();
    // Character offsets in UTF-16, as NSRange counts them.
    let mut utf16 = 0usize;
    let mut current: Option<(usize, String)> = None;
    let flush = |start: usize, end: usize, word: String, words: &mut Vec<TextWord>| {
        // SAFETY: the range lies inside the candidate's string (UTF-16 offsets).
        if let Ok(observation) = unsafe { candidate.boundingBoxForRange_error(NSRange::new(start, end - start)) } {
            // SAFETY: a plain property read.
            let box_ = unsafe { observation.boundingBox() };
            words.push(TextWord { string: word, rect: RecognitionTiling::pixel_rect_from_normalized(rect_of(box_), area) });
        }
    };
    for ch in string.chars() {
        if ch.is_whitespace() {
            if let Some((start, word)) = current.take() {
                flush(start, utf16, word, &mut words);
            }
        } else {
            current.get_or_insert_with(|| (utf16, String::new())).1.push(ch);
        }
        utf16 += ch.len_utf16();
    }
    if let Some((start, word)) = current.take() {
        flush(start, utf16, word, &mut words);
    }
    words
}

/// The text of `image` (VisionTextRecognizer): the whole image, plus overlapping tiles for large
/// images when `options.tiles_large_images`; lines found twice are kept once, in reading order.
pub fn recognize_text(image: &VisionImage, options: &TextRecognitionOptions, cancel: &Cancel) -> Result<TextDocument, VisionError> {
    Ok(TextDocument { image_size: image.size(), lines: TextRecognizer::recognize(image, image.whole(), options, cancel)? })
}

/// The text tools' recognition (Capture Text): one pass, tiles only for tiny text, then the
/// uncertain or missed areas read again (see `ToolTextRecognition`).
pub fn recognize_for_tools(image: &VisionImage, options: &TextRecognitionOptions, cancel: &Cancel) -> Result<TextDocument, VisionError> {
    ToolTextRecognition::recognize(image, options, cancel)
}

impl TextRecognizer for VisionImage {
    fn size(&self) -> (f64, f64) { VisionImage::size(self) }

    fn recognize(&self, area: Rect, options: &TextRecognitionOptions, cancel: &Cancel) -> Result<Vec<TextLine>, VisionError> {
        let areas = if options.tiles_large_images {
            RecognitionTiling::areas((area.width(), area.height())).into_iter().map(|a| a.offset(area.min_x(), area.min_y())).collect()
        } else {
            vec![area]
        };
        let lines = in_parallel(&areas, |a| recognize_text_in(self, *a, options, cancel))?;
        Ok(TextLayout::reading_order(TextLayout::deduplicated(lines.into_iter().flatten().collect())))
    }

    fn text_rectangles(&self, cancel: &Cancel) -> Result<Vec<Rect>, VisionError> { text_rectangles(self, cancel) }
}

/// Runs `work` on each item, a few at a time, results in the items' order. Stops at the first
/// error.
fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> Result<R, VisionError> + Sync) -> Result<Vec<R>, VisionError> {
    if items.len() <= 1 {
        return items.iter().map(&work).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: Mutex<Vec<Option<Result<R, VisionError>>>> = Mutex::new((0..items.len()).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..MAXIMUM_CONCURRENT_PASSES.min(items.len()) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(item) = items.get(i) else { break };
                    let result = work(item);
                    let failed = result.is_err();
                    results.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(result);
                    if failed {
                        // The others stop at their next item.
                        next.store(items.len(), std::sync::atomic::Ordering::Relaxed);
                        break;
                    }
                }
            });
        }
    });
    let results = results.into_inner().unwrap_or_else(|e| e.into_inner());
    if let Some(error) = results.iter().find_map(|r| r.as_ref().and_then(|r| r.as_ref().err())) {
        return Err(error.clone());
    }
    Ok(results.into_iter().flatten().filter_map(Result::ok).collect())
}

/// Text rectangles from Vision's text detector (pixels, top-left origin). Takes 2–25 ms.
pub fn text_rectangles(image: &VisionImage, cancel: &Cancel) -> Result<Vec<Rect>, VisionError> {
    // SAFETY: a plain initializer.
    let request = unsafe { VNDetectTextRectanglesRequest::new() };
    perform(&request, &image.image, cancel)?;
    let whole = image.whole();
    Ok(autoreleasepool(|_| {
        // SAFETY: plain property reads of the results.
        unsafe { request.results() }.map_or_else(Vec::new, |results| {
            results.iter().map(|o| RecognitionTiling::pixel_rect_from_normalized(rect_of(unsafe { o.boundingBox() }), whole)).collect()
        })
    }))
}

// MARK: - Saliency

/// The salient parts of the image (the templates' focus): where attention goes (`attention`),
/// or objects. The most salient first, 0…1 from the image's top left.
pub fn salient_parts(image: &VisionImage, attention: bool, cancel: &Cancel) -> Result<Vec<[f64; 4]>, VisionError> {
    let observations = |results: Option<Retained<NSArray<VNSaliencyImageObservation>>>| -> Vec<(f32, [f64; 4])> {
        let Some(observation) = results.and_then(|r| r.firstObject()) else { return Vec::new() };
        // SAFETY: plain property reads of a result.
        let objects = unsafe { observation.salientObjects() };
        objects.map_or_else(Vec::new, |objects| {
            objects
                .iter()
                .map(|o| {
                    // SAFETY: as above.
                    let (b, confidence) = unsafe { (rect_of(o.boundingBox()), o.confidence()) };
                    // Vision's origin is at the bottom left.
                    (confidence, [b[0], 1.0 - b[1] - b[3], b[2], b[3]])
                })
                .collect()
        })
    };
    let mut parts = if attention {
        // SAFETY: a plain initializer.
        let request = unsafe { VNGenerateAttentionBasedSaliencyImageRequest::new() };
        perform(&request, &image.image, cancel)?;
        // SAFETY: the results of a performed request.
        autoreleasepool(|_| observations(unsafe { request.results() }))
    } else {
        // SAFETY: a plain initializer.
        let request = unsafe { VNGenerateObjectnessBasedSaliencyImageRequest::new() };
        perform(&request, &image.image, cancel)?;
        // SAFETY: the results of a performed request.
        autoreleasepool(|_| observations(unsafe { request.results() }))
    };
    parts.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(parts.into_iter().map(|(_, r)| r).collect())
}

// MARK: - Faces

/// Faces in `area` (whole-image pixels), as rectangles and confidences only: no landmarks.
pub fn faces_in(image: &VisionImage, area: Rect, cancel: &Cancel) -> Result<Vec<(Rect, f32)>, VisionError> {
    let Some(pixels) = image.pixels(area) else { return Ok(Vec::new()) };
    // SAFETY: a plain initializer.
    let request = unsafe { VNDetectFaceRectanglesRequest::new() };
    perform(&request, &pixels, cancel)?;
    Ok(autoreleasepool(|_| {
        // SAFETY: plain property reads of the results.
        unsafe { request.results() }.map_or_else(Vec::new, |results| {
            results.iter().map(|o| unsafe { (RecognitionTiling::pixel_rect_from_normalized(rect_of(o.boundingBox()), area), o.confidence()) }).collect()
        })
    }))
}

// MARK: - Codes

/// The codes of `area` of `image` (whole-image pixels), or of the whole image.
fn detect_codes(image: &VisionImage, area: Rect, cancel: &Cancel) -> Result<Vec<ScannedCode>, VisionError> {
    let Some(pixels) = image.pixels(area) else { return Ok(Vec::new()) };
    // SAFETY: a plain initializer, then the request's own supported symbologies.
    let request = unsafe { VNDetectBarcodesRequest::new() };
    // SAFETY: as above.
    if let Ok(all) = unsafe { request.supportedSymbologiesAndReturnError() } {
        // SAFETY: symbologies the request reported itself.
        unsafe { request.setSymbologies(&all) };
    }
    perform(&request, &pixels, cancel)?;
    Ok(autoreleasepool(|_| {
        // SAFETY: plain property reads of the results.
        unsafe { request.results() }.map_or_else(Vec::new, |results| {
            results
                .iter()
                .map(|o| unsafe {
                    ScannedCode {
                        symbology: clicke_core::codes::symbology_name(&o.symbology().to_string()).to_string(),
                        payload: o.payloadStringValue().map(|p| p.to_string()).unwrap_or_default(),
                        rect: RecognitionTiling::pixel_rect_from_normalized(rect_of(o.boundingBox()), area),
                        confidence: o.confidence(),
                    }
                })
                .collect()
        })
    }))
}

/// Every code of `image`, top to bottom, including copies of the same code and codes that hold
/// only binary data (empty payload): what redaction hides. Large images are also read in
/// overlapping tiles (small codes on a full Retina screen); when nothing is found, small or blurry
/// codes are tried again at twice the size.
pub fn all_codes(image: &VisionImage, cancel: &Cancel) -> Result<Vec<ScannedCode>, VisionError> {
    let mut codes: Vec<ScannedCode> = Vec::new();
    for area in RecognitionTiling::areas(image.size()) {
        cancel.check()?;
        // A code read in the whole image and again in a tile is the same code.
        for code in detect_codes(image, area, cancel)? {
            if !codes.iter().any(|c| c.payload == code.payload && c.rect.intersects(&code.rect)) {
                codes.push(code);
            }
        }
    }
    let (w, h) = image.size();
    if codes.is_empty() && w.max(h) <= 2400.0 && let Some(larger) = image.upscaled(2) {
        cancel.check()?;
        codes = detect_codes(&larger, larger.whole(), cancel)?
            .into_iter()
            .map(|mut c| {
                c.rect = c.rect.scaled(0.5);
                c
            })
            .collect();
    }
    codes.sort_by(|a, b| a.rect.min_y().total_cmp(&b.rect.min_y()).then(a.rect.min_x().total_cmp(&b.rect.min_x())));
    Ok(codes)
}

/// The codes with text, top to bottom, each text once (Scan QR Code).
pub fn codes(image: &VisionImage, cancel: &Cancel) -> Result<Vec<ScannedCode>, VisionError> {
    let mut seen = std::collections::HashSet::new();
    Ok(all_codes(image, cancel)?.into_iter().filter(|c| !c.payload.is_empty() && seen.insert(c.payload.clone())).collect())
}

/// Loads the barcode model, whose first use otherwise takes 1.1–1.6 s. Call at idle, off the UI
/// thread.
pub fn prewarm_barcodes() {
    let Some(white) = Bitmap::new(64, 64, 1.0, vec![255u8; 64 * 64 * 4]) else { return };
    if let Some(image) = VisionImage::new(&white) {
        let _ = detect_codes(&image, image.whole(), &Cancel::never());
    }
}

#[cfg(test)]
#[path = "vision_tests.rs"]
mod tests;
