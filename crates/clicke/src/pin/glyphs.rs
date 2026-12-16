//! Glyphs of the pins and the scrolling capture's panel (the SF Symbols the Swift app used),
//! drawn in their element's color; the ones the overlays show are in OpenCode's line style (a
//! 16-point grid, 1-point strokes), next to `rune_theme_opencode::icons`.

use rune::Icon;

/// `circle.lefthalf.filled` (Opacity)
pub static HALF_CIRCLE: Icon = Icon {
    name: "clicke-circle-lefthalf-filled",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="6.5" stroke="currentColor"/><path d="M8 1.5A6.5 6.5 0 0 0 8 14.5Z" fill="currentColor"/>"#,
};

/// `1.magnifyingglass` (Actual Size)
pub static ACTUAL_SIZE: Icon = Icon {
    name: "clicke-1-magnifyingglass",
    view: 16.0,
    body: r#"<path d="M12.5 7.5C12.5 10.2614 10.2614 12.5 7.5 12.5C4.73858 12.5 2.5 10.2614 2.5 7.5C2.5 4.73858 4.73858 2.5 7.5 2.5C10.2614 2.5 12.5 4.73858 12.5 7.5Z" stroke="currentColor"/><path d="M11.25 11.25L14.5 14.5" stroke="currentColor" stroke-linecap="round"/><path d="M6.5 6.25L7.75 5.25V9.75" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// `lock` (Click Through)
pub static LOCK: Icon = Icon {
    name: "clicke-lock-outline",
    view: 20.0,
    body: r#"<rect x="4.5" y="9" width="11" height="8.5" rx="2" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M7 9V6.5a3 3 0 0 1 6 0V9" fill="none" stroke="currentColor" stroke-width="1.6"/>"#,
};

/// `computermouse` (scroll by hand)
pub static MOUSE: Icon = Icon {
    name: "clicke-computermouse",
    view: 16.0,
    body: r#"<rect x="4.5" y="1.5" width="7" height="13" rx="3.5" stroke="currentColor"/><path d="M8 4V6.5" stroke="currentColor" stroke-linecap="round"/>"#,
};

/// `arrow.down.circle` (Auto-Scroll)
pub static ARROW_DOWN_CIRCLE: Icon = Icon {
    name: "clicke-arrow-down-circle",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="6.5" stroke="currentColor"/><path d="M8 4.5V11.5M5.5 9L8 11.5L10.5 9" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// `arrow.down.to.line` (the maximum height)
pub static ARROW_DOWN_TO_LINE: Icon = Icon {
    name: "clicke-arrow-down-to-line",
    view: 20.0,
    body: r#"<path d="M10 3v10M6 9.5l4 4 4-4M4.5 17h11" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
