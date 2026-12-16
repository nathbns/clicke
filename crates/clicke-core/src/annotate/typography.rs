//! The typography of text annotations (`AnnotationTypography.swift`, `TextPresets.swift`): font
//! family and weight, case, alignment, spacing, decorations and the effect that makes a text
//! stand out, with their automatic colors; and the looks of the Text Styles gallery.

use serde_json::{Map, Value, json};

use super::color::AnnotationColor;
use super::{json_f64, json_str};

// MARK: - Font Family

/// A typeface: one of the system's designs (SF Pro, SF Pro Rounded, New York, SF Mono) or an
/// installed family, by name. Stored as one string. A family this Mac doesn't have is drawn in
/// SF Pro, and keeps its name: on a Mac that has it, it comes back.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FontFamily(pub String);

/// The system's designs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SystemDesign {
    Standard,
    Rounded,
    Serif,
    Monospaced,
}

impl FontFamily {
    pub fn new(name: impl Into<String>) -> FontFamily { FontFamily(name.into()) }
    /// SF Pro.
    pub fn system() -> FontFamily { FontFamily::new("system") }
    /// SF Pro Rounded.
    pub fn system_rounded() -> FontFamily { FontFamily::new("system-rounded") }
    /// New York.
    pub fn system_serif() -> FontFamily { FontFamily::new("system-serif") }
    /// SF Mono.
    pub fn system_monospaced() -> FontFamily { FontFamily::new("system-monospaced") }

    pub fn raw(&self) -> &str { &self.0 }

    /// The system design, or `None` for an installed family.
    pub fn system_design(&self) -> Option<SystemDesign> {
        match self.0.as_str() {
            "system" => Some(SystemDesign::Standard),
            "system-rounded" => Some(SystemDesign::Rounded),
            "system-serif" => Some(SystemDesign::Serif),
            "system-monospaced" => Some(SystemDesign::Monospaced),
            _ => None,
        }
    }

    /// Decoding: an empty or missing name is SF Pro.
    pub fn from_json(value: Option<&Value>) -> FontFamily {
        let name = value.and_then(Value::as_str).unwrap_or("").trim();
        if name.is_empty() { FontFamily::system() } else { FontFamily::new(name) }
    }

    /// The families offered first: the system's designs, then classics that ship with macOS,
    /// sans, serif, monospaced, then handwritten (those missing on this Mac are left out).
    pub fn curated() -> Vec<FontFamily> {
        let mut out = vec![FontFamily::system(), FontFamily::system_rounded(), FontFamily::system_serif(), FontFamily::system_monospaced()];
        for name in [
            "Helvetica Neue",
            "Avenir Next",
            "Futura",
            "Gill Sans",
            "Georgia",
            "Didot",
            "Baskerville",
            "Menlo",
            "Marker Felt",
            "Chalkboard SE",
            "Noteworthy",
            "American Typewriter",
        ] {
            out.push(FontFamily::new(name));
        }
        out
    }
}

// MARK: - Weight

/// How heavy the strokes are. Families that lack a weight use their nearest one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FontWeight {
    UltraLight,
    Thin,
    Light,
    Regular,
    Medium,
    Semibold,
    Bold,
    Heavy,
    Black,
}

impl FontWeight {
    pub const ALL: [FontWeight; 9] = [
        FontWeight::UltraLight,
        FontWeight::Thin,
        FontWeight::Light,
        FontWeight::Regular,
        FontWeight::Medium,
        FontWeight::Semibold,
        FontWeight::Bold,
        FontWeight::Heavy,
        FontWeight::Black,
    ];

    pub fn raw(self) -> &'static str {
        ["ultraLight", "thin", "light", "regular", "medium", "semibold", "bold", "heavy", "black"][self as usize]
    }

    pub fn from_raw(raw: &str) -> Option<FontWeight> { Self::ALL.into_iter().find(|w| w.raw() == raw) }

    /// Core Text's weight trait (−1…1), as `NSFont.Weight` defines it.
    pub fn value(self) -> f64 { [-0.8, -0.6, -0.4, 0.0, 0.23, 0.3, 0.4, 0.56, 0.62][self as usize] }

    /// The weight closest to a Core Text weight trait.
    pub fn nearest(value: f64) -> FontWeight {
        let mut best = FontWeight::Regular;
        for w in Self::ALL {
            if (w.value() - value).abs() < (best.value() - value).abs() {
                best = w;
            }
        }
        best
    }

    /// English source text.
    pub fn title(self) -> &'static str {
        ["Ultralight", "Thin", "Light", "Regular", "Medium", "Semibold", "Bold", "Heavy", "Black"][self as usize]
    }
}

