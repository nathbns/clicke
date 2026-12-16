//! The welcome guide's pieces (`OnboardingVisuals.swift`), in OpenCode's language: text
//! appearing letter by letter, flat keycaps, the keystroke panel, where the guide is, its flat
//! floating panels and buttons.

use rune::{Color, Curve, Easing, El, Spring, TextStyle, Transition, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use crate::app::Clicke;
use crate::i18n::trf;

/// Each letter starts this long after the one before.
pub const LETTER_DELAY: f32 = 0.022;
/// How long a letter takes to come into place.
pub const LETTER_DURATION: f32 = 0.5;
/// `1 - (1 - t)³`.
const EASE_OUT_CUBIC: Easing = Easing::cubic(0.33, 1.0, 0.68, 1.0);

pub fn black(alpha: f32) -> Color {
    Color::BLACK.alpha(alpha)
}

/// A text whose letters come up one after another from a little below, blurred and transparent,
/// into place. A new `key` plays it again. `animated` false shows it at once (Reduce Motion).
pub fn reveal_text(key: &str, value: &str, style: TextStyle, color: Color, animated: bool) -> El {
    let mut words = Vec::new();
    let mut index = 0usize;
    let count = value.split(' ').count();
    for (w, word) in value.split(' ').enumerate() {
        let mut letters: Vec<El> = Vec::new();
        let mut chars: Vec<String> = word.chars().map(String::from).collect();
        if w + 1 < count {
            chars.push(" ".into());
        }
        for ch in chars {
            let mut letter = text(ch).font(style).color(color).a11y_hidden().key(format!("{key}-l{index}"));
            if animated {
                letter = letter
                    .transition(Transition::offset(0.0, 10.0).combined(Transition::opacity()).combined(Transition::blur(8.0)))
                    .transition_motion(Curve::tween(LETTER_DURATION, EASE_OUT_CUBIC), Curve::tween(0.2, Easing::EASE_OUT))
                    .enter_delay(index as f32 * LETTER_DELAY);
            }
            letters.push(letter);
            index += 1;
        }
        words.push(row().children(letters).key(format!("{key}-w{w}")));
    }
    row().flex_wrap().children(words).key(key.to_string()).role("heading").label(value.to_string())
}

/// A keyboard key, flat: a face with a hairline over a thin edge; pressed, it sinks onto its
/// edge and lights up (the contrast fill).
pub fn keycap(label: &str, pressed: bool, size: f32) -> El {
    let c = &rune_theme_opencode::kit(true).c;
    let radius = (size * 0.14).round();
    let depth = (size * 0.06).round();
    let long = label.chars().count() > 1;
    let font = TextStyle::new(if long { size * 0.24 } else { size * 0.36 }, 500.0).mono();
    let (fill, ink) = if pressed { (c.text_base, c.bg_base) } else { (c.layer_01, c.text_base) };
    // The key's edge, under its face.
    let edge = el().pin(Some(0.0), Some(depth), Some(0.0), None).h(size).radius(radius).fill(c.bg_deep).border(1.0, c.border_base);
    let face = row()
        .min_w(size)
        .h(size)
        .px(if long { size * 0.2 } else { 0.0 })
        .center()
        .radius(radius)
        .fill(fill)
        .border(1.0, crate::ui::tone::border_strong(true))
        .offset(0.0, if pressed { depth } else { 0.0 })
        .offset_motion(Curve::tween(0.12, Easing::EASE_OUT))
        .child(text(label.to_string()).font(font).color(ink));
    el().pb(depth).child(edge).child(face).a11y_hidden()
}

/// The keys being pressed, at the bottom of a demo: "⇧ ⌘ 4" as keycaps on a small panel.
pub fn keystroke_pill(keys: &[String]) -> El {
    let c = &rune_theme_opencode::kit(true).c;
    let cap = |key: &String| {
        row()
            .min_w(34.0)
            .h(34.0)
            .px(8.0)
            .center()
            .radius(6.0)
            .fill(c.layer_01)
            .border(1.0, c.border_base)
            .child(text(key.clone()).font(TextStyle::new(16.0, 500.0).mono()).color(c.text_base))
    };
    panel(row().gap(6.0).padding(8.0).children(keys.iter().map(cap)), 10.0).a11y_hidden()
}

/// Where the guide is: "2/7" in mono, then one segment per step, the current one longer and in
/// the brand's color, the ones seen gray.
pub fn progress(count: usize, index: usize) -> El {
    let c = &rune_theme_opencode::kit(true).c;
    let count = count.max(1);
    let segments = row()
        .gap(3.0)
        .children((0..count).map(|step| {
            let fill = if step == index {
                crate::ui::tone::brand(true)
            } else if step < index {
                c.text_faint
            } else {
                c.layer_03
            };
            el().key(format!("progress-{step}")).w(if step == index { 18.0 } else { 8.0 }).h(3.0).radius(1.5).fill(fill)
        }))
        .motion(Spring::from_response(0.3, 1.0));
    row()
        .gap(10.0)
        .items_center()
        .child(text(format!("{}/{}", index + 1, count)).key("progress-count").font(TextStyle::new(11.5, 400.0).mono()).color(c.text_faint).a11y_hidden())
        .child(segments)
        .role("progressbar")
        .label(trf("Step %lld of %lld", &[&(index + 1).to_string(), &count.to_string()]))
}

/// Where the editor's tour is: a capsule for the step on screen, dots for the others.
pub fn dots(count: usize, index: usize, ink: Color) -> El {
    row()
        .gap(6.0)
        .children((0..count).map(|dot| {
            el().key(format!("dot-{dot}"))
                .w(if dot == index { 18.0 } else { 7.0 })
                .h(7.0)
                .radius(3.5)
                .fill(ink.alpha(if dot == index { 0.9 } else { 0.25 }))
        }))
        .motion(Spring::from_response(0.35, 1.0))
        .role("progressbar")
        .label(trf("Step %lld of %lld", &[&(index + 1).to_string(), &count.to_string()]))
}

/// A flat panel floating over the stage's picture: the panel color, a hairline, the kit's
/// floating shadow.
pub fn panel(content: El, radius: f32) -> El {
    let k = rune_theme_opencode::kit(true);
    crate::settings::form::elevate(content.radius(radius).fill(k.c.bg_base).border(1.0, k.c.border_base), &k.elevation.floating)
}

/// One of the guide's buttons: Back quiet, Not Now… neutral, the main one in the contrast fill.
pub fn button(k: &Kit, key: &str, variant: ButtonVariant, title: String, press: impl Fn(&mut Clicke, &mut rune::Tx) + 'static) -> El {
    Button::new(title).variant(variant).control_size(ControlSize::Large).on_press(press).build(k).key(key.to_string())
}

/// A short list under a page's message: a symbol in a small bordered tile and a line each.
pub fn points(items: &[(&'static rune::Icon, String)], secondary: Color, label: Color) -> El {
    let c = &rune_theme_opencode::kit(true).c;
    col().gap(12.0).children(items.iter().enumerate().map(|(i, (glyph, line))| {
        row()
            .key(format!("point-{i}"))
            .gap(12.0)
            .items_center()
            .child(el().size(26.0, 26.0).center().radius(6.0).fill(c.layer_01).border(1.0, c.border_base).child(rune::icon(*glyph, 14.0).color(secondary)))
            .child(text(line.clone()).font(TextStyle::new(13.0, 440.0).lh(19.0)).color(label).wrap().shrink())
    }))
}
