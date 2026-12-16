//! The templates (`ScreenshotTemplate` in `ScreenshotTemplates.swift`, `TemplateLook.swift`):
//! compositions designed by hand, filled with the screenshot. Each is made of the editor's own
//! layers, background and texts, so everything stays editable once chosen.

use super::analysis::ScreenshotAnalysis;
use super::blocks::{CaptureParts, PartKind};
use super::director::Mood;
use super::sheet::{CaptureSheet, Kind};
use super::{focus, guide};
use crate::style::{LayerShadow, LayerStyle, Mockup};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Template {
    /// A tutorial: numbered steps on the things to use, explained in a column beside it.
    Guide,
    /// The thing that matters (the main button, the key figure) framed and in the light.
    Focus,
    /// The part that matters, enlarged in front of the whole screenshot.
    Zoom,
    /// A headline on the left, the screenshot tilted and leaving by the right edge.
    Hero,
    /// Tilted in 3D under a beam of light, like a product shot.
    Perspective,
    /// Two parts of the screenshot, as overlapping cards.
    Duo,
    /// Centered, deep and quiet.
    Studio,
    /// The capture's useful parts as a grid of cards of different sizes.
    Bento,
    /// Its key parts lifting off the capture, in place, with a deep shadow.
    Relief,
    /// Circled and pointed at by hand, with handwritten notes in the margin.
    Sketch,
}

/// What's behind the screenshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backdrop {
    /// A macOS wallpaper, sharp.
    Wallpaper,
    /// A macOS wallpaper, softened, with a fine grain.
    SoftWallpaper,
    /// The template's own background, drawn from the screenshot's colors.
    Drawn,
    /// One flat color from the screenshot's, in the mood's light.
    Flat,
}

/// The frame around the screenshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    /// Clické's glass frame.
    Glass,
    /// No frame: rounded corners and a shadow.
    Plain,
    /// A white border, like a printed card.
    White,
}

/// How a template is dressed. Each template has looks of its own, so the gallery's tiles don't
/// all show the same glass frame on the same blurred wallpaper; "Other Styles" turns to the next
/// ones, and the director's mood colors the flat ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub backdrop: Backdrop,
    pub frame: Frame,
}

impl Look {
    pub fn uses_wallpaper(&self) -> bool { matches!(self.backdrop, Backdrop::Wallpaper | Backdrop::SoftWallpaper) }
}

impl Template {
    pub const ALL: [Template; 10] =
        [Template::Guide, Template::Focus, Template::Zoom, Template::Hero, Template::Perspective, Template::Duo, Template::Studio, Template::Bento, Template::Relief, Template::Sketch];

