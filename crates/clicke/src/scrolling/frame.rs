//! The captured area on screen (port of `ScrollingFrameOverlay`): the rest of its display dimmed
//! a little, a white edge with a soft dark ring around it. Clicks go through to the content.

use clicke_core::selection::{DisplayGeometry, Rect, space};
use clicke_mac::displays::Display;
use rune::{
    Color, Cx, DisplayTarget, El, NativeDisplayId, OverlayHandle, OverlayInput, OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, el,
};

use crate::app::Clicke;

/// `NSWindow.Level.statusBar`.
const STATUS_BAR_LEVEL: isize = 25;

/// The overlay's state: the area in display-local points (y down).
pub(crate) struct FrameOverlay {
    pub area: Rect,
    pub size: (f64, f64),
    pub high_contrast: bool,
}

pub(super) fn show(s: &mut Clicke, area: Rect, display: &Display) -> OverlayHandle<FrameOverlay> {
    let geometry = display.geometry();
    let state = FrameOverlay {
        area: space::display_local_rect(&area, &geometry),
        size: (geometry.frame.width, geometry.frame.height),
        high_contrast: clicke_mac::workspace::increase_contrast(),
    };
    let overlay = s.handle().overlay(move || (spec(&geometry), state));
    overlay.show();
    overlay
}

/// Over the whole display, under the panel, never in captures, never taking a click.
pub(super) fn spec(display: &DisplayGeometry) -> OverlaySpec<FrameOverlay> {
    let options = OverlayOptions {
        display: DisplayTarget::Native(NativeDisplayId::MacOS(display.display_id)),
        placement: Some(OverlayPlacement::FullScreen),
        level: OverlayLevel::Status,
        input: OverlayInput::None,
        exclude_from_capture: true,
        ..Default::default()
    };
    OverlaySpec::new("scrolling-frame", (display.frame.width as f32, display.frame.height as f32), view).options(options).macos_level(STATUS_BAR_LEVEL)
}

fn placed(rect: &Rect) -> El {
    el().absolute(rect.x as f32, rect.y as f32).size(rect.width.max(0.0) as f32, rect.height.max(0.0) as f32)
}

pub(super) fn view(o: &FrameOverlay, _cx: &mut Cx<FrameOverlay>) -> El {
    let (w, h) = o.size;
    let a = o.area;
    let dim = Color::BLACK.alpha(0.3);
    let bands = [
        Rect::new(0.0, 0.0, w, a.min_y()),
        Rect::new(0.0, a.max_y(), w, h - a.max_y()),
        Rect::new(0.0, a.min_y(), a.min_x(), a.height),
        Rect::new(a.max_x(), a.min_y(), w - a.max_x(), a.height),
    ];
    let ring = Color::BLACK.alpha(if o.high_contrast { 0.8 } else { 0.45 });
    el().w_full()
        .h_full()
        .children(bands.iter().map(|band| placed(band).fill(dim)))
        // The edge sits just outside the area, on a soft dark ring.
        .child(placed(&a.inset(-3.5, -3.5)).border(2.0, ring).radius(2.0))
        .child(placed(&a.inset(-2.0, -2.0)).border(2.0, Color::WHITE))
}
