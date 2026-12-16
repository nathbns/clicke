//! The annotation tools (`AnnotationTool.swift`), with CleanShot's single-key shortcuts, their
//! default styles and sizes.

use super::color::AnnotationColor;
use super::object::{AnnotationKind, AnnotationObject};
use super::style::{AnnotationFill, AnnotationStyle};
use super::typography::TextPreset;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AnnotationTool {
    Select,
    Arrow,
    Line,
    Rectangle,
    FilledRectangle,
    Ellipse,
    Text,
    Counter,
    Highlighter,
    Pen,
    Spotlight,
    Censor,
    Magnifier,
}

use AnnotationTool as T;

impl AnnotationTool {
    pub const ALL: [AnnotationTool; 13] =
        [T::Select, T::Arrow, T::Line, T::Rectangle, T::FilledRectangle, T::Ellipse, T::Text, T::Counter, T::Highlighter, T::Pen, T::Spotlight, T::Censor, T::Magnifier];

    /// The drawing tools as the inspector lays them out, three by row (Select comes first, on
    /// its own).
    pub const GRID_ROWS: [[AnnotationTool; 3]; 4] =
        [[T::Arrow, T::Line, T::Pen], [T::Rectangle, T::FilledRectangle, T::Ellipse], [T::Text, T::Counter, T::Highlighter], [T::Censor, T::Spotlight, T::Magnifier]];

