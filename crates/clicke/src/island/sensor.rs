//! The window exactly over the hardware notch while the island rests (`IslandSensorPanel`): it
//! takes a click or a two-finger swipe without covering anything of the menu bar (nothing is
//! ever under the notch). The pointer itself is followed desktop-wide by the controller.

use clicke_core::island::IslandSwipeTracker;
use rune::{Color, Cx, El, GesturePhase, OverlayHandle, OverlayInput, OverlayLevel, OverlayOptions, OverlaySpec, Tx, WheelEvent, el};

use super::overlay::IslandView;
use crate::i18n::tr;

/// The overlay's key.
pub(super) const OVERLAY: &str = "island-sensor";

pub(crate) struct Sensor {
    pub(super) canvas: Option<OverlayHandle<IslandView>>,
    swipe: IslandSwipeTracker,
    natural_scrolling: bool,
}

impl Sensor {
    pub(super) fn new(canvas: OverlayHandle<IslandView>) -> Sensor {
        Sensor { canvas: Some(canvas), swipe: IslandSwipeTracker::default(), natural_scrolling: true }
    }
}

pub(super) fn spec(size: (f32, f32)) -> OverlaySpec<Sensor> {
    let options = OverlayOptions {
        level: OverlayLevel::Status,
        input: OverlayInput::All,
        exclude_from_capture: true,
        ..Default::default()
    };
    OverlaySpec::new(OVERLAY, size, view).options(options).macos_level(super::ISLAND_LEVEL)
}

fn view(_: &Sensor, _: &mut Cx<Sensor>) -> El {
    // Over the camera housing: black there is invisible, and it makes sure the panel takes the
    // pointer.
    el().key("sensor")
        .w_full()
        .h_full()
        .fill(Color::BLACK.alpha(0.01))
        .hit()
        .label(tr("Clické Notch"))
        .help(tr("Opens your recent captures and quick captures."))
        .on_press(|s: &mut Sensor, _: &mut Tx| {
            if let Some(canvas) = &s.canvas {
                canvas.update(|v, tx| v.clicked(tx));
            }
        })
        .on_wheel(|s: &mut Sensor, event: WheelEvent, _: &mut Tx| {
            if event.phase == GesturePhase::Began {
                s.natural_scrolling = clicke_mac::notch::natural_scrolling();
            }
            let Some(down) = swipe(&mut s.swipe, &event, s.natural_scrolling) else { return false };
            if let Some(canvas) = &s.canvas {
                canvas.update(move |v, tx| v.swiped(down, tx));
            }
            true
        })
}

/// One swipe per two-finger gesture on a trackpad (`IslandSwipeTracker.track`): `Some(true)`
/// down, `Some(false)` up. The fingers' direction, whatever the scrolling preference.
pub(super) fn swipe(tracker: &mut IslandSwipeTracker, event: &WheelEvent, natural_scrolling: bool) -> Option<bool> {
    if !event.precise || event.momentum {
        return None;
    }
    match event.phase {
        GesturePhase::Began => tracker.reset(),
        GesturePhase::Ended => {
            tracker.reset();
            return None;
        }
        _ => {}
    }
    if event.dy.abs() <= event.dx.abs() {
        return None;
    }
    // Rune's deltas move the content: with natural scrolling, the fingers' way.
    let fingers_down = if natural_scrolling { event.dy } else { -event.dy };
    tracker.record(f64::from(fingers_down))
}
