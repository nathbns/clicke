//! The few SF Symbols Settings, toasts, the license window and the welcome guide draw, as small
//! vector glyphs (Rune draws SVG icons, not SF Symbols). [`sf`] maps a Swift symbol name to one.

use rune::{El, Icon, el};

pub static TRIANGLE_FILL: Icon = Icon {
    name: "clicke-triangle-fill",
    view: 24.0,
    body: r#"<path fill-rule="evenodd" fill="currentColor" d="M10.27 3.5a2 2 0 0 1 3.46 0l8.03 13.9a2 2 0 0 1-1.73 3H3.97a2 2 0 0 1-1.73-3ZM11 9a1 1 0 0 1 2 0v4.5a1 1 0 0 1-2 0ZM13.2 17a1.2 1.2 0 1 1-2.4 0a1.2 1.2 0 1 1 2.4 0Z"/>"#,
};
pub static XMARK_OCTAGON_FILL: Icon = Icon {
    name: "clicke-xmark-octagon-fill",
    view: 24.0,
    body: r#"<path fill-rule="evenodd" fill="currentColor" d="M7.86 2H16.14L22 7.86V16.14L16.14 22H7.86L2 16.14V7.86ZM8.46 7.04L12 10.59L15.54 7.04L16.96 8.46L13.41 12L16.96 15.54L15.54 16.96L12 13.41L8.46 16.96L7.04 15.54L10.59 12L7.04 8.46Z"/>"#,
};
pub static XMARK_CIRCLE_FILL: Icon = Icon {
    name: "clicke-xmark-circle-fill",
    view: 24.0,
    body: r#"<path fill-rule="evenodd" fill="currentColor" d="M22 12a10 10 0 1 1-20 0a10 10 0 1 1 20 0ZM8.9 7.5L12 10.6L15.1 7.5L16.5 8.9L13.4 12L16.5 15.1L15.1 16.5L12 13.4L8.9 16.5L7.5 15.1L10.6 12L7.5 8.9Z"/>"#,
};
pub static CHECK_CIRCLE_FILL: Icon = Icon {
    name: "clicke-check-circle-fill",
    view: 24.0,
    body: r#"<path fill-rule="evenodd" fill="currentColor" d="M22 12a10 10 0 1 1-20 0a10 10 0 1 1 20 0ZM6.7 12.2L8.1 10.8L10.6 13.3L15.9 8L17.3 9.4L10.6 16.1Z"/>"#,
};
pub static CHECKMARK: Icon = Icon {
    name: "clicke-checkmark",
    view: 24.0,
    body: r#"<path d="M5 12.5L9.5 17L19 7.5" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub static SEAL: Icon = Icon {
    name: "clicke-seal",
    view: 24.0,
    body: r#"<path d="M12 2L14.25 3.6L17 3.34L18.15 5.85L20.66 7L20.4 9.75L22 12L20.4 14.25L20.66 17L18.15 18.15L17 20.66L14.25 20.4L12 22L9.75 20.4L7 20.66L5.85 18.15L3.34 17L3.6 14.25L2 12L3.6 9.75L3.34 7L5.85 5.85L7 3.34L9.75 3.6Z" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/>"#,
};
pub static CHECKMARK_SEAL: Icon = Icon {
    name: "clicke-checkmark-seal",
    view: 24.0,
    body: r#"<path d="M12 2L14.25 3.6L17 3.34L18.15 5.85L20.66 7L20.4 9.75L22 12L20.4 14.25L20.66 17L18.15 18.15L17 20.66L14.25 20.4L12 22L9.75 20.4L7 20.66L5.85 18.15L3.34 17L3.6 14.25L2 12L3.6 9.75L3.34 7L5.85 5.85L7 3.34L9.75 3.6Z" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/><path d="M8 12.2L10.8 15L16.2 9.4" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub static GEAR: Icon = Icon {
    name: "clicke-gearshape",
    view: 24.0,
    body: r#"<path d="M19.42 10.34L21.92 10.7L21.92 13.3L19.42 13.66L18.42 16.07L19.93 18.09L18.09 19.93L16.07 18.42L13.66 19.42L13.3 21.92L10.7 21.92L10.34 19.42L7.93 18.42L5.91 19.93L4.07 18.09L5.58 16.07L4.58 13.66L2.08 13.3L2.08 10.7L4.58 10.34L5.58 7.93L4.07 5.91L5.91 4.07L7.93 5.58L10.34 4.58L10.7 2.08L13.3 2.08L13.66 4.58L16.07 5.58L18.09 4.07L19.93 5.91L18.42 7.93Z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/><circle cx="12" cy="12" r="3.2" fill="none" stroke="currentColor" stroke-width="1.5"/>"#,
};
pub static KEYBOARD: Icon = Icon {
    name: "clicke-keyboard",
    view: 24.0,
    body: r#"<rect x="2" y="5.5" width="20" height="13" rx="2.5" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M6 9.5h1M9.5 9.5h1M13 9.5h1M16.5 9.5h1.5M6 12.5h1.5M10 12.5h1M13 12.5h1M16.5 12.5h1.5M8 15.5h8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#,
};
pub static MACBOOK: Icon = Icon {
    name: "clicke-macbook",
    view: 24.0,
    body: r#"<rect x="4" y="5" width="16" height="11" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M10.5 5h3v1h-3Z" fill="currentColor"/><path d="M1.5 18h21l-.6 1.2a1.5 1.5 0 0 1-1.3.8H3.4a1.5 1.5 0 0 1-1.3-.8Z" fill="currentColor"/>"#,
};
pub static PLAY_FILL: Icon = Icon {
    name: "clicke-play-fill",
    view: 24.0,
    body: r#"<path d="M7 4.8a1 1 0 0 1 1.5-.86l11 6.9a1.4 1.4 0 0 1 0 2.32l-11 6.9A1 1 0 0 1 7 19.2Z" fill="currentColor"/>"#,
};
pub static SPEAKER_FILL: Icon = Icon {
    name: "clicke-speaker-fill",
    view: 24.0,
    body: r#"<path d="M4 9h3.5L12 5v14l-4.5-4H4a1 1 0 0 1-1-1v-4a1 1 0 0 1 1-1Z" fill="currentColor"/>"#,
};
pub static SPEAKER_WAVES: Icon = Icon {
    name: "clicke-speaker-waves",
    view: 24.0,
    body: r#"<path d="M2 9h3.5L10 5v14l-4.5-4H2a1 1 0 0 1-1-1v-4a1 1 0 0 1 1-1Z" fill="currentColor"/><path d="M13.5 9.2a4 4 0 0 1 0 5.6M16.3 6.6a7.6 7.6 0 0 1 0 10.8M19.1 4a11.3 11.3 0 0 1 0 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>"#,
};
pub static CHEVRON_DOWN: Icon = Icon {
    name: "clicke-chevron-down",
    view: 24.0,
    body: r#"<path d="M6.5 9.5L12 15L17.5 9.5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub static CAMERA_VIEWFINDER: Icon = Icon {
    name: "clicke-camera-viewfinder",
    view: 24.0,
    body: r#"<path d="M3 8V5.5A2.5 2.5 0 0 1 5.5 3H8M16 3h2.5A2.5 2.5 0 0 1 21 5.5V8M21 16v2.5a2.5 2.5 0 0 1-2.5 2.5H16M8 21H5.5A2.5 2.5 0 0 1 3 18.5V16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/><path d="M7 10a1.5 1.5 0 0 1 1.5-1.5h1.3l.9-1.3h2.6l.9 1.3h1.3A1.5 1.5 0 0 1 17 10v4.5a1.5 1.5 0 0 1-1.5 1.5h-7A1.5 1.5 0 0 1 7 14.5Z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/><circle cx="12" cy="12.2" r="1.9" fill="none" stroke="currentColor" stroke-width="1.4"/>"#,
};
pub static PAINTBRUSH: Icon = Icon {
    name: "clicke-paintbrush",
    view: 24.0,
    body: r#"<path d="M20.5 3.5c-3.2 1.6-7.6 5.6-9.6 8.6l1 1c3-2 7-6.4 8.6-9.6Z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/><path d="M9.6 13.2c-2.2 0-3.6 1.4-3.6 3.4c0 1.4-.8 2.4-2.5 2.9c1.4.9 3 1.3 4.6 1.1c2.4-.3 3.9-2.1 3.9-4.2Z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>"#,
};
pub static SHARE: Icon = Icon {
    name: "clicke-square-and-arrow-up",
    view: 24.0,
    body: r#"<path d="M12 14.5V3M8 6.8L12 3l4 3.8" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/><path d="M8.5 9.5H7a2 2 0 0 0-2 2V19a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-7.5a2 2 0 0 0-2-2h-1.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>"#,
};
pub static CLIPBOARD_FILL: Icon = Icon {
    name: "clicke-doc-on-clipboard-fill",
    view: 24.0,
    body: r#"<path fill-rule="evenodd" fill="currentColor" d="M9 2.5h6a1 1 0 0 1 1 1V4h1.5A2.5 2.5 0 0 1 20 6.5v13A2.5 2.5 0 0 1 17.5 22h-11A2.5 2.5 0 0 1 4 19.5v-13A2.5 2.5 0 0 1 6.5 4H8v-.5a1 1 0 0 1 1-1ZM9.5 4v1.5h5V4Z"/>"#,
};
pub static LINK: Icon = Icon {
    name: "clicke-link",
    view: 24.0,
    body: r#"<path d="M10.2 13.8a4 4 0 0 0 5.7 0l3.4-3.4a4 4 0 0 0-5.7-5.7l-1.2 1.2M13.8 10.2a4 4 0 0 0-5.7 0l-3.4 3.4a4 4 0 0 0 5.7 5.7l1.2-1.2" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>"#,
};
pub static SPARKLES: Icon = Icon {
    name: "clicke-sparkles",
    view: 24.0,
    body: r#"<path d="M10 3l1.6 4.9L16.5 9.5l-4.9 1.6L10 16l-1.6-4.9L3.5 9.5l4.9-1.6Z" fill="currentColor"/><path d="M18 13l.8 2.2L21 16l-2.2.8L18 19l-.8-2.2L15 16l2.2-.8Z" fill="currentColor"/>"#,
};
pub static MAGNIFIER: Icon = Icon {
    name: "clicke-magnifyingglass",
    view: 24.0,
    body: r#"<circle cx="10.5" cy="10.5" r="6.5" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="M15.3 15.3L21 21" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};

/// The glyph for a Swift SF Symbol name, `None` for one Clické doesn't draw.
pub static PENCIL_TIP: Icon = Icon {
    name: "clicke-pencil-tip",
    view: 24.0,
    body: r#"<circle cx="12" cy="12" r="9.5" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M8.5 15.5L9.3 12.4L14.6 7.1L16.9 9.4L11.6 14.7Z" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/>"#,
};
pub static RECT_EXPAND: Icon = Icon {
    name: "clicke-rectangle-expand-vertical",
    view: 24.0,
    body: r#"<rect x="4" y="8" width="16" height="8" rx="2" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M12 1.8V5.4M9.8 3.8L12 5.6L14.2 3.8M12 22.2V18.6M9.8 20.2L12 18.4L14.2 20.2" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub static PAPERPLANE: Icon = Icon {
    name: "clicke-paperplane",
    view: 24.0,
    body: r#"<path d="M21 3L10.2 13.8M21 3L14.4 21L10.2 13.8L3 9.6Z" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" stroke-linecap="round"/>"#,
};
pub static CLOCK_ARROW: Icon = Icon {
    name: "clicke-clock-arrow-circlepath",
    view: 24.0,
    body: r#"<path d="M4.2 13.5A8 8 0 1 0 6 6.6" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/><path d="M3.2 4.2L4.4 8.6L8.6 7.2" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/><path d="M12 8V12.4L15 14.2" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub static PIN: Icon = Icon {
    name: "clicke-pin",
    view: 24.0,
    body: r#"<path d="M9 3.5H15M10 3.5V9.5L7 13H17L14 9.5V3.5M12 13V21" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub static EYE_SLASH: Icon = Icon {
    name: "clicke-eye-slash",
    view: 24.0,
    body: r#"<path d="M2.5 12C4.6 7.9 8 5.8 12 5.8S19.4 7.9 21.5 12C19.4 16.1 16 18.2 12 18.2S4.6 16.1 2.5 12Z" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/><circle cx="12" cy="12" r="3" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M4 3.5L20 20.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>"#,
};
pub static RECT_DASHED: Icon = Icon {
    name: "clicke-rectangle-dashed",
    view: 24.0,
    body: r#"<rect x="3" y="5" width="18" height="14" rx="2" fill="none" stroke="currentColor" stroke-width="1.6" stroke-dasharray="3 2.4"/>"#,
};
pub static MACWINDOW: Icon = Icon {
    name: "clicke-macwindow",
    view: 24.0,
    body: r#"<rect x="3" y="4.5" width="18" height="15" rx="2.5" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M3 9h18" stroke="currentColor" stroke-width="1.6"/><circle cx="6" cy="6.9" r=".8" fill="currentColor"/><circle cx="8.5" cy="6.9" r=".8" fill="currentColor"/>"#,
};
pub static DISPLAY: Icon = Icon {
    name: "clicke-display",
    view: 24.0,
    body: r#"<rect x="2.5" y="3.5" width="19" height="13" rx="2" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M9 20.5h6M12 16.5v4" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>"#,
};
pub static TEXT_VIEWFINDER: Icon = Icon {
    name: "clicke-text-viewfinder",
    view: 24.0,
    body: r#"<path d="M3 8V5.5A2.5 2.5 0 0 1 5.5 3H8M16 3h2.5A2.5 2.5 0 0 1 21 5.5V8M21 16v2.5a2.5 2.5 0 0 1-2.5 2.5H16M8 21H5.5A2.5 2.5 0 0 1 3 18.5V16M7.5 9h9M7.5 12h9M7.5 15h5.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>"#,
};
pub static SCROLL_TEXT: Icon = Icon {
    name: "clicke-arrow-up-and-down-text",
    view: 24.0,
    body: r#"<path d="M5 3.5V20.5M2.8 5.7L5 3.5L7.2 5.7M2.8 18.3L5 20.5L7.2 18.3M11 7h10M11 12h10M11 17h7" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub static SQUARE_STACK: Icon = Icon {
    name: "clicke-square-stack",
    view: 24.0,
    body: r#"<rect x="4" y="8" width="16" height="13" rx="2.5" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M6.5 5h11M9 2.5h6" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>"#,
};
pub static CROP: Icon = Icon {
    name: "clicke-crop",
    view: 24.0,
    body: r#"<path d="M6 2.5V18h15.5M2.5 6H18v15.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub static XMARK: Icon = Icon {
    name: "clicke-xmark",
    view: 24.0,
    body: r#"<path d="M6 6L18 18M18 6L6 18" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};
/// Settings' sidebar: a keyboard, drawn like OpenCode's icons (16 points, 1 point strokes).
pub static OC_KEYBOARD: Icon = Icon {
    name: "clicke-oc-keyboard",
    view: 16.0,
    body: r#"<path d="M1.5 3.5H14.5V12.5H1.5V3.5Z" stroke-linejoin="round" stroke="currentColor"/><path d="M4 6.25H4.5M6.25 6.25H6.75M9.25 6.25H9.75M11.5 6.25H12M4 8.25H4.5M6.25 8.25H6.75M9.25 8.25H9.75M11.5 8.25H12M5.5 10.25H10.5" stroke-linecap="round" stroke="currentColor"/>"#,
};

/// Settings' sidebar: a laptop with its notch, drawn like OpenCode's icons.
pub static OC_NOTCH: Icon = Icon {
    name: "clicke-oc-notch",
    view: 16.0,
    body: r#"<path d="M2.5 11.5V3.5H13.5V11.5M6.5 3.5V4.5H9.5V3.5M1 13H15" stroke-linecap="round" stroke-linejoin="round" stroke="currentColor"/>"#,
};

pub fn sf(name: &str) -> Option<&'static Icon> {
    Some(match name {
        "exclamationmark.triangle.fill" | "exclamationmark.triangle" | "exclamationmark.circle.fill" => &TRIANGLE_FILL,
        "xmark.octagon.fill" | "nosign" => &XMARK_OCTAGON_FILL,
        "xmark.circle.fill" => &XMARK_CIRCLE_FILL,
        "xmark" => &XMARK,
        "rectangle.dashed" => &RECT_DASHED,
        "macwindow" => &MACWINDOW,
        "display" => &DISPLAY,
        "arrow.up.and.down.text.horizontal" => &SCROLL_TEXT,
        "square.stack" => &SQUARE_STACK,
        "crop" => &CROP,
        "checkmark.circle.fill" | "checkmark.circle" => &CHECK_CIRCLE_FILL,
        "checkmark" => &CHECKMARK,
        "checkmark.seal" | "checkmark.seal.fill" => &CHECKMARK_SEAL,
        "seal" | "seal.fill" => &SEAL,
        "gearshape" | "gearshape.fill" => &GEAR,
        "keyboard" => &KEYBOARD,
        "macbook" => &MACBOOK,
        "pencil.tip.crop.circle" => &PENCIL_TIP,
        "rectangle.expand.vertical" => &RECT_EXPAND,
        "paperplane" => &PAPERPLANE,
        "clock.arrow.circlepath" => &CLOCK_ARROW,
        "pin" => &PIN,
        "eye.slash" => &EYE_SLASH,
        "play.fill" => &PLAY_FILL,
        "speaker.fill" => &SPEAKER_FILL,
        "speaker.wave.3.fill" => &SPEAKER_WAVES,
        "chevron.down" => &CHEVRON_DOWN,
        "camera.viewfinder" | "qrcode.viewfinder" => &CAMERA_VIEWFINDER,
        "text.viewfinder" => &TEXT_VIEWFINDER,
        "paintbrush.pointed" | "paintbrush" => &PAINTBRUSH,
        "square.and.arrow.up" => &SHARE,
        "doc.on.clipboard.fill" | "doc.on.clipboard" | "doc.on.doc" => &CLIPBOARD_FILL,
        "link" => &LINK,
        "sparkles" => &SPARKLES,
        "magnifyingglass" | "text.magnifyingglass" => &MAGNIFIER,
        "lock" | "lock.fill" => &crate::pin::glyphs::LOCK,
        "arrow.down.to.line" => &crate::pin::glyphs::ARROW_DOWN_TO_LINE,
        _ => return None,
    })
}

/// Clické's icon (`ClickeLogo`), `size` points square.
pub fn logo(size: f32) -> El {
    thread_local! {
        static LOGO: Option<rune::Pixels> = clicke_mac::imageio::decode(include_bytes!("../../assets/app-icon.png"))
            .ok()
            .map(|b| rune::Pixels::from_shared(b.width, b.height, b.rgba));
    }
    let out = el().size(size, size).a11y_hidden();
    LOGO.with(|logo| match logo {
        Some(pixels) => out.pixels(pixels),
        None => out,
    })
}
