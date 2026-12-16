//! The typography of text annotations: coding (versions, tolerance, documents of the first
//! version), colors, looks, and the editor's text controls (`AnnotationTypographyTests.swift`).

use std::collections::HashSet;

use serde_json::{Value, json};

use super::color::AnnotationColor as C;
use super::model_tests::{plain, text_object};
use super::object::{AnnotationDocument, AnnotationKind as K, AnnotationShape};
use super::settings::{AnnotateSettings, Changes};
use super::style::AnnotationStyle;
use super::test_support::*;
use super::text::TextLayout;
use super::tool::AnnotationTool;
use super::typography::{AnnotationTypography, BackgroundShape, FontFamily, FontWeight, TextAlignment, TextCase, TextEffect, TextPreset};

fn full() -> AnnotationTypography {
    AnnotationTypography {
        family: FontFamily::new("Georgia"),
        weight: FontWeight::Bold,
        is_italic: true,
        is_underlined: true,
        is_struck_through: true,
        text_case: TextCase::Uppercase,
        alignment: TextAlignment::Center,
        letter_spacing: 0.12,
        line_height: 1.4,
        text_color: Some(C::WHITE),
        effect: TextEffect::Glow,
        effect_color: Some(C::PURPLE),
        effect_amount: 0.7,
        effect_opacity: 0.6,
        background_shape: BackgroundShape::Pill,
    }
}

fn decode_style(text: &str) -> AnnotationStyle { AnnotationStyle::from_json(&serde_json::from_str(text).unwrap()).unwrap() }

fn preset_style(preset: TextPreset) -> AnnotationStyle { AnnotationStyle::default().with_preset(preset) }

// MARK: Coding

#[test]
fn typography_survives_a_coding_round_trip() {
    let style = AnnotationStyle { typography: full(), has_shadow: false, ..AnnotationStyle::new(C::BLUE, 30.0) };
    let decoded = AnnotationStyle::from_json(&style.to_json()).unwrap();
    assert_eq!(decoded, style);
    assert_eq!(decoded.typography, full());
}

#[test]
fn typography_is_written_with_its_version() {
    let style = AnnotationStyle { typography: full(), ..Default::default() }.to_json();
    let typography = &style["typography"];
    assert_eq!(typography["version"].as_i64(), Some(AnnotationTypography::CURRENT_VERSION));
    assert_eq!(typography["family"].as_str(), Some("Georgia"));
    // Automatic colors aren't written.
    let automatic = AnnotationTypography::default().to_json();
    assert!(automatic.get("textColor").is_none() && automatic.get("effectColor").is_none());
}

#[test]
fn older_versions_can_still_read_a_look() {
    // A version before typography reads only `textPreset`: the closest of its seven looks.
    let look = |p| preset_style(p).to_json()["textPreset"].as_str().map(str::to_string);
    assert_eq!(look(TextPreset::Label).as_deref(), Some("label"));
    assert_eq!(look(TextPreset::Neon).as_deref(), Some("plain"));
    assert_eq!(look(TextPreset::Callout).as_deref(), Some("label"));
    assert_eq!(look(TextPreset::Sticker).as_deref(), Some("outline"));
}

