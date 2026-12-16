//! Glyphs of the capture UI (the SF Symbols the Swift app used), drawn in their element's color.

use rune::Icon;

/// `doc.on.doc`
pub static COPY: Icon = Icon {
    name: "clicke-doc-on-doc",
    view: 20.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"><rect x="7" y="6" width="9" height="11.5" rx="2"/><path d="M5.2 13.6A2 2 0 0 1 4 11.8V4.5a2 2 0 0 1 2-2h5.5a2 2 0 0 1 1.8 1.2"/></g>"#,
};

/// `square.and.arrow.down`
pub static SAVE: Icon = Icon {
    name: "clicke-square-and-arrow-down",
    view: 20.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M7 8H5.5a1.5 1.5 0 0 0-1.5 1.5v6A1.5 1.5 0 0 0 5.5 17h9a1.5 1.5 0 0 0 1.5-1.5v-6A1.5 1.5 0 0 0 14.5 8H13"/><path d="M10 2.5v9.5M7 9l3 3 3-3"/></g>"#,
};

/// `lock.fill`
pub static LOCK: Icon = Icon {
    name: "clicke-lock",
    view: 20.0,
    body: r#"<rect x="4.5" y="9" width="11" height="8.5" rx="2" fill="currentColor"/><path d="M7 9V6.5a3 3 0 0 1 6 0V9" fill="none" stroke="currentColor" stroke-width="1.7"/>"#,
};

/// The glyph of a confirm button's SF Symbol, in OpenCode's line style (the viewfinder for one
/// this file doesn't draw).
pub fn confirm_symbol(name: &str) -> &'static Icon {
    match name {
        "arrow.down" => &ARROW_DOWN_LINE,
        "record.circle" => &RECORD_LINE,
        _ => &VIEWFINDER_LINE,
    }
}

/// A viewfinder in OpenCode's line style (16-point grid, 1-point strokes, square ends).
pub static VIEWFINDER_LINE: Icon = Icon {
    name: "clicke-viewfinder-line",
    view: 16.0,
    body: r#"<path d="M1.5 5V1.5H5M11 1.5H14.5V5M14.5 11V14.5H11M5 14.5H1.5V11" stroke="currentColor" stroke-linecap="square"/><circle cx="8" cy="8" r="2.5" stroke="currentColor"/>"#,
};

/// An arrow down in OpenCode's line style (a scrolling capture's Start).
pub static ARROW_DOWN_LINE: Icon = Icon {
    name: "clicke-arrow-down-line",
    view: 16.0,
    body: r#"<path d="M8 2.5V13M4.5 9.5L8 13L11.5 9.5" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// A record button in OpenCode's line style.
pub static RECORD_LINE: Icon = Icon {
    name: "clicke-record-line",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="6.5" stroke="currentColor"/><circle cx="8" cy="8" r="3.5" fill="currentColor"/>"#,
};

/// An open padlock in OpenCode's line style (`lock` with its shackle up).
pub static LOCK_OPEN_LINE: Icon = Icon {
    name: "clicke-lock-open-line",
    view: 16.0,
    body: r#"<path d="M2.5 14.5V7.5H13.5V14.5H2.5Z" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/><path d="M5.5 7.5V4C5.5 2.61929 6.61929 1.5 8 1.5C9.08 1.5 10 2.19 10.35 3.15" stroke="currentColor" stroke-linecap="round"/>"#,
};