    /// The Swift raw value (what the director answers, the backgrounds' file names).
    pub fn raw(self) -> &'static str {
        match self {
            Template::Guide => "guide",
            Template::Focus => "focus",
            Template::Zoom => "zoom",
            Template::Hero => "hero",
            Template::Perspective => "perspective",
            Template::Duo => "duo",
            Template::Studio => "studio",
            Template::Bento => "bento",
            Template::Relief => "relief",
            Template::Sketch => "sketch",
        }
    }

    pub fn from_raw(raw: &str) -> Option<Template> { Template::ALL.into_iter().find(|t| t.raw() == raw) }

    /// Its name, in English (a `tr()` key).
    pub fn title(self) -> &'static str {
        match self {
            Template::Guide => "Guide",
            Template::Focus => "Focus",
            Template::Zoom => "Zoom",
            Template::Hero => "Hero",
            Template::Perspective => "Perspective",
            Template::Duo => "Duo",
            Template::Studio => "Studio",
            Template::Bento => "Bento",
            Template::Relief => "Relief",
            Template::Sketch => "Sketch",
        }
    }

    /// Its looks, the first one shown first. Across the templates the first ones mix sharp and
    /// soft wallpapers, drawn backgrounds and flat colors, glass, white and no frames.
    pub fn looks(self) -> &'static [Look] {
        use Backdrop::*;
        use Frame::*;
        macro_rules! look {
            ($backdrop:expr, $frame:expr) => {
                Look { backdrop: $backdrop, frame: $frame }
            };
        }
        match self {
            Template::Studio => &[look!(Wallpaper, Glass), look!(Flat, Plain), look!(SoftWallpaper, White)],
            Template::Focus => &[look!(Drawn, Plain), look!(SoftWallpaper, Glass)],
            Template::Perspective => &[look!(SoftWallpaper, Plain), look!(Drawn, Glass), look!(Wallpaper, White)],
            Template::Zoom => &[look!(Drawn, White), look!(SoftWallpaper, Glass)],
            Template::Hero => &[look!(Flat, Plain), look!(Drawn, Glass), look!(Wallpaper, Plain)],
            Template::Duo => &[look!(SoftWallpaper, White), look!(Flat, White)],
            Template::Bento => &[look!(Drawn, Plain), look!(SoftWallpaper, Plain)],
            Template::Relief => &[look!(SoftWallpaper, Glass), look!(Drawn, Glass)],
            Template::Sketch => &[look!(Drawn, Plain), look!(SoftWallpaper, White)],
            Template::Guide => &[look!(Drawn, Glass), look!(Flat, Plain)],
        }
    }

    /// The look at `step` ("Other Styles" turns them).
    pub fn look(self, step: i64) -> Look {
        let looks = self.looks();
        looks[step.rem_euclid(looks.len() as i64) as usize]
    }

    /// The mood a flat background has when the director didn't say.
    pub fn flat_mood(self) -> Mood {
        match self {
            Template::Hero => Mood::Vivid,
            Template::Duo => Mood::Calm,
            _ => Mood::Dark,
        }
    }

    /// Every template that can be drawn for `sheet`, the ones that fit it best first.
    pub fn fitting(sheet: Option<&CaptureSheet>) -> Vec<Template> {
        use Template::*;
        let has_steps = sheet.is_some_and(|s| !guide::steps(s).is_empty());
        // Something understood to point at: annotations are offered.
        let has_focus = sheet.is_some_and(|s| focus::target(s).is_some());
        let mut list = match sheet.map(|s| s.kind) {
            Some(Kind::Tutorial) if has_steps => vec![Guide, Focus, Zoom, Hero, Studio, Perspective],
            Some(Kind::Dialog | Kind::Form | Kind::Settings) => {
                if has_steps {
                    vec![Guide, Focus, Zoom, Studio, Perspective]
                } else {
                    vec![Focus, Zoom, Studio, Perspective, Hero]
                }
            }
            Some(Kind::WebPage) => vec![Hero, Focus, Perspective, Zoom, Studio],
            Some(Kind::Dashboard) => vec![Focus, Zoom, Duo, Studio, Perspective],
            _ => vec![Studio, Focus, Perspective, Zoom, Hero, Duo],
        };
        if !has_focus {
            list.retain(|t| *t != Focus);
        }
        if !has_steps {
            list.retain(|t| *t != Guide);
        }
        // The original ones, when the capture has the parts they need.
        let parts = sheet.map(CaptureParts::of).unwrap_or_default();
        let mut original = Vec::new();
        if parts.len() >= 2 {
            original.push(Bento);
        }
        if parts.iter().any(|p| p.kind != PartKind::Navigation && p.kind != PartKind::Fields) {
            original.push(Relief);
        }
        if parts.iter().any(|p| matches!(p.kind, PartKind::Action | PartKind::Visual | PartKind::Figure | PartKind::Title)) {
            original.push(Sketch);
        }
        let at = list.len().min(1);
        list.splice(at..at, original);
        // Then the others that can be drawn.
        for template in [Studio, Perspective, Hero, Zoom, Duo] {
            if !list.contains(&template) {
                list.push(template);
            }
        }
        list
    }

    /// The templates that fit what the capture is, best first (six).
    pub fn recommended_for(sheet: Option<&CaptureSheet>) -> Vec<Template> { Template::fitting(sheet).into_iter().take(6).collect() }

    /// The templates for `analysis`: the art director's order when there's one (those that can
    /// be drawn), completed by the ones that fit what the capture is.
    pub fn recommended(analysis: &ScreenshotAnalysis) -> Vec<Template> {
        use Template::*;
        let mut fitting = Template::fitting(analysis.sheet.as_ref());
        // A pair with an empty side (half a terminal) isn't one, nor a detail that's most of it.
        if !analysis.pair_is_filled() {
            fitting.retain(|t| *t != Duo);
        }
        if !analysis.focus_is_detail() {
            fitting.retain(|t| *t != Zoom);
        }
        let (Some(plan), Some(sheet)) = (&analysis.plan, &analysis.sheet) else { return fitting.into_iter().take(6).collect() };
        // The plan's steps make a guide only for a screen that shows how to do something (a
        // terminal's commands do).
        let shows_how = !matches!(sheet.kind, Kind::Dashboard | Kind::Document | Kind::Chat);
        if shows_how && plan.steps.len() >= 2 && !fitting.contains(&Guide) {
            fitting.insert(0, Guide);
        }
        if !plan.avoided.is_empty() {
            // Other ideas: the ones shown first last time go to the end.
            let (avoided, kept): (Vec<Template>, Vec<Template>) = fitting.into_iter().partition(|t| plan.avoided.contains(t));
            fitting = kept.into_iter().chain(avoided).collect();
        }
        if plan.templates.is_empty() {
            return fitting.into_iter().take(6).collect();
        }
        let parts = CaptureParts::of_featured(sheet, &plan.featured);
        let mut list: Vec<Template> = plan
            .templates
            .iter()
            .copied()
            .filter(|template| match template {
                Guide => (shows_how && plan.steps.len() >= 2) || !guide::steps(sheet).is_empty(),
                Sketch => !plan.notes.is_empty() || !parts.is_empty(),
                Bento => parts.len() >= 2,
                Relief => parts.iter().any(|p| p.kind != PartKind::Navigation && p.kind != PartKind::Fields),
                Focus => !plan.featured.is_empty() || focus::target(sheet).is_some(),
                Duo => analysis.pair_is_filled(),
                Zoom => analysis.focus_is_detail(),
                _ => true,
            })
            .collect();
        for template in fitting {
            if !list.contains(&template) {
                list.push(template);
            }
        }
        list.truncate(6);
        list
    }

    /// `style` in `frame`: the glass at `width` (the template's own), a white border, or none.
    pub fn dress(style: &mut LayerStyle, frame: Frame, width: f64) {
        match frame {
            Frame::Glass => {
                glass(style);
                style.frame_width = width;
            }
            Frame::Plain => {
                style.mockup = Mockup::None;
                style.corner_radius = 12.0;
                style.shadow = shadow(46.0, 0.42, 24.0);
            }
            Frame::White => {
                white_border(style);
                style.frame_width = (width * 0.3).round().max(6.0);
                style.shadow = shadow(40.0, 0.3, 20.0);
            }
        }
    }
}

/// A shadow that's on.
pub fn shadow(radius: f64, opacity: f64, offset_y: f64) -> LayerShadow { LayerShadow { enabled: true, radius, opacity, offset_y } }

/// The editor's glass frame, as Clické's first look has it.
pub fn glass(style: &mut LayerStyle) {
    style.mockup = Mockup::Glass;
    style.glass = crate::style::GlassStyle::Clear;
    style.frame_width = 40.0;
    style.corner_radius = 14.0;
    style.shadow = shadow(40.0, 0.3, 20.0);
}

/// A white border, for cards.
pub fn white_border(style: &mut LayerStyle) {
    style.mockup = Mockup::Border;
    style.frame_width = 6.0;
    style.border_color = crate::color::Rgba::WHITE;
    style.corner_radius = 16.0;
}
