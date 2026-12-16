//! The text sections of Annotate's inspector (`AnnotateTextInspector.swift`), for the Text tool
//! and selected texts: Text Styles (ready-made looks), Font (family, weight, size, style,
//! alignment, spacing, text color) and Effect. Every change applies like the style's.

use clicke_core::annotate::color::AnnotationColor;
use clicke_core::annotate::geometry::{self, Rect};
use clicke_core::annotate::model::AnnotationModel;
use clicke_core::annotate::object::{AnnotationKind, AnnotationObject, AnnotationShape};
use clicke_core::annotate::style::AnnotationStyle;
use clicke_core::annotate::text::TextLayout;
use clicke_core::annotate::typography::{AnnotationTypography, BackgroundShape, FontWeight, TextAlignment, TextCase, TextEffect, TextPreset};
use rune::{El, PopupItem, PopupMenu, Tx, col, el, icon, row, text};

use super::inspector::{stacked, swatch, wide_slider, well};
use super::render::{self, Frame};
use super::{canvas, edit, font_picker, glyphs};
use crate::app::Clicke;
use crate::editor::inspector::controls::{self as c, BODY, CALLOUT, Ink, Segment};
use crate::i18n::tr_pro as tr;

/// A preview tile's height (`TextPreviewTile`).
const TILE_HEIGHT: f32 = 36.0;
const WEIGHT_MENU_KEY: &str = "text-weight-menu";
/// The size slider's sizes, in points (the keys reach the tool's whole range).
const SLIDER_SIZES: (f64, f64) = (8.0, 200.0);

pub fn sections(s: &Clicke, ink: &Ink, model: &AnnotationModel, overlays: &mut Vec<El>) -> Vec<El> {
    vec![styles(ink, model), font(s, ink, model, overlays), effect(s, ink, model, overlays)]
}

// MARK: - Text Styles

fn styles(ink: &Ink, model: &AnnotationModel) -> El {
    let style = model.style();
    let current = style.text_preset();
    let tiles: Vec<El> = TextPreset::ALL
        .into_iter()
        .map(|preset| {
            let preview = preview(&preset.applied(&AnnotationStyle::new(style.color, 17.0)), tr(preset.title()));
            tile(ink, format!("preset-{}", preset.raw()), tr(preset.title()), current == Some(preset), preview, move |s, tx| {
                edit(s, tx, |m| m.set_text_preset(preset));
            })
        })
        .collect();
    c::section(ink, "annotate-text-styles", Some(c::header(ink, "Text Styles", None)), vec![grid("preset-grid", tiles)], Some(tr("A starting point: change anything after.")))
}

/// Tiles three by row.
fn grid(key: &str, tiles: Vec<El>) -> El {
    let mut rows = Vec::new();
    let mut tiles = tiles.into_iter().peekable();
    let mut r = 0;
    while tiles.peek().is_some() {
        let mut cells: Vec<El> = tiles.by_ref().take(3).map(|t| t.grow(1.0).flex_basis(0.0)).collect();
        while cells.len() < 3 {
            cells.push(el().grow(1.0).flex_basis(0.0));
        }
        rows.push(row().key(format!("row-{r}")).w_full().gap(6.0).children(cells));
        r += 1;
    }
    col().key(key.to_string()).w_full().py(4.0).gap(6.0).children(rows)
}

/// A tile showing what a look or an effect does, a ring when chosen (its colors are its own).
fn tile(ink: &Ink, key: String, title: String, selected: bool, preview: El, press: impl Fn(&mut Clicke, &mut Tx) + 'static) -> El {
    let mut b = el()
        .key(key)
        .h(TILE_HEIGHT)
        .radius(c::RADIUS)
        .fill(ink.tile)
        .clip_rounded(c::RADIUS)
        .items_center()
        .justify_center()
        .role("radio")
        .checked(selected)
        .label(title.clone())
        .help(title)
        .child(preview);
    if selected {
        b = b.child(el().absolute(0.0, 0.0).w_full().h_full().radius(c::RADIUS).border(1.5, ink.ink).inert());
    } else {
        b = b.child(el().absolute(0.0, 0.0).w_full().h_full().radius(c::RADIUS).border(1.0, ink.border).inert()).hover(ink.tile_hover).on_press(press);
    }
    b
}