// MARK: - Case

/// Whether the text shows as typed or in capitals. The text itself never changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextCase {
    AsTyped,
    Uppercase,
}

impl TextCase {
    pub const ALL: [TextCase; 2] = [TextCase::AsTyped, TextCase::Uppercase];

    pub fn raw(self) -> &'static str {
        match self {
            TextCase::AsTyped => "asTyped",
            TextCase::Uppercase => "uppercase",
        }
    }

    pub fn from_raw(raw: &str) -> Option<TextCase> { Self::ALL.into_iter().find(|c| c.raw() == raw) }

    pub fn title(self) -> &'static str {
        match self {
            TextCase::AsTyped => "As Typed",
            TextCase::Uppercase => "All Caps",
        }
    }

    /// What the text shows. Letter by letter, keeping the text's length in UTF-16 units (the
    /// text field maps the caret one to one): a letter whose capital takes more room (ß → SS)
    /// stays as typed.
    pub fn display(self, text: &str) -> String {
        match self {
            TextCase::AsTyped => text.to_string(),
            TextCase::Uppercase => {
                let units: Vec<u16> = text.encode_utf16().map(|u| uppercased(u).unwrap_or(u)).collect();
                String::from_utf16_lossy(&units)
            }
        }
    }
}

/// The capital of one UTF-16 unit, when it's one unit too.
fn uppercased(unit: u16) -> Option<u16> {
    let c = char::from_u32(unit as u32)?;
    let mut upper = c.to_uppercase();
    let first = upper.next()?;
    if upper.next().is_some() || first == c {
        return None;
    }
    let mut buffer = [0u16; 2];
    let encoded = first.encode_utf16(&mut buffer);
    (encoded.len() == 1).then(|| encoded[0])
}

// MARK: - Alignment

/// How the lines of a text line up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextAlignment {
    Left,
    Center,
    Right,
}

impl TextAlignment {
    pub const ALL: [TextAlignment; 3] = [TextAlignment::Left, TextAlignment::Center, TextAlignment::Right];

    pub fn raw(self) -> &'static str { ["left", "center", "right"][self as usize] }

    pub fn from_raw(raw: &str) -> Option<TextAlignment> { Self::ALL.into_iter().find(|a| a.raw() == raw) }

    /// Where the free space of a line goes: 0 after it, 1 before it.
    pub fn factor(self) -> f64 { [0.0, 0.5, 1.0][self as usize] }

    pub fn title(self) -> &'static str { ["Left", "Center", "Right"][self as usize] }

    pub fn symbol(self) -> &'static str { ["text.alignleft", "text.aligncenter", "text.alignright"][self as usize] }
}

// MARK: - Effect

/// What makes a text stand out. One at a time; outlines and backgrounds can also cast the
/// annotation's soft shadow (`AnnotationStyle::has_shadow`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextEffect {
    None,
    Shadow,
    Outline,
    Background,
    Highlight,
    Glow,
}

impl TextEffect {
    pub const ALL: [TextEffect; 6] =
        [TextEffect::None, TextEffect::Shadow, TextEffect::Outline, TextEffect::Background, TextEffect::Highlight, TextEffect::Glow];

    pub fn raw(self) -> &'static str { ["none", "shadow", "outline", "background", "highlight", "glow"][self as usize] }

    pub fn from_raw(raw: &str) -> Option<TextEffect> { Self::ALL.into_iter().find(|e| e.raw() == raw) }

    pub fn title(self) -> &'static str { ["None", "Shadow", "Outline", "Background", "Highlight", "Glow"][self as usize] }

