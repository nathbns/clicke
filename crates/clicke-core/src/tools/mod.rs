//! The tools: what each one is (descriptors), where it shows (menus, Settings), which shortcut it
//! takes, and how its text results are presented. Pure; the app runs the tools and draws them.
//!
//! Titles and summaries are the Swift app's English source strings: the app passes them through
//! `tr()` before showing them.

pub mod menu;
pub mod presentation;
pub mod shortcuts;

use crate::hotkey::{Hotkey, flags};

/// Groups tools in menus, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ToolCategory {
    /// Tools that capture the screen their own way (record it, capture while scrolling…).
    Capture,
    Text,
    Privacy,
    Image,
    Understand,
    /// Tools that send the image somewhere (a post, a message…).
    Share,
}

impl ToolCategory {
    pub const ALL: [ToolCategory; 6] =
        [ToolCategory::Capture, ToolCategory::Text, ToolCategory::Privacy, ToolCategory::Image, ToolCategory::Understand, ToolCategory::Share];

    /// English source text of the section title.
    pub fn title(self) -> &'static str {
        match self {
            ToolCategory::Capture => "Capture",
            ToolCategory::Text => "Text",
            ToolCategory::Privacy => "Privacy",
            ToolCategory::Image => "Image",
            ToolCategory::Understand => "Understand",
            ToolCategory::Share => "Share",
        }
    }
}

/// How a tool gets its image when invoked without one (menu bar, shortcut).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolCaptureMode {
    /// Ask the user to select an area (the usual case).
    Area,
    Window,
    FullScreen,
    /// Only works on an existing image (preview, editor, clipboard).
    None,
    /// Takes no image: starts on its own (records the screen, captures while scrolling…).
    Standalone,
}

/// Where a tool may appear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ToolSurfaces(u8);

impl ToolSurfaces {
    pub const MENU_BAR: ToolSurfaces = ToolSurfaces(1);
    pub const PREVIEW: ToolSurfaces = ToolSurfaces(1 << 1);
    pub const EDITOR: ToolSurfaces = ToolSurfaces(1 << 2);
    pub const LAYER_MENU: ToolSurfaces = ToolSurfaces(1 << 3);
    pub const INTENTS: ToolSurfaces = ToolSurfaces(1 << 4);
    pub const ALL: ToolSurfaces = ToolSurfaces(0b1_1111);

    pub const fn union(self, other: ToolSurfaces) -> ToolSurfaces { ToolSurfaces(self.0 | other.0) }
    pub fn contains(self, other: ToolSurfaces) -> bool { self.0 & other.0 == other.0 }
}

/// Everything the app needs to show a tool without running it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolDescriptor {
    /// Stable identifier ("text.capture"): persisted (shortcuts, menus), never shown.
    pub id: &'static str,
    /// Menu title, title-style capitalization, with an ellipsis if it asks for more input.
    pub title: &'static str,
    /// One sentence for tooltips and Settings, sentence-style, no trailing period.
    pub summary: &'static str,
    /// SF Symbol name (the app maps it to a glyph).
    pub symbol: &'static str,
    pub category: ToolCategory,
    pub capture_mode: ToolCaptureMode,
    pub surfaces: ToolSurfaces,
    /// Shortcut suggested for this tool (users can change or remove it in Settings).
    pub default_hotkey: Option<Hotkey>,
    /// Order inside its category.
    pub sort_order: i32,
    /// At the top level of the status menu unless the user chose otherwise.
    pub pinned_by_default: bool,
}

impl ToolDescriptor {
    /// A descriptor with the defaults of the Swift `ToolDescriptor` (area capture, every
    /// surface, no shortcut, not pinned).
    pub const fn new(id: &'static str, title: &'static str, summary: &'static str, symbol: &'static str, category: ToolCategory) -> ToolDescriptor {
        ToolDescriptor {
            id,
            title,
            summary,
            symbol,
            category,
            capture_mode: ToolCaptureMode::Area,
            surfaces: ToolSurfaces::ALL,
            default_hotkey: None,
            sort_order: 0,
            pinned_by_default: false,
        }
    }

    /// Whether it starts with a capture from the menu bar or a shortcut.
    pub fn starts_with_capture(&self) -> bool { self.capture_mode != ToolCaptureMode::None }

    /// The title without its trailing ellipsis or period, for "Couldn’t Complete “%@”" and the
    /// HUD's progress.
    pub fn plain_title(title: &str) -> &str { title.trim_end_matches(['…', '.']) }
}

/// Copies the text of an area of the screen, without keeping the image.
pub const CAPTURE_TEXT: ToolDescriptor = ToolDescriptor {
    capture_mode: ToolCaptureMode::Area,
    // kVK_ANSI_1
    default_hotkey: Some(Hotkey::new(0x12, flags::OPTION | flags::SHIFT)),
    sort_order: 0,
    ..ToolDescriptor::new(
        "text.capture",
        "Capture Text",
        "Copies the text of an area of the screen, without keeping the image",
        "text.viewfinder",
        ToolCategory::Text,
    )
};

