//! The stitcher with its preview bookkeeping (port of `ScrollStitchingEngine`): frames go in as
//! they're captured, progress (and the preview, when asked for and it changed) comes out. The app
//! runs it on its capture thread.

use super::preview::ScrollPreview;
use super::stitcher::{Event, ScrollStitcher};
use crate::image::Bitmap;

/// What the app shows after a frame.
#[derive(Clone, Debug)]
pub struct Progress {
    pub event: Event,
    /// Height of the result, in pixels.
    pub height: usize,
    /// The preview, when it was asked for and the result changed since the last one.
    pub preview: Option<ScrollPreview>,
    pub has_scrolled: bool,
}

pub struct StitchingEngine {
    stitcher: ScrollStitcher,
    /// The result changed since the last preview was made.
    preview_is_stale: bool,
}

impl StitchingEngine {
    pub fn new(maximum_height: usize, preview_width: usize, scrollbar_zone: usize) -> StitchingEngine {
        StitchingEngine { stitcher: ScrollStitcher::new(maximum_height, preview_width, scrollbar_zone), preview_is_stale: false }
    }

    /// Adds a frame. `wants_preview`: whether to make the preview if the result changed (since
    /// the last one, not only with this frame): the caller decides how often it's shown.
    pub fn add(&mut self, frame: &Bitmap, wants_preview: bool) -> Progress {
        let event = self.stitcher.add(frame);
        if matches!(event, Event::First | Event::Grew(_) | Event::LimitReached) {
            self.preview_is_stale = true;
        }
        let mut preview = None;
        if wants_preview && self.preview_is_stale {
            preview = self.stitcher.make_preview();
            self.preview_is_stale = false;
        }
        Progress { event, height: self.stitcher.height(), preview, has_scrolled: self.stitcher.has_scrolled() }
    }

    /// Whether a frame was captured at all.
    pub fn has_frames(&self) -> bool {
        self.stitcher.has_frames()
    }

    /// The full-resolution result. The frames are let go of right after (the image is all that's
    /// needed from here on), so the engine is empty again.
    pub fn finish(&mut self) -> Option<Bitmap> {
        let image = self.stitcher.make_image();
        let (height, width, zone) = (self.stitcher.maximum_height, self.stitcher.preview_width, self.stitcher.scrollbar_zone);
        self.stitcher = ScrollStitcher::new(height, width, zone);
        self.preview_is_stale = false;
        image
    }
}
