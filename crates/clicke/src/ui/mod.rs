//! Clické's look: OpenCode's design language (`rune-theme-opencode`: its tokens, Inter and IBM
//! Plex Mono), in light and dark, plus the few controls rune-kit doesn't have (grouped form
//! sections, keycaps). Every window and overlay builds its kit with [`kit`] and takes its colors
//! from [`tone`], so the whole app reads as one system: flat layers, hairline borders, one accent.

use rune::Cx;
use rune_kit::Kit;

pub mod overlay;

/// The app's colors in one appearance, from the theme's semantic tokens.
pub mod tone {
    use rune::Color;

    fn c(dark: bool) -> &'static rune_kit::Palette { &rune_theme_opencode::kit(dark).c }

    /// A window's page: the Studio, Settings, History behind their panels.
    pub fn window_bg(dark: bool) -> Color { c(dark).page }
    /// Panels and cards on the page.
    pub fn content_bg(dark: bool) -> Color { c(dark).bg_base }
    /// The deepest layer: behind the canvas.
    pub fn under_page_bg(dark: bool) -> Color { c(dark).bg_deep }
    /// A raised element on a panel (tiles, chips, wells), and its hover.
    pub fn layer(dark: bool) -> Color { c(dark).layer_01 }
    pub fn layer_hover(dark: bool) -> Color { c(dark).layer_02 }
    pub fn label(dark: bool) -> Color { c(dark).text_base }
    pub fn secondary_label(dark: bool) -> Color { c(dark).text_muted }
    pub fn tertiary_label(dark: bool) -> Color { c(dark).text_faint }
    pub fn separator(dark: bool) -> Color { c(dark).border_base }
    pub fn border(dark: bool) -> Color { c(dark).border_base }
    pub fn border_strong(dark: bool) -> Color { c(dark).border_strong }
    /// The interactive accent (links, focus, selected outlines).
    pub fn accent(dark: bool) -> Color { c(dark).text_accent }
    /// OpenCode's warm brand color, for the few marks that should read as Clické.
    pub fn brand(dark: bool) -> Color { rune_theme_opencode::brand(dark) }
    pub fn system_blue(dark: bool) -> Color { accent(dark) }
}

/// The kit for this window's appearance.
pub fn kit<S>(cx: &Cx<S>) -> Kit {
    rune_theme_opencode::kit(cx.system_dark()).clone()
}
