//! The frames of a scrolling capture (the capture part of `ScrollingCapture.swift`): one area of
//! a display grabbed again and again, without any of Clické's windows (the frame around the area
//! and the side panel stay out of every frame), kept in memory.
//!
//! A grabber is made and used on one thread (the capture loop's): ScreenCaptureKit objects
//! aren't shared between threads.

use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use clicke_core::image::Bitmap;
use clicke_core::selection::{DisplayGeometry, Rect, space};
use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSError};
use objc2_screen_capture_kit::{
    SCContentFilter, SCRunningApplication, SCScreenshotConfiguration, SCScreenshotDynamicRange, SCScreenshotManager, SCScreenshotOutput, SCWindow,
};

use crate::capture::{CaptureError, TIMEOUT, error_text, info, shareable_content};
use crate::{imageio, workspace};

/// Grabs `rect` of a display, as often as asked.
pub struct AreaGrabber {
    filter: Retained<SCContentFilter>,
    /// Made once: every frame has the same size and source.
    configuration: Retained<SCScreenshotConfiguration>,
    scale: f64,
}

impl AreaGrabber {
    /// A grabber for `rect` (global AppKit coordinates, on `display`). Blocks while
    /// ScreenCaptureKit lists what can be captured (fails without the Screen Recording
    /// permission).
    pub fn new(rect: &Rect, display: &DisplayGeometry) -> Result<AreaGrabber, CaptureError> {
        let content = shareable_content(TIMEOUT)?;
        let own = workspace::own_pid();
        // SAFETY: reading the snapshot's lists and building a filter from its own objects.
        let filter = unsafe {
            let shown = content.0.displays().iter().find(|d| d.displayID() == display.display_id).ok_or(CaptureError::DisplayNotFound)?;
            let clicke: Vec<Retained<SCRunningApplication>> = content.0.applications().iter().filter(|a| a.processID() == own).collect();
            let none: Retained<NSArray<SCWindow>> = NSArray::new();
            SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
                SCContentFilter::alloc(),
                &shown,
                &NSArray::from_retained_slice(&clicke),
                &none,
            )
        };
        let (_, scale) = info(&filter);
        let area = rect.intersection(&display.frame).filter(|a| !a.is_empty()).ok_or(CaptureError::DisplayNotFound)?;
        let local = space::display_local_rect(&area, display);
        // SAFETY: a fresh configuration, set before its first use.
        let configuration = unsafe {
            let configuration = SCScreenshotConfiguration::new();
            configuration.setShowsCursor(false);
            configuration.setDynamicRange(SCScreenshotDynamicRange::SDR);
            configuration.setWidth((area.width * scale).round().max(1.0) as isize);
            configuration.setHeight((area.height * scale).round().max(1.0) as isize);
            configuration.setSourceRect(CGRect::new(CGPoint::new(local.x, local.y), CGSize::new(local.width, local.height)));
            configuration
        };
        Ok(AreaGrabber { filter, configuration, scale })
    }

    /// Pixels per point of the frames.
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// The area as it is on screen now. Blocks until ScreenCaptureKit answers (`timeout` at
    /// most).
    pub fn grab(&self, timeout: Duration) -> Result<Bitmap, CaptureError> {
        let (tx, rx) = mpsc::channel::<Result<Bitmap, CaptureError>>();
        let scale = self.scale;
        let block = RcBlock::new(move |output: *mut SCScreenshotOutput, error: *mut NSError| {
            // SAFETY: a valid `SCScreenshotOutput` for the duration of the call, or null.
            let image = unsafe { output.as_ref() }.and_then(|o| unsafe { o.sdrImage() });
            let result = match image {
                Some(image) => imageio::from_cg_image(&image, scale).ok_or_else(|| CaptureError::NoImage("undecodable".into())),
                None => Err(CaptureError::NoImage(error_text(error))),
            };
            let _ = tx.send(result);
        });
        // SAFETY: the filter, configuration and block are retained by ScreenCaptureKit for the
        // duration of the capture; neither is changed after it's made.
        unsafe {
            SCScreenshotManager::captureScreenshotWithFilter_configuration_completionHandler(&self.filter, &self.configuration, Some(&block));
        }
        rx.recv_timeout(timeout).map_err(|_| CaptureError::TimedOut)?
    }
}
