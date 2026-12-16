//! Headless scenes of a pin (`--window pin --scene …`), with a part of the made-up desktop as its
//! image.

use clicke_core::image::Bitmap;
use clicke_core::selection::Rect;
use rune::{App, OverlaySpec};

use super::window::{PinWindow, SHADOW_MARGIN, view};
use crate::app::Clicke;
use crate::capture::demo;

type Scene = (&'static str, fn(&mut PinWindow));

const SCENES: &[Scene] = &[("pin", pin), ("hovered", hovered), ("compact", compact), ("zoomed", zoomed), ("faded", faded)];

/// The pin's image: the top of the demo Safari window (480 × 300 points).
fn image() -> Bitmap {
    let capture = demo::capture();
    let s = capture.scale;
    capture.cropped([0, 0, (480.0 * s) as u32, (300.0 * s) as u32]).unwrap_or(capture)
}

const FRAME: Rect = Rect::new(200.0, 300.0, 480.0, 300.0);

pub(crate) fn register_scenes(app: &mut App<Clicke>) {
    if !rune::is_headless() {
        return;
    }
    let state = PinWindow::new(1, &image(), FRAME, true, None);
    let size = ((FRAME.width + 2.0 * SHADOW_MARGIN) as f32, (FRAME.height + 2.0 * SHADOW_MARGIN) as f32);
    app.overlay(OverlaySpec::new("pin", size, view).scenes(SCENES).max_native_materials(4), state);
}

fn reset(p: &mut PinWindow) {
    *p = PinWindow::new(1, &image(), FRAME, true, None);
}

/// A pin as it opens: the image at 100 %, its shadow.
fn pin(p: &mut PinWindow) {
    reset(p);
}

/// The pointer over it: the bar.
fn hovered(p: &mut PinWindow) {
    reset(p);
    p.show_hovered();
}

/// A narrow pin keeps More and Close.
fn compact(p: &mut PinWindow) {
    reset(p);
    p.frame = Rect::new(FRAME.x, FRAME.y, 240.0, 150.0);
    p.show_hovered();
}

/// Zoomed out to 75 %: the scale shows for a moment.
fn zoomed(p: &mut PinWindow) {
    reset(p);
    p.frame = Rect::new(FRAME.x, FRAME.y, 360.0, 225.0);
    p.show_scale_until(f64::MAX);
}

/// At 50 %, without its shadow (to compare with what's below).
fn faded(p: &mut PinWindow) {
    reset(p);
    p.opacity = 0.5;
}