    /// What `effect_amount` sets, for the inspector (`None`: nothing to set).
    pub fn amount_title(self) -> Option<&'static str> {
        [None, Some("Softness"), Some("Thickness"), Some("Padding"), Some("Height"), Some("Size")][self as usize]
    }

    /// What `effect_opacity` sets (`None`: the effect is always opaque).
    pub fn opacity_title(self) -> Option<&'static str> {
        [None, Some("Opacity"), None, Some("Opacity"), Some("Opacity"), Some("Intensity")][self as usize]
    }

    /// The name of the effect's color.
    pub fn color_title(self) -> &'static str {
        ["Color", "Shadow Color", "Outline Color", "Background Color", "Highlight Color", "Glow Color"][self as usize]
    }

    /// Whether the annotation's soft shadow can lift it too.
    pub fn accepts_drop_shadow(self) -> bool { matches!(self, TextEffect::Outline | TextEffect::Background) }

    pub fn default_amount(self) -> f64 { [0.5, 0.45, 0.5, 0.45, 0.75, 0.55][self as usize] }

    pub fn default_opacity(self) -> f64 { if self == TextEffect::Shadow { 0.5 } else { 1.0 } }
}

/// The shape of a text's background.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BackgroundShape {
    Rounded,
    Pill,
    Square,
}

impl BackgroundShape {
    pub const ALL: [BackgroundShape; 3] = [BackgroundShape::Rounded, BackgroundShape::Pill, BackgroundShape::Square];

    pub fn raw(self) -> &'static str { ["rounded", "pill", "square"][self as usize] }

    pub fn from_raw(raw: &str) -> Option<BackgroundShape> { Self::ALL.into_iter().find(|s| s.raw() == raw) }

    pub fn title(self) -> &'static str { ["Rounded", "Pill", "Square"][self as usize] }
}

// MARK: - Typography

/// How a text annotation is set. The annotation's color is the text's key color: the text color
/// and the effect color follow it unless they're set (`None` is "Automatic"). Written with a
/// `version`; decoding is tolerant, field by field.
#[derive(Clone, Debug, PartialEq)]
pub struct AnnotationTypography {
    pub family: FontFamily,
    pub weight: FontWeight,
    pub is_italic: bool,
    pub is_underlined: bool,
    pub is_struck_through: bool,
    pub text_case: TextCase,
    pub alignment: TextAlignment,
    /// Extra space after each letter, in ems.
    pub letter_spacing: f64,
    /// The distance between baselines, as a multiple of the font's.
    pub line_height: f64,
    pub text_color: Option<AnnotationColor>,
    pub effect: TextEffect,
    pub effect_color: Option<AnnotationColor>,
    /// The effect's size, 0…1.
    pub effect_amount: f64,
    /// The effect's opacity, 0…1.
    pub effect_opacity: f64,
    pub background_shape: BackgroundShape,
}

impl Eq for AnnotationTypography {}

impl std::hash::Hash for AnnotationTypography {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.family.hash(state);
        self.weight.hash(state);
        (self.is_italic, self.is_underlined, self.is_struck_through).hash(state);
        (self.text_case, self.alignment, self.effect, self.background_shape).hash(state);
        for v in [self.letter_spacing, self.line_height, self.effect_amount, self.effect_opacity] {
            state.write_u64(v.to_bits());
        }
        self.text_color.hash(state);
        self.effect_color.hash(state);
    }
}

impl Default for AnnotationTypography {
    fn default() -> Self {
        AnnotationTypography {
            family: FontFamily::system(),
            weight: FontWeight::Bold,
            is_italic: false,
            is_underlined: false,
            is_struck_through: false,
            text_case: TextCase::AsTyped,
            alignment: TextAlignment::Left,
            letter_spacing: 0.0,
            line_height: 1.0,
            text_color: None,
            effect: TextEffect::Outline,
            effect_color: None,
            effect_amount: 0.5,
            effect_opacity: 1.0,
            background_shape: BackgroundShape::Rounded,
        }
    }
}

fn clamped(value: f64, range: (f64, f64), fallback: f64) -> f64 { if value.is_finite() { value.clamp(range.0, range.1) } else { fallback } }

impl AnnotationTypography {
    /// The version this build writes.
    pub const CURRENT_VERSION: i64 = 1;
    pub const LETTER_SPACING_RANGE: (f64, f64) = (-0.1, 0.5);
    pub const LINE_HEIGHT_RANGE: (f64, f64) = (0.7, 2.5);

