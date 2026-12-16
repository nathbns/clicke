//! Glyphs for the SF Symbols the tools name (descriptors, HUD, panels), drawn on a 16-point grid
//! in `currentColor`. Filled symbols are drawn as SwiftUI's hierarchical rendering shows them:
//! the shape lighter, its mark at full strength.

use rune::Icon;

macro_rules! glyph {
    ($name:ident, $id:literal, $body:literal) => {
        pub static $name: Icon = Icon { name: $id, view: 16.0, body: $body };
    };
}

glyph!(TEXT_VIEWFINDER, "tools-text-viewfinder", r#"<path d="M1.5 5V3.2c0-.9.8-1.7 1.7-1.7H5M11 1.5h1.8c.9 0 1.7.8 1.7 1.7V5M14.5 11v1.8c0 .9-.8 1.7-1.7 1.7H11M5 14.5H3.2c-.9 0-1.7-.8-1.7-1.7V11" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/><path d="M4.5 5.5h7M4.5 8h7M4.5 10.5h4.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
glyph!(QRCODE_VIEWFINDER, "tools-qrcode-viewfinder", r#"<path d="M1.5 5V3.2c0-.9.8-1.7 1.7-1.7H5M11 1.5h1.8c.9 0 1.7.8 1.7 1.7V5M14.5 11v1.8c0 .9-.8 1.7-1.7 1.7H11M5 14.5H3.2c-.9 0-1.7-.8-1.7-1.7V11" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/><rect x="4.4" y="4.4" width="3" height="3" rx=".5" stroke="currentColor" stroke-width="1.1" fill="none"/><rect x="8.6" y="4.4" width="3" height="3" rx=".5" stroke="currentColor" stroke-width="1.1" fill="none"/><rect x="4.4" y="8.6" width="3" height="3" rx=".5" stroke="currentColor" stroke-width="1.1" fill="none"/><rect x="9" y="9" width="1.2" height="1.2" fill="currentColor"/><rect x="10.6" y="10.6" width="1.2" height="1.2" fill="currentColor"/>"#);
glyph!(CAMERA_VIEWFINDER, "tools-camera-viewfinder", r#"<path d="M1.5 5V3.2c0-.9.8-1.7 1.7-1.7H5M11 1.5h1.8c.9 0 1.7.8 1.7 1.7V5M14.5 11v1.8c0 .9-.8 1.7-1.7 1.7H11M5 14.5H3.2c-.9 0-1.7-.8-1.7-1.7V11" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/><path d="M5 6.2h1.3l.7-1h2l.7 1H11c.4 0 .7.3.7.7v3.6c0 .4-.3.7-.7.7H5c-.4 0-.7-.3-.7-.7V6.9c0-.4.3-.7.7-.7z" fill="currentColor"/>"#);
glyph!(WAND, "tools-wand-and-rays", r#"<path d="M2.5 13.5l7-7" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/><path d="M11 1.8v2M11 7.2v2M7.3 5.5h2M12.7 5.5h2M8.6 3.1l1.1 1.1M13.4 7.9l-1.1-1.1M13.4 3.1l-1.1 1.1" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#);
glyph!(STAR, "tools-star", r#"<path d="M8 1.8l1.9 3.9 4.3.6-3.1 3 .7 4.3L8 11.6l-3.8 2 .7-4.3-3.1-3 4.3-.6z" stroke="currentColor" stroke-width="1.2" fill="none" stroke-linejoin="round"/>"#);

glyph!(WIFI, "tools-wifi", r#"<path d="M1.8 6.2a9 9 0 0 1 12.4 0M3.9 8.5a6 6 0 0 1 8.2 0M6 10.8a3 3 0 0 1 4 0" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round"/><circle cx="8" cy="12.9" r="1.1" fill="currentColor"/>"#);
glyph!(ENVELOPE, "tools-envelope", r#"<rect x="1.8" y="3.5" width="12.4" height="9" rx="1.6" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M2.4 4.4L8 8.6l5.6-4.2" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/>"#);
glyph!(PHONE, "tools-phone", r#"<path d="M4.6 2.2l1.6-.3c.4-.1.7.1.9.5l.9 2.2c.1.3 0 .7-.2.9l-1 .9a8.4 8.4 0 0 0 2.8 2.8l.9-1c.2-.2.6-.3.9-.2l2.2.9c.4.2.6.5.5.9l-.3 1.6c-.1.5-.5.8-1 .8A10.9 10.9 0 0 1 3.8 3.2c0-.5.3-.9.8-1z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/>"#);
glyph!(MESSAGE, "tools-message", r#"<path d="M8 2.2c3.5 0 6.2 2.3 6.2 5.2S11.5 12.6 8 12.6c-.7 0-1.4-.1-2-.3L3 13.8l.7-2.6C2.6 10.2 1.8 8.9 1.8 7.4 1.8 4.5 4.5 2.2 8 2.2z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/>"#);
glyph!(MAP, "tools-map", r#"<path d="M1.8 3.8l4-1.6 4.4 1.6 4-1.6v10l-4 1.6-4.4-1.6-4 1.6zM5.8 2.2v10M10.2 3.8v10" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/>"#);
glyph!(PERSON_CARD, "tools-person-crop-rectangle", r#"<rect x="1.6" y="2.6" width="12.8" height="10.8" rx="1.8" stroke="currentColor" stroke-width="1.3" fill="none"/><circle cx="8" cy="6.6" r="1.9" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M4.6 12.4c.5-1.6 1.8-2.4 3.4-2.4s2.9.8 3.4 2.4" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/>"#);
glyph!(CALENDAR, "tools-calendar", r#"<rect x="1.8" y="2.8" width="12.4" height="11" rx="1.8" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M1.8 6.2h12.4M5 1.6v2.4M11 1.6v2.4" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
glyph!(KEY, "tools-key", r#"<circle cx="5.2" cy="8" r="3" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M8.2 8h6M12.2 8v2.2M14.2 8v1.6" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
glyph!(SIMCARD, "tools-simcard", r#"<path d="M4.2 1.6h5.4l3 3v8.6c0 .7-.5 1.2-1.2 1.2H4.2c-.7 0-1.2-.5-1.2-1.2V2.8c0-.7.5-1.2 1.2-1.2z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/><rect x="5.2" y="7.2" width="5.6" height="4.6" rx=".8" stroke="currentColor" stroke-width="1.1" fill="none"/>"#);
glyph!(BANKNOTE, "tools-banknote", r#"<rect x="1.4" y="4" width="13.2" height="8" rx="1.4" stroke="currentColor" stroke-width="1.3" fill="none"/><circle cx="8" cy="8" r="1.8" stroke="currentColor" stroke-width="1.2" fill="none"/>"#);
glyph!(TEXT_ALIGN_LEFT, "tools-text-alignleft", r#"<path d="M2.5 3.5h11M2.5 6.5h7M2.5 9.5h11M2.5 12.5h7" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#);

/// The glyph for an SF Symbol name: OpenCode's icon when it has one, else Clické's (a star for
/// names without one).
pub fn for_symbol(symbol: &str) -> &'static Icon {
    use rune_theme_opencode::icons as oc;
    match symbol {
        "checkmark.circle.fill" => &oc::CIRCLE_CHECK,
        "exclamationmark.triangle.fill" => &oc::WARNING,
        "text.viewfinder" => &TEXT_VIEWFINDER,
        "qrcode.viewfinder" | "qrcode" => &QRCODE_VIEWFINDER,
        "magnifyingglass" => &oc::MAGNIFYING_GLASS,
        "info.circle" => &oc::INFO,
        "xmark" => &oc::CLOSE,
        "checkmark" => &oc::CHECK,
        "lock" | "lock.fill" => &oc::LOCK,
        "link" => &oc::LINK,
        "camera.viewfinder" => &CAMERA_VIEWFINDER,
        "doc.on.clipboard" => &oc::COPY,
        "wand.and.rays" => &WAND,
        "wifi" => &WIFI,
        "envelope" => &ENVELOPE,
        "phone" => &PHONE,
        "message" => &MESSAGE,
        "map" => &MAP,
        "person.crop.rectangle" => &PERSON_CARD,
        "calendar" => &CALENDAR,
        "key" => &KEY,
        "simcard" => &SIMCARD,
        "banknote" => &BANKNOTE,
        "text.alignleft" => &TEXT_ALIGN_LEFT,
        _ => &STAR,
    }
}
