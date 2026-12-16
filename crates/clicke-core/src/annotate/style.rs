//! What an annotation looks like (`AnnotationStyle.swift`): one style for every kind, each kind
//! reading the fields it uses, and its options (fills, arrows, numbering, hiding, spotlights).

use serde_json::{Map, Value, json};

use super::color::AnnotationColor;
use super::typography::{AnnotationTypography, TextPreset};
use super::{json_f64, json_str};

macro_rules! raw_enum {
    ($name:ident { $($variant:ident = $raw:literal),+ $(,)? }) => {
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            pub fn raw(self) -> &'static str { match self { $($name::$variant => $raw),+ } }
            pub fn from_raw(raw: &str) -> Option<$name> { Self::ALL.iter().copied().find(|v| v.raw() == raw) }
        }
    };
}

/// How rectangles and ellipses are filled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnnotationFill {
    None,
    /// A light tint of the color, with the outline.
    Semi,
    Solid,
}
raw_enum!(AnnotationFill { None = "none", Semi = "semi", Solid = "solid" });

impl AnnotationFill {
    pub fn title(self) -> &'static str {
        match self {
            AnnotationFill::None => "No Fill",
            AnnotationFill::Semi => "Tinted Fill",
            AnnotationFill::Solid => "Solid Fill",
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            AnnotationFill::None => "square",
            AnnotationFill::Semi => "square.inset.filled",
            AnnotationFill::Solid => "square.fill",
        }
    }
}

/// The four arrows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArrowStyle {
    /// Tapered shaft, sharp head.
    Standard,
    /// The same, drawn with a bend.
    Curved,
    /// Heads at both ends.
    Double,
    /// A thin line ending with a dot.
    Dot,
}
raw_enum!(ArrowStyle { Standard = "standard", Curved = "curved", Double = "double", Dot = "dot" });

impl ArrowStyle {
    pub fn title(self) -> &'static str {
        match self {
            ArrowStyle::Standard => "Arrow",
            ArrowStyle::Curved => "Curved Arrow",
            ArrowStyle::Double => "Double Arrow",
            ArrowStyle::Dot => "Line with Dot",
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            ArrowStyle::Standard => "arrow.up.right",
            ArrowStyle::Curved => "arrow.turn.up.right",
            ArrowStyle::Double => "arrow.up.left.and.arrow.down.right",
            ArrowStyle::Dot => "circle.and.line.horizontal",
        }
    }
}

/// How counters write their number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CounterStyle {
    Decimal,
    Roman,
    Uppercase,
    Lowercase,
}
raw_enum!(CounterStyle { Decimal = "decimal", Roman = "roman", Uppercase = "uppercase", Lowercase = "lowercase" });

impl CounterStyle {
    pub fn title(self) -> &'static str {
        match self {
            CounterStyle::Decimal => "Numbers",
            CounterStyle::Roman => "Roman Numerals",
            CounterStyle::Uppercase => "Uppercase Letters",
            CounterStyle::Lowercase => "Lowercase Letters",
        }
    }

    /// "1", "I", "A", "a"…
    pub fn label(self, number: i64) -> String {
        let n = number.max(1);
        match self {
            CounterStyle::Decimal => n.to_string(),
            CounterStyle::Roman => roman(n),
            CounterStyle::Uppercase => letters(n),
            CounterStyle::Lowercase => letters(n).to_lowercase(),
        }
    }
}

/// 1 → A, 26 → Z, 27 → AA.
fn letters(number: i64) -> String {
    let mut n = number;
    let mut result = Vec::new();
    while n > 0 {
        let remainder = (n - 1) % 26;
        result.push((b'A' + remainder as u8) as char);
        n = (n - 1) / 26;
    }
    result.iter().rev().collect()
}

fn roman(number: i64) -> String {
    if number >= 4000 {
        return number.to_string();
    }
    const VALUES: [(i64, &str); 13] =
        [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")];
    let mut n = number;
    let mut result = String::new();
    for (value, numeral) in VALUES {
        while n >= value {
            result.push_str(numeral);
            n -= value;
        }
    }
    result
}

/// How the pixelate/blur tool hides an area.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CensorMode {
    Pixelate,
    Blur,
}
raw_enum!(CensorMode { Pixelate = "pixelate", Blur = "blur" });

impl CensorMode {
    pub fn title(self) -> &'static str {
        match self {
            CensorMode::Pixelate => "Pixelate",
            CensorMode::Blur => "Blur",
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            CensorMode::Pixelate => "mosaic",
            CensorMode::Blur => "drop.halffull",
        }
    }
}

/// The spotlight's opening.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpotlightShape {
    Rectangle,
    Ellipse,
}
raw_enum!(SpotlightShape { Rectangle = "rectangle", Ellipse = "ellipse" });

impl SpotlightShape {
    pub fn title(self) -> &'static str {
        match self {
            SpotlightShape::Rectangle => "Rectangle",
            SpotlightShape::Ellipse => "Ellipse",
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            SpotlightShape::Rectangle => "rectangle.dashed",
            SpotlightShape::Ellipse => "circle.dashed",
        }
    }
}

// MARK: - Style