/// One text annotation in `style`, drawn by the renderer, fitted in a tile.
fn preview(style: &AnnotationStyle, words: String) -> El {
    let layout = TextLayout::make(&words, style);
    let mut object = AnnotationObject::new(AnnotationKind::Text, AnnotationShape::Box(Rect::new(0.0, 0.0, layout.size[0], layout.size[1])), style.clone());
    object.text = words;
    // Room for what paints outside the box: glows, shadows.
    let painted = geometry::painted_bounds(&object).inset(-1.0, -1.0);
    let (w, h) = (84.0, TILE_HEIGHT as f64 - 6.0);
    let scale = (w / painted.width).min(h / painted.height).min(1.0);
    let origin = [(w - painted.width * scale) / 2.0 - painted.x * scale, (h - painted.height * scale) / 2.0 - painted.y * scale];
    el().size(w as f32, h as f32).inert().child(render::annotation(&object, Frame { zoom: scale, origin }))
}

// MARK: - Font

fn font(s: &Clicke, ink: &Ink, model: &AnnotationModel, overlays: &mut Vec<El>) -> El {
    let typography = &model.style().typography;
    let mut rows = vec![family_row(s, ink, model, overlays)];
    rows.push(c::labeled(ink, "text-weight", &tr("Weight"), weight_menu(ink, typography)));
    rows.push(size_row(ink, model));
    rows.push(stacked(ink, "text-style", &tr("Style"), None, vec![row().key("toggles").gap(8.0).child(toggles(ink, typography)).child(case_picker(ink, typography))]));
    let alignments = TextAlignment::ALL.iter().map(|a| Segment::glyph(glyphs::sf(a.symbol()), tr(a.title()))).collect();
    let alignment = TextAlignment::ALL.iter().position(|a| *a == typography.alignment);
    rows.push(stacked(
        ink,
        "text-alignment",
        &tr("Alignment"),
        None,
        vec![c::segmented(ink, "alignments", &tr("Alignment"), alignments, alignment, false, c::CHIP_HEIGHT, true, |s, i, tx| {
            edit(s, tx, |m| m.set_text_alignment(TextAlignment::ALL[i]));
        })],
    ));
    let spacing = typography.letter_spacing;
    let spacing_value = if spacing.abs() < 0.0005 { canvas::percent(0.0) } else { format!("{}{}", if spacing > 0.0 { "+" } else { "" }, canvas::percent(spacing)) };
    rows.push(stacked(
        ink,
        "text-letter-spacing",
        &tr("Letter Spacing"),
        Some(spacing_value),
        vec![wide_slider(ink, "letter-spacing", &tr("Letter Spacing"), spacing, AnnotationTypography::LETTER_SPACING_RANGE, |s, v, _, tx| {
            edit(s, tx, |m| m.set_letter_spacing(snapped(v, 0.0), true));
        })
        .help(tr("Space between letters"))],
    ));
    rows.push(stacked(
        ink,
        "text-line-spacing",
        &tr("Line Spacing"),
        Some(canvas::percent(typography.line_height)),
        vec![wide_slider(ink, "line-spacing", &tr("Line Spacing"), typography.line_height, AnnotationTypography::LINE_HEIGHT_RANGE, |s, v, _, tx| {
            edit(s, tx, |m| m.set_line_height(snapped(v, 1.0), true));
        })
        .help(tr("Space between the lines of a text"))],
    ));
    let style = model.style();
    rows.push(color_row(
        s,
        ink,
        model,
        overlays,
        ColorTarget::Text,
        &tr("Text Color"),
        typography.text_color,
        typography.resolved_text_color(style.color),
        tr("The annotation’s color, or what reads best on its background"),
    ));
    c::section(ink, "annotate-font", Some(c::header(ink, "Font", None)), rows, None)
}

