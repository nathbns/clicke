//! sRGB colors as the style stores them.

use serde::{Deserialize, Serialize};

/// An sRGB color with components in 0…1, coded `{"red":…,"green":…,"blue":…,"alpha":…}` like
/// the Swift `RGBAColor`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rgba {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    #[serde(default = "one")]
    pub alpha: f64,
}

fn one() -> f64 { 1.0 }

impl Rgba {
    pub const WHITE: Rgba = Rgba { red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0 };
    pub const BLACK: Rgba = Rgba { red: 0.0, green: 0.0, blue: 0.0, alpha: 1.0 };
    pub const CLEAR: Rgba = Rgba { red: 0.0, green: 0.0, blue: 0.0, alpha: 0.0 };

    pub const fn new(red: f64, green: f64, blue: f64, alpha: f64) -> Rgba { Rgba { red, green, blue, alpha } }

    /// "fff", "ffffff" or "ffffffff" (ARGB), with or without "#"; anything else is opaque black.
    pub fn hex(hex: &str) -> Rgba {
        let digits: String = hex.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let value = u64::from_str_radix(&digits, 16).unwrap_or(0);
        let (a, r, g, b) = match digits.len() {
            3 => (255, (value >> 8) * 17, (value >> 4 & 0xF) * 17, (value & 0xF) * 17),
            6 => (255, value >> 16, value >> 8 & 0xFF, value & 0xFF),
            8 => (value >> 24, value >> 16 & 0xFF, value >> 8 & 0xFF, value & 0xFF),
            _ => (255, 0, 0, 0),
        };
        Rgba::new(r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0, a as f64 / 255.0)
    }

    /// The color as 8-bit RGBA.
    pub fn to_u8(self) -> [u8; 4] {
        let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [c(self.red), c(self.green), c(self.blue), c(self.alpha)]
    }

    /// "#rrggbb" (alpha ignored).
    pub fn to_hex(self) -> String {
        let [r, g, b, _] = self.to_u8();
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    pub fn with_alpha(self, alpha: f64) -> Rgba { Rgba { alpha, ..self } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_forms() {
        assert_eq!(Rgba::hex("fff").to_u8(), [255, 255, 255, 255]);
        assert_eq!(Rgba::hex("#667eea").to_u8(), [0x66, 0x7e, 0xea, 255]);
        assert_eq!(Rgba::hex("80ff0000").to_u8(), [255, 0, 0, 128]);
        assert_eq!(Rgba::hex("zz").to_u8(), [0, 0, 0, 255]);
    }

    #[test]
    fn codes_like_swift() {
        let json = serde_json::to_string(&Rgba::WHITE).unwrap();
        assert_eq!(json, r#"{"red":1.0,"green":1.0,"blue":1.0,"alpha":1.0}"#);
        let c: Rgba = serde_json::from_str(r#"{"red":0.5,"green":0,"blue":1}"#).unwrap();
        assert_eq!(c.alpha, 1.0);
    }
}