/// Reads QR codes and barcodes and copies what they contain.
pub const SCAN_CODES: ToolDescriptor = ToolDescriptor {
    sort_order: 40,
    ..ToolDescriptor::new("text.scanCodes", "Scan QR Code", "Reads QR codes and barcodes and copies what they contain", "qrcode.viewfinder", ToolCategory::Text)
};

/// Captures a long page or document in one image while the user scrolls.
pub const SCROLLING_CAPTURE: ToolDescriptor = ToolDescriptor {
    capture_mode: ToolCaptureMode::Standalone,
    surfaces: ToolSurfaces::MENU_BAR,
    // kVK_ANSI_S
    default_hotkey: Some(Hotkey::new(0x01, flags::OPTION | flags::SHIFT)),
    sort_order: 10,
    pinned_by_default: true,
    ..ToolDescriptor::new(
        "capture.scrolling",
        "Scrolling Capture…",
        "Captures a long page or document in one image while you scroll",
        "rectangle.expand.vertical",
        ToolCategory::Capture,
    )
};

/// Captures the area selected last time again, without selecting it.
pub const PREVIOUS_AREA: ToolDescriptor = ToolDescriptor {
    capture_mode: ToolCaptureMode::Standalone,
    surfaces: ToolSurfaces::MENU_BAR,
    sort_order: 20,
    ..ToolDescriptor::new(
        "capture.previousArea",
        "Capture Previous Area",
        "Captures the area you selected last time again, without selecting it",
        "arrow.counterclockwise.square",
        ToolCategory::Capture,
    )
};

/// Keeps the image floating above the other windows.
pub const PIN: ToolDescriptor = ToolDescriptor {
    surfaces: ToolSurfaces::MENU_BAR.union(ToolSurfaces::PREVIEW).union(ToolSurfaces::EDITOR).union(ToolSurfaces::LAYER_MENU),
    sort_order: 50,
    ..ToolDescriptor::new("pin.image", "Pin to Screen…", "Keeps the image floating above your windows, to compare or copy from", "pin", ToolCategory::Image)
};

/// Opens the image in the Studio in Annotate mode (`AnnotateTool`); on a layer of the Studio,
/// the layer goes to Annotate. Annotate is a mode of the Studio's picker, not a button of its
/// own there (Swift's `showsInEditorToolbar: false`).
pub const ANNOTATE: ToolDescriptor = ToolDescriptor {
    // kVK_ANSI_E: "E" for edit, the same physical key on QWERTY and AZERTY.
    default_hotkey: Some(Hotkey::new(0x0E, flags::OPTION | flags::SHIFT)),
    sort_order: 0,
    ..ToolDescriptor::new(
        "annotate.image",
        "Annotate…",
        "Arrows, shapes, text, highlights, numbered steps, spotlight, blur and more",
        "pencil.tip.crop.circle",
        ToolCategory::Image,
    )
};

/// The tools of this build, in menu order (category, then sort order). Later waves add theirs.
pub fn descriptors() -> Vec<ToolDescriptor> { sorted(vec![CAPTURE_TEXT, SCAN_CODES, SCROLLING_CAPTURE, PREVIOUS_AREA, ANNOTATE, PIN]) }

/// `tools` in menu order: by category, then sort order, then title.
pub fn sorted(mut tools: Vec<ToolDescriptor>) -> Vec<ToolDescriptor> {
    tools.sort_by(|a, b| a.category.cmp(&b.category).then(a.sort_order.cmp(&b.sort_order)).then(a.title.cmp(b.title)));
    tools
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_text_has_the_default_shortcut() {
        assert_eq!(CAPTURE_TEXT.id, "text.capture");
        assert_eq!(CAPTURE_TEXT.capture_mode, ToolCaptureMode::Area);
        assert_eq!(CAPTURE_TEXT.default_hotkey.map(|h| h.display(None)), Some("⌥⇧1".to_string()));
        assert_eq!(SCAN_CODES.default_hotkey, None);
        assert_eq!(SCROLLING_CAPTURE.default_hotkey.map(|h| h.display(None)), Some("⌥⇧S".to_string()));
        assert_eq!(PIN.default_hotkey, None);
        assert_eq!(ANNOTATE.default_hotkey.map(|h| h.display(None)), Some("⌥⇧E".to_string()));
    }

    #[test]
    fn tools_are_in_menu_order() {
        let ids: Vec<&str> = descriptors().iter().map(|d| d.id).collect();
        assert_eq!(ids, ["capture.scrolling", "capture.previousArea", "text.capture", "text.scanCodes", "annotate.image", "pin.image"]);
    }

    #[test]
    fn plain_title_drops_the_ellipsis() {
        assert_eq!(ToolDescriptor::plain_title("Pin to Screen…"), "Pin to Screen");
        assert_eq!(ToolDescriptor::plain_title("Capture Text"), "Capture Text");
        assert_eq!(ToolDescriptor::plain_title("Annotate..."), "Annotate");
    }

    #[test]
    fn surfaces() {
        assert!(ToolSurfaces::ALL.contains(ToolSurfaces::MENU_BAR));
        let preview_only = ToolSurfaces::PREVIEW.union(ToolSurfaces::EDITOR);
        assert!(!preview_only.contains(ToolSurfaces::MENU_BAR));
        assert!(preview_only.contains(ToolSurfaces::EDITOR));
    }
}
