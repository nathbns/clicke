//! Templates ("Modèles", `clické/Pro/Templates`): ready-made compositions of the user's capture,
//! and the art director that picks them and writes their words.
//!
//! - [`reader`] reads a capture into a [`sheet::CaptureSheet`] (what it is, what's on it);
//! - [`analysis`] adds its colors ([`palette`]), the part that draws the eye and a pair;
//! - [`template::Template`] lists the templates, their looks, and which fit a capture;
//! - [`compose`] (with [`guide`], [`focus`], [`blocks`], [`sketch`]) lays one out: a canvas,
//!   layers, a [`background::Background`] or a macOS wallpaper ([`wallpapers`]), and
//!   [`marks`] (texts and drawings, Annotate's objects);
//! - [`director`] asks a model (through `clicke-ai`) and checks its answer;
//! - [`sensitive`] hides what's personal.
//!
//! Every capture still opens with the default look: templates apply only when chosen.

pub mod analysis;
pub mod background;
pub mod blocks;
pub mod compose;
pub mod director;
pub mod focus;
pub mod guide;
pub mod marks;
pub mod palette;
pub mod reader;
pub mod rect;
pub mod sensitive;
pub mod sheet;
pub mod sketch;
pub mod template;
pub mod wallpapers;

pub use analysis::ScreenshotAnalysis;
pub use compose::{Composition, Context, WallpaperChoice};
pub use director::{Mood, TemplatePlan};
pub use marks::TemplateMark;
pub use rect::Rect;
pub use sheet::CaptureSheet;
pub use template::Template;

/// Where the templates' backgrounds are kept, under the app's support folder.
pub const BACKGROUNDS_FOLDER: &str = "Templates";

/// The file name of a template's background: "hero-1a2b3c4d.png".
pub fn background_file_name(template: Template, unique: u64) -> String { format!("{}-{:08x}.png", template.raw(), unique as u32) }