    /// The values clamped as the Swift initializer clamps them.
    pub fn normalized(mut self) -> AnnotationTypography {
        self.letter_spacing = clamped(self.letter_spacing, Self::LETTER_SPACING_RANGE, 0.0);
        self.line_height = clamped(self.line_height, Self::LINE_HEIGHT_RANGE, 1.0);
        self.effect_amount = clamped(self.effect_amount, (0.0, 1.0), 0.5);
        self.effect_opacity = clamped(self.effect_opacity, (0.0, 1.0), 1.0);
        self
    }

    pub fn to_json(&self) -> Value {
        let mut map = Map::new();
        map.insert("version".into(), json!(Self::CURRENT_VERSION));
        map.insert("family".into(), json!(self.family.0));
        map.insert("weight".into(), json!(self.weight.raw()));
        map.insert("isItalic".into(), json!(self.is_italic));
        map.insert("isUnderlined".into(), json!(self.is_underlined));
        map.insert("isStruckThrough".into(), json!(self.is_struck_through));
        map.insert("textCase".into(), json!(self.text_case.raw()));
        map.insert("alignment".into(), json!(self.alignment.raw()));
        map.insert("letterSpacing".into(), json!(self.letter_spacing));
        map.insert("lineHeight".into(), json!(self.line_height));
        if let Some(color) = self.text_color {
            map.insert("textColor".into(), color.to_json());
        }
        map.insert("effect".into(), json!(self.effect.raw()));
        if let Some(color) = self.effect_color {
            map.insert("effectColor".into(), color.to_json());
        }
        map.insert("effectAmount".into(), json!(self.effect_amount));
        map.insert("effectOpacity".into(), json!(self.effect_opacity));
        map.insert("backgroundShape".into(), json!(self.background_shape.raw()));
        Value::Object(map)
    }

    /// Tolerant decoding: `None` only when `value` isn't an object; any field that can't be
    /// read falls back to its default, alone. A later version may add fields: they're ignored.
    pub fn from_json(value: &Value) -> Option<AnnotationTypography> {
        let c = value.as_object()?;
        let d = AnnotationTypography::default();
        let flag = |key: &str, fallback: bool| c.get(key).and_then(Value::as_bool).unwrap_or(fallback);
        let effect = json_str(c.get("effect")).and_then(TextEffect::from_raw).unwrap_or(d.effect);
        Some(AnnotationTypography {
            family: if c.contains_key("family") { FontFamily::from_json(c.get("family")) } else { d.family.clone() },
            weight: json_str(c.get("weight")).and_then(FontWeight::from_raw).unwrap_or(d.weight),
            is_italic: flag("isItalic", d.is_italic),
            is_underlined: flag("isUnderlined", d.is_underlined),
            is_struck_through: flag("isStruckThrough", d.is_struck_through),
            text_case: json_str(c.get("textCase")).and_then(TextCase::from_raw).unwrap_or(d.text_case),
            alignment: json_str(c.get("alignment")).and_then(TextAlignment::from_raw).unwrap_or(d.alignment),
            letter_spacing: clamped(json_f64(c.get("letterSpacing")).unwrap_or(d.letter_spacing), Self::LETTER_SPACING_RANGE, d.letter_spacing),
            line_height: clamped(json_f64(c.get("lineHeight")).unwrap_or(d.line_height), Self::LINE_HEIGHT_RANGE, d.line_height),
            text_color: c.get("textColor").and_then(AnnotationColor::from_json),
            effect,
            effect_color: c.get("effectColor").and_then(AnnotationColor::from_json),
            effect_amount: clamped(json_f64(c.get("effectAmount")).unwrap_or(effect.default_amount()), (0.0, 1.0), effect.default_amount()),
            effect_opacity: clamped(json_f64(c.get("effectOpacity")).unwrap_or(effect.default_opacity()), (0.0, 1.0), effect.default_opacity()),
            background_shape: json_str(c.get("backgroundShape")).and_then(BackgroundShape::from_raw).unwrap_or(d.background_shape),
        })
    }

    // MARK: Colors

