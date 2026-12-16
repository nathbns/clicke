//! The areas Redact hides and how (`RedactionRegion.swift`): the style (Pixelate, Blur, Solid),
//! its strength or fill, and the order regions are composited in.

use crate::text::Rect;

/// How a region hides the pixels underneath it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RedactionStyle {
    #[default]
    Pixelate,
    Blur,
    Solid,
}

impl RedactionStyle {
    pub const ALL: [RedactionStyle; 3] = [RedactionStyle::Pixelate, RedactionStyle::Blur, RedactionStyle::Solid];

    /// The Swift raw value.
    pub fn raw_value(self) -> &'static str {
        match self {
            RedactionStyle::Pixelate => "pixelate",
            RedactionStyle::Blur => "blur",
            RedactionStyle::Solid => "solid",
        }
    }

    /// The title in pickers and menus (English source text).
    pub fn title(self) -> &'static str {
        match self {
            RedactionStyle::Pixelate => "Pixelate",
            RedactionStyle::Blur => "Blur",
            RedactionStyle::Solid => "Solid",
        }
    }

    /// The SF Symbol of the style.
    pub fn symbol_name(self) -> &'static str {
        match self {
            RedactionStyle::Pixelate => "mosaic",
            RedactionStyle::Blur => "drop.halffull",
            RedactionStyle::Solid => "rectangle.fill",
        }
    }

    /// Whether the strength setting affects this style.
    pub fn uses_strength(self) -> bool { self != RedactionStyle::Solid }
}

/// The color of the solid style.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RedactionFill {
    #[default]
    Black,
    White,
    Gray,
}

impl RedactionFill {
    pub const ALL: [RedactionFill; 3] = [RedactionFill::Black, RedactionFill::White, RedactionFill::Gray];

    pub fn raw_value(self) -> &'static str {
        match self {
            RedactionFill::Black => "black",
            RedactionFill::White => "white",
            RedactionFill::Gray => "gray",
        }
    }

    /// The title in pickers (English source text).
    pub fn title(self) -> &'static str {
        match self {
            RedactionFill::Black => "Black",
            RedactionFill::White => "White",
            RedactionFill::Gray => "Gray",
        }
    }

    /// Gray level from 0 (black) to 1 (white).
    pub fn white_level(self) -> f64 {
        match self {
            RedactionFill::Black => 0.0,
            RedactionFill::White => 1.0,
            RedactionFill::Gray => 0.55,
        }
    }

    /// The fill as an opaque sRGB pixel.
    pub fn rgba(self) -> [u8; 4] {
        let level = (self.white_level() * 255.0).round() as u8;
        [level, level, level, 255]
    }
}

/// The style applied to newly drawn or detected regions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RedactionToolSettings {
    pub style: RedactionStyle,
    /// Effect strength from 0 to 1. Defaults high so pixelated text stays unreadable.
    pub strength: f64,
    pub fill: RedactionFill,
}

impl Default for RedactionToolSettings {
    fn default() -> Self { RedactionToolSettings { style: RedactionStyle::Pixelate, strength: 0.8, fill: RedactionFill::Black } }
}

/// A rectangle of the image to hide, with its own style.
#[derive(Clone, Debug, PartialEq)]
pub struct RedactionRegion {
    /// Unique within a Redact session (a finding's region shares the finding's id).
    pub id: u64,
    /// Rectangle in the image's pixels, top-left origin.
    pub rect: Rect,
    pub style: RedactionStyle,
    /// Effect strength from 0 to 1 (pixelate and blur only).
    pub strength: f64,
    pub fill: RedactionFill,
    /// Short text written in the middle of a solid region ("EMAIL 1"), so a reader of the image
    /// knows what was hidden. Drawn only when the region is tall enough; ignored by other styles.
    pub label: Option<String>,
}

impl RedactionRegion {
    pub fn new(id: u64, rect: Rect, settings: RedactionToolSettings) -> RedactionRegion {
        RedactionRegion { id, rect, style: settings.style, strength: settings.strength, fill: settings.fill, label: None }
    }

    pub fn settings(&self) -> RedactionToolSettings { RedactionToolSettings { style: self.style, strength: self.strength, fill: self.fill } }

    /// Regions in the order they are composited: effects first, then solid fills on top, so a
    /// blur or pixelation drawn later can never re-expose a filled area.
    pub fn compositing_order<'a>(regions: impl IntoIterator<Item = &'a RedactionRegion> + Clone) -> Vec<&'a RedactionRegion> {
        let effects = regions.clone().into_iter().filter(|r| r.style != RedactionStyle::Solid);
        let solids = regions.into_iter().filter(|r| r.style == RedactionStyle::Solid);
        effects.chain(solids).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solids_are_composited_last() {
        let pixelate = RedactionToolSettings::default();
        let solid = RedactionToolSettings { style: RedactionStyle::Solid, ..pixelate };
        let regions = [
            RedactionRegion::new(1, Rect::new(0.0, 0.0, 10.0, 10.0), solid),
            RedactionRegion::new(2, Rect::new(0.0, 0.0, 10.0, 10.0), pixelate),
            RedactionRegion::new(3, Rect::new(0.0, 0.0, 10.0, 10.0), solid),
        ];
        let ids: Vec<u64> = RedactionRegion::compositing_order(&regions).iter().map(|r| r.id).collect();
        assert_eq!(ids, [2, 1, 3]);
    }

    #[test]
    fn defaults_and_fills() {
        let settings = RedactionToolSettings::default();
        assert_eq!(settings.style, RedactionStyle::Pixelate);
        assert_eq!(settings.strength, 0.8);
        assert_eq!(settings.fill, RedactionFill::Black);
        assert_eq!(RedactionFill::Gray.rgba(), [140, 140, 140, 255]);
        assert_eq!(RedactionFill::White.rgba(), [255, 255, 255, 255]);
        assert!(!RedactionStyle::Solid.uses_strength());
        assert!(RedactionStyle::Blur.uses_strength());
        assert_eq!(RedactionStyle::Blur.raw_value(), "blur");
    }
}
