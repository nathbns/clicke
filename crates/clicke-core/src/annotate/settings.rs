//! What Annotate remembers (`AnnotateSettings.swift`): the last style of each tool, the last
//! tool, the colors picked with the color panel, the fonts picked lately. Stored as one JSON value
//! under `"Pro.Annotate"`; decoding is tolerant (a style that can't be read falls back to its
//! tool's default, alone).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use super::color::AnnotationColor;
use super::style::AnnotationStyle;
use super::tool::AnnotationTool;
use super::typography::FontFamily;

#[derive(Clone, Debug, PartialEq)]
pub struct AnnotateSettings {
    /// The last style of each tool, by tool raw value.
    pub styles: BTreeMap<String, AnnotationStyle>,
    /// The tool the mode opens with.
    pub last_tool: AnnotationTool,
    /// Colors picked with the color panel, most recent first.
    pub custom_colors: Vec<AnnotationColor>,
    /// Fonts picked for text, most recent first.
    pub recent_fonts: Vec<FontFamily>,
}

impl Default for AnnotateSettings {
    fn default() -> Self { AnnotateSettings { styles: BTreeMap::new(), last_tool: AnnotationTool::Arrow, custom_colors: Vec::new(), recent_fonts: Vec::new() } }
}

/// What one session changed in its copy of the settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    /// The tools whose style changed.
    pub tools: BTreeSet<AnnotationTool>,
    pub last_tool: bool,
    /// Colors remembered from the color panel, oldest first.
    pub custom_colors: Vec<AnnotationColor>,
    /// Fonts picked, oldest first.
    pub fonts: Vec<FontFamily>,
}

impl Changes {
    pub fn is_empty(&self) -> bool { self.tools.is_empty() && !self.last_tool && self.custom_colors.is_empty() && self.fonts.is_empty() }
}

impl AnnotateSettings {
    pub const MAXIMUM_CUSTOM_COLORS: usize = 6;
    pub const MAXIMUM_RECENT_FONTS: usize = 5;
    /// The preferences key.
    pub const DEFAULTS_KEY: &'static str = "Pro.Annotate";

    /// The style a tool draws with.
    pub fn style(&self, tool: AnnotationTool) -> AnnotationStyle { self.styles.get(tool.raw()).cloned().unwrap_or_else(|| tool.default_style()) }

    pub fn set_style(&mut self, style: AnnotationStyle, tool: AnnotationTool) { self.styles.insert(tool.raw().to_string(), style); }

    /// Puts `color` first in the custom colors (unless it's in the palette).
    pub fn remember_custom_color(&mut self, color: AnnotationColor) {
        if AnnotationColor::PALETTE.contains(&color) {
            return;
        }
        self.custom_colors.retain(|c| *c != color);
        self.custom_colors.insert(0, color);
        self.custom_colors.truncate(Self::MAXIMUM_CUSTOM_COLORS);
    }

    /// Puts `family` first in the recent fonts.
    pub fn remember_font(&mut self, family: FontFamily) {
        self.recent_fonts.retain(|f| *f != family);
        self.recent_fonts.insert(0, family);
        self.recent_fonts.truncate(Self::MAXIMUM_RECENT_FONTS);
    }

    /// These settings (as stored, maybe by another session since) with the `changes` made in
    /// `edited` written over them: what another session changed meanwhile stays.
    pub fn merging(&self, changes: &Changes, edited: &AnnotateSettings) -> AnnotateSettings {
        let mut merged = self.clone();
        for tool in &changes.tools {
            match edited.styles.get(tool.raw()) {
                Some(style) => merged.styles.insert(tool.raw().to_string(), style.clone()),
                None => merged.styles.remove(tool.raw()),
            };
        }
        if changes.last_tool {
            merged.last_tool = edited.last_tool;
        }
        for color in &changes.custom_colors {
            merged.remember_custom_color(*color);
        }
        for family in &changes.fonts {
            merged.remember_font(family.clone());
        }
        merged
    }

    pub fn to_json(&self) -> Value {
        let styles: Map<String, Value> = self.styles.iter().map(|(k, v)| (k.clone(), v.to_json())).collect();
        json!({
            "styles": styles,
            "lastTool": self.last_tool.raw(),
            "customColors": self.custom_colors.iter().map(|c| c.to_json()).collect::<Vec<_>>(),
            "recentFonts": self.recent_fonts.iter().map(|f| f.0.clone()).collect::<Vec<_>>(),
        })
    }

    /// Tolerant decoding: anything unreadable is left at its default.
    pub fn from_json(value: &Value) -> AnnotateSettings {
        let mut settings = AnnotateSettings::default();
        let Some(c) = value.as_object() else { return settings };
        if let Some(styles) = c.get("styles").and_then(Value::as_object) {
            for (key, style) in styles {
                if AnnotationTool::from_raw(key).is_some()
                    && let Some(style) = AnnotationStyle::from_json(style)
                {
                    settings.styles.insert(key.clone(), style);
                }
            }
        }
        if let Some(tool) = c.get("lastTool").and_then(Value::as_str).and_then(AnnotationTool::from_raw) {
            settings.last_tool = tool;
        }
        // A list with an unreadable entry is unreadable as a whole (as Swift decodes arrays).
        if let Some(colors) = c.get("customColors").and_then(Value::as_array).and_then(|a| a.iter().map(AnnotationColor::from_json).collect::<Option<Vec<_>>>()) {
            settings.custom_colors = colors.into_iter().take(Self::MAXIMUM_CUSTOM_COLORS).collect();
        }
        if let Some(fonts) = c.get("recentFonts").and_then(Value::as_array) {
            settings.recent_fonts = fonts.iter().map(|f| FontFamily::from_json(Some(f))).take(Self::MAXIMUM_RECENT_FONTS).collect();
        }
        settings
    }

    /// Reads stored JSON bytes (defaults when missing or unreadable).
    pub fn from_data(data: Option<&[u8]>) -> AnnotateSettings {
        data.and_then(|d| serde_json::from_slice::<Value>(d).ok()).map(|v| AnnotateSettings::from_json(&v)).unwrap_or_default()
    }

    pub fn to_data(&self) -> Vec<u8> { serde_json::to_vec(&self.to_json()).unwrap_or_default() }
}
