//! Screen captures with ScreenCaptureKit (port of `ScreenGrabber.swift`) and the system's
//! `screencapture` (port of `ScreenCapturer.swift`), returned as bitmaps in memory.
//!
//! Every capture is at the display's native pixel density, without the cursor. Clické's own
//! overlays are excluded explicitly (their window numbers): a window's sharing type alone isn't
//! honored by every capture path. Everything here blocks: call it off the main thread.

use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use clicke_core::image::Bitmap;
use clicke_core::selection::{DisplayGeometry, Rect, space};
use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, CGInterpolationQuality, kCGColorSpaceSRGB};
use objc2_foundation::{NSArray, NSError};
use objc2_screen_capture_kit::{
    SCContentFilter, SCScreenshotConfiguration, SCScreenshotDynamicRange, SCScreenshotManager, SCScreenshotOutput, SCShareableContent,
    SCWindow,
};

use crate::imageio;

/// Why a capture failed.
#[derive(Clone, Debug, PartialEq)]
pub enum CaptureError {
    /// ScreenCaptureKit gave nothing to capture: usually the Screen Recording permission is
    /// missing.
    NoContent(String),
    DisplayNotFound,
    WindowNotFound,
    /// ScreenCaptureKit returned no image.
    NoImage(String),
    TimedOut,
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CaptureError::NoContent(why) => write!(f, "nothing to capture: {why}"),
            CaptureError::DisplayNotFound => f.write_str("the display isn’t available"),
            CaptureError::WindowNotFound => f.write_str("the window isn’t available"),
            CaptureError::NoImage(why) => write!(f, "ScreenCaptureKit returned no image: {why}"),
            CaptureError::TimedOut => f.write_str("the capture timed out"),
        }
    }
}

impl std::error::Error for CaptureError {}

/// How long a capture may take before it's given up.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(5);

/// The windows and displays that can be captured right now.
pub(crate) struct Content(pub(crate) Retained<SCShareableContent>);

// SAFETY: `SCShareableContent` is an immutable snapshot (`Sendable` in Swift); it's only read.
unsafe impl Send for Content {}

pub(crate) fn error_text(error: *mut NSError) -> String {
    // SAFETY: ScreenCaptureKit passes a valid `NSError` or null.
    unsafe { error.as_ref() }.map_or_else(|| "unknown error".into(), |e| e.localizedDescription().to_string())
}

pub(crate) fn shareable_content(timeout: Duration) -> Result<Content, CaptureError> {
    let (tx, rx) = mpsc::channel::<Result<Content, CaptureError>>();
    let block = RcBlock::new(move |content: *mut SCShareableContent, error: *mut NSError| {
        // SAFETY: a valid `SCShareableContent` (retained here, as the block returns) or null.
        let result = match unsafe { Retained::retain(content) } {
            Some(content) => Ok(Content(content)),
            None => Err(CaptureError::NoContent(error_text(error))),
        };
        let _ = tx.send(result);
    });
    // SAFETY: the block lives as long as ScreenCaptureKit keeps it (it's reference counted).
    unsafe { SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(false, true, &block) };
    rx.recv_timeout(timeout).map_err(|_| CaptureError::TimedOut)?
}

/// A filter for the whole display without `excluded` windows (Clické's overlays).
fn display_filter(content: &Content, display_id: u32, excluded: &[u32]) -> Result<Retained<SCContentFilter>, CaptureError> {
    // SAFETY: reading the snapshot's lists and building a filter from its own objects.
    unsafe {
        let display = content.0.displays().iter().find(|d| d.displayID() == display_id).ok_or(CaptureError::DisplayNotFound)?;
        let windows: Vec<Retained<SCWindow>> = content.0.windows().iter().filter(|w| excluded.contains(&w.windowID())).collect();
        Ok(SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), &display, &NSArray::from_retained_slice(&windows)))
    }
}

/// A screenshot of `filter`: `size` in pixels (sourceRect in display-local points if any),
/// tagged with `scale` pixels per point. The result arrives on `tx`.
fn start(filter: &SCContentFilter, size: (f64, f64), source: Option<CGRect>, ignores_shadows: bool, scale: f64, tx: mpsc::Sender<Result<Bitmap, CaptureError>>) {
    let block = RcBlock::new(move |output: *mut SCScreenshotOutput, error: *mut NSError| {
        // SAFETY: a valid `SCScreenshotOutput` for the duration of the call, or null.
        let image = unsafe { output.as_ref() }.and_then(|o| unsafe { o.sdrImage() });
        let result = match image {
            Some(image) => imageio::from_cg_image(&image, scale).ok_or_else(|| CaptureError::NoImage("undecodable".into())),
            None => Err(CaptureError::NoImage(error_text(error))),
        };
        let _ = tx.send(result);
    });
    // SAFETY: a fresh configuration set before use; the filter and block are retained by
    // ScreenCaptureKit for the duration of the capture.
    unsafe {
        let configuration = SCScreenshotConfiguration::new();
        configuration.setShowsCursor(false);
        configuration.setDynamicRange(SCScreenshotDynamicRange::SDR);
        configuration.setIgnoreShadows(ignores_shadows);
        configuration.setWidth(size.0.round().max(1.0) as isize);
        configuration.setHeight(size.1.round().max(1.0) as isize);
        if let Some(source) = source {
            configuration.setSourceRect(source);
        }
        SCScreenshotManager::captureScreenshotWithFilter_configuration_completionHandler(filter, &configuration, Some(&block));
    }
}

