//! The editor's short tour, after the welcome guide's first capture (`EditorTour.swift`): the
//! window darkens, an opening slides from the modes to the inspector to the export buttons,
//! and a card says what each one does. Next moves on; Esc or a click elsewhere ends it.
//!
//! The editor draws it: it knows where its modes, inspector and export buttons are. It lays
//! [`overlay`] over its content with each step's target rect (window points, top-left origin),
//! calls [`handle_key`] from its key handler, and [`start`] runs it.

use rune::{El, Spring, TextStyle, Transition, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};

use super::visuals::{self, black};
use crate::app::Clicke;
use crate::i18n::tr;

/// A step of the tour, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Modes,
    Inspector,
    Export,
}

impl Step {
    pub const ALL: [Step; 3] = [Step::Modes, Step::Inspector, Step::Export];

    pub fn index(self) -> usize {
        Step::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    pub fn title(self) -> String {
        tr(match self {
            Step::Modes => "Edit Your Screenshot",
            Step::Inspector => "Make It Look Right",
            Step::Export => "Copy, Share, Export",
        })
    }

    pub fn message(self) -> String {
        tr(match self {
            Step::Modes => "Style adds a background and a frame. The other modes annotate, crop, hide what’s private or copy the text.",
            Step::Inspector => "The background, the frame and the size of the image: everything is in this panel.",
            Step::Export => "Copy the image, send it to an app, or save it as a file. You can also drag the picture at the bottom of the panel.",
        })
    }

    fn next(self) -> Option<Step> {
        Step::ALL.get(self.index() + 1).copied()
    }
}

/// The tour's state (`s.onboarding.tour`).
#[derive(Default)]
pub struct Tour {
    /// The step on screen, if any.
    pub step: Option<Step>,
}

/// Starts the tour on its first step (the editor shows it over its window).
pub fn start(s: &mut Clicke, tx: &mut Tx) {
    s.onboarding.tour.step = Some(Step::Modes);
    // It may start from a timer: it still fades in.
    tx.animated();
    tx.announce(Step::Modes.title(), rune::LiveRegion::Polite);
}

/// The next step, or the end after the last.
pub fn next(s: &mut Clicke, tx: &mut Tx) {
    s.onboarding.tour.step = s.onboarding.tour.step.and_then(Step::next);
    if let Some(step) = s.onboarding.tour.step {
        tx.announce(step.title(), rune::LiveRegion::Polite);
    }
}

pub fn end(s: &mut Clicke, _tx: &mut Tx) {
    s.onboarding.tour.step = None;
}

pub fn is_running(s: &Clicke) -> bool {
    s.onboarding.tour.step.is_some()
}

/// Esc ends the tour, Return moves on. For the editor's `on_key`: `true` when it took the key.
pub fn handle_key(s: &mut Clicke, key: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if !is_running(s) {
        return false;
    }
    match key.key {
        rune::Key::Escape => end(s, tx),
        rune::Key::Enter => next(s, tx),
        _ => return false,
    }
    true
}

// MARK: - Placement

/// The card's width.
pub const CARD_WIDTH: f32 = 320.0;
/// The card's height, for placing it (it's laid out after).
pub const CARD_ESTIMATED_HEIGHT: f32 = 190.0;
const GAP: f32 = 14.0;
const MARGIN: f32 = 16.0;
/// The opening's corners.
const HOLE_RADIUS: f32 = 8.0;

/// The opening around a target `[x, y, w, h]`: 8 points of room around it.
pub fn hole(target: [f32; 4]) -> [f32; 4] {
    [target[0] - 8.0, target[1] - 8.0, target[2] + 16.0, target[3] + 16.0]
}

/// Where the card goes for an opening `hole` in a `container` (width, height): under a target
/// near the top, else beside it (left when the target is on the right), always inside.
pub fn place_bubble(hole: [f32; 4], container: (f32, f32)) -> (f32, f32) {
    let [x, y, w, h] = hole;
    let (mid_x, mid_y) = (x + w / 2.0, y + h / 2.0);
    let (ox, oy) = if mid_y < container.1 / 3.0 {
        (mid_x - CARD_WIDTH / 2.0, y + h + GAP)
    } else if mid_x > container.0 / 2.0 {
        (x - CARD_WIDTH - GAP, y + 40.0)
    } else {
        (x + w + GAP, y + 40.0)
    };
    let px = ox.max(MARGIN).min(container.0 - CARD_WIDTH - MARGIN);
    let py = oy.max(MARGIN).min(container.1 - CARD_ESTIMATED_HEIGHT - MARGIN);
    (px, py)
}

// MARK: - Views

/// A step's card: its title appearing letter by letter, a sentence, where the tour is, Next.
/// Reusable on its own (`dark` follows the window). A popover of the kit: the panel's color, a
/// hairline, the overlay's elevation.
pub fn bubble(k: &Kit, step: Step, dark: bool, animated: bool) -> El {
    let ink = k.c.text_base;
    let last = step.next().is_none();
    let close = IconButton::new(&rune_theme_opencode::icons::CLOSE)
        .variant(IconButtonVariant::GhostMuted)
        .control_size(ControlSize::Regular)
        .label(tr("Close"))
        .on_press(|s: &mut Clicke, tx: &mut Tx| end(s, tx))
        .build(k)
        .key("tour-close");
    let next_button = Button::new(tr(if last { "Done" } else { "Next" }))
        .variant(ButtonVariant::Submit)
        .control_size(ControlSize::Large)
        .on_press(|s: &mut Clicke, tx: &mut Tx| next(s, tx))
        .build(k)
        .key("tour-next");
    let title = visuals::reveal_text(&format!("tour-title-{}", step.index()), &step.title(), TextStyle::new(15.0, 600.0), ink, animated);
    let card = col()
        .w(CARD_WIDTH)
        .padding(16.0)
        .gap(8.0)
        .child(row().items_start().gap(8.0).child(title.grow(1.0).shrink().pt(3.0)).child(close.mt(-2.0).mr(-6.0)))
        .child(text(step.message()).font(TextStyle::new(13.0, 440.0)).color(k.c.text_muted).wrap())
        .child(row().pt(8.0).items_center().justify_between().child(visuals::dots(Step::ALL.len(), step.index(), ink)).child(next_button));
    let card = card.radius(8.0).fill(crate::ui::tone::content_bg(dark)).border(1.0, k.c.border_base).role("dialog").label(step.title());
    k.elevate(card, &k.elevation.overlay)
}

/// The darkened window with a lit opening around the step's target, and the card next to it.
/// `target` is the step's target in window points, `container` the window's content size.
/// `None` when the tour isn't running.
pub fn overlay(s: &Clicke, k: &Kit, target: Option<[f32; 4]>, container: (f32, f32), dark: bool, animated: bool) -> Option<El> {
    let step = s.onboarding.tour.step?;
    let opening = target.map(hole).unwrap_or([container.0 / 2.0, container.1 / 2.0, 0.0, 0.0]);
    // The opening slides to the next target without overshooting.
    let glide = if animated { Spring::from_response(0.45, 1.0) } else { Spring::from_response(0.2, 1.0) };
    // A click on the dark ends the tour.
    let catcher = el().absolute(0.0, 0.0).size(container.0, container.1).on_press(|s: &mut Clicke, tx: &mut Tx| end(s, tx)).key("tour-dim");
    // Everything dark but a rounded opening: a border as wide as the window around the hole,
    // its inner corners the opening's.
    let reach = container.0.max(container.1) * 2.0;
    let dim = el()
        .absolute(opening[0] - reach, opening[1] - reach)
        .size(opening[2] + 2.0 * reach, opening[3] + 2.0 * reach)
        .radius(HOLE_RADIUS + reach)
        .border(reach, black(if dark { 0.6 } else { 0.45 }))
        .frame_motion(glide)
        .inert()
        .key("tour-hole");
    let mut layer = el().size(container.0, container.1).clip_rounded(0.0).child(catcher).child(dim);
    if target.is_some() {
        // The opening's edge: the focus ring's color.
        let ring = el()
            .absolute(opening[0], opening[1])
            .size(opening[2], opening[3])
            .radius(HOLE_RADIUS)
            .border(1.5, k.c.border_focus)
            .frame_motion(glide)
            .inert()
            .key("tour-ring");
        let (x, y) = place_bubble(opening, container);
        let card = bubble(k, step, dark, animated).absolute(x, y).key(format!("tour-card-{}", step.index())).transition(Transition::opacity());
        layer = layer.child(ring).child(card);
    }
    Some(layer.transition(Transition::opacity()).key("editor-tour"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_goes_under_a_target_near_the_top() {
        let (x, y) = place_bubble([400.0, 20.0, 200.0, 40.0], (1200.0, 800.0));
        assert_eq!((x, y), (500.0 - CARD_WIDTH / 2.0, 74.0));
    }

    #[test]
    fn the_card_goes_left_of_a_target_on_the_right() {
        let (x, y) = place_bubble([900.0, 300.0, 280.0, 400.0], (1200.0, 800.0));
        assert_eq!((x, y), (900.0 - CARD_WIDTH - 14.0, 340.0));
    }

    #[test]
    fn the_card_goes_right_of_a_target_on_the_left_and_stays_inside() {
        let (x, y) = place_bubble([20.0, 700.0, 100.0, 90.0], (1200.0, 800.0));
        assert_eq!(x, 134.0);
        assert_eq!(y, 800.0 - CARD_ESTIMATED_HEIGHT - 16.0);
        let (x, _) = place_bubble([-50.0, 300.0, 10.0, 10.0], (1200.0, 800.0));
        assert_eq!(x, 16.0);
    }

    #[test]
    fn the_hole_has_room_around_the_target() {
        assert_eq!(hole([10.0, 20.0, 30.0, 40.0]), [2.0, 12.0, 46.0, 56.0]);
    }

    #[test]
    fn steps_run_in_order() {
        assert_eq!(Step::Modes.next(), Some(Step::Inspector));
        assert_eq!(Step::Export.next(), None);
        assert_eq!(Step::Export.index(), 2);
    }
}
