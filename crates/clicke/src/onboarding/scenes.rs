//! Headless scenes of the welcome guide and the editor's tour:
//! `clicke --scene onboarding-welcome --window onboarding --snap OUT.png`, and
//! `--scene tour-modes --window tour`.

use rune::{Cx, El, SharedWindowSpec, TextStyle, el, text};

use super::{Intro, pages, tour};
use crate::app::Clicke;

pub const SCENES: &[(&str, fn(&mut Clicke))] = &[
    ("onboarding-intro-dark", |s| intro(s, Intro::Dark)),
    ("onboarding-intro-risen", |s| intro(s, Intro::Risen)),
    ("onboarding-intro-title", |s| intro(s, Intro::Title)),
    ("onboarding-welcome", |s| page(s, "welcome")),
    ("onboarding-permission", |s| page(s, "permission")),
    ("onboarding-permission-granted", |s| {
        page(s, "permission");
        s.onboarding.granted = true;
    }),
    ("onboarding-capture", |s| page(s, "capture")),
    ("onboarding-notch", |s| page(s, "pro.island")),
    ("onboarding-notch-none", |s| {
        page(s, "pro.island");
        s.onboarding.has_notch = false;
    }),
    ("onboarding-style", |s| page(s, "style")),
    ("onboarding-tabs", |s| page(s, "pro.editorTabs")),
    ("onboarding-first-capture", |s| page(s, "firstCapture")),
    ("onboarding-first-capture-held", |s| {
        page(s, "firstCapture");
        s.onboarding.held_mods = clicke_core::hotkey::flags::SHIFT | clicke_core::hotkey::flags::COMMAND;
    }),
    ("onboarding-first-capture-no-shortcut", |s| {
        s.settings.area_hotkey = None;
        page(s, "firstCapture");
    }),
    ("tour-modes", |s| tour_scene(s, tour::Step::Modes)),
    ("tour-inspector", |s| tour_scene(s, tour::Step::Inspector)),
    ("tour-export", |s| tour_scene(s, tour::Step::Export)),
];

/// The guide, as for a look: nothing remembered, the permission page included.
fn open(s: &mut Clicke) {
    let o = &mut s.onboarding;
    o.preview = true;
    o.is_open = true;
    o.granted = false;
    o.asks_permission = true;
    o.has_notch = true;
    o.reduce_motion = false;
    o.intro = Intro::Over;
    if o.landscapes.is_empty() {
        o.landscapes = super::landscape::load();
        o.landscapes_requested = true;
    }
    rune::scene_window(super::spec());
}

fn page(s: &mut Clicke, id: &str) {
    open(s);
    s.onboarding.index = pages::pages(s).iter().position(|p| p.id == id).unwrap_or(0);
}

fn intro(s: &mut Clicke, phase: Intro) {
    open(s);
    s.onboarding.index = 0;
    s.onboarding.intro = phase;
}

// MARK: - Tour

/// Where the tour's targets sit in the scene's stand-in window: x, y, width, height.
fn target(step: tour::Step) -> [f32; 4] {
    match step {
        tour::Step::Modes => [380.0, 14.0, 340.0, 32.0],
        tour::Step::Inspector => [820.0, 70.0, 260.0, 520.0],
        tour::Step::Export => [820.0, 610.0, 260.0, 90.0],
    }
}

const TOUR_SIZE: (f32, f32) = (1100.0, 720.0);

fn tour_scene(s: &mut Clicke, step: tour::Step) {
    s.onboarding.tour.step = Some(step);
    rune::scene_window(SharedWindowSpec::new("tour", "Tour", TOUR_SIZE, tour_view).on_key(tour::handle_key));
}

/// A plain window with outlined areas where the editor's modes, inspector and export buttons
/// are, under the tour.
fn tour_view(s: &Clicke, cx: &mut Cx<Clicke>) -> El {
    let k = crate::ui::kit(cx);
    let dark = cx.system_dark();
    let mut root = el().size(TOUR_SIZE.0, TOUR_SIZE.1).fill(crate::ui::tone::window_bg(dark));
    for step in tour::Step::ALL {
        let [x, y, w, h] = target(step);
        root = root.child(
            el().absolute(x, y)
                .size(w, h)
                .radius(10.0)
                .border(1.0, crate::ui::tone::separator(dark))
                .center()
                .child(text(format!("{step:?}")).font(TextStyle::new(12.0, 500.0)).color(crate::ui::tone::secondary_label(dark))),
        );
    }
    let target = s.onboarding.tour.step.map(target);
    if let Some(overlay) = tour::overlay(s, &k, target, TOUR_SIZE, dark, true) {
        root = root.child(overlay.absolute(0.0, 0.0));
    }
    root
}
