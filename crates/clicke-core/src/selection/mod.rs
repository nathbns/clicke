//! Clické's own area selection, as plain values (port of `Pro/Capture/Selection`): geometry,
//! coordinate spaces, the model the overlays forward events to, the windows that can be picked
//! and what each overlay draws. Unit tested without screens, windows or events.

pub mod geometry;
pub mod model;
pub mod overlay;
pub mod previous;
pub mod space;
pub mod windows;

pub use geometry::{Handle, Point, Rect, Size};
pub use model::{AreaSelection, Configuration, Outcome, Phase, SelectionModel, Target};
pub use space::DisplayGeometry;
pub use windows::{WindowCandidate, WindowInfo};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod model_tests;
