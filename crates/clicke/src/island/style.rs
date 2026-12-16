//! The island's look (ports `IslandStyle`), in OpenCode's dark language inside the black notch:
//! its text ramp (base, muted, faint), one button (a symbol on a raised square with a hairline,
//! OpenCode's icon button), the caption line naming what's under the pointer, and the motion:
//! buttons revealed from the middle outward, content entering blurred from the top. The notch is
//! the one place where motion is lively.

use clicke_core::island::{ActivityStyle, IslandButtonSize, REVEAL_DELAY, REVEAL_INTERVAL};
use rune::{Color, Curve, Easing, Effect, El, Spring, SpringPair, TextStyle, Transition, Tx, Vec2, el, icon, row, text};
use rune_kit::Kit;

use super::glyphs::glyph;
use super::overlay::IslandView;
use crate::i18n::trf;
use crate::ui;

// MARK: - Palette

/// OpenCode's dark kit: the notch is black in both appearances.
pub(super) fn kit() -> &'static Kit {
    ui::overlay::capture_kit()
}

/// The island's text and line colors (`IslandPalette`): OpenCode's dark ramp; brighter with
/// Increase Contrast.
#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub increased_contrast: bool,
}

impl Palette {
    pub fn primary(self) -> Color {
        if self.increased_contrast { Color::WHITE } else { kit().c.text_base }
    }
    pub fn secondary(self) -> Color {
        if self.increased_contrast { Color::WHITE.alpha(0.85) } else { kit().c.text_muted }
    }
    pub fn tertiary(self) -> Color {
        if self.increased_contrast { Color::WHITE.alpha(0.65) } else { ui::tone::tertiary_label(true) }
    }
    pub fn separator(self) -> Color {
        if self.increased_contrast { Color::WHITE.alpha(0.45) } else { ui::tone::border_strong(true) }
    }
    /// A hairline around a plate or a thumbnail; `strong` under the pointer.
    pub fn edge(self, strong: bool) -> Color {
        match (self.increased_contrast, strong) {
            (true, _) => Color::WHITE.alpha(0.45),
            (false, true) => kit().c.border_strong,
            (false, false) => kit().c.border_base,
        }
    }
}

/// The plate under thumbnails: OpenCode's dark base, a step above the notch's black.
pub(super) fn plate() -> Color {
    kit().c.bg_base
}

pub(super) fn red() -> Color {
    kit().c.danger.fg
}

pub(super) fn green() -> Color {
    kit().c.success.fg
}

pub(super) fn orange() -> Color {
    kit().c.warning.fg
}

/// The color of an activity's style.
pub(super) fn tint(style: ActivityStyle) -> Color {
    match style {
        ActivityStyle::Neutral => Color::WHITE,
        ActivityStyle::Recording | ActivityStyle::Error => red(),
        ActivityStyle::Success => green(),
        ActivityStyle::Warning => orange(),
        ActivityStyle::Intelligence => rune_theme_opencode::scale("lilac", true, 11),
    }
}

// MARK: - Motion

/// The springs of the island (`IslandRootView.animation(for:)` and friends).
pub(super) fn spring(response: f32, damping: f32) -> Spring {
    Spring::from_response(response, damping)
}

/// Content of an open island: blurred, smaller from the top, transparent; it leaves quickly.
/// Reduce Motion: a short fade.
pub(super) fn content_in(content: El, reduce_motion: bool) -> El {
    if reduce_motion {
        let fade = Curve::tween(0.18, Easing::EASE_IN_OUT);
        return content.transition(Transition::opacity()).transition_motion(fade, fade);
    }
    let top = Vec2::new(0.5, 0.0);
    let insertion = Effect { opacity: 0.0, scale: 0.8, anchor: top, blur: 4.0, small_scale: true, ..Effect::IDENTITY };
    let removal = Effect { opacity: 0.0, scale: 0.9, anchor: top, blur: 3.0, ..Effect::IDENTITY };
    let enter = spring(0.42, 0.86);
    content
        .transition(Transition { insertion, removal, pop_layout: true, springs: SpringPair::new(enter, enter) })
        .transition_motion(enter, Curve::tween(0.13, Easing::EASE_IN))
        .enter_delay(0.05)
}

