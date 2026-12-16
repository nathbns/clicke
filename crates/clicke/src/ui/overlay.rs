//! What floats over other apps (toasts, the preview card, pins' chrome, the scrolling panel, the
//! tools' panels and HUD, the capture overlay's labels and bar), in OpenCode's language: a solid
//! layer with a hairline edge, radius 8 and the kit's floating elevation; Inter for words and
//! IBM Plex Mono for sizes, coordinates, shortcuts and counters.
//!
//! Panels follow the system appearance (`ui::kit(cx)`), except the capture overlay's, which sit
//! on the dimmed screen and are always dark ([`capture_kit`]).

use rune::{El, TextStyle};
use rune_kit::Kit;

/// A floating panel's corner radius.
pub const RADIUS: f32 = 8.0;
/// Small floating labels (a size badge, a counter): OpenCode's tooltip radius.
pub const LABEL_RADIUS: f32 = 6.0;

/// The capture overlay's kit: OpenCode dark, whatever the appearance, so its labels and bar read
/// the same over any screen content.
pub fn capture_kit() -> &'static Kit {
    rune_theme_opencode::kit(true)
}

/// `e` as a floating panel: the kit's raised layer, a hairline inside the edge and the floating
/// elevation (its own half-point ring outside the edge), radius 8.
pub fn panel(k: &Kit, e: El) -> El {
    surface(k, e, RADIUS)
}

/// [`panel`] at another radius (labels, capsules).
pub fn surface(k: &Kit, e: El, radius: f32) -> El {
    k.elevate(e.radius(radius).fill(k.c.layer_01).border(0.5, k.c.border_base), &k.elevation.floating)
}

/// IBM Plex Mono at `size`, regular: sizes ("1440 × 900"), coordinates, shortcuts, counters.
pub const fn mono(size: f32) -> TextStyle {
    TextStyle::new(size, 400.0).mono()
}

/// IBM Plex Mono at `size`, medium (Plex Mono ships 400 and 500).
pub const fn mono_medium(size: f32) -> TextStyle {
    TextStyle::new(size, 500.0).mono()
}

/// A hairline between groups of a toolbar or rows of a panel.
pub fn vrule(k: &Kit, height: f32) -> El {
    rune::el().w(1.0).h(height).fill(k.c.border_base)
}

/// A horizontal hairline across a panel.
pub fn hrule(k: &Kit) -> El {
    rune::el().w_full().h(1.0).fill(k.c.border_base)
}
