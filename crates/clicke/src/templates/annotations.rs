//! A template's marks as the image's annotations: Swift's `AnnotationDocument` JSON (the payload
//! of the Annotate overlay, `ScreenshotTemplates.textOverlays`), so Annotate opens them as its
//! own objects, editable. Every key the Swift encoder writes is written.

use clicke_core::color::Rgba;
use clicke_core::templates::marks::{MarkKind, MarkShape, TemplateMark, TextAlignment, TextEffect, TextPreset};
use serde_json::{Value, json};

/// The marks of a composition, for Annotate.
#[derive(Clone, Debug, PartialEq)]
pub struct TemplateAnnotations {
    /// Swift's `AnnotationDocument`: `{"canvasSize": [w, h], "objects": […]}`.
    pub document: Value,
    /// Canvas points per layer point of the largest layer, its own scale left out
    /// (`CanvasOverlayFrame.contentScale`).
    pub content_scale: f64,
}

/// The document of `marks` on a canvas of `canvas` points. `seed` makes the objects' ids and
/// seeds (fresh for each application).
pub fn document(marks: &[TemplateMark], canvas: [f64; 2], seed: u64) -> Value {
    let objects: Vec<Value> = marks.iter().enumerate().map(|(i, m)| object(m, splitmix(seed.wrapping_add(i as u64)))).collect();
    json!({ "canvasSize": [canvas[0], canvas[1]], "objects": objects })
}

/// One object (`AnnotationObject`'s synthesized coding).
fn object(mark: &TemplateMark, random: u64) -> Value {
    let kind = match mark.kind {
        MarkKind::Text => "text",
        MarkKind::Pen => "pen",
        MarkKind::Rectangle => "rectangle",
        MarkKind::Counter => "counter",
        MarkKind::Spotlight => "spotlight",
    };
    let shape = match &mark.shape {
        MarkShape::Box(r) => json!({ "box": { "_0": [[r.x, r.y], [r.w, r.h]] } }),
        MarkShape::Stroke(points) => json!({ "stroke": { "_0": points.iter().map(|p| json!([p[0], p[1]])).collect::<Vec<_>>() } }),
    };
    json!({
        "id": uuid(random),
        "kind": kind,
        "shape": shape,
        "style": style(mark),
        "text": mark.text,
        "number": mark.number,
        "seed": splitmix(random).max(1),
    })
}

/// `AnnotationStyle`'s coding: the tool's defaults, the template's color and size, and for texts
/// the preset's typography (its alignment kept).
fn style(mark: &TemplateMark) -> Value {
    let s = &mark.style;
    let text = mark.kind == MarkKind::Text;
    // Texts' presets draw no annotation shadow, nor do spotlights; the other tools do.
    let has_shadow = !matches!(mark.kind, MarkKind::Text | MarkKind::Spotlight);
    let typography = if text { typography(s.preset, s.alignment) } else { default_typography() };
    json!({
        "color": rgba(s.color),
        "size": s.size,
        "fill": "none",
        "arrowStyle": "standard",
        "typography": typography,
        "textPreset": legacy_preset(text.then_some(s.preset)),
        "counterStyle": "decimal",
        "censorMode": "pixelate",
        "spotlightShape": "rectangle",
        "dimming": 0.55,
        "magnification": 2.0,
        "hasShadow": has_shadow,
    })
}

fn rgba(c: Rgba) -> Value { json!({ "red": c.red, "green": c.green, "blue": c.blue, "alpha": c.alpha }) }

/// A preset's typography (`TextPreset.typography`, written as `AnnotationTypography` codes it).
fn typography(preset: TextPreset, alignment: TextAlignment) -> Value {
    let t = preset.typography();
    let weight = match t.weight as i64 {
        w if w >= 800 => "heavy",
        w if w >= 700 => "bold",
        w if w >= 600 => "semibold",
        w if w >= 500 => "medium",
        _ => "regular",
    };
    let effect = match t.effect {
        TextEffect::None => "none",
        TextEffect::Shadow => "shadow",
        TextEffect::Outline => "outline",
    };
    json!({
        "version": 1,
        "family": t.family.unwrap_or("system"),
        "weight": weight,
        "isItalic": false,
        "isUnderlined": false,
        "isStruckThrough": false,
        "textCase": "asTyped",
        "alignment": match alignment {
            TextAlignment::Left => "left",
            TextAlignment::Center => "center",
            TextAlignment::Right => "right",
        },
        "letterSpacing": t.letter_spacing,
        "lineHeight": t.line_height,
        "effect": effect,
        "effectAmount": t.effect_amount,
        "effectOpacity": t.effect_opacity,
        "backgroundShape": "rounded",
    })
}

/// `AnnotationTypography()`: what a non-text object carries.
fn default_typography() -> Value {
    json!({
        "version": 1, "family": "system", "weight": "bold", "isItalic": false, "isUnderlined": false,
        "isStruckThrough": false, "textCase": "asTyped", "alignment": "left", "letterSpacing": 0.0,
        "lineHeight": 1.0, "effect": "outline", "effectAmount": 0.5, "effectOpacity": 1.0, "backgroundShape": "rounded",
    })
}

/// The look older versions knew (`closestLegacyPreset`): Title's shadow is "shadow", Plain is
/// "plain", Handwritten's outline (and a default typography's) is "outline".
fn legacy_preset(preset: Option<TextPreset>) -> &'static str {
    match preset {
        Some(TextPreset::Title) => "shadow",
        Some(TextPreset::Plain) => "plain",
        Some(TextPreset::Handwritten) | None => "outline",
    }
}

/// A version 4 UUID from `random`'s bits (uppercase, as Foundation writes them).
fn uuid(random: u64) -> String {
    let (a, b) = (random, splitmix(random ^ 0x9E37_79B9_7F4A_7C15));
    let bytes: Vec<u8> = a.to_be_bytes().into_iter().chain(b.to_be_bytes()).collect();
    let mut b16 = [0u8; 16];
    b16.copy_from_slice(&bytes);
    b16[6] = (b16[6] & 0x0F) | 0x40;
    b16[8] = (b16[8] & 0x3F) | 0x80;
    let hex: String = b16.iter().map(|b| format!("{b:02X}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}
