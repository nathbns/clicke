//! Annotation colors (`AnnotationColor` of `AnnotationStyle.swift`): sRGB components, the
//! palette, luminance and contrast.

use serde_json::{Value, json};

use super::json_f64;

/// An annotation color, in sRGB, components clamped to 0…1. Coded
/// `{"red":…,"green":…,"blue":…,"alpha":…}`; decoding is tolerant (a missing component is 0,
/// a missing alpha 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnnotationColor {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

impl Eq for AnnotationColor {}

impl std::hash::Hash for AnnotationColor {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        for c in [self.red, self.green, self.blue, self.alpha] {
            state.write_u64(c.to_bits());
        }
    }
}

fn clamped(value: f64) -> f64 { if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 } }

impl AnnotationColor {
    pub fn new(red: f64, green: f64, blue: f64, alpha: f64) -> AnnotationColor {
        AnnotationColor { red: clamped(red), green: clamped(green), blue: clamped(blue), alpha: clamped(alpha) }
    }

    /// An opaque color.
    pub fn rgb(red: f64, green: f64, blue: f64) -> AnnotationColor { AnnotationColor::new(red, green, blue, 1.0) }

    /// `0xRRGGBB`.
    pub const fn hex(hex: u32) -> AnnotationColor {
        AnnotationColor {
            red: ((hex >> 16) & 0xFF) as f64 / 255.0,
            green: ((hex >> 8) & 0xFF) as f64 / 255.0,
            blue: (hex & 0xFF) as f64 / 255.0,
            alpha: 1.0,
        }
    }

    pub fn with_alpha(self, alpha: f64) -> AnnotationColor { AnnotationColor::new(self.red, self.green, self.blue, alpha) }

    /// This color moved `amount` (0…1) of the way to `other`.
    pub fn mixed(self, other: AnnotationColor, amount: f64) -> AnnotationColor {
        let t = amount.clamp(0.0, 1.0);
        AnnotationColor::new(
            self.red + (other.red - self.red) * t,
            self.green + (other.green - self.green) * t,
            self.blue + (other.blue - self.blue) * t,
            self.alpha + (other.alpha - self.alpha) * t,
        )
    }

    /// Relative luminance (WCAG), 0 for black to 1 for white.
    pub fn luminance(self) -> f64 {
        fn linear(c: f64) -> f64 { if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }
        0.2126 * linear(self.red) + 0.7152 * linear(self.green) + 0.0722 * linear(self.blue)
    }

    /// Light colors (yellow, white…) take dark text and outlines.
    pub fn is_light(self) -> bool { self.luminance() > 0.45 }

    /// Black or white, whichever reads best on this color.
    pub fn contrasting(self) -> AnnotationColor { if self.is_light() { Self::INK } else { Self::WHITE } }

    /// WCAG contrast ratio with `other`, 1 (same) to 21 (black on white).
    pub fn contrast_ratio(self, other: AnnotationColor) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    // MARK: Palette

    pub const RED: AnnotationColor = AnnotationColor::hex(0xFF3B30);
    pub const ORANGE: AnnotationColor = AnnotationColor::hex(0xFF9500);
    pub const YELLOW: AnnotationColor = AnnotationColor::hex(0xFFCC00);
    pub const GREEN: AnnotationColor = AnnotationColor::hex(0x34C759);
    pub const BLUE: AnnotationColor = AnnotationColor::hex(0x007AFF);
    pub const PURPLE: AnnotationColor = AnnotationColor::hex(0xAF52DE);
    /// Apple's text black: deep, never harsh.
    pub const INK: AnnotationColor = AnnotationColor::hex(0x1D1D1F);
    pub const WHITE: AnnotationColor = AnnotationColor::hex(0xFFFFFF);
    /// The color of automatic shadows.
    pub const SHADOW_BLACK: AnnotationColor = AnnotationColor::hex(0x000000);

    /// The eight colors of the style bar, in order.
    pub const PALETTE: [AnnotationColor; 8] =
        [Self::RED, Self::ORANGE, Self::YELLOW, Self::GREEN, Self::BLUE, Self::PURPLE, Self::INK, Self::WHITE];

    /// The palette color's name (English source text), for VoiceOver and tooltips; `None` for a
    /// custom color.
    pub fn palette_name(self) -> Option<&'static str> {
        const NAMES: [&str; 8] = ["Red", "Orange", "Yellow", "Green", "Blue", "Purple", "Black", "White"];
        Self::PALETTE.iter().position(|c| *c == self).map(|i| NAMES[i])
    }

    /// The name VoiceOver reads (English source text).
    pub fn accessibility_name(self) -> &'static str { self.palette_name().unwrap_or("Custom color") }

    // MARK: Coding

    pub fn to_json(self) -> Value { json!({"red": self.red, "green": self.green, "blue": self.blue, "alpha": self.alpha}) }

    /// Tolerant: `None` only when `value` isn't an object.
    pub fn from_json(value: &Value) -> Option<AnnotationColor> {
        let object = value.as_object()?;
        let component = |key: &str| json_f64(object.get(key)).unwrap_or(0.0);
        Some(AnnotationColor::new(component("red"), component("green"), component("blue"), json_f64(object.get("alpha")).unwrap_or(1.0)))
    }

    /// 8-bit RGBA.
    pub fn to_u8(self) -> [u8; 4] {
        let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [c(self.red), c(self.green), c(self.blue), c(self.alpha)]
    }
}
