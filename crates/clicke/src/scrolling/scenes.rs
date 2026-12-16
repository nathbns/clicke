//! Headless scenes of a scrolling capture (`--window scrolling-panel --scene …`,
//! `--window scrolling-frame`): the panel fed by the real stitching engine with demo frames (the
//! made-up web page, scrolled), and the area's frame.

use clicke_core::image::Bitmap;
use clicke_core::scrolling::{PanelState, ScrollPreview, StitchingEngine};
use clicke_core::selection::Rect;
use rune::{App, OverlaySpec};

use super::frame::{self, FrameOverlay};
use super::panel::{self, PREVIEW_WIDTH, PanelOverlay};
use crate::app::Clicke;
use crate::capture::demo;

type Scene = (&'static str, fn(&mut PanelOverlay));

const SCENES: &[Scene] = &[
    ("waiting", waiting),
    ("scrolling", scrolling),
    ("auto-scrolling", auto_scrolling),
    ("too-fast", too_fast),
    ("needs-accessibility", needs_accessibility),
    ("limit", limit),
];

pub(crate) fn register_scenes(app: &mut App<Clicke>) {
    if !rune::is_headless() {
        return;
    }
    let mut state = PanelOverlay::new(None);
    scrolling(&mut state);
    let spec: OverlaySpec<PanelOverlay> = panel::spec(None).scenes(SCENES).max_native_materials(4);
    app.overlay(spec, state);

    let display = demo::DISPLAY;
    let area = Rect::new(160.0, 260.0, 600.0, 460.0);
    let frame_state = FrameOverlay { area, size: (display.frame.width, display.frame.height), high_contrast: false };
    app.overlay(OverlaySpec::new("scrolling-frame", (display.frame.width as f32, display.frame.height as f32), frame::view), frame_state);
}

/// A made-up web page at 2x: a sticky bar on top, then headlines, paragraphs of varied lines
/// and pictures, all in plain shapes.
struct DemoPage {
    width: usize,
    rgba: Vec<u8>,
}

/// The page's sticky bar, in pixels: in every frame, stitched once.
const BAR: usize = 88;

impl DemoPage {
    fn new(width: usize, height: usize) -> DemoPage {
        let mut page = DemoPage { width, rgba: [255u8, 255, 255, 255].repeat(width * height) };
        let mut seed = 7u32;
        let mut random = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f64 / (1u32 << 24) as f64
        };
        let mut y = BAR + 48;
        let mut block = 0;
        while y + 40 < height {
            match block % 3 {
                0 => {
                    let w = (width as f64 * (0.45 + 0.35 * random())) as usize;
                    page.fill(64, y, w, 26, [40, 40, 46], None);
                    y += 26 + 28;
                }
                1 => {
                    for _ in 0..(3 + (random() * 4.0) as usize) {
                        let w = ((width - 128) as f64 * (0.55 + 0.45 * random())) as usize;
                        page.fill(64, y, w, 14, [200, 200, 206], None);
                        y += 30;
                    }
                    y += 26;
                }
                _ => {
                    let h = 180 + (random() * 120.0) as usize;
                    let hue = random();
                    let top = [(90.0 + 120.0 * hue) as u8, (140.0 - 40.0 * hue) as u8, (210.0 - 90.0 * hue) as u8];
                    page.fill(64, y, width - 128, h, top, Some([250, 200, 150]));
                    y += h + 36;
                }
            }
            block += 1;
        }
        let h = page.rgba.len() / 4 / width;
        page.fill(0, 0, width, BAR, [242, 242, 245], None);
        page.fill(48, 30, 180, 28, [0, 122, 255], None);
        page.fill(width - 248, 34, 200, 20, [205, 205, 210], None);
        page.fill(0, BAR - 2, width, 2, [220, 220, 225], None);
        debug_assert_eq!(h, height);
        page
    }

    /// Fills a rectangle, with a vertical gradient to `bottom` if given.
    fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, top: [u8; 3], bottom: Option<[u8; 3]>) {
        let height = self.rgba.len() / 4 / self.width;
        for row in y..(y + h).min(height) {
            let t = (row - y) as f64 / h.max(1) as f64;
            let color: Vec<u8> = match bottom {
                Some(b) => (0..3).map(|i| (top[i] as f64 + (b[i] as f64 - top[i] as f64) * t) as u8).collect(),
                None => top.to_vec(),
            };
            for column in x..(x + w).min(self.width) {
                let i = (row * self.width + column) * 4;
                self.rgba[i..i + 3].copy_from_slice(&color);
            }
        }
    }

    /// The window on the page at `y` (the bar staying on top), `height` pixels tall.
    fn frame(&self, y: usize, height: usize) -> Option<Bitmap> {
        let row = self.width * 4;
        let mut rgba = self.rgba[..BAR * row].to_vec();
        rgba.extend_from_slice(self.rgba.get((y + BAR) * row..(y + height) * row)?);
        Bitmap::new(self.width as u32, height as u32, 2.0, rgba)
    }
}

/// Frames of the demo page, 300 points tall, scrolled 130 points at a time.
fn demo_frames() -> Vec<Bitmap> {
    let page = DemoPage::new(800, 2400);
    (0..6).filter_map(|i| page.frame(i * 260, 600)).collect()
}

/// What the engine shows after the demo frames.
fn demo_preview() -> (ScrollPreview, usize) {
    let mut engine = StitchingEngine::new(clicke_core::scrolling::MAXIMUM_HEIGHT, (PREVIEW_WIDTH * 2.0) as usize, 40);
    let mut last = (ScrollPreview::default(), 0);
    for frame in demo_frames() {
        let progress = engine.add(&frame, true);
        if let Some(preview) = progress.preview {
            last = (preview, progress.height);
        }
    }
    last
}

fn with_preview(p: &mut PanelOverlay, state: PanelState, auto_scrolling: bool) {
    let (preview, height) = demo_preview();
    p.set_preview(&preview);
    p.set_status(state, height, auto_scrolling);
}

/// Before the first frame: a spinner.
fn waiting(p: &mut PanelOverlay) {
    *p = PanelOverlay::new(None);
}

/// Scrolled by hand: the image so far and its height.
fn scrolling(p: &mut PanelOverlay) {
    with_preview(p, PanelState::Scrolling, false);
}

fn auto_scrolling(p: &mut PanelOverlay) {
    with_preview(p, PanelState::AutoScrolling, true);
}

fn too_fast(p: &mut PanelOverlay) {
    with_preview(p, PanelState::TooFast, false);
}

/// Auto-Scroll without the Accessibility permission.
fn needs_accessibility(p: &mut PanelOverlay) {
    with_preview(p, PanelState::NeedsAccessibility, false);
}

fn limit(p: &mut PanelOverlay) {
    with_preview(p, PanelState::LimitReached, false);
}