/// The compact wings: a quick fade with a little blur (they live in the menu bar).
pub(super) fn compact_in(content: El, reduce_motion: bool) -> El {
    if reduce_motion {
        let fade = Curve::tween(0.18, Easing::EASE_IN_OUT);
        return content.transition(Transition::opacity()).transition_motion(fade, fade);
    }
    content
        .transition(Transition::blur(3.0))
        .transition_motion(Curve::tween(0.25, Easing::EASE_OUT), Curve::tween(0.12, Easing::EASE_IN))
        .enter_delay(0.08)
}

/// Buttons revealed in turn (`IslandRevealSlot`): slot `order` of a row whose reveal starts after
/// `delay` and steps every `interval`. The slot keeps its size, so nothing moves as the row fills.
pub(super) fn reveal(content: El, order: usize, delay: f64, interval: f64, reduce_motion: bool) -> El {
    if reduce_motion {
        let fade = Curve::tween(0.2, Easing::EASE_OUT);
        return content.transition(Transition::opacity()).transition_motion(fade, fade);
    }
    let spring = spring(0.42, 0.76);
    content
        .transition(Transition::scale(0.6).allow_small_scale().springs(SpringPair::new(spring, spring)))
        .enter_delay((delay + order as f64 * interval) as f32)
}

/// The default reveal of a row of buttons.
pub(super) fn reveal_default(content: El, order: usize, reduce_motion: bool) -> El {
    reveal(content, order, REVEAL_DELAY, REVEAL_INTERVAL, reduce_motion)
}

/// Content rising in as the panel opens (`IslandEntrance`).
pub(super) fn entrance(content: El, delay: f64, reduce_motion: bool) -> El {
    if reduce_motion {
        let fade = Curve::tween(0.2, Easing::EASE_OUT);
        return content.transition(Transition::opacity()).transition_motion(fade, fade);
    }
    let insertion = Effect { opacity: 0.0, scale: 0.9, anchor: Vec2::new(0.5, 0.0), offset: Vec2::new(0.0, -6.0), blur: 4.0, ..Effect::IDENTITY };
    let enter = spring(0.44, 0.8);
    content
        .transition(Transition { insertion, removal: Effect::opacity(0.0), pop_layout: true, springs: SpringPair::new(enter, enter) })
        .enter_delay(delay as f32)
}

// MARK: - Button

/// What a button says by its look (`IslandButtonRole`): plain; prominent, filled with a color (a
/// white fill takes OpenCode's contrast button: light grey with dark ink); destructive, a red
/// symbol until the pointer fills it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ButtonRole {
    Normal,
    Prominent(Color),
    Destructive,
}

/// The island's only button (`IslandIslandButton`), as OpenCode's icon button on black: a raised
/// square with a hairline, the symbol in the icon color.
pub(super) struct IslandButton {
    pub symbol: String,
    pub title: String,
    /// Said after the name, dimmer: a shortcut ("⌥⇧4").
    pub detail: Option<String>,
    pub size: IslandButtonSize,
    /// Overrides the size's diameter (a short menu bar).
    pub diameter: Option<f64>,
    pub role: ButtonRole,
    pub locked: bool,
}

impl IslandButton {
    pub fn new(symbol: &str, title: String) -> IslandButton {
        IslandButton {
            symbol: symbol.to_string(),
            title,
            detail: None,
            size: IslandButtonSize::Large,
            diameter: None,
            role: ButtonRole::Normal,
            locked: false,
        }
    }

    pub fn small(mut self) -> IslandButton {
        self.size = IslandButtonSize::Small;
        self
    }

    pub fn diameter(mut self, diameter: f64) -> IslandButton {
        self.diameter = Some(diameter);
        self
    }

    pub fn detail(mut self, detail: Option<String>) -> IslandButton {
        self.detail = detail;
        self
    }

    pub fn role(mut self, role: ButtonRole) -> IslandButton {
        self.role = role;
        self
    }

