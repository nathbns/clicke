//! A brief white flash over an area that was just captured without a selection (port of
//! `AreaFlash`): Capture Previous Area shows what it took.

use std::time::Duration;

use clicke_core::selection::{Rect, space};
use rune::{Color, Cx, DisplayTarget, El, NativeDisplayId, OverlayInput, OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, el};

use crate::app::Clicke;

struct Flash;

fn view(_: &Flash, _: &mut Cx<Flash>) -> El {
    el().w_full().h_full().fill(Color::WHITE.alpha(0.25)).border(2.0, Color::WHITE)
}

/// Flashes `rect` (global AppKit coordinates) on the display `display_id`, fading out at once.
pub(super) fn show(s: &mut Clicke, rect: Rect, display_id: u32) {
    let Some(display) = clicke_mac::displays::with_id(display_id) else { return };
    let Some(area) = rect.intersection(&display.frame) else { return };
    let local = space::display_local_rect(&area, &display.geometry());
    let fade = Duration::from_millis(if clicke_mac::workspace::reduce_motion() { 100 } else { 450 });
    let handle = s.handle().overlay(move || {
        let options = OverlayOptions {
            display: DisplayTarget::Native(NativeDisplayId::MacOS(display_id)),
            placement: Some(OverlayPlacement::Rect { x: local.x as f32, y: local.y as f32, width: local.width as f32, height: local.height as f32 }),
            level: OverlayLevel::AboveOverlays,
            input: OverlayInput::None,
            exclude_from_capture: true,
            ..Default::default()
        };
        (OverlaySpec::new("capture-flash", (local.width as f32, local.height as f32), view).options(options), Flash)
    });
    handle.show();
    handle.fade_out(fade);
    let closing = handle.clone();
    handle.after_hidden(move |_, _| closing.close());
}