/// Sliders stick to the usual value as they pass it.
fn snapped(value: f64, usual: f64) -> f64 { if (value - usual).abs() < 0.012 { usual } else { (value * 1000.0).round() / 1000.0 } }

/// The family, in its own face; opens the font picker.
fn family_row(s: &Clicke, ink: &Ink, model: &AnnotationModel, overlays: &mut Vec<El>) -> El {
    let typography = &model.style().typography;
    let family = &typography.family;
    let name = clicke_mac::annotation_text::display_name(family);
    let face = font_picker::face(family, typography.weight, 17.0, &name);
    let button = row()
        .key(font_picker::ANCHOR_KEY)
        .w_full()
        .min_h(36.0)
        .px(10.0)
        .gap(8.0)
        .items_center()
        .radius(c::RADIUS)
        .fill(ink.k.c.bg_button_neutral)
        .border(1.0, if s.annotate.fonts.is_some() { ink.border_strong } else { ink.border })
        .role("button")
        .label(crate::i18n::trf("Font: %@", &[&name]))
        .help(tr("Choose a font"))
        .hover(ink.tile_hover)
        .on_press(|s: &mut Clicke, _: &mut Tx| font_picker::toggle(s))
        .child(text(name.clone()).font(face).color(ink.label).truncate().grow(1.0).shrink())
        .child(icon(&glyphs::CHEVRON_UP_DOWN, 13.0).color(ink.secondary));
    if let Some(picker) = &s.annotate.fonts {
        font_picker::popover(ink, picker, family, typography.weight, &model.settings().recent_fonts, overlays);
    }
    let mut content = vec![button];
    if !clicke_mac::annotation_text::is_installed(family) {
        content.push(
            row()
                .key("missing")
                .w_full()
                .gap(6.0)
                .items_start()
                .child(icon(glyphs::sf("exclamationmark.triangle.fill"), 13.0).color(crate::editor::canvas::srgb(1.0, 0.62, 0.04, 1.0)))
                .child(text(tr("This font isn’t on this Mac: the text shows in SF Pro.")).font(CALLOUT).color(ink.secondary).wrap().grow(1.0).shrink()),
        );
    }
    stacked(ink, "text-family", &tr("Font"), None, content)
}

/// The family's weights (and the current one, even when the family lacks it), in a menu.
fn weight_menu(ink: &Ink, typography: &AnnotationTypography) -> El {
    let current = typography.weight;
    row()
        .key(WEIGHT_MENU_KEY)
        .h(c::CHIP_HEIGHT)
        .px(10.0)
        .gap(6.0)
        .items_center()
        .radius(c::RADIUS)
        .fill(ink.k.c.bg_button_neutral)
        .border(1.0, ink.border)
        .role("button")
        .label(tr("Weight"))
        .hover(ink.tile_hover)
        .on_press(show_weights)
        .child(text(tr(current.title())).font(BODY).color(ink.label).nowrap())
        .child(icon(&glyphs::CHEVRON_UP_DOWN, 11.0).color(ink.secondary))
}

fn show_weights(s: &mut Clicke, tx: &mut Tx) {
    let Some(typography) = s.annotate.session.as_ref().map(|x| x.model.style().typography.clone()) else { return };
    let mut weights = clicke_mac::annotation_text::available_weights(&typography.family);
    if !weights.contains(&typography.weight) {
        weights.push(typography.weight);
        weights.sort_by_key(|w| *w as usize);
    }
    let menu = PopupMenu::new().items(weights.iter().map(|w| PopupItem::new(w.raw(), tr(w.title())).checked(*w == typography.weight)));
    tx.popup_menu(menu, WEIGHT_MENU_KEY, |s: &mut Clicke, picked: Option<&str>, tx: &mut Tx| {
        if let Some(weight) = picked.and_then(FontWeight::from_raw) {
            edit(s, tx, |m| m.set_font_weight(weight));
        }
    });
}

