//! The SF Symbols Redact draws, as glyphs on a 16-point grid in `currentColor`: the kinds of
//! sensitive information, the zoom control's and the rules' plus and minus. [`sf`] falls back on
//! the Studio's glyphs.

use rune::Icon;

macro_rules! glyph {
    ($name:ident, $id:literal, $body:literal) => {
        pub static $name: Icon = Icon { name: $id, view: 16.0, body: $body };
    };
}

glyph!(ENVELOPE, "redact-envelope", r#"<rect x="1.5" y="3.2" width="13" height="9.6" rx="1.6" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M2 4l6 4.6L14 4" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/>"#);
glyph!(PHONE, "redact-phone", r#"<path d="M4.6 1.8l1.6 2.9c.2.4.1.9-.2 1.2L5 6.9c.8 1.7 2.2 3.1 4 4l1-1c.3-.3.8-.4 1.2-.2l2.9 1.6c.4.2.6.7.4 1.1-.6 1.4-1.8 2.1-3.2 1.8C6.6 13.4 2.6 9.4 1.8 4.7 1.5 3.3 2.2 2.1 3.5 1.5c.4-.2.9 0 1.1.3z" stroke="currentColor" stroke-width="1.2" fill="none" stroke-linejoin="round"/>"#);
glyph!(CREDITCARD, "redact-creditcard", r#"<rect x="1.5" y="3.2" width="13" height="9.6" rx="1.6" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M1.8 6.2h12.4" stroke="currentColor" stroke-width="1.8"/><path d="M3.8 10.2h3" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
glyph!(NETWORK, "redact-network", r#"<circle cx="8" cy="8" r="6.4" stroke="currentColor" stroke-width="1.3" fill="none"/><ellipse cx="8" cy="8" rx="2.8" ry="6.4" stroke="currentColor" stroke-width="1.1" fill="none"/><path d="M1.8 6h12.4M1.8 10h12.4" stroke="currentColor" stroke-width="1.1"/>"#);
glyph!(LINK, "redact-link", r#"<path d="M6.8 9.2a2.8 2.8 0 0 0 4 0l2.2-2.2a2.8 2.8 0 0 0-4-4L8 4" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round"/><path d="M9.2 6.8a2.8 2.8 0 0 0-4 0L3 9a2.8 2.8 0 0 0 4 4l1-1" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round"/>"#);
glyph!(KEY, "redact-key", r#"<circle cx="5" cy="8" r="3.2" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M8.2 8h6.2M12.2 8v2.4M14.2 8v1.8" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/>"#);
glyph!(BUILDING_COLUMNS, "redact-building-columns", r#"<path d="M1.8 5.6L8 2l6.2 3.6z" stroke="currentColor" stroke-width="1.2" fill="none" stroke-linejoin="round"/><path d="M3.4 6.8v5.2M6.4 6.8v5.2M9.6 6.8v5.2M12.6 6.8v5.2M1.6 13.8h12.8" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
glyph!(LOCK, "redact-lock", r#"<rect x="3.2" y="7" width="9.6" height="7.2" rx="1.6" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M5.3 7V5.2a2.7 2.7 0 0 1 5.4 0V7" stroke="currentColor" stroke-width="1.3" fill="none"/>"#);
glyph!(PERSON, "redact-person", r#"<circle cx="8" cy="5" r="2.9" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M2.4 14.4c.4-3 2.8-5 5.6-5s5.2 2 5.6 5" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/>"#);
glyph!(MAPPIN, "redact-mappin-and-ellipse", r#"<path d="M8 11.2s3.8-3.6 3.8-6.4A3.8 3.8 0 0 0 4.2 4.8c0 2.8 3.8 6.4 3.8 6.4z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/><circle cx="8" cy="4.8" r="1.2" fill="currentColor"/><path d="M4.6 11.4c-2 .4-3 1-3 1.6 0 1 2.9 1.7 6.4 1.7s6.4-.7 6.4-1.7c0-.6-1-1.2-3-1.6" stroke="currentColor" stroke-width="1.1" fill="none" stroke-linecap="round"/>"#);
glyph!(FACE_SMILING, "redact-face-smiling", r#"<circle cx="8" cy="8" r="6.4" stroke="currentColor" stroke-width="1.3" fill="none"/><circle cx="5.8" cy="6.4" r=".9" fill="currentColor"/><circle cx="10.2" cy="6.4" r=".9" fill="currentColor"/><path d="M5.2 9.6c.6 1.2 1.6 1.8 2.8 1.8s2.2-.6 2.8-1.8" stroke="currentColor" stroke-width="1.2" fill="none" stroke-linecap="round"/>"#);
glyph!(QRCODE, "redact-qrcode", r#"<rect x="1.8" y="1.8" width="4.8" height="4.8" rx=".6" stroke="currentColor" stroke-width="1.2" fill="none"/><rect x="9.4" y="1.8" width="4.8" height="4.8" rx=".6" stroke="currentColor" stroke-width="1.2" fill="none"/><rect x="1.8" y="9.4" width="4.8" height="4.8" rx=".6" stroke="currentColor" stroke-width="1.2" fill="none"/><rect x="3.6" y="3.6" width="1.2" height="1.2" fill="currentColor"/><rect x="11.2" y="3.6" width="1.2" height="1.2" fill="currentColor"/><rect x="3.6" y="11.2" width="1.2" height="1.2" fill="currentColor"/><path d="M9.4 9.4h2v2h-2zM12.4 12.4h1.8v1.8h-1.8zM12.4 9.4h1.8v1.6h-1.8zM9.4 12.6h1.8v1.6H9.4z" fill="currentColor"/>"#);
glyph!(PERSON_TEXT_RECTANGLE, "redact-person-text-rectangle", r#"<rect x="1.4" y="2.8" width="13.2" height="10.4" rx="1.6" stroke="currentColor" stroke-width="1.3" fill="none"/><circle cx="5.2" cy="6.8" r="1.5" stroke="currentColor" stroke-width="1.1" fill="none"/><path d="M3 11.2c.3-1.3 1.1-2 2.2-2s1.9.7 2.2 2M9.2 6.4h3.4M9.2 9h3.4" stroke="currentColor" stroke-width="1.1" fill="none" stroke-linecap="round"/>"#);
glyph!(MAGNIFIER_TEXT, "redact-text-magnifyingglass", r#"<path d="M1.6 3h6M1.6 6h3.6M1.6 9h2.8" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/><circle cx="9.6" cy="8.6" r="3.2" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M12 11l2.4 2.4" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#);
glyph!(PLUS, "redact-plus", r#"<path d="M8 2.6v10.8M2.6 8h10.8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>"#);
glyph!(MINUS, "redact-minus", r#"<path d="M2.6 8h10.8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>"#);
glyph!(INFO_CIRCLE, "redact-info-circle", r#"<circle cx="8" cy="8" r="6.4" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M8 7.2v4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/><circle cx="8" cy="4.9" r=".9" fill="currentColor"/>"#);
glyph!(RECTANGLE_DASHED, "redact-rectangle-dashed", r#"<rect x="1.8" y="3.2" width="12.4" height="9.6" rx="1.2" stroke="currentColor" stroke-width="1.3" fill="none" stroke-dasharray="2.4 1.6"/>"#);

/// The glyph for an SF Symbol name: Redact's, else the Studio's.
pub fn sf(name: &str) -> &'static Icon {
    match name {
        "envelope" => &ENVELOPE,
        "phone" => &PHONE,
        "creditcard" => &CREDITCARD,
        "network" => &NETWORK,
        "link" => &LINK,
        "key" => &KEY,
        "building.columns" => &BUILDING_COLUMNS,
        "lock" => &LOCK,
        "person" => &PERSON,
        "mappin.and.ellipse" => &MAPPIN,
        "face.smiling" => &FACE_SMILING,
        "qrcode" => &QRCODE,
        "person.text.rectangle" => &PERSON_TEXT_RECTANGLE,
        "text.magnifyingglass" => &MAGNIFIER_TEXT,
        "plus" => &PLUS,
        "minus" => &MINUS,
        "info.circle" => &INFO_CIRCLE,
        "rectangle.dashed" => &RECTANGLE_DASHED,
        _ => crate::editor::glyphs::sf(name),
    }
}

#[cfg(test)]
mod tests {
    use clicke_core::redact::RedactionKind;

    #[test]
    fn every_kind_has_its_own_glyph() {
        for kind in RedactionKind::ALL {
            let glyph = super::sf(kind.symbol_name());
            assert_ne!(glyph.name, "studio-sparkles", "{kind:?}");
        }
    }
}
