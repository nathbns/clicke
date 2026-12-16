//! Headless scenes of the selection overlay over the demo desktop (`--window selection
//! --scene …`). The states come from the real model, driven by made-up pointer events.

use clicke_core::selection::overlay::{self as look, PointerLook};
use clicke_core::selection::{Configuration, Point, SelectionModel, Size};
use rune::{App, OverlaySpec, Pixels};

use super::{Accessory, BarState, Overlay, PointerLookState, ViewState, view};
use crate::app::Clicke;
use crate::capture::demo;
use crate::i18n::tr;

type Scene = (&'static str, fn(&mut Overlay));

const SCENES: &[Scene] = &[
    ("window", window),
    ("area", area),
    ("full-screen", full_screen),
    ("adjusting", adjusting),
    ("hint", hint),
    ("live", live),
    ("scrolling", scrolling),
    ("accessory", accessory),
];

pub(in crate::capture) fn register_scenes(app: &mut App<Clicke>) {
    let display = demo::DISPLAY;
    let desktop = demo::desktop();
    let frozen = Pixels::from_shared(desktop.width, desktop.height, desktop.rgba.clone());
    let mut overlay = Overlay::still(display, Some(frozen), ViewState::default());
    window(&mut overlay);
    let spec = OverlaySpec::new("selection", (display.frame.width as f32, display.frame.height as f32), view::view).scenes(SCENES);
    app.overlay(spec, overlay);
}

fn model(adjustable: bool) -> SelectionModel {
    let configuration = Configuration { is_adjustable: adjustable, ..Configuration::default() };
    SelectionModel::new(configuration, vec![demo::DISPLAY], demo::windows(), Point::new(700.0, 500.0), None)
}

fn show(o: &mut Overlay, model: &SelectionModel, bar_shows: bool) {
    let state = look::overlay_state(model, &o.display, bar_shows, &tr("Full Screen"));
    let bar = if bar_shows {
        state.hole.map(|hole| {
            let title = crate::i18n::tr_pro("Capture");
            let size = view::bar_size(&title, None);
            let bounds = Size::new(o.display.frame.width, o.display.frame.height);
            let frame = look::bar_frame(size, &hole, &look::bar_available_area(bounds, 32.0));
            BarState { frame, size: hole.size(), keeps_ratio: model.keeps_ratio, confirm_title: title, confirm_symbol: "camera.viewfinder", accessory: None }
        })
    } else {
        None
    };
    let pointer = PointerLookState(look::pointer_look(model, model.pointer()));
    o.view = ViewState { state, glides: false, look: pointer, hint: None, bar, high_contrast: false };
    o.sync_fields();
}

/// The bar of `o` for another purpose: its confirm button and the caller's switch.
fn retitle(o: &mut Overlay, title: String, symbol: &'static str, accessory: Option<(String, bool)>) {
    let bounds = Size::new(o.display.frame.width, o.display.frame.height);
    if let (Some(bar), Some(hole)) = (&mut o.view.bar, o.view.state.hole) {
        let size = view::bar_size(&title, accessory.as_ref().map(|(t, _)| t.as_str()));
        bar.frame = look::bar_frame(size, &hole, &look::bar_available_area(bounds, 32.0));
        bar.confirm_title = title;
        bar.confirm_symbol = symbol;
        bar.accessory = accessory;
    }
}

/// Hovering Safari: its window lit, its name and size.
fn window(o: &mut Overlay) {
    let mut model = model(false);
    model.pointer_moved(Point::new(500.0, 450.0));
    show(o, &model, false);
}

/// Drawing an area: its size under the corner.
fn area(o: &mut Overlay) {
    let mut model = model(false);
    model.mouse_down(Point::new(260.0, 720.0), 1);
    model.mouse_dragged(Point::new(760.0, 400.0));
    show(o, &model, false);
}

/// Over the desktop: the whole display.
fn full_screen(o: &mut Overlay) {
    let mut model = model(false);
    model.pointer_moved(Point::new(1200.0, 120.0));
    show(o, &model, false);
}

/// An adjustable selection (recordings, scrolling captures): handles and the bar.
fn adjusting(o: &mut Overlay) {
    let mut model = model(true);
    model.mouse_down(Point::new(300.0, 700.0), 1);
    model.mouse_dragged(Point::new(900.0, 330.0));
    model.mouse_up(Point::new(900.0, 330.0));
    show(o, &model, true);
    o.view.look = PointerLookState(PointerLook::OpenHand);
}

/// The first selections: the tip at the bottom.
fn hint(o: &mut Overlay) {
    window(o);
    o.view.hint = Some(tr("Drag to select · Click a window or the desktop · Hold Space to move · Esc to cancel"));
}

/// Not frozen (the live screen shows through).
fn live(o: &mut Overlay) {
    o.frozen = None;
    window(o);
}

/// A scrolling capture's area: Start, and its tip.
fn scrolling(o: &mut Overlay) {
    adjusting(o);
    retitle(o, tr("Start"), "arrow.down", None);
    o.view.hint = Some(tr("Drag to select · Click a window · Adjust, then press Return · Esc to cancel"));
}

/// The caller's switch in the bar (a recording's microphone).
fn accessory(o: &mut Overlay) {
    adjusting(o);
    let switch = Accessory { title: tr("Microphone"), is_on: true, changed: |_, _, _| {} };
    retitle(o, tr("Record"), "record.circle", Some((switch.title.clone(), switch.is_on)));
}