    /// The button; `press` runs on a click.
    pub fn build(self, key: &str, press: impl Fn(&mut IslandView, &mut Tx) + 'static) -> El {
        let k = kit();
        let diameter = self.diameter.unwrap_or(self.size.diameter());
        let scale = diameter / self.size.diameter();
        let symbol_size = (self.size.symbol_size() * scale).round() as f32 * 1.2;
        // OpenCode's radii: 8 for the large buttons, 6 for the small ones.
        let radius = if diameter >= 32.0 { k.radius.lg } else { k.radius.md };
        let (foreground, fill, edge, hover, pressed) = match self.role {
            ButtonRole::Normal => (k.c.icon_base, k.c.layer_01, k.c.border_base, k.c.hover, k.c.pressed),
            ButtonRole::Prominent(color) if color == Color::WHITE => {
                (k.c.text_inverse, k.c.bg_icon_button_contrast, Color::TRANSPARENT, k.c.submit_hover, k.c.contrast_pressed)
            }
            ButtonRole::Prominent(color) => (k.c.text_inverse, color, Color::TRANSPARENT, k.c.submit_hover, k.c.contrast_pressed),
            ButtonRole::Destructive => (red(), k.c.layer_01, k.c.border_base, k.c.danger.bg, k.c.danger.bg),
        };
        let caption_id = format!("button|{}|{}", self.symbol, self.title);
        let (title, detail, locked) = (self.title.clone(), self.detail.clone(), self.locked);
        let help = if self.locked {
            trf("%@ (Clické Pro)", &[&self.title])
        } else if let Some(detail) = &self.detail {
            trf("%@ (%@)", &[&self.title, detail])
        } else {
            self.title.clone()
        };
        let mut glyph_el = icon(glyph(&self.symbol), symbol_size).color(foreground).a11y_hidden();
        if self.locked {
            glyph_el = glyph_el.opacity(0.42);
        }
        let mut button = el()
            .key(key.to_string())
            .size(diameter as f32, diameter as f32)
            .radius(radius)
            .fill(fill)
            .center()
            .child(glyph_el)
            .hover(hover)
            .press(pressed)
            // The notch keeps a little life: the press sinks in.
            .press_scale(0.92)
            .motion(spring(0.3, 0.8));
        if edge.a > 0.0 {
            button = button.border(1.0, edge).hover_border(if self.role == ButtonRole::Destructive { k.c.danger.border } else { k.c.border_strong });
        }
        button
            .role("button")
            .label(self.title)
            .help(help)
            .on_hover_change(move |v: &mut IslandView, hovered: bool, _: &mut Tx| {
                if hovered {
                    let detail = if locked { Some(crate::i18n::tr("Clické Pro")) } else { detail.clone() };
                    v.caption.show(&caption_id, &title, detail.as_deref());
                } else {
                    v.caption.hide(&caption_id);
                }
            })
            .on_press(press)
    }
}

// MARK: - Caption

/// The name of what's under the pointer (its detail dimmer), else `fallback`
/// (`IslandCaptionLine`).
pub(super) fn caption_line(v: &IslandView, palette: Palette, font: TextStyle, fallback: El) -> El {
    let content = match v.caption.current() {
        Some(entry) => {
            let mut line = row()
                .key(format!("caption-{}", entry.id))
                .gap(6.0)
                .items_center()
                .child(text(entry.text.clone()).font(font).color(palette.primary()).truncate());
            if let Some(detail) = &entry.detail {
                line = line.child(text(detail.clone()).font(font).color(palette.tertiary()).nowrap());
            }
            line.a11y_hidden()
        }
        None => fallback.key("caption-fallback"),
    };
    let fade = Curve::tween(0.16, Easing::EASE_OUT);
    let transition = Transition::blur_replace().combined(Transition::offset(0.0, 3.0));
    row().key("caption").items_center().min_w(0.0).child(content.transition(transition).transition_motion(fade, fade))
}

// MARK: - Top Strip

/// The strip at the height of the menu bar (`IslandTopStrip`): content on each side of the
/// notch (the camera sits in the middle).
pub(super) fn top_strip(width: f64, notch: clicke_core::selection::Size, padding: f64, leading: El, trailing: El) -> El {
    let wing = ((width - notch.width) / 2.0).max(0.0) as f32;
    row()
        .key("strip")
        .w(width as f32)
        .h(notch.height as f32)
        .items_center()
        .child(row().key("strip-leading").w(wing).h_full().pl(padding as f32).items_center().justify_start().child(leading.shrink()))
        .child(el().w(notch.width as f32).h_full())
        .child(row().key("strip-trailing").w(wing).h_full().pr(padding as f32).items_center().justify_end().child(trailing))
}