fn wait(rx: &mpsc::Receiver<Result<Bitmap, CaptureError>>, timeout: Duration) -> Result<Bitmap, CaptureError> {
    rx.recv_timeout(timeout).map_err(|_| CaptureError::TimedOut)?
}

/// The filter's content size in points and its pixels per point.
pub(crate) fn info(filter: &SCContentFilter) -> (CGRect, f64) {
    // SAFETY: a valid filter.
    let info = unsafe { SCShareableContent::infoForFilter(filter) };
    // SAFETY: plain property reads.
    unsafe { (info.contentRect(), f64::from(info.pointPixelScale())) }
}

/// The whole display, as it is now, without `excluded` windows.
pub fn capture_display(display_id: u32, excluded: &[u32]) -> Result<Bitmap, CaptureError> {
    capture_displays(&[display_id], excluded, TIMEOUT).into_iter().next().map(|(_, b)| b).ok_or(CaptureError::DisplayNotFound)
}

/// Every display in `ids` at once (the frozen screen while selecting), given up after
/// `timeout`: the ones that came back, in no particular order.
pub fn capture_displays(ids: &[u32], excluded: &[u32], timeout: Duration) -> Vec<(u32, Bitmap)> {
    let deadline = std::time::Instant::now() + timeout;
    let Ok(content) = shareable_content(timeout) else { return Vec::new() };
    let pending: Vec<(u32, mpsc::Receiver<_>)> = ids
        .iter()
        .filter_map(|&id| {
            let filter = display_filter(&content, id, excluded).ok()?;
            let (rect, scale) = info(&filter);
            let (tx, rx) = mpsc::channel();
            start(&filter, (rect.size.width * scale, rect.size.height * scale), None, false, scale, tx);
            Some((id, rx))
        })
        .collect();
    pending
        .into_iter()
        .filter_map(|(id, rx)| {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            wait(&rx, left).ok().map(|bitmap| (id, bitmap))
        })
        .collect()
}

/// `rect` (global AppKit coordinates, on `display`) as it is on screen now.
pub fn capture_area(rect: &Rect, display: &DisplayGeometry, excluded: &[u32]) -> Result<Bitmap, CaptureError> {
    let content = shareable_content(TIMEOUT)?;
    let filter = display_filter(&content, display.display_id, excluded)?;
    let (_, scale) = info(&filter);
    let area = rect.intersection(&display.frame).filter(|a| !a.is_empty()).ok_or(CaptureError::DisplayNotFound)?;
    let local = space::display_local_rect(&area, display);
    let source = CGRect::new(CGPoint::new(local.x, local.y), CGSize::new(local.width, local.height));
    let (tx, rx) = mpsc::channel();
    start(&filter, (area.width * scale, area.height * scale), Some(source), false, scale, tx);
    wait(&rx, TIMEOUT)
}

/// The window alone, as `screencapture -o -w` does: its own pixels even when covered,
/// transparent around its rounded corners, no shadow.
pub fn capture_window(window_id: u32) -> Result<Bitmap, CaptureError> {
    let content = shareable_content(TIMEOUT)?;
    // SAFETY: reading the snapshot's windows and filtering one of them.
    let filter = unsafe {
        let window = content.0.windows().iter().find(|w| w.windowID() == window_id).ok_or(CaptureError::WindowNotFound)?;
        SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &window)
    };
    let (rect, scale) = info(&filter);
    let (tx, rx) = mpsc::channel();
    start(&filter, (rect.size.width * scale, rect.size.height * scale), None, true, scale, tx);
    wait(&rx, TIMEOUT)
}