#[test]
fn styles_of_the_first_version_keep_their_look() {
    for preset in TextPreset::LEGACY {
        let style = decode_style(&format!(r#"{{"color":{{"red":1,"green":0.23,"blue":0.19}},"size":24,"textPreset":"{}","hasShadow":false}}"#, preset.raw()));
        assert_eq!(style.typography, preset.typography(), "{}", preset.raw());
        assert_eq!(style.color, C::rgb(1.0, 0.23, 0.19));
        assert_eq!(style.size, 24.0);
        assert!(!style.has_shadow);
    }
}

#[test]
fn plain_text_with_a_shadow_becomes_a_soft_shadow() {
    let shadowed = decode_style(r#"{"textPreset":"plain","hasShadow":true}"#);
    assert_eq!(shadowed.typography.effect, TextEffect::Shadow);
    assert!(shadowed.typography.effect_opacity < 0.5);
    assert_eq!(decode_style(r#"{"textPreset":"plain","hasShadow":false}"#).typography.effect, TextEffect::None);
}

#[test]
fn a_label_of_the_first_version_looks_the_same() {
    // Contrasting text on a label of the annotation's color, as the first version drew it.
    let style = decode_style(r#"{"color":{"red":1,"green":0.23137,"blue":0.18824},"textPreset":"label"}"#);
    assert_eq!(style.typography.effect, TextEffect::Background);
    assert_eq!(style.typography.resolved_effect_color(style.color), style.color);
    assert_eq!(style.typography.resolved_text_color(style.color), C::WHITE);
}

#[test]
fn documents_of_the_first_version_open() {
    let mut text = boxed_with(K::Text, rect(10.0, 20.0, 120.0, 40.0), AnnotationStyle::new(C::BLUE, 18.0));
    text.text = "⌘⌥F".into();
    let arrow = arrow(0.0, 0.0, 50.0, 50.0);
    let document = AnnotationDocument::new([400.0, 300.0], vec![text, arrow.clone()]);
    // As the first version wrote it: each style with a look's name, no typography.
    let mut root = document.to_json();
    for (object, look) in root["objects"].as_array_mut().unwrap().iter_mut().zip([TextPreset::Code, TextPreset::Label]) {
        let style = object["style"].as_object_mut().unwrap();
        style.remove("typography");
        style.insert("textPreset".into(), Value::String(look.raw().into()));
    }
    let decoded = AnnotationDocument::from_json(&root).unwrap();
    assert_eq!(decoded.objects.len(), 2);
    let first = &decoded.objects[0];
    assert_eq!(first.text, "⌘⌥F");
    assert_eq!(first.style.typography, TextPreset::Code.typography());
    assert_eq!(first.style.size, 18.0);
    assert_eq!(first.style.color, C::BLUE);
    // Arrows never used the look: they stay as they were.
    assert_eq!(decoded.objects[1].style.color, arrow.style.color);
    assert_eq!(decoded.objects[1].shape, arrow.shape);
}

#[test]
fn typography_decodes_tolerantly() {
    let value = json!({"version":99,"family":"","weight":"extraFat","isItalic":"yes","letterSpacing":4,"lineHeight":-1,"effect":"sparkles","effectAmount":"lots","effectOpacity":3,"backgroundShape":"star","textColor":{"red":0,"green":1,"blue":0},"futureField":{"a":1}});
    let t = AnnotationTypography::from_json(&value).unwrap();
    assert_eq!(t.family, FontFamily::system());
    assert_eq!(t.weight, FontWeight::Bold);
    assert!(!t.is_italic);
    assert_eq!(t.letter_spacing, AnnotationTypography::LETTER_SPACING_RANGE.1);
    assert_eq!(t.line_height, AnnotationTypography::LINE_HEIGHT_RANGE.0);
    assert_eq!(t.effect, TextEffect::Outline);
    assert_eq!(t.effect_amount, TextEffect::Outline.default_amount());
    assert_eq!(t.effect_opacity, 1.0);
    assert_eq!(t.background_shape, BackgroundShape::Rounded);
    assert_eq!(t.text_color, Some(C::rgb(0.0, 1.0, 0.0)));
}

#[test]
fn an_unreadable_typography_falls_back_to_the_look() {
    assert_eq!(decode_style(r#"{"typography":"garbage","textPreset":"card"}"#).typography, TextPreset::Card.typography());
    assert_eq!(decode_style(r#"{"typography":[1,2]}"#).typography, AnnotationTypography::default());
}

#[test]
fn settings_remember_text_styles_and_fonts() {
    let json = r#"{"styles":{"text":{"size":30,"textPreset":"tint"}},"recentFonts":["Georgia","system-rounded","A","B","C","D"]}"#;
    let settings = AnnotateSettings::from_data(Some(json.as_bytes()));
    assert_eq!(settings.style(AnnotationTool::Text).typography, TextPreset::Tint.typography());
    assert_eq!(settings.recent_fonts.len(), AnnotateSettings::MAXIMUM_RECENT_FONTS);
    assert_eq!(settings.recent_fonts.first(), Some(&FontFamily::new("Georgia")));
    let mut edited = settings.clone();
    edited.remember_font(FontFamily::system_serif());
    edited.remember_font(FontFamily::new("Georgia"));
    assert_eq!(edited.recent_fonts[..2], [FontFamily::new("Georgia"), FontFamily::system_serif()]);
    // Another window's fonts stay when this one's are merged in.
    let mut stored = AnnotateSettings::default();
    stored.remember_font(FontFamily::system_monospaced());
    let merged = stored.merging(&Changes { fonts: vec![FontFamily::system_serif()], ..Default::default() }, &edited);
    assert_eq!(merged.recent_fonts, [FontFamily::system_serif(), FontFamily::system_monospaced()]);
}

// MARK: Case

#[test]
fn capitals_keep_the_texts_length() {
    let text = "straße, ﬁ café 👋 ǆ";
    let display = TextCase::Uppercase.display(text);
    assert_eq!(display.encode_utf16().count(), text.encode_utf16().count());
    assert!(display.starts_with("STRAßE, "));
    assert!(display.contains("CAFÉ 👋"));
    assert_eq!(TextCase::AsTyped.display(text), text);
}

// MARK: Colors

#[test]
fn automatic_colors_follow_the_key_color() {
    let outline = TextPreset::Outline.typography();
    assert_eq!(outline.resolved_text_color(C::RED), C::RED);
    assert_eq!(outline.resolved_effect_color(C::RED), C::WHITE);
    assert_eq!(outline.resolved_effect_color(C::YELLOW), C::INK);
    let card = TextPreset::Card.typography();
    assert_eq!(card.resolved_text_color(C::BLUE), C::BLUE);
    // Yellow on white doesn't read: the text goes dark.
    assert_eq!(card.resolved_text_color(C::YELLOW), C::INK);
    let tint = TextPreset::Tint.typography();
    assert_eq!(tint.resolved_effect_color(C::GREEN), C::GREEN);
    assert_eq!(tint.resolved_text_color(C::GREEN), C::GREEN);
    assert_eq!(TextPreset::Code.typography().resolved_text_color(C::INK), C::WHITE);
    let mut custom = TextPreset::Label.typography();
    custom.text_color = Some(C::YELLOW);
    custom.effect_color = Some(C::INK);
    assert_eq!(custom.resolved_text_color(C::RED), C::YELLOW);
    assert_eq!(custom.resolved_effect_color(C::RED), C::INK);
    let glow = TextPreset::Neon.typography();
    assert_eq!(glow.resolved_effect_color(C::RED), C::RED);
    assert_eq!(glow.resolved_text_color(C::RED), C::RED.mixed(C::WHITE, 0.6));
    let marker = TextPreset::Marker.typography();
    assert_eq!(marker.resolved_effect_color(C::YELLOW), C::YELLOW);
    assert_eq!(marker.resolved_text_color(C::YELLOW), C::INK);
}

// MARK: Looks

#[test]
fn every_look_is_recognized() {
    for preset in TextPreset::ALL {
        let mut style = preset.applied(&AnnotationStyle::new(C::GREEN, 20.0));
        assert_eq!(style.text_preset(), Some(preset));
        assert_eq!(style.has_shadow, preset.has_shadow());
        // Alignment isn't part of a look.
        style.typography.alignment = TextAlignment::Right;
        assert_eq!(style.text_preset(), Some(preset));
        assert_eq!(preset.applied(&style).typography.alignment, TextAlignment::Right);
    }
    assert_eq!(TextPreset::ALL.iter().map(|p| p.typography()).collect::<HashSet<_>>().len(), TextPreset::ALL.len());
    let mut custom = TextPreset::Title.typography();
    custom.letter_spacing = 0.3;
    assert_eq!(TextPreset::matching(&custom), None);
}

// MARK: Editing

#[test]
fn text_controls_change_the_selected_text() {
    let text = text_object("Hi", point(50.0, 50.0), plain(24.0));
    let mut model = model_with(400.0, 300.0, vec![text.clone()]);
    model.set_selection(HashSet::from([text.id]));
    model.set_text_preset(TextPreset::Callout);
    assert_eq!(model.objects()[0].style.text_preset(), Some(TextPreset::Callout));
    assert_eq!(model.style().typography, model.objects()[0].style.typography);
    model.set_font_family(FontFamily::system_serif());
    model.set_font_weight(FontWeight::Heavy);
    model.set_italic(true);
    model.set_underlined(true);
    model.set_text_case(TextCase::Uppercase);
    model.set_text_alignment(TextAlignment::Center);
    model.set_letter_spacing(9.0, false);
    model.set_line_height(1.5, false);
    model.set_text_effect(TextEffect::Glow);
    model.set_text_effect_amount(0.9, false);
    model.set_text_effect_opacity(0.4, false);
    model.set_text_effect_color(Some(C::BLUE), false);
    model.set_text_color(Some(C::WHITE), false);
    model.set_text_size(48.0, false);
    let t = model.objects()[0].style.typography.clone();
    assert_eq!(t.family, FontFamily::system_serif());
    assert_eq!(t.weight, FontWeight::Heavy);
    assert!(t.is_italic && t.is_underlined);
    assert!(t.text_case == TextCase::Uppercase && t.alignment == TextAlignment::Center);
    assert_eq!(t.letter_spacing, AnnotationTypography::LETTER_SPACING_RANGE.1);
    assert_eq!(t.line_height, 1.5);
    assert!(t.effect == TextEffect::Glow && t.effect_amount == 0.9 && t.effect_opacity == 0.4);
    assert!(t.effect_color == Some(C::BLUE) && t.text_color == Some(C::WHITE));
    assert_eq!(model.objects()[0].style.size, 48.0);
    // The box follows the text's new size.
    let size = TextLayout::make("Hi", &model.objects()[0].style).size;
    let r = model.objects()[0].rect().unwrap();
    assert_eq!([r.width, r.height], size);
    // Each change is a step.
    model.undo();
    assert_eq!(model.objects()[0].style.size, 24.0);
    assert_eq!(model.objects()[0].style.typography.text_color, Some(C::WHITE));
}

#[test]
fn a_new_effect_starts_from_its_defaults() {
    let mut model = model();
    model.select_tool(AnnotationTool::Text);
    model.set_text_effect(TextEffect::Background);
    model.set_text_effect_amount(1.0, false);
    model.set_text_effect_color(Some(C::GREEN), false);
    model.set_text_effect(TextEffect::Shadow);
    let t = model.style().typography.clone();
    assert_eq!(t.effect, TextEffect::Shadow);
    assert_eq!(t.effect_amount, TextEffect::Shadow.default_amount());
    assert_eq!(t.effect_opacity, TextEffect::Shadow.default_opacity());
    assert_eq!(t.effect_color, None);
    // What's drawn next uses it.
    model.pointer_down(point(100.0, 100.0), super::model::Modifiers::NONE, 1);
    assert_eq!(model.objects()[0].style.typography.effect, TextEffect::Shadow);
}

#[test]
fn a_font_without_the_weight_takes_its_nearest() {
    let mut model = model();
    model.select_tool(AnnotationTool::Text);
    model.set_font_weight(FontWeight::Black);
    model.set_font_family(FontFamily::new("Georgia"));
    assert_eq!(model.style().typography.weight, FontWeight::Bold);
    assert_eq!(model.settings().recent_fonts.first(), Some(&FontFamily::new("Georgia")));
    model.set_font_weight(FontWeight::UltraLight);
    model.set_font_family(FontFamily::system());
    // SF Pro has every weight.
    assert_eq!(model.style().typography.weight, FontWeight::UltraLight);
}

#[test]
fn looks_leave_other_annotations_alone() {
    let a = arrow(10.0, 10.0, 90.0, 90.0);
    let style = AnnotationStyle { has_shadow: false, ..plain(24.0) };
    let text = text_object("Hi", point(150.0, 50.0), style);
    let mut model = model_with(400.0, 300.0, vec![text.clone(), a.clone()]);
    model.set_selection(HashSet::from([text.id, a.id]));
    model.set_text_preset(TextPreset::Sticker);
    model.set_text_size(60.0, false);
    assert_eq!(model.objects()[0].style.text_preset(), Some(TextPreset::Sticker));
    assert!(model.objects()[0].style.has_shadow);
    assert_eq!(model.objects()[1].style, a.style);
}

#[test]
fn the_text_being_typed_takes_the_new_look() {
    let mut model = model();
    model.select_tool(AnnotationTool::Text);
    model.pointer_down(point(100.0, 100.0), super::model::Modifiers::NONE, 1);
    model.update_editing_text("Hello");
    model.set_text_preset(TextPreset::Label);
    model.set_font_family(FontFamily::system_rounded());
    assert!(model.editing_text_id().is_some());
    assert_eq!(model.objects()[0].style.typography.effect, TextEffect::Background);
    assert_eq!(model.objects()[0].style.typography.family, FontFamily::system_rounded());
    // And the tool remembers it for the next text.
    model.end_text_editing();
    assert_eq!(model.drawing_style(AnnotationTool::Text).typography.family, FontFamily::system_rounded());
}

#[test]
fn shapes_keep_their_swift_json() {
    let shape = AnnotationShape::Segment { start: point(1.0, 2.0), end: point(3.0, 4.0), bend: 5.0 };
    assert_eq!(shape.to_json(), json!({"segment": {"start": [1.0, 2.0], "end": [3.0, 4.0], "bend": 5.0}}));
    let shape = AnnotationShape::Box(rect(1.0, 2.0, 3.0, 4.0));
    assert_eq!(shape.to_json(), json!({"box": {"_0": [[1.0, 2.0], [3.0, 4.0]]}}));
}
