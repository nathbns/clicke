//! The island's glyphs, in OpenCode's line style: `rune_theme_opencode::icons` where it has the
//! symbol, and the ones it doesn't drawn here the same way (a 16-point grid, 1-point strokes,
//! square or round ends). The lookup goes by SF Symbol name (the island's own first, then
//! Settings' glyphs).

use rune::Icon;
use rune_theme_opencode::icons as oc;

use crate::settings::glyphs;

macro_rules! glyph {
    ($(#[$m:meta])* $name:ident, $id:literal, $body:literal) => {
        $(#[$m])*
        pub static $name: Icon = Icon { name: $id, view: 16.0, body: $body };
    };
}

glyph!(
    /// `rectangle.dashed` (Capture Area)
    AREA,
    "island-rectangle-dashed",
    r#"<path d="M1.5 4.5V2.5H3.5M6 2.5H10M12.5 2.5H14.5V4.5M14.5 6.75V9.25M14.5 11.5V13.5H12.5M10 13.5H6M3.5 13.5H1.5V11.5M1.5 9.25V6.75" stroke="currentColor" stroke-linecap="square"/>"#
);
glyph!(
    /// `macwindow` (Capture Window)
    WINDOW,
    "island-macwindow",
    r#"<path d="M1.5 2.5H14.5V13.5H1.5V2.5Z" stroke="currentColor" stroke-linejoin="round"/><path d="M1.5 5.5H14.5" stroke="currentColor"/><path d="M3.5 4H4M5.5 4H6" stroke="currentColor" stroke-linecap="round"/>"#
);
glyph!(
    /// `text.viewfinder` (Capture Text)
    TEXT,
    "island-text-viewfinder",
    r#"<path d="M1.5 4.5V1.5H4.5M11.5 1.5H14.5V4.5M14.5 11.5V14.5H11.5M4.5 14.5H1.5V11.5" stroke="currentColor" stroke-linecap="square"/><path d="M4.5 5.5H11.5M4.5 8H11.5M4.5 10.5H9" stroke="currentColor" stroke-linecap="round"/>"#
);
glyph!(
    /// `rectangle.expand.vertical` (Scrolling Capture)
    SCROLL,
    "island-rectangle-expand-vertical",
    r#"<path d="M2.5 1.5H13.5M2.5 14.5H13.5" stroke="currentColor" stroke-linecap="round"/><path d="M8 4V12M5.5 6.5L8 4L10.5 6.5M5.5 9.5L8 12L10.5 9.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#
);
glyph!(
    /// `clock.arrow.circlepath` (Capture History)
    HISTORY,
    "island-clock-arrow-circlepath",
    r#"<path d="M2.6 9.5A5.5 5.5 0 1 0 3.9 4.3" stroke="currentColor" stroke-linecap="round"/><path d="M3.5 1.5V4.5H6.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/><path d="M8.5 5V8.5L10.5 10" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#
);
glyph!(
    /// `pin` (Pin to Screen)
    PIN,
    "island-pin",
    r#"<path d="M5.5 1.5H10.5M6.5 1.5V6L4 9H12L9.5 6V1.5M8 9V14.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#
);
glyph!(
    /// `pencil.tip.crop.circle` (Annotate)
    ANNOTATE,
    "island-pencil-tip-crop-circle",
    r#"<path d="M14.5 8A6.5 6.5 0 1 1 8 1.5" stroke="currentColor" stroke-linecap="round"/><path d="M13.5 2.5L8 8L6.5 9.5L7 7.5L12.5 2L13.5 2.5Z" stroke="currentColor" stroke-linejoin="round"/>"#
);
glyph!(
    /// `photo.stack`
    PHOTO_STACK,
    "island-photo-stack",
    r#"<path d="M3.5 4.5H14.5V14.5H3.5V4.5Z" stroke="currentColor" stroke-linejoin="round"/><path d="M1.5 12.5V2.5H12.5" stroke="currentColor" stroke-linecap="square"/><path d="M14.5 12L11 8.5L8.5 11L7 9.5L3.5 13" stroke="currentColor" stroke-linejoin="round"/>"#
);
glyph!(
    /// `video.fill`
    VIDEO,
    "island-video",
    r#"<path d="M1.5 4.5H10.5V11.5H1.5V4.5Z" fill="currentColor"/><path d="M10.5 7L14.5 4.5V11.5L10.5 9V7Z" fill="currentColor"/>"#
);
glyph!(
    /// `paperplane` (Post)
    PAPERPLANE,
    "island-paperplane",
    r#"<path d="M14.5 1.5L1.5 7L6.5 9.5L9 14.5L14.5 1.5Z" stroke="currentColor" stroke-linejoin="round"/><path d="M6.5 9.5L10 6" stroke="currentColor" stroke-linecap="round"/>"#
);

/// The glyph for an SF Symbol name: outlines where SF has them (`IslandSymbol.name`), so
/// `doc.on.clipboard.fill` shows as a plain copy glyph.
pub(super) fn glyph(name: &str) -> &'static Icon {
    match name {
        "rectangle.dashed" => &AREA,
        "macwindow" => &WINDOW,
        "display" => &oc::MONITOR,
        "text.viewfinder" => &TEXT,
        "rectangle.expand.vertical" | "arrow.up.and.down.text.horizontal" => &SCROLL,
        "clock.arrow.circlepath" => &HISTORY,
        "gearshape" | "gearshape.fill" => &oc::SETTINGS_GEAR,
        "pin" => &PIN,
        "pencil.tip.crop.circle" => &ANNOTATE,
        "paperplane" => &PAPERPLANE,
        "slider.horizontal.3" => &oc::SLIDERS,
        "eye" => &oc::EYE,
        "trash" => &oc::TRASH,
        "tray.and.arrow.down" | "tray.and.arrow.down.fill" => &oc::ARCHIVE,
        "ellipsis" => &oc::OUTLINE_DOTS,
        "photo.on.rectangle.angled" | "photo" => &oc::PHOTO,
        "photo.stack" => &PHOTO_STACK,
        "video.fill" => &VIDEO,
        "folder" => &oc::FOLDER,
        "doc.on.clipboard" | "doc.on.clipboard.fill" | "doc.on.doc" => &oc::COPY,
        "exclamationmark.triangle" | "exclamationmark.triangle.fill" => &oc::WARNING,
        "checkmark.circle" | "checkmark.circle.fill" => &oc::CIRCLE_CHECK,
        "checkmark" => &oc::CHECK,
        "square.and.arrow.down" => &oc::DOWNLOAD,
        "xmark" => &oc::CLOSE,
        "pencil" => &oc::PENCIL_LINE,
        "link" => &oc::LINK,
        "arrow.uturn.backward" => &oc::RESET,
        other => glyphs::sf(other).unwrap_or(&oc::CIRCLE_CHECK),
    }
}