/// The text size: a slider whose steps look even (small sizes get room).
fn size_row(ink: &Ink, model: &AnnotationModel) -> El {
    let size = model.style().size / model.style_unit;
    let slider = wide_slider(ink, "text-size", &tr("Size"), position(size), (0.0, 1.0), |s, v, _, tx| {
        edit(s, tx, |m| m.set_text_size(size_at(v), true));
    });
    let content = row()
        .key("size")
        .w_full()
        .gap(10.0)
        .items_center()
        .child(icon(&glyphs::SIZE_SMALLER, 14.0).color(ink.secondary))
        .child(slider.grow(1.0).shrink())
        .child(icon(&glyphs::SIZE_LARGER, 16.0).color(ink.secondary));
    // Not ported yet: typing an exact size (the slider, `[` and `]` set it).
    stacked(ink, "text-size", &tr("Size"), Some(super::inspector::points(size)), vec![content]).help(tr("[ and ] make it smaller or larger"))
}

/// Where a size is on the slider (0…1).
pub fn position(size: f64) -> f64 {
    let (low, high) = SLIDER_SIZES;
    (size.clamp(low, high) / low).ln() / (high / low).ln()
}

/// The size at a slider position, in whole points.
pub fn size_at(position: f64) -> f64 {
    let (low, high) = SLIDER_SIZES;
    (low * (high / low).powf(position)).round()
}

/// Italic, underline and strikethrough.
fn toggles(ink: &Ink, typography: &AnnotationTypography) -> El {
    let toggle = |key: &str, glyph: &'static rune::Icon, title: &str, on: bool, set: fn(&mut AnnotationModel, bool)| {
        let mut b = el()
            .key(key.to_string())
            .size(32.0, c::CHIP_HEIGHT - 2.0)
            .radius(c::RADIUS - 1.0)
            .items_center()
            .justify_center()
            .role("switch")
            .checked(on)
            .label(tr(title))
            .help(tr(title))
            .on_press(move |s: &mut Clicke, tx: &mut Tx| {
                edit(s, tx, |m| set(m, !on));
            })
            .child(icon(glyph, 14.0).color(if on { ink.label } else { ink.secondary }));
        b = if on { b.fill(ink.section).border(0.5, ink.border_strong) } else { b.hover(ink.tile_hover) };
        b
    };
    row()
        .key("style-toggles")
        .h(c::CHIP_HEIGHT + 2.0)
        .padding(1.0)
        .gap(0.0)
        .radius(c::RADIUS)
        .fill(ink.tile)
        .border(0.5, ink.border)
        .child(toggle("italic", &glyphs::ITALIC, "Italic", typography.is_italic, AnnotationModel::set_italic))
        .child(toggle("underline", &glyphs::UNDERLINE, "Underline", typography.is_underlined, AnnotationModel::set_underlined))
        .child(toggle("strikethrough", &glyphs::STRIKETHROUGH, "Strikethrough", typography.is_struck_through, AnnotationModel::set_struck_through))
}

/// As typed (Aa) or in capitals (AA).
fn case_picker(ink: &Ink, typography: &AnnotationTypography) -> El {
    let segments = TextCase::ALL
        .iter()
        .map(|t| Segment { title: Some(if *t == TextCase::Uppercase { "AA".into() } else { "Aa".into() }), glyph: None, help: Some(tr(t.title())) })
        .collect();
    let current = TextCase::ALL.iter().position(|t| *t == typography.text_case);
    c::segmented(ink, "case", &tr("Case"), segments, current, false, c::CHIP_HEIGHT, true, |s, i, tx| {
        edit(s, tx, |m| m.set_text_case(TextCase::ALL[i]));
    })
}