    /// The color of the glyphs, for a text whose key color is `key`.
    pub fn resolved_text_color(&self, key: AnnotationColor) -> AnnotationColor {
        if let Some(color) = self.text_color {
            return color;
        }
        match self.effect {
            TextEffect::Background | TextEffect::Highlight => {
                let behind = self.resolved_effect_color(key);
                if behind.alpha * self.effect_opacity >= 0.5 {
                    return if behind.contrast_ratio(key) >= 2.2 { key } else { behind.contrasting() };
                }
                // A tint: the text is what shows. Light colors darken to stay readable.
                if key.is_light() { key.mixed(AnnotationColor::INK, 0.45) } else { key }
            }
            // A neon tube: a hot, light core in a halo of the color.
            TextEffect::Glow => key.mixed(AnnotationColor::WHITE, 0.6),
            TextEffect::None | TextEffect::Shadow | TextEffect::Outline => key,
        }
    }

    /// The effect's color, for a text whose key color is `key`.
    pub fn resolved_effect_color(&self, key: AnnotationColor) -> AnnotationColor {
        if let Some(color) = self.effect_color {
            return color;
        }
        match self.effect {
            TextEffect::None | TextEffect::Shadow => AnnotationColor::SHADOW_BLACK,
            TextEffect::Outline => self.resolved_text_color(key).contrasting(),
            TextEffect::Background | TextEffect::Glow => key,
            TextEffect::Highlight => {
                if key.is_light() {
                    key
                } else {
                    key.mixed(AnnotationColor::WHITE, 0.5)
                }
            }
        }
    }

    // MARK: Older Versions

    /// The closest of the seven looks of the first version, written next to the typography so
    /// an older build opens the text with a similar look.
    pub fn closest_legacy_preset(&self) -> TextPreset {
        if let Some(preset) = TextPreset::matching(self)
            && TextPreset::LEGACY.contains(&preset)
        {
            return preset;
        }
        match self.effect {
            TextEffect::None | TextEffect::Glow => TextPreset::Plain,
            TextEffect::Shadow => TextPreset::Shadow,
            TextEffect::Outline => TextPreset::Outline,
            TextEffect::Highlight => TextPreset::Tint,
            TextEffect::Background => {
                if self.family == FontFamily::system_monospaced() {
                    TextPreset::Code
                } else if self.effect_opacity < 0.5 {
                    TextPreset::Tint
                } else if self.effect_color.is_none() {
                    TextPreset::Label
                } else {
                    TextPreset::Card
                }
            }
        }
    }
}

// MARK: - Text Styles

/// Ready-made looks for text: the Text Styles gallery. Each is a starting point; colors are
/// automatic, so each look takes the annotation's color. The first version had seven of them
/// (`LEGACY`) and stored a text's look by name: they're still read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextPreset {
    Title,
    Subtitle,
    Outline,
    Label,
    Callout,
    Card,
    Marker,
    Neon,
    Sticker,
    Handwritten,
    Code,
    Tint,
    Shadow,
    Plain,
}

impl TextPreset {
    /// In the gallery's order.
    pub const ALL: [TextPreset; 14] = [
        TextPreset::Title,
        TextPreset::Subtitle,
        TextPreset::Outline,
        TextPreset::Label,
        TextPreset::Callout,
        TextPreset::Card,
        TextPreset::Marker,
        TextPreset::Neon,
        TextPreset::Sticker,
        TextPreset::Handwritten,
        TextPreset::Code,
        TextPreset::Tint,
        TextPreset::Shadow,
        TextPreset::Plain,
    ];

    /// The looks of the first version.
    pub const LEGACY: [TextPreset; 7] =
        [TextPreset::Outline, TextPreset::Plain, TextPreset::Shadow, TextPreset::Label, TextPreset::Card, TextPreset::Tint, TextPreset::Code];

