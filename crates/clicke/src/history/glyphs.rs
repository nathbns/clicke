//! The SF Symbols the history draws, as small vector glyphs; [`symbol`] maps a Swift symbol name
//! to one (the capture and Settings glyphs included).

use rune::Icon;

use crate::capture::icons;
use crate::settings::glyphs as settings_glyphs;

/// `star`
pub static STAR: Icon = Icon {
    name: "clicke-history-star",
    view: 20.0,
    body: r#"<path d="M10 2.6l2.2 4.6 5 .7-3.6 3.5.9 5-4.5-2.4-4.5 2.4.9-5L2.8 7.9l5-.7z" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round"/>"#,
};

/// `star.fill`
pub static STAR_FILL: Icon = Icon {
    name: "clicke-history-star-fill",
    view: 20.0,
    body: r#"<path d="M10 2.6l2.2 4.6 5 .7-3.6 3.5.9 5-4.5-2.4-4.5 2.4.9-5L2.8 7.9l5-.7z" fill="currentColor" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round"/>"#,
};

/// `star.slash`
pub static STAR_SLASH: Icon = Icon {
    name: "clicke-history-star-slash",
    view: 20.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" stroke-linecap="round"><path d="M7.4 5.4L10 2.6l2.2 4.6 5 .7-3 2.9M14.4 14.6l.1.6-4.5-2.4-4.5 2.4.9-5L2.8 7.9l2.7-.4"/><path d="M3 3l14 14"/></g>"#,
};

/// `trash`
pub static TRASH: Icon = Icon {
    name: "clicke-history-trash",
    view: 20.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 5.5h13M8 5.5V4a1 1 0 0 1 1-1h2a1 1 0 0 1 1 1v1.5"/><path d="M5 5.5l.8 10.6a1.5 1.5 0 0 0 1.5 1.4h5.4a1.5 1.5 0 0 0 1.5-1.4L15 5.5"/><path d="M8.3 8.5v6M11.7 8.5v6"/></g>"#,
};

/// `slider.horizontal.3` (Edit: the editor beautifies)
pub static SLIDERS: Icon = Icon {
    name: "clicke-history-sliders",
    view: 20.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><path d="M3 5h3.5M10.5 5H17M3 10h8.5M15.5 10H17M3 15h1.5M8.5 15H17"/><circle cx="8.5" cy="5" r="2"/><circle cx="13.5" cy="10" r="2"/><circle cx="6.5" cy="15" r="2"/></g>"#,
};

/// `square.grid.2x2`
pub static GRID_2X2: Icon = Icon {
    name: "clicke-history-grid-2x2",
    view: 20.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.4"><rect x="3" y="3" width="6" height="6" rx="1.5"/><rect x="11" y="3" width="6" height="6" rx="1.5"/><rect x="3" y="11" width="6" height="6" rx="1.5"/><rect x="11" y="11" width="6" height="6" rx="1.5"/></g>"#,
};

/// `square.grid.3x3`
pub static GRID_3X3: Icon = Icon {
    name: "clicke-history-grid-3x3",
    view: 20.0,
    body: r#"<g fill="currentColor"><rect x="3" y="3" width="3.6" height="3.6" rx="1"/><rect x="8.2" y="3" width="3.6" height="3.6" rx="1"/><rect x="13.4" y="3" width="3.6" height="3.6" rx="1"/><rect x="3" y="8.2" width="3.6" height="3.6" rx="1"/><rect x="8.2" y="8.2" width="3.6" height="3.6" rx="1"/><rect x="13.4" y="8.2" width="3.6" height="3.6" rx="1"/><rect x="3" y="13.4" width="3.6" height="3.6" rx="1"/><rect x="8.2" y="13.4" width="3.6" height="3.6" rx="1"/><rect x="13.4" y="13.4" width="3.6" height="3.6" rx="1"/></g>"#,
};

/// `clock.badge.xmark` (History is off)
pub static CLOCK_BADGE_XMARK: Icon = Icon {
    name: "clicke-history-clock-badge-xmark",
    view: 20.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M17 9.2A7 7 0 1 1 10.8 3"/><path d="M10 6v4l2.5 1.5"/><path d="M13.5 2.5l4 4M17.5 2.5l-4 4"/></g>"#,
};

/// The glyph the window draws for a Swift symbol name: OpenCode's icon where it has one (copy,
/// edit, save, annotate, trash), else [`symbol`]'s.
pub fn drawn(name: &str) -> Option<&'static Icon> {
    use rune_theme_opencode::icons as oc;
    Some(match name {
        "doc.on.doc" => &oc::COPY,
        "slider.horizontal.3" => &oc::SLIDERS,
        "square.and.arrow.down" => &oc::DOWNLOAD,
        "trash" => &oc::TRASH,
        "pencil.tip.crop.circle" => &oc::PENCIL_LINE,
        other => return symbol(other),
    })
}

/// A Swift symbol name's glyph.
pub fn symbol(name: &str) -> Option<&'static Icon> {
    Some(match name {
        "star" => &STAR,
        "star.fill" => &STAR_FILL,
        "star.slash" => &STAR_SLASH,
        "trash" => &TRASH,
        "slider.horizontal.3" => &SLIDERS,
        "square.grid.2x2" => &GRID_2X2,
        "square.grid.3x3" => &GRID_3X3,
        "clock.badge.xmark" => &CLOCK_BADGE_XMARK,
        "doc.on.doc" => &icons::COPY,
        "square.and.arrow.down" => &icons::SAVE,
        "lock.fill" => &icons::LOCK,
        other => return settings_glyphs::sf(other),
    })
}
