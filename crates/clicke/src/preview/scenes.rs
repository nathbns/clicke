//! Headless scenes of the preview cards (`--window capture-preview --scene …`), with demo
//! captures of the made-up desktop.

use rune::{App, OverlaySpec};

use super::{Card, Cards, STACK_SIZE, view};
use crate::app::Clicke;
use crate::capture::{Shot, demo};

type Scene = (&'static str, fn(&mut Cards));

const SCENES: &[Scene] = &[("card", card), ("hovered", hovered), ("stack", stack)];

pub(crate) fn register_scenes(app: &mut App<Clicke>) {
    let mut cards = Cards { cards: Vec::new(), app: None, folder_name: "Desktop".into() };
    card(&mut cards);
    let spec = OverlaySpec::new("capture-preview", (STACK_SIZE[0] as f32, STACK_SIZE[1] as f32), view::view)
        .scenes(SCENES)
        .max_native_materials(8);
    app.overlay(spec, cards);
}

/// A demo card: the whole desktop, or the Safari window.
fn demo_card(id: u64, window: bool) -> Option<Card> {
    let bitmap = if window { demo::capture() } else { demo::desktop() };
    let shot = Shot::make(bitmap, None)?;
    Some(Card::new(id, &shot))
}

/// One capture, as it appears.
fn card(cards: &mut Cards) {
    cards.cards = demo_card(1, true).into_iter().collect();
}

/// The pointer over it: dimmed, with its controls.
fn hovered(cards: &mut Cards) {
    card(cards);
    if let Some(card) = cards.cards.first_mut() {
        card.hovered = true;
    }
}

/// Three captures in a row (the oldest on top).
fn stack(cards: &mut Cards) {
    cards.cards = [(1, false), (2, true), (3, false)].into_iter().filter_map(|(id, window)| demo_card(id, window)).collect();
}