    pub fn raw(self) -> &'static str {
        [
            "title",
            "subtitle",
            "outline",
            "label",
            "callout",
            "card",
            "marker",
            "neon",
            "sticker",
            "handwritten",
            "code",
            "tint",
            "shadow",
            "plain",
        ][self as usize]
    }

    pub fn from_raw(raw: &str) -> Option<TextPreset> { Self::ALL.into_iter().find(|p| p.raw() == raw) }

    pub fn title(self) -> &'static str {
        [
            "Title",
            "Subtitle",
            "Outline",
            "Label",
            "Callout",
            "Card",
            "Marker",
            "Neon",
            "Sticker",
            "Handwritten",
            "Code",
            "Tint",
            "Shadow",
            "Plain",
        ][self as usize]
    }

    /// The look's typography (left aligned; applying a look keeps the text's alignment).
    pub fn typography(self) -> AnnotationTypography {
        use TextEffect as E;
        let t = |weight, effect, amount: f64| AnnotationTypography { weight, effect, effect_amount: amount, ..AnnotationTypography::default() };
        let typography = match self {
            TextPreset::Title => AnnotationTypography {
                letter_spacing: -0.02,
                line_height: 0.95,
                effect_opacity: 0.4,
                ..t(FontWeight::Heavy, E::Shadow, 0.4)
            },
            TextPreset::Subtitle => AnnotationTypography {
                text_case: TextCase::Uppercase,
                letter_spacing: 0.12,
                effect_opacity: 0.35,
                ..t(FontWeight::Semibold, E::Shadow, 0.25)
            },
            TextPreset::Outline => t(FontWeight::Bold, E::Outline, 0.5),
            TextPreset::Label => t(FontWeight::Semibold, E::Background, 0.45),
            TextPreset::Callout => AnnotationTypography {
                family: FontFamily::system_rounded(),
                background_shape: BackgroundShape::Pill,
                ..t(FontWeight::Bold, E::Background, 0.5)
            },
            TextPreset::Card => AnnotationTypography { effect_color: Some(AnnotationColor::WHITE), ..t(FontWeight::Semibold, E::Background, 0.67) },
            TextPreset::Marker => t(FontWeight::Semibold, E::Highlight, 0.8),
            TextPreset::Neon => AnnotationTypography { family: FontFamily::system_rounded(), ..t(FontWeight::Semibold, E::Glow, 0.6) },
            TextPreset::Sticker => AnnotationTypography {
                family: FontFamily::system_rounded(),
                effect_color: Some(AnnotationColor::WHITE),
                ..t(FontWeight::Heavy, E::Outline, 0.8)
            },
            TextPreset::Handwritten => AnnotationTypography { family: FontFamily::new("Noteworthy"), ..t(FontWeight::Bold, E::Outline, 0.25) },
            TextPreset::Code => AnnotationTypography {
                family: FontFamily::system_monospaced(),
                effect_color: Some(AnnotationColor::hex(0x1C1C1E)),
                effect_opacity: 0.94,
                ..t(FontWeight::Medium, E::Background, 0.67)
            },
            TextPreset::Tint => AnnotationTypography { effect_opacity: 0.16, ..t(FontWeight::Semibold, E::Background, 0.45) },
            TextPreset::Shadow => AnnotationTypography { effect_opacity: 0.55, ..t(FontWeight::Bold, E::Shadow, 0.55) },
            TextPreset::Plain => AnnotationTypography { effect: E::None, ..t(FontWeight::Semibold, E::None, 0.5) },
        };
        typography.normalized()
    }

    /// Whether the look lifts the text with the annotation's soft shadow.
    pub fn has_shadow(self) -> bool {
        matches!(self, TextPreset::Outline | TextPreset::Label | TextPreset::Callout | TextPreset::Card | TextPreset::Sticker | TextPreset::Code)
    }

    /// `style` with this look (its color, size and alignment stay).
    pub fn applied(self, style: &super::AnnotationStyle) -> super::AnnotationStyle {
        let mut style = style.clone();
        let mut typography = self.typography();
        typography.alignment = style.typography.alignment;
        style.typography = typography;
        style.has_shadow = self.has_shadow();
        style
    }

    /// The look `typography` is, if it's one (whatever its alignment).
    pub fn matching(typography: &AnnotationTypography) -> Option<TextPreset> {
        Self::ALL.into_iter().find(|preset| {
            let mut candidate = preset.typography();
            candidate.alignment = typography.alignment;
            candidate == *typography
        })
    }

    /// The typography of a text stored by an older version with this look. Plain text there
    /// could cast the soft shadow: it becomes a soft Shadow effect.
    pub fn legacy_typography(self, has_shadow: bool) -> AnnotationTypography {
        if self == TextPreset::Plain && has_shadow {
            return AnnotationTypography { weight: FontWeight::Semibold, effect: TextEffect::Shadow, effect_amount: 0.2, effect_opacity: 0.3, ..AnnotationTypography::default() };
        }
        self.typography()
    }
}
