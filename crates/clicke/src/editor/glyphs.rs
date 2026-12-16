//! The SF Symbols the Studio's toolbar and inspector draw, as glyphs on a 16-point grid in
//! `currentColor` (Rune draws SVG icons, not SF Symbols). [`sf`] maps a symbol name to one,
//! falling back on the glyphs of Settings.

use rune::Icon;

macro_rules! glyph {
    ($name:ident, $id:literal, $body:literal) => {
        pub static $name: Icon = Icon { name: $id, view: 16.0, body: $body };
    };
}

glyph!(UNDO, "studio-arrow-uturn-backward", r#"<path d="M5.5 3.2L2.5 6.2l3 3" stroke="currentColor" stroke-width="1.5" fill="none" stroke-linecap="round" stroke-linejoin="round"/><path d="M2.8 6.2h7a3.7 3.7 0 0 1 0 7.4H7.5" stroke="currentColor" stroke-width="1.5" fill="none" stroke-linecap="round"/>"#);
glyph!(REDO, "studio-arrow-uturn-forward", r#"<path d="M10.5 3.2l3 3-3 3" stroke="currentColor" stroke-width="1.5" fill="none" stroke-linecap="round" stroke-linejoin="round"/><path d="M13.2 6.2h-7a3.7 3.7 0 0 0 0 7.4h2.3" stroke="currentColor" stroke-width="1.5" fill="none" stroke-linecap="round"/>"#);
glyph!(PHOTO, "studio-photo", r#"<rect x="1.5" y="2.8" width="13" height="10.4" rx="1.8" stroke="currentColor" stroke-width="1.3" fill="none"/><circle cx="5.3" cy="6.1" r="1.2" fill="currentColor"/><path d="M2 12l3.6-3.4 2.4 2.2 2.8-3 3.6 3.6" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/>"#);
glyph!(PHOTO_BADGE_PLUS, "studio-photo-badge-plus", r#"<path d="M9.2 3H3.3c-1 0-1.8.8-1.8 1.8v7.4c0 1 .8 1.8 1.8 1.8h8.4c1 0 1.8-.8 1.8-1.8V8.6" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/><circle cx="5" cy="7.2" r="1.1" fill="currentColor"/><path d="M2 13l3.2-3 2.2 2 2.6-2.8 3.4 3.4" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/><path d="M12.6 1v5M10.1 3.5h5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#);
glyph!(PHOTO_ON_RECTANGLE, "studio-photo-on-rectangle", r#"<path d="M4 2h8.5c1 0 1.7.7 1.7 1.7V10" stroke="currentColor" stroke-width="1.2" fill="none" stroke-linecap="round"/><rect x="1.6" y="4.4" width="10.6" height="9.4" rx="1.6" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M2.2 12.6l3-2.8 2 1.8 2.4-2.6 2.4 2.4" stroke="currentColor" stroke-width="1.2" fill="none" stroke-linejoin="round"/>"#);
glyph!(DOC_ON_DOC, "studio-doc-on-doc", r#"<rect x="5" y="4.6" width="8.6" height="10" rx="1.6" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M3.6 11.2c-.8 0-1.4-.6-1.4-1.4V2.8c0-.8.6-1.4 1.4-1.4h5.6c.8 0 1.4.6 1.4 1.4" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/>"#);
glyph!(SHARE, "studio-square-and-arrow-up", r#"<path d="M8 1.6v8.4M5.2 4.2L8 1.4l2.8 2.8" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round" stroke-linejoin="round"/><path d="M5.4 6.4H4.2c-.9 0-1.6.7-1.6 1.6v5.2c0 .9.7 1.6 1.6 1.6h7.6c.9 0 1.6-.7 1.6-1.6V8c0-.9-.7-1.6-1.6-1.6h-1.2" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/>"#);
glyph!(PAINTBRUSH, "studio-paintbrush", r#"<path d="M14.2 1.8c-1.6.6-5.6 4.6-7.2 6.6l1.4 1.4c2-1.6 6-5.6 6.6-7.2.1-.5-.3-.9-.8-.8z" stroke="currentColor" stroke-width="1.2" fill="none" stroke-linejoin="round"/><path d="M6.2 9.4c-1.6 0-2.8 1-3 2.6-.1 1-.6 1.6-1.4 2 2.4.7 5.6.2 5.9-3.1" stroke="currentColor" stroke-width="1.2" fill="none" stroke-linejoin="round"/>"#);
glyph!(CROP, "studio-crop", r#"<path d="M4.2 1.4v9.2c0 .7.5 1.2 1.2 1.2h9.2M1.4 4.2h9.2c.7 0 1.2.5 1.2 1.2v9.2" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#);
glyph!(TEXT_VIEWFINDER, "studio-text-viewfinder", r#"<path d="M1.5 5V3.2c0-.9.8-1.7 1.7-1.7H5M11 1.5h1.8c.9 0 1.7.8 1.7 1.7V5M14.5 11v1.8c0 .9-.8 1.7-1.7 1.7H11M5 14.5H3.2c-.9 0-1.7-.8-1.7-1.7V11" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/><path d="M4.5 5.5h7M4.5 8h7M4.5 10.5h4.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
glyph!(EYE_SLASH, "studio-eye-slash", r#"<path d="M2.2 2.2l11.6 11.6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/><path d="M4.4 4.6C2.8 5.6 1.6 7 1.2 8c.9 2.2 3.6 4.6 6.8 4.6 1.2 0 2.3-.3 3.2-.8M7 3.5c.3 0 .7-.1 1-.1 3.2 0 5.9 2.4 6.8 4.6-.3.8-.9 1.6-1.6 2.4" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/><path d="M6.1 6.4a2.5 2.5 0 0 0 3.5 3.5" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/>"#);
glyph!(MACWINDOW, "studio-macwindow", r#"<rect x="1.5" y="2.5" width="13" height="11" rx="1.8" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M1.8 5.6h12.4" stroke="currentColor" stroke-width="1.2"/><circle cx="3.7" cy="4.05" r=".6" fill="currentColor"/><circle cx="5.5" cy="4.05" r=".6" fill="currentColor"/>"#);
glyph!(ASPECTRATIO, "studio-aspectratio", r#"<rect x="1.5" y="3" width="13" height="10" rx="1.8" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M4 7.6V5.6h2.4M12 8.4v2H9.6" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#);
glyph!(TRASH, "studio-trash", r#"<path d="M2.4 4h11.2M6 4V2.6c0-.4.3-.7.7-.7h2.6c.4 0 .7.3.7.7V4" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/><path d="M3.6 4l.7 9.2c.1.8.7 1.3 1.4 1.3h4.6c.7 0 1.3-.5 1.4-1.3l.7-9.2M6.6 6.6v5.4M9.4 6.6v5.4" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/>"#);
glyph!(ROTATE_LEFT, "studio-rotate-left", r#"<rect x="5.4" y="6.4" width="9" height="8" rx="1.4" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M2.4 8V5.4a3 3 0 0 1 3-3h3.4M7.2 .8l1.7 1.6-1.7 1.6" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#);
glyph!(ROTATE_RIGHT, "studio-rotate-right", r#"<rect x="1.6" y="6.4" width="9" height="8" rx="1.4" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M13.6 8V5.4a3 3 0 0 0-3-3H7.2M8.8 .8L7.1 2.4l1.7 1.6" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#);
glyph!(ALIGN_CENTER, "studio-align-horizontal-center", r#"<path d="M8 1.2v13.6" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/><rect x="3.4" y="3.2" width="9.2" height="3.6" rx="1" stroke="currentColor" stroke-width="1.2" fill="none"/><rect x="4.8" y="9.2" width="6.4" height="3.6" rx="1" stroke="currentColor" stroke-width="1.2" fill="none"/>"#);
glyph!(COUNTERCLOCKWISE, "studio-arrow-counterclockwise", r#"<path d="M3.2 6.2A5.2 5.2 0 1 1 3 9.8" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round"/><path d="M2.4 2.8v3.6H6" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#);
glyph!(DICE, "studio-dice", r#"<rect x="2" y="2" width="12" height="12" rx="2.4" stroke="currentColor" stroke-width="1.3" fill="none"/><circle cx="5.3" cy="5.3" r="1" fill="currentColor"/><circle cx="10.7" cy="5.3" r="1" fill="currentColor"/><circle cx="8" cy="8" r="1" fill="currentColor"/><circle cx="5.3" cy="10.7" r="1" fill="currentColor"/><circle cx="10.7" cy="10.7" r="1" fill="currentColor"/>"#);
glyph!(RECTANGLE, "studio-rectangle", r#"<rect x="1.5" y="4" width="13" height="8" rx="1.6" stroke="currentColor" stroke-width="1.3" fill="none"/>"#);
glyph!(RECTANGLE_PORTRAIT, "studio-rectangle-portrait", r#"<rect x="4" y="1.5" width="8" height="13" rx="1.6" stroke="currentColor" stroke-width="1.3" fill="none"/>"#);
glyph!(CURSOR_CLICK, "studio-cursorarrow-click", r#"<path d="M6.4 5.4l7 3-3 1.1-1.2 3.1z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/><path d="M4.2 1.4l.5 1.8M1.4 4.2l1.8.5M2 1.9l1.3 1.3" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#);
glyph!(TEXT_BUBBLE, "studio-text-bubble", r#"<path d="M3.2 2.2h9.6c1 0 1.7.8 1.7 1.7v6c0 1-.8 1.7-1.7 1.7H7l-3.2 2.6v-2.6h-.6c-1 0-1.7-.8-1.7-1.7v-6c0-1 .8-1.7 1.7-1.7z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/><path d="M4.6 5.6h6.8M4.6 8.2h4.4" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#);
glyph!(CAMERA, "studio-camera", r#"<path d="M2.6 4.6h2.2l1.1-1.6h4.2l1.1 1.6h2.2c.6 0 1.1.5 1.1 1.1v6.6c0 .6-.5 1.1-1.1 1.1H2.6c-.6 0-1.1-.5-1.1-1.1V5.7c0-.6.5-1.1 1.1-1.1z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/><circle cx="8" cy="8.8" r="2.4" stroke="currentColor" stroke-width="1.3" fill="none"/>"#);
glyph!(BRIEFCASE, "studio-briefcase", r#"<rect x="1.5" y="4.6" width="13" height="9" rx="1.6" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M5.6 4.6V3.2c0-.6.4-1 1-1h2.8c.6 0 1 .4 1 1v1.4M1.6 8.6h12.8" stroke="currentColor" stroke-width="1.3" fill="none"/>"#);
glyph!(PLAY_RECTANGLE, "studio-play-rectangle", r#"<rect x="1.5" y="3" width="13" height="10" rx="1.8" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M6.6 5.6v4.8L10.6 8z" fill="currentColor"/>"#);
glyph!(BASKETBALL, "studio-basketball", r#"<circle cx="8" cy="8" r="6.5" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M1.5 8h13M8 1.5v13M3.4 3.4c2 1.8 2 7.4 0 9.2M12.6 3.4c-2 1.8-2 7.4 0 9.2" stroke="currentColor" stroke-width="1.1" fill="none"/>"#);
glyph!(PIN, "studio-pin", r#"<path d="M5.4 1.8h5.2M6.2 1.8v4.4L4 8.8h8L9.8 6.2V1.8M8 8.8v5.4" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#);
glyph!(SUN, "studio-sun-max", r#"<circle cx="8" cy="8" r="3" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M8 1v1.6M8 13.4V15M1 8h1.6M13.4 8H15M3 3l1.1 1.1M11.9 11.9L13 13M3 13l1.1-1.1M11.9 4.1L13 3" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
glyph!(HEXAGON_GRID, "studio-circle-hexagongrid", r#"<circle cx="8" cy="8" r="6.5" stroke="currentColor" stroke-width="1.3" fill="none"/><circle cx="8" cy="8" r="1.2" fill="currentColor"/><circle cx="5.2" cy="6.4" r="1" fill="currentColor"/><circle cx="10.8" cy="6.4" r="1" fill="currentColor"/><circle cx="5.2" cy="9.6" r="1" fill="currentColor"/><circle cx="10.8" cy="9.6" r="1" fill="currentColor"/><circle cx="8" cy="4.6" r="1" fill="currentColor"/><circle cx="8" cy="11.4" r="1" fill="currentColor"/>"#);
glyph!(CLOUD, "studio-cloud", r#"<path d="M4.6 12.6h7.4a2.8 2.8 0 0 0 .4-5.6 4 4 0 0 0-7.6-1A3.3 3.3 0 0 0 4.6 12.6z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/>"#);
glyph!(CIRCLE_DOTTED, "studio-circle-dotted", r#"<circle cx="8" cy="8" r="6.2" stroke="currentColor" stroke-width="1.5" fill="none" stroke-dasharray="0.1 2.3" stroke-linecap="round"/>"#);
glyph!(MOON_STARS, "studio-moon-stars", r#"<path d="M9.6 2.4a5.8 5.8 0 1 0 4 9.8A5 5 0 0 1 9.6 2.4z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/><path d="M12 2v2.4M10.8 3.2h2.4" stroke="currentColor" stroke-width="1.1" stroke-linecap="round"/>"#);
glyph!(DOCK_RECTANGLE, "studio-menubar-dock-rectangle", r#"<rect x="1.5" y="2.5" width="13" height="11" rx="1.8" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M1.8 4.8h12.4" stroke="currentColor" stroke-width="1.1"/><rect x="4.6" y="10.2" width="6.8" height="1.8" rx=".6" fill="currentColor"/>"#);
glyph!(WARNING, "studio-exclamationmark-triangle", r#"<path d="M8 2.2l6.4 11.2H1.6z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/><path d="M8 6.4v3.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/><circle cx="8" cy="11.6" r=".8" fill="currentColor"/>"#);
glyph!(CHECKMARK, "studio-checkmark", r#"<path d="M3.5 8.4l3 3 6-6.6" stroke="currentColor" stroke-width="1.7" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#);
glyph!(SPARKLES, "studio-sparkles", r#"<path d="M6.4 2.2l1.1 3.1 3.1 1.1-3.1 1.1-1.1 3.1-1.1-3.1-3.1-1.1 3.1-1.1zM12 9l.6 1.6 1.6.6-1.6.6-.6 1.6-.6-1.6-1.6-.6 1.6-.6z" stroke="currentColor" stroke-width="1.1" fill="none" stroke-linejoin="round"/>"#);
glyph!(LOCK, "studio-lock", r#"<rect x="3.2" y="7" width="9.6" height="7.2" rx="1.6" fill="currentColor"/><path d="M5.3 7V5.2a2.7 2.7 0 0 1 5.4 0V7" stroke="currentColor" stroke-width="1.4" fill="none"/>"#);

/// The glyph for an SF Symbol name: the Studio's, else Settings' (sparkles for an unknown
/// name).
pub fn sf(name: &str) -> &'static Icon {
    match name {
        "arrow.uturn.backward" => &UNDO,
        "arrow.uturn.forward" => &REDO,
        "photo" => &PHOTO,
        "photo.badge.plus" => &PHOTO_BADGE_PLUS,
        "photo.on.rectangle" => &PHOTO_ON_RECTANGLE,
        "doc.on.doc" => &DOC_ON_DOC,
        "square.and.arrow.up" => &SHARE,
        "paintbrush" | "paintbrush.pointed" => &PAINTBRUSH,
        "crop" => &CROP,
        "text.viewfinder" => &TEXT_VIEWFINDER,
        "eye.slash" => &EYE_SLASH,
        "macwindow" => &MACWINDOW,
        "aspectratio" => &ASPECTRATIO,
        "trash" => &TRASH,
        "rotate.left" => &ROTATE_LEFT,
        "rotate.right" => &ROTATE_RIGHT,
        "align.horizontal.center" => &ALIGN_CENTER,
        "arrow.counterclockwise" => &COUNTERCLOCKWISE,
        "dice" => &DICE,
        "rectangle" => &RECTANGLE,
        "rectangle.portrait" => &RECTANGLE_PORTRAIT,
        "cursorarrow.click" => &CURSOR_CLICK,
        "text.bubble" => &TEXT_BUBBLE,
        "camera" => &CAMERA,
        "briefcase" => &BRIEFCASE,
        "play.rectangle" => &PLAY_RECTANGLE,
        "basketball" => &BASKETBALL,
        "pin" => &PIN,
        "sun.max" => &SUN,
        "circle.hexagongrid" => &HEXAGON_GRID,
        "cloud" => &CLOUD,
        "circle.dotted" => &CIRCLE_DOTTED,
        "moon.stars" => &MOON_STARS,
        "menubar.dock.rectangle" => &DOCK_RECTANGLE,
        "exclamationmark.triangle" => &WARNING,
        "checkmark" => &CHECKMARK,
        "sparkles" => &SPARKLES,
        "lock" | "lock.fill" => &LOCK,
        _ => crate::settings::glyphs::sf(name).unwrap_or(&SPARKLES),
    }
}