/// `bitmap` scaled down so its longest side is at most `max_pixels` (the preview's thumbnail),
/// or a copy when it's already small enough. Its scale keeps its size in points.
pub fn thumbnail(bitmap: &Bitmap, max_pixels: u32) -> Option<Bitmap> {
    let longest = bitmap.width.max(bitmap.height);
    if longest <= max_pixels {
        return Some(bitmap.clone());
    }
    let ratio = f64::from(max_pixels) / f64::from(longest);
    let w = ((f64::from(bitmap.width) * ratio).round() as usize).max(1);
    let h = ((f64::from(bitmap.height) * ratio).round() as usize).max(1);
    let image = imageio::to_cg_image(bitmap)?;
    let mut pixels = vec![0u8; w * h * 4];
    // SAFETY: valid static name.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    // SAFETY: `pixels` holds w*h*4 bytes, outlives the context, rows are w*4 bytes.
    let ctx = unsafe {
        CGBitmapContextCreate(pixels.as_mut_ptr().cast(), w, h, 8, w * 4, Some(&space), CGImageAlphaInfo::PremultipliedLast.0)
    }?;
    CGContext::set_interpolation_quality(Some(&ctx), CGInterpolationQuality::High);
    let bounds = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64));
    CGContext::draw_image(Some(&ctx), bounds, Some(&image));
    drop(ctx);
    for px in pixels.as_chunks_mut::<4>().0 {
        let a = u32::from(px[3]);
        if a != 0 && a != 255 {
            for c in &mut px[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Bitmap::new(w as u32, h as u32, bitmap.scale * ratio, pixels)
}

/// The system's own interactive capture (`screencapture -i`), when Clické's selection is
/// turned off in Settings: an area (or a window with `window`), without sound. `Ok(None)` when
/// the user cancelled. Blocks until the user is done.
pub fn system_interactive(window: bool) -> Result<Option<Bitmap>, String> {
    let folder = crate::capture::temporary_folder("Captures").map_err(|e| e.to_string())?;
    let path = folder.join(format!("{}.png", unique_name()));
    let mut command = std::process::Command::new("/usr/sbin/screencapture");
    command.args(["-x", "-t", "png", "-i"]);
    if window {
        command.args(["-w", "-o"]);
    } else {
        command.arg("-o");
    }
    let output = command.arg(&path).output().map_err(|e| e.to_string())?;
    let bytes = std::fs::read(&path).ok();
    let _ = std::fs::remove_file(&path);
    match bytes {
        Some(bytes) => imageio::decode(&bytes).map(Some).map_err(|e| e.to_string()),
        None if !output.status.success() && !output.stderr.is_empty() => Err(String::from_utf8_lossy(&output.stderr).trim().to_string()),
        None => Ok(None),
    }
}

/// A name nobody else uses in the temporary folders.
pub fn unique_name() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("{}-{nanos:x}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

/// `$TMPDIR/<bundle id>/<name>`, private to the user (port of `CaptureTemporaryStorage`):
/// `Captures` for `screencapture`'s files, `Drag` for files dragged out of a preview.
pub fn temporary_folder(name: &str) -> std::io::Result<std::path::PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let root = std::env::temp_dir().join(crate::prefs::domain());
    let folder = root.join(name);
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder)?;
    for dir in [&root, &folder] {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(folder)
}

/// Writes `bytes` as `file_name` in a folder of its own under `Drag` (the receiving app gets the
/// file name it expects), after removing folders handed out over an hour ago.
pub fn write_drag_file(bytes: &[u8], file_name: &str) -> std::io::Result<std::path::PathBuf> {
    let parent = temporary_folder("Drag")?;
    remove_stale(&parent, Duration::from_secs(60 * 60));
    let folder = parent.join(unique_name());
    std::fs::create_dir(&folder)?;
    let path = folder.join(clicke_core::capture::safe_file_name(file_name));
    std::fs::write(&path, bytes)?;
    Ok(path)
}

fn remove_stale(parent: &std::path::Path, lifetime: Duration) {
    let Ok(entries) = std::fs::read_dir(parent) else { return };
    for entry in entries.flatten() {
        let old = entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|age| age > lifetime));
        if old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Removes every temporary capture file (at launch and quit).
pub fn remove_temporary_files() {
    let root = std::env::temp_dir().join(crate::prefs::domain());
    for name in ["Captures", "Drag", "Handoff"] {
        let _ = std::fs::remove_dir_all(root.join(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnails_keep_the_point_size() {
        let bitmap = Bitmap::new(1000, 500, 2.0, vec![200; 1000 * 500 * 4]).expect("bitmap");
        let small = thumbnail(&bitmap, 640).expect("thumbnail");
        assert_eq!((small.width, small.height), (640, 320));
        assert_eq!(small.point_size(), bitmap.point_size());
        let tiny = Bitmap::new(10, 10, 1.0, vec![0; 400]).expect("bitmap");
        assert_eq!(thumbnail(&tiny, 640).map(|t| t.width), Some(10));
    }

    /// Captures the main display into memory (never written anywhere) when Clické's test
    /// binary may record the screen; skipped otherwise.
    #[test]
    fn captures_the_main_display_in_memory() {
        if !crate::permission::is_granted() {
            eprintln!("skipped: no Screen Recording permission");
            return;
        }
        let id = objc2_core_graphics::CGMainDisplayID();
        let Some(display) = crate::displays::all().into_iter().find(|d| d.id == id) else { return };
        let bitmap = capture_display(id, &[]).expect("capture");
        assert_eq!(bitmap.width, (display.frame.width * display.scale).round() as u32);
        assert_eq!(bitmap.height, (display.frame.height * display.scale).round() as u32);
    }
}