// MARK: - Colors

#[derive(Clone, Copy)]
enum ColorTarget {
    Text,
    Effect,
}

impl ColorTarget {
    fn set(self, m: &mut AnnotationModel, color: Option<AnnotationColor>, coalescing: bool) {
        match self {
            ColorTarget::Text => m.set_text_color(color, coalescing),
            ColorTarget::Effect => m.set_text_effect_color(color, coalescing),
        }
    }
}

/// A color of the text or of its effect: Automatic, the palette's, or any color.
#[allow(clippy::too_many_arguments)]
fn color_row(
    s: &Clicke,
    ink: &Ink,
    model: &AnnotationModel,
    overlays: &mut Vec<El>,
    target: ColorTarget,
    title: &str,
    color: Option<AnnotationColor>,
    automatic: AnnotationColor,
    automatic_help: String,
) -> El {
    let value = match color {
        Some(c) => c.palette_name().map(tr).unwrap_or_else(|| tr("Custom")),
        None => tr("Automatic"),
    };
    let prefix = match target {
        ColorTarget::Text => "text-color",
        ColorTarget::Effect => "effect-color",
    };
    let palette = row().key("palette").w_full().children(AnnotationColor::PALETTE.iter().enumerate().map(|(i, &swatch_color)| {
        el().grow(1.0).flex_basis(0.0).items_center().child(swatch(ink, format!("{prefix}-{i}"), swatch_color, 32.0, color == Some(swatch_color), move |s, tx| {
            edit(s, tx, |m| target.set(m, Some(swatch_color), false));
        }))
    }));
    let mut auto = row()
        .key("automatic")
        .h(c::CHIP_HEIGHT)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .radius(c::RADIUS)
        .role("button")
        .checked(color.is_none())
        .label(tr("Automatic"))
        .help(automatic_help)
        .hover(ink.tile_hover)
        .on_press(move |s: &mut Clicke, tx: &mut Tx| {
            edit(s, tx, |m| target.set(m, None, false));
        })
        .child(el().size(14.0, 14.0).radius(7.0).fill(render::color(automatic)).border(1.0, ink.border_strong))
        .child(text(tr("Automatic")).font(BODY).color(ink.label).nowrap());
    if color.is_none() {
        auto = auto.child(icon(glyphs::sf("checkmark"), 12.0).color(ink.label));
    }
    let mut other = row().key("other").w_full().gap(6.0).items_center().child(auto).child(el().grow(1.0));
    for (i, &custom) in model.settings().custom_colors.iter().take(2).enumerate() {
        other = other.child(swatch(ink, format!("{prefix}-custom-{i}"), custom, 32.0, color == Some(custom), move |s, tx| {
            edit(s, tx, |m| target.set(m, Some(custom), false));
        }));
    }
    let key = match target {
        ColorTarget::Text => "annotate-text-color",
        ColorTarget::Effect => "annotate-effect-color",
    };
    let setter: fn(&mut AnnotationModel, AnnotationColor) = match target {
        ColorTarget::Text => |m, c| m.set_text_color(Some(c), true),
        ColorTarget::Effect => |m, c| m.set_text_effect_color(Some(c), true),
    };
    other = other.child(well(s, ink, overlays, key, tr("Pick any color"), color.unwrap_or(automatic), setter));
    stacked(ink, prefix, title, Some(value), vec![palette, other])
}

// MARK: - Effect