/// What an annotation looks like. Decoding is tolerant: a missing or invalid field falls back to
/// its default.
#[derive(Clone, Debug, PartialEq)]
pub struct AnnotationStyle {
    /// The color of the palette; a text's key color.
    pub color: AnnotationColor,
    /// The main size, in points: stroke width, shaft width, marker height, font size, diameter,
    /// block size or ring width, by kind.
    pub size: f64,
    pub fill: AnnotationFill,
    pub arrow_style: ArrowStyle,
    pub typography: AnnotationTypography,
    pub counter_style: CounterStyle,
    pub censor_mode: CensorMode,
    pub spotlight_shape: SpotlightShape,
    /// How dark the spotlight makes the rest of the image, 0…1.
    pub dimming: f64,
    /// How much the magnifier enlarges.
    pub magnification: f64,
    /// A soft drop shadow under the annotation.
    pub has_shadow: bool,
}

impl Eq for AnnotationStyle {}

impl std::hash::Hash for AnnotationStyle {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.color.hash(state);
        for v in [self.size, self.dimming, self.magnification] {
            state.write_u64(v.to_bits());
        }
        (self.fill, self.arrow_style, self.counter_style, self.censor_mode, self.spotlight_shape, self.has_shadow).hash(state);
        self.typography.hash(state);
    }
}

impl Default for AnnotationStyle {
    fn default() -> Self {
        AnnotationStyle {
            color: AnnotationColor::RED,
            size: 4.0,
            fill: AnnotationFill::None,
            arrow_style: ArrowStyle::Standard,
            typography: AnnotationTypography::default(),
            counter_style: CounterStyle::Decimal,
            censor_mode: CensorMode::Pixelate,
            spotlight_shape: SpotlightShape::Rectangle,
            dimming: 0.55,
            magnification: 2.0,
            has_shadow: true,
        }
    }
}

impl AnnotationStyle {
    /// A style of `color` and `size`, the rest default.
    pub fn new(color: AnnotationColor, size: f64) -> AnnotationStyle { AnnotationStyle { color, size, ..AnnotationStyle::default() } }

    /// A style with a look for text (its typography; not its shadow).
    pub fn with_preset(mut self, preset: TextPreset) -> AnnotationStyle {
        self.typography = preset.typography();
        self
    }

    /// The look of the Text Styles gallery the typography is, if any.
    pub fn text_preset(&self) -> Option<TextPreset> { TextPreset::matching(&self.typography) }

    pub fn to_json(&self) -> Value {
        let mut map = Map::new();
        map.insert("color".into(), self.color.to_json());
        map.insert("size".into(), json!(self.size));
        map.insert("fill".into(), json!(self.fill.raw()));
        map.insert("arrowStyle".into(), json!(self.arrow_style.raw()));
        map.insert("typography".into(), self.typography.to_json());
        map.insert("textPreset".into(), json!(self.typography.closest_legacy_preset().raw()));
        map.insert("counterStyle".into(), json!(self.counter_style.raw()));
        map.insert("censorMode".into(), json!(self.censor_mode.raw()));
        map.insert("spotlightShape".into(), json!(self.spotlight_shape.raw()));
        map.insert("dimming".into(), json!(self.dimming));
        map.insert("magnification".into(), json!(self.magnification));
        map.insert("hasShadow".into(), json!(self.has_shadow));
        Value::Object(map)
    }

    /// Tolerant decoding: `None` only when `value` isn't an object.
    pub fn from_json(value: &Value) -> Option<AnnotationStyle> {
        let c = value.as_object()?;
        let d = AnnotationStyle::default();
        let size = json_f64(c.get("size")).unwrap_or(d.size);
        let dimming = json_f64(c.get("dimming")).unwrap_or(d.dimming);
        let magnification = json_f64(c.get("magnification")).unwrap_or(d.magnification);
        let has_shadow = c.get("hasShadow").and_then(Value::as_bool).unwrap_or(d.has_shadow);
        let typography = match c.get("typography").and_then(AnnotationTypography::from_json) {
            Some(typography) => typography,
            // Stored before typography: the look it named.
            None => match json_str(c.get("textPreset")).and_then(TextPreset::from_raw) {
                Some(preset) => preset.legacy_typography(has_shadow),
                None => d.typography.clone(),
            },
        };
        Some(AnnotationStyle {
            color: c.get("color").and_then(AnnotationColor::from_json).unwrap_or(d.color),
            size: if size.is_finite() && size > 0.0 { size } else { d.size },
            fill: json_str(c.get("fill")).and_then(AnnotationFill::from_raw).unwrap_or(d.fill),
            arrow_style: json_str(c.get("arrowStyle")).and_then(ArrowStyle::from_raw).unwrap_or(d.arrow_style),
            typography,
            counter_style: json_str(c.get("counterStyle")).and_then(CounterStyle::from_raw).unwrap_or(d.counter_style),
            censor_mode: json_str(c.get("censorMode")).and_then(CensorMode::from_raw).unwrap_or(d.censor_mode),
            spotlight_shape: json_str(c.get("spotlightShape")).and_then(SpotlightShape::from_raw).unwrap_or(d.spotlight_shape),
            dimming: if dimming.is_finite() { dimming.clamp(0.1, 0.9) } else { d.dimming },
            magnification: if magnification.is_finite() { magnification.clamp(1.25, 8.0) } else { d.magnification },
            has_shadow,
        })
    }
}
