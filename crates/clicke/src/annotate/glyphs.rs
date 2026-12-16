//! Annotate's SF Symbols as glyphs on a 16-point grid in `currentColor`: the tools, the style
//! options, arranging, zooming, the text inspector's. [`sf`] maps a symbol name to one, falling
//! back on the Studio's (then Settings') glyphs.

use rune::Icon;

macro_rules! glyph {
    ($name:ident, $id:literal, $body:literal) => {
        pub static $name: Icon = Icon { name: $id, view: 16.0, body: $body };
    };
}

glyph!(CURSOR, "annotate-cursorarrow", r#"<path d="M4 1.8v11.4l3-2.9 1.9 4.2 1.8-.8-1.9-4.1h4.1z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/>"#);
glyph!(ARROW, "annotate-arrow-up-right", r#"<path d="M3 13L13 3M6 3h7v7" stroke="currentColor" stroke-width="1.5" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#);
glyph!(ARROW_CURVED, "annotate-arrow-turn-up-right", r#"<path d="M3 13.5V9.6c0-2.2 1.8-4 4-4h6.4M10.4 2.6l3 3-3 3" stroke="currentColor" stroke-width="1.5" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#);
glyph!(ARROW_DOUBLE, "annotate-arrow-double", r#"<path d="M3 13L13 3M8.5 3H13v4.5M3 8.5V13h4.5" stroke="currentColor" stroke-width="1.5" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#);
glyph!(LINE_DOT, "annotate-circle-and-line", r#"<circle cx="4" cy="8" r="2.4" fill="currentColor"/><path d="M6 8h8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#);
glyph!(LINE, "annotate-line-diagonal", r#"<path d="M3 13L13 3" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#);
glyph!(RECTANGLE, "annotate-rectangle", r#"<rect x="1.8" y="3.6" width="12.4" height="8.8" rx="1.4" stroke="currentColor" stroke-width="1.4" fill="none"/>"#);
glyph!(RECTANGLE_FILL, "annotate-rectangle-fill", r#"<rect x="1.8" y="3.6" width="12.4" height="8.8" rx="1.4" fill="currentColor"/>"#);
glyph!(CIRCLE, "annotate-circle", r#"<circle cx="8" cy="8" r="6" stroke="currentColor" stroke-width="1.4" fill="none"/>"#);
glyph!(TEXTFORMAT, "annotate-textformat", r#"<path d="M1.6 12.6L4.9 3.6h.6l3.3 9M2.8 9.6h4.8" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round" stroke-linejoin="round"/><path d="M14.4 7.4v5.2M14.4 9.6c0-1.3-1-2.2-2.2-2.2s-2.2 1-2.2 2.6.9 2.6 2.2 2.6 2.2-.9 2.2-2.2" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/>"#);
glyph!(COUNTER, "annotate-1-circle", r#"<circle cx="8" cy="8" r="6.4" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M6.6 5.6L8.4 4.6v6.8M6.6 11.4h3.6" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#);
glyph!(HIGHLIGHTER, "annotate-highlighter", r#"<path d="M10.2 1.8l4 4-6.4 6.4-4-4z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/><path d="M3.8 8.2l-1.2 3.2 2 2 3.2-1.2M2.6 11.4l-1.2 2.8h3.2" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/>"#);
glyph!(PEN, "annotate-pencil-and-scribble", r#"<path d="M11.4 1.6l2.8 2.8-6.6 6.6-3.4.8.8-3.4z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/><path d="M1.6 14c1.4-1.4 2.6-.4 3.6-.4s2-1 3.2-1 2.2.8 3.2.8" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/>"#);
glyph!(SPOTLIGHT, "annotate-flashlight", r#"<path d="M5.4 4.6h5.2l-1 3.2v5.8c0 .6-.5 1-1 1H7.4c-.5 0-1-.4-1-1V7.8z" fill="currentColor"/><path d="M5.2 3h5.6M3.4 1.4l1.2 1M12.6 1.4l-1.2 1M8 .6v1" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#);
glyph!(MOSAIC, "annotate-mosaic", r#"<rect x="1.8" y="1.8" width="3.8" height="3.8" rx=".6" fill="currentColor"/><rect x="6.1" y="1.8" width="3.8" height="3.8" rx=".6" fill="currentColor" fill-opacity=".45"/><rect x="10.4" y="1.8" width="3.8" height="3.8" rx=".6" fill="currentColor"/><rect x="1.8" y="6.1" width="3.8" height="3.8" rx=".6" fill="currentColor" fill-opacity=".45"/><rect x="6.1" y="6.1" width="3.8" height="3.8" rx=".6" fill="currentColor"/><rect x="10.4" y="6.1" width="3.8" height="3.8" rx=".6" fill="currentColor" fill-opacity=".45"/><rect x="1.8" y="10.4" width="3.8" height="3.8" rx=".6" fill="currentColor"/><rect x="6.1" y="10.4" width="3.8" height="3.8" rx=".6" fill="currentColor" fill-opacity=".45"/><rect x="10.4" y="10.4" width="3.8" height="3.8" rx=".6" fill="currentColor"/>"#);
glyph!(DROP_HALF, "annotate-drop-halffull", r#"<path d="M8 1.6C6 4.4 3.4 7.2 3.4 9.8a4.6 4.6 0 0 0 9.2 0C12.6 7.2 10 4.4 8 1.6z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/><path d="M8 14.4a4.6 4.6 0 0 1-4.6-4.6c0-.4.1-.8.2-1.2h8.8c.1.4.2.8.2 1.2a4.6 4.6 0 0 1-4.6 4.6z" fill="currentColor"/>"#);
glyph!(MAGNIFIER, "annotate-magnifyingglass-circle", r#"<circle cx="8" cy="8" r="6.6" stroke="currentColor" stroke-width="1.3" fill="none"/><circle cx="7.2" cy="7.2" r="2.4" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M9 9l2.2 2.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#);
glyph!(CIRCLE_DASHED, "annotate-circle-dashed", r#"<circle cx="8" cy="8" r="6" stroke="currentColor" stroke-width="1.4" fill="none" stroke-dasharray="2.2 1.9"/>"#);
glyph!(RECT_DASHED, "annotate-rectangle-dashed", r#"<rect x="1.8" y="3.6" width="12.4" height="8.8" rx="1.4" stroke="currentColor" stroke-width="1.4" fill="none" stroke-dasharray="2.2 1.9"/>"#);
glyph!(SQUARE, "annotate-square", r#"<rect x="2.4" y="2.4" width="11.2" height="11.2" rx="2" stroke="currentColor" stroke-width="1.4" fill="none"/>"#);
glyph!(SQUARE_INSET, "annotate-square-inset-filled", r#"<rect x="2.4" y="2.4" width="11.2" height="11.2" rx="2" stroke="currentColor" stroke-width="1.4" fill="none"/><rect x="4.6" y="4.6" width="6.8" height="6.8" rx="1" fill="currentColor" fill-opacity=".45"/>"#);
glyph!(SQUARE_FILL, "annotate-square-fill", r#"<rect x="2.4" y="2.4" width="11.2" height="11.2" rx="2" fill="currentColor"/>"#);
glyph!(ALIGN_LEFT, "annotate-text-alignleft", r#"<path d="M2 3.5h12M2 6.5h8M2 9.5h12M2 12.5h8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#);
glyph!(ALIGN_CENTER, "annotate-text-aligncenter", r#"<path d="M2 3.5h12M4 6.5h8M2 9.5h12M4 12.5h8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#);
glyph!(ALIGN_RIGHT, "annotate-text-alignright", r#"<path d="M2 3.5h12M6 6.5h8M2 9.5h12M6 12.5h8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#);
glyph!(ITALIC, "annotate-italic", r#"<path d="M6.6 2.6h5M4.4 13.4h5M9.6 2.6L6.4 13.4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#);
glyph!(UNDERLINE, "annotate-underline", r#"<path d="M4.4 2.4v5a3.6 3.6 0 0 0 7.2 0v-5M3.4 14h9.2" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round"/>"#);
glyph!(STRIKETHROUGH, "annotate-strikethrough", r#"<path d="M11.4 4.2c-.4-1.2-1.7-2-3.4-2-2 0-3.4 1-3.4 2.6 0 1.4 1 2.1 2.6 2.5M2.4 8.4h11.2M10.4 9.8c.5.4.8 1 .8 1.7 0 1.6-1.4 2.7-3.4 2.7-1.8 0-3.2-.9-3.6-2.2" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round"/>"#);
glyph!(FRONT, "annotate-front", r#"<path d="M8 8.6l6-3-6-3-6 3z" fill="currentColor" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><path d="M2 8.4l6 3 6-3M2 11l6 3 6-3" stroke="currentColor" stroke-width="1.2" fill="none" stroke-linejoin="round" stroke-linecap="round"/>"#);
glyph!(FORWARD, "annotate-forward", r#"<path d="M8 9.6l6-3-6-3-6 3z" fill="currentColor" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><path d="M2 9.6l6 3 6-3" stroke="currentColor" stroke-width="1.2" fill="none" stroke-linejoin="round" stroke-linecap="round"/>"#);
glyph!(BACKWARD, "annotate-backward", r#"<path d="M8 9.6l6-3-6-3-6 3z" stroke="currentColor" stroke-width="1.2" fill="none" stroke-linejoin="round"/><path d="M2 9.6l6 3 6-3-6 3z" fill="currentColor" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>"#);
glyph!(BACK, "annotate-back", r#"<path d="M8 8.6l6-3-6-3-6 3zM2 8.4l6 3 6-3" stroke="currentColor" stroke-width="1.2" fill="none" stroke-linejoin="round" stroke-linecap="round"/><path d="M2 11l6 3 6-3-6 3z" fill="currentColor" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>"#);
glyph!(DUPLICATE, "annotate-plus-square-on-square", r#"<rect x="5" y="5" width="9.4" height="9.4" rx="1.8" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M3.4 11H3.2c-.9 0-1.6-.7-1.6-1.6V3.2c0-.9.7-1.6 1.6-1.6h6.2c.9 0 1.6.7 1.6 1.6v.2M9.7 7.6v4.2M7.6 9.7h4.2" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/>"#);
glyph!(SELECT_ALL, "annotate-square-on-square-dashed", r#"<rect x="5" y="5" width="9.4" height="9.4" rx="1.8" stroke="currentColor" stroke-width="1.3" fill="none"/><path d="M3.4 11H3.2c-.9 0-1.6-.7-1.6-1.6V3.2c0-.9.7-1.6 1.6-1.6h6.2c.9 0 1.6.7 1.6 1.6v.2" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round" stroke-dasharray="1.8 1.6"/>"#);
glyph!(PLUS, "annotate-plus", r#"<path d="M8 2.6v10.8M2.6 8h10.8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#);
glyph!(MINUS, "annotate-minus", r#"<path d="M2.6 8h10.8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#);
glyph!(CHEVRON_UP_DOWN, "annotate-chevron-up-chevron-down", r#"<path d="M5 6l3-3 3 3M5 10l3 3 3-3" stroke="currentColor" stroke-width="1.5" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#);
glyph!(PALETTE, "annotate-paintpalette", r#"<path d="M8 1.8c-3.6 0-6.4 2.7-6.4 6.1 0 3.4 2.8 6.3 6.2 6.3 1 0 1.5-.6 1.5-1.3 0-.9-.8-1.2-.8-2 0-.7.6-1.2 1.3-1.2h1.6c2 0 3-1.2 3-2.8 0-2.8-2.9-5.1-6.4-5.1z" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linejoin="round"/><circle cx="4.8" cy="7.6" r="1" fill="currentColor"/><circle cx="6.8" cy="4.8" r="1" fill="currentColor"/><circle cx="10" cy="4.8" r="1" fill="currentColor"/>"#);
glyph!(SIZE_SMALLER, "annotate-textformat-size-smaller", r#"<path d="M2 12.4l2.8-7.6h.6l2.8 7.6M3 10h4.2" stroke="currentColor" stroke-width="1.2" fill="none" stroke-linecap="round" stroke-linejoin="round"/><path d="M10.6 7h3.6" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
glyph!(SIZE_LARGER, "annotate-textformat-size-larger", r#"<path d="M1.6 13.2L5 3.8h.7l3.4 9.4M2.8 10.2h5" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round" stroke-linejoin="round"/><path d="M12.4 4.8v4M10.4 6.8h4" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);

/// The glyph for an SF Symbol name Annotate uses.
pub fn sf(name: &str) -> &'static Icon {
    match name {
        "cursorarrow" => &CURSOR,
        "arrow.up.right" => &ARROW,
        "arrow.turn.up.right" => &ARROW_CURVED,
        "arrow.up.left.and.arrow.down.right" => &ARROW_DOUBLE,
        "circle.and.line.horizontal" => &LINE_DOT,
        "line.diagonal" => &LINE,
        "rectangle" => &RECTANGLE,
        "rectangle.fill" => &RECTANGLE_FILL,
        "circle" => &CIRCLE,
        "textformat" => &TEXTFORMAT,
        "1.circle" => &COUNTER,
        "highlighter" => &HIGHLIGHTER,
        "pencil.and.scribble" => &PEN,
        "flashlight.on.fill" => &SPOTLIGHT,
        "mosaic" => &MOSAIC,
        "drop.halffull" => &DROP_HALF,
        "magnifyingglass.circle" => &MAGNIFIER,
        "circle.dashed" => &CIRCLE_DASHED,
        "rectangle.dashed" => &RECT_DASHED,
        "square" => &SQUARE,
        "square.inset.filled" => &SQUARE_INSET,
        "square.fill" => &SQUARE_FILL,
        "text.alignleft" => &ALIGN_LEFT,
        "text.aligncenter" => &ALIGN_CENTER,
        "text.alignright" => &ALIGN_RIGHT,
        "italic" => &ITALIC,
        "underline" => &UNDERLINE,
        "strikethrough" => &STRIKETHROUGH,
        "square.3.layers.3d.top.filled" => &FRONT,
        "square.2.layers.3d.top.filled" => &FORWARD,
        "square.2.layers.3d.bottom.filled" => &BACKWARD,
        "square.3.layers.3d.bottom.filled" => &BACK,
        "plus.square.on.square" => &DUPLICATE,
        "square.on.square.dashed" => &SELECT_ALL,
        "plus" => &PLUS,
        "minus" => &MINUS,
        "chevron.up.chevron.down" => &CHEVRON_UP_DOWN,
        "paintpalette" => &PALETTE,
        "textformat.size.smaller" => &SIZE_SMALLER,
        "textformat.size.larger" => &SIZE_LARGER,
        other => crate::editor::glyphs::sf(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clicke_core::annotate::tool::AnnotationTool;

    #[test]
    fn every_tool_has_its_own_glyph() {
        for tool in AnnotationTool::ALL {
            let glyph = sf(tool.symbol());
            assert!(glyph.name.starts_with("annotate-"), "{:?}", tool);
        }
    }
}