fn effect(s: &Clicke, ink: &Ink, model: &AnnotationModel, overlays: &mut Vec<El>) -> El {
    let style = model.style();
    let typography = &style.typography;
    let current = typography.effect;
    let tiles = TextEffect::ALL
        .into_iter()
        .map(|candidate| {
            tile(ink, format!("effect-{}", candidate.raw()), tr(candidate.title()), current == candidate, effect_preview(candidate, style), move |s, tx| {
                edit(s, tx, |m| m.set_text_effect(candidate));
            })
        })
        .collect();
    let mut rows = vec![grid("effect-grid", tiles)];
    if current != TextEffect::None {
        rows.push(color_row(
            s,
            ink,
            model,
            overlays,
            ColorTarget::Effect,
            &tr(current.color_title()),
            typography.effect_color,
            typography.resolved_effect_color(style.color),
            tr("A color that goes with the text"),
        ));
        if let Some(title) = current.amount_title() {
            rows.push(stacked(
                ink,
                "effect-amount",
                &tr(title),
                Some(canvas::percent(typography.effect_amount)),
                vec![wide_slider(ink, "effect-amount", &tr(title), typography.effect_amount, (0.0, 1.0), |s, v, _, tx| {
                    edit(s, tx, |m| m.set_text_effect_amount(v, true));
                })],
            ));
        }
        if let Some(title) = current.opacity_title() {
            rows.push(stacked(
                ink,
                "effect-opacity",
                &tr(title),
                Some(canvas::percent(typography.effect_opacity)),
                vec![wide_slider(ink, "effect-opacity", &tr(title), typography.effect_opacity, (0.05, 1.0), |s, v, _, tx| {
                    edit(s, tx, |m| m.set_text_effect_opacity(v, true));
                })],
            ));
        }
        if current == TextEffect::Background {
            let segments = BackgroundShape::ALL.iter().map(|b| Segment::title(tr(b.title()))).collect();
            let shape = BackgroundShape::ALL.iter().position(|b| *b == typography.background_shape);
            rows.push(stacked(
                ink,
                "effect-shape",
                &tr("Shape"),
                None,
                vec![c::segmented(ink, "background-shapes", &tr("Shape"), segments, shape, false, c::CHIP_HEIGHT, true, |s, i, tx| {
                    edit(s, tx, |m| m.set_text_background_shape(BackgroundShape::ALL[i]));
                })],
            ));
        }
        if current.accepts_drop_shadow() {
            rows.push(c::switch(ink, "effect-shadow", &tr("Drop Shadow"), style.has_shadow, true, Some(&tr("A soft shadow lifts it off the image")), |s, tx| {
                edit(s, tx, |m| {
                    let on = !m.style().has_shadow;
                    m.set_shadow(on)
                });
            }));
        }
    }
    c::section(ink, "annotate-effect", Some(c::header(ink, "Effect", Some(tr(current.title())))), rows, None)
}

/// “Aa” in the style's font and color, with `effect` (its own defaults when it isn't the
/// current one).
fn effect_preview(effect: TextEffect, style: &AnnotationStyle) -> El {
    let mut sample = AnnotationStyle { has_shadow: effect.accepts_drop_shadow() && style.has_shadow, ..AnnotationStyle::new(style.color, 20.0) };
    sample.typography = style.typography.clone();
    sample.typography.is_underlined = false;
    sample.typography.is_struck_through = false;
    sample.typography.text_case = TextCase::AsTyped;
    sample.typography.letter_spacing = 0.0;
    if sample.typography.effect != effect {
        sample.typography.effect = effect;
        sample.typography.effect_amount = effect.default_amount();
        sample.typography.effect_opacity = effect.default_opacity();
        sample.typography.effect_color = None;
    }
    preview(&sample, "Aa".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_slider_round_trips() {
        for size in [8.0, 17.0, 24.0, 64.0, 200.0] {
            assert_eq!(size_at(position(size)), size);
        }
        assert_eq!(position(4.0), 0.0);
        assert_eq!(position(400.0), 1.0);
    }

    #[test]
    fn sliders_snap_to_the_usual_value() {
        assert_eq!(snapped(0.005, 0.0), 0.0);
        assert_eq!(snapped(1.011, 1.0), 1.0);
        assert_eq!(snapped(0.1234, 0.0), 0.123);
    }
}