    pub fn raw(self) -> &'static str {
        [
            "select",
            "arrow",
            "line",
            "rectangle",
            "filledRectangle",
            "ellipse",
            "text",
            "counter",
            "highlighter",
            "pen",
            "spotlight",
            "censor",
            "magnifier",
        ][self as usize]
    }

    pub fn from_raw(raw: &str) -> Option<AnnotationTool> { Self::ALL.into_iter().find(|t| t.raw() == raw) }

    /// The key that picks the tool (no modifier).
    pub fn key(self) -> char { ['v', 'a', 'l', 'r', 'f', 'e', 't', 'c', 'm', 'd', 'h', 'p', 'g'][self as usize] }

    /// The tool whose key is `character`, if any.
    pub fn for_key(character: char) -> Option<AnnotationTool> {
        let key = character.to_lowercase().next()?;
        Self::ALL.into_iter().find(|t| t.key() == key)
    }

    /// English source text.
    pub fn title(self) -> &'static str {
        [
            "Select",
            "Arrow",
            "Line",
            "Rectangle",
            "Filled Rectangle",
            "Ellipse",
            "Text",
            "Counter",
            "Highlighter",
            "Pen",
            "Spotlight",
            "Pixelate",
            "Magnifier",
        ][self as usize]
    }

    /// Tooltip (English source text, `%@` is the key).
    pub fn help(self) -> &'static str {
        [
            "Select, move and resize annotations (%@)",
            "Draw an arrow (%@)",
            "Draw a line (%@)",
            "Draw a rectangle (%@)",
            "Draw a filled rectangle (%@)",
            "Draw an ellipse (%@)",
            "Add text (%@)",
            "Add numbered steps (%@)",
            "Highlight text (%@)",
            "Draw freehand (%@)",
            "Dim everything but an area (%@)",
            "Pixelate or blur an area: what’s underneath is scrambled, not kept (%@)",
            "Magnify a detail (%@)",
        ][self as usize]
    }

    /// What the size is, for this tool (the inspector's label).
    pub fn size_title(self) -> &'static str {
        match self {
            T::Arrow | T::Line | T::Rectangle | T::FilledRectangle | T::Ellipse | T::Pen => "Line Width",
            T::Text => "Text Size",
            T::Highlighter => "Marker Size",
            T::Censor => "Block Size",
            T::Magnifier => "Border Width",
            T::Select | T::Counter | T::Spotlight => "Size",
        }
    }

    pub fn symbol(self) -> &'static str {
        [
            "cursorarrow",
            "arrow.up.right",
            "line.diagonal",
            "rectangle",
            "rectangle.fill",
            "circle",
            "textformat",
            "1.circle",
            "highlighter",
            "pencil.and.scribble",
            "flashlight.on.fill",
            "mosaic",
            "magnifyingglass.circle",
        ][self as usize]
    }

    /// What the tool creates (`None` for Select).
    pub fn kind(self) -> Option<AnnotationKind> {
        use AnnotationKind as K;
        match self {
            T::Select => None,
            T::Arrow => Some(K::Arrow),
            T::Line => Some(K::Line),
            T::Rectangle | T::FilledRectangle => Some(K::Rectangle),
            T::Ellipse => Some(K::Ellipse),
            T::Text => Some(K::Text),
            T::Counter => Some(K::Counter),
            T::Highlighter => Some(K::Highlighter),
            T::Pen => Some(K::Pen),
            T::Spotlight => Some(K::Spotlight),
            T::Censor => Some(K::Censor),
            T::Magnifier => Some(K::Magnifier),
        }
    }

    /// The tool that draws objects like `object` (its style is remembered as that tool's).
    pub fn for_object(object: &AnnotationObject) -> AnnotationTool {
        use AnnotationKind as K;
        match object.kind {
            K::Arrow => T::Arrow,
            K::Line => T::Line,
            K::Rectangle if object.style.fill == AnnotationFill::Solid => T::FilledRectangle,
            K::Rectangle => T::Rectangle,
            K::Ellipse => T::Ellipse,
            K::Text => T::Text,
            K::Counter => T::Counter,
            K::Highlighter => T::Highlighter,
            K::Pen => T::Pen,
            K::Spotlight => T::Spotlight,
            K::Censor => T::Censor,
            K::Magnifier => T::Magnifier,
        }
    }

    /// The style a tool starts with, before the user changes it.
    pub fn default_style(self) -> AnnotationStyle {
        use AnnotationColor as C;
        let style = |color, size: f64| AnnotationStyle::new(color, size);
        match self {
            T::Select | T::Arrow => style(C::RED, 5.0),
            T::Line | T::Rectangle | T::Ellipse | T::Pen => style(C::RED, 4.0),
            T::FilledRectangle => AnnotationStyle { fill: AnnotationFill::Solid, has_shadow: false, ..style(C::INK, 4.0) },
            T::Text => style(C::RED, 24.0).with_preset(TextPreset::Outline),
            T::Counter => style(C::RED, 32.0),
            T::Highlighter => AnnotationStyle { has_shadow: false, ..style(C::YELLOW, 22.0) },
            T::Spotlight => AnnotationStyle { has_shadow: false, ..style(C::INK, 0.0) },
            T::Censor => AnnotationStyle { has_shadow: false, ..style(C::INK, 12.0) },
            T::Magnifier => AnnotationStyle { magnification: 2.0, ..style(C::WHITE, 4.0) },
        }
    }

    /// Small, medium and large, in points (before the document's style unit). Empty when the
    /// tool has no size, or any size (text: its size is set with the font).
    pub fn size_presets(self) -> &'static [f64] {
        match self {
            T::Select | T::Spotlight | T::Text => &[],
            T::Arrow => &[3.0, 5.0, 8.0],
            T::Line | T::Rectangle | T::FilledRectangle | T::Ellipse | T::Pen => &[2.0, 4.0, 7.0],
            T::Counter => &[24.0, 32.0, 44.0],
            T::Highlighter => &[14.0, 22.0, 32.0],
            T::Censor => &[8.0, 12.0, 18.0],
            T::Magnifier => &[2.0, 4.0, 6.0],
        }
    }

    /// The sizes `[` and `]` can reach, in points (before the style unit).
    pub fn size_range(self) -> (f64, f64) {
        match self {
            T::Select | T::Spotlight => (0.0, 0.0),
            T::Arrow => (1.5, 24.0),
            T::Line | T::Rectangle | T::FilledRectangle | T::Ellipse | T::Pen => (1.0, 24.0),
            T::Text => (6.0, 400.0),
            T::Counter => (16.0, 120.0),
            T::Highlighter => (6.0, 80.0),
            // Smaller blocks wouldn't hide text as well.
            T::Censor => (8.0, 48.0),
            T::Magnifier => (1.0, 12.0),
        }
    }

    /// The tools that use the color.
    pub fn uses_color(self) -> bool { !matches!(self, T::Spotlight | T::Censor | T::Select) }

    /// The tools whose style has the shadow switch (text has its own).
    pub fn uses_shadow(self) -> bool { matches!(self, T::Arrow | T::Line | T::Rectangle | T::FilledRectangle | T::Ellipse | T::Counter | T::Pen | T::Magnifier) }
}
