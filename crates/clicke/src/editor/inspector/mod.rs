//! The inspector, fixed on the right of the Studio (`EditorInspectorView.swift`,
//! `ImageModeInspector` in `StudioView.swift`): a panel docked on the right, the current mode's
//! options. In Style, three pages chosen at the top (remembered under `EditorInspectorPage`):
//! Background, Frame and Canvas, with the drag-to-export card at the bottom. Crop, Select Text
//! and the modes other areas register bring their own page, with Done at the bottom.
//!
//! Every edit goes through [`edit`] or [`edit_live`]: the change lands in the undo history (a
//! slider drag is one step), the window's edited dot follows.

pub mod background;
pub mod canvas;
pub mod controls;
pub mod style;
pub mod wallpapers;

use clicke_core::document::Document;
use clicke_core::document::modes::ModeId;
use clicke_core::style::BackgroundImage;
use rune::{Cx, El, ScrollSpec, Tx, col, el, row};

use self::controls::{Ink, Segment};
use super::studio::{INSPECTOR_WIDTH, crossfade};
use super::{crop, document_changed, export_card, live_text, modes};
use crate::app::Clicke;
use crate::i18n::tr_app as tr;

/// A page of the Style inspector.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Background,
    Frame,
    Canvas,
}

impl Page {
    pub const ALL: [Page; 3] = [Page::Background, Page::Frame, Page::Canvas];

    pub fn title(self) -> &'static str {
        match self {
            Page::Background => "Background",
            Page::Frame => "Frame",
            Page::Canvas => "Canvas",
        }
    }

    /// The value saved under `EditorInspectorPage` (Swift's raw values).
    pub fn raw(self) -> &'static str {
        match self {
            Page::Background => "background",
            Page::Frame => "frame",
            Page::Canvas => "canvas",
        }
    }

    pub fn from_raw(raw: &str) -> Option<Page> { Page::ALL.into_iter().find(|p| p.raw() == raw) }
}

/// The inspector's state (`s.editor.studio.inspector`).
#[derive(Default)]
pub struct Inspector {
    /// The page shown; read from the preferences on first use.
    pub(in crate::editor) page: Option<Page>,
    /// The slider or color well being dragged (its edits are one undo step).
    editing: Option<String>,
    /// The color well whose picker is open.
    pub color_open: Option<String>,
    /// The last image background that isn't the desktop picture: choosing Image again brings
    /// it back.
    pub remembered_image: Option<BackgroundImage>,
    /// Choosing Desktop failed (the wallpaper can't be used).
    pub desktop_failed: bool,
    pub wallpapers: wallpapers::Picker,
    /// The platform whose canvas sizes are shown (`None`: the chosen size's; "": Auto).
    pub browsed_platform: Option<String>,
    /// What the Desktop preview can show (looked up once per choice of Desktop).
    desktop: std::cell::RefCell<Option<clicke_mac::wallpaper::Availability>>,
}

impl Inspector {
    /// Whether the desktop picture can be shown without reading a protected folder.
    pub fn desktop_availability(&self) -> clicke_mac::wallpaper::Availability {
        // Headless runs never show the user's own wallpaper.
        if rune::is_headless() {
            return clicke_mac::wallpaper::Availability::Unavailable;
        }
        self.desktop.borrow_mut().get_or_insert_with(clicke_mac::wallpaper::availability).clone()
    }

    /// Looks the desktop picture up again next time.
    pub fn forget_desktop(&self) { *self.desktop.borrow_mut() = None; }

    /// The Style page shown.
    pub fn page(&self) -> Page {
        self.page.unwrap_or_else(|| clicke_mac::prefs::string("EditorInspectorPage").as_deref().and_then(Page::from_raw).unwrap_or_default())
    }
}

/// Shows `page` (and remembers it).
pub fn show_page(s: &mut Clicke, page: Page, _tx: &mut Tx) {
    s.editor.studio.inspector.page = Some(page);
    clicke_mac::prefs::set_string("EditorInspectorPage", page.raw());
}

// MARK: - Edits

/// A discrete edit (a choice, a button): part of the step being edited, committed once edits
/// pause.
pub fn edit(s: &mut Clicke, tx: &mut Tx, change: impl FnOnce(&mut Document, &mut Option<u64>)) {
    let Some(session) = &mut s.editor.session else { return };
    remember_image(&mut s.editor.studio.inspector, &session.doc);
    session.change(change);
    remember_image(&mut s.editor.studio.inspector, &session.doc);
    document_changed(s, tx);
}

/// An edit from a slider or a color well: `key` names the control, `done` ends the drag. A
/// drag is one undo step; a key step (done at once) joins the edits around it.
pub fn edit_live(s: &mut Clicke, key: &str, done: bool, tx: &mut Tx, change: impl FnOnce(&mut Document, &mut Option<u64>)) {
    let Some(session) = &mut s.editor.session else { return };
    let inspector = &mut s.editor.studio.inspector;
    if !done && inspector.editing.as_deref() != Some(key) {
        if inspector.editing.take().is_some() {
            session.end_interaction();
        }
        session.begin_interaction();
        inspector.editing = Some(key.to_string());
    }
    session.change(change);
    if done && inspector.editing.as_deref() == Some(key) {
        inspector.editing = None;
        session.end_interaction();
    }
    document_changed(s, tx);
}

/// Remembers the canvas's image background when it isn't the desktop picture.
fn remember_image(inspector: &mut Inspector, doc: &Document) {
    if doc.config.background_image != BackgroundImage::DesktopWallpaper {
        inspector.remembered_image = Some(doc.config.background_image.clone());
    }
}

/// Opens or closes the picker of the color well `key`.
pub fn toggle_color(s: &mut Clicke, key: &str, open: bool, _tx: &mut Tx) {
    let inspector = &mut s.editor.studio.inspector;
    if open {
        inspector.color_open = Some(key.to_string());
    } else if inspector.color_open.as_deref() == Some(key) {
        inspector.color_open = None;
    }
}

// MARK: - Panel

/// The docked panel (full height under the toolbar, a hairline on its leading edge) and the
/// current mode's page.
pub fn panel(s: &Clicke, cx: &mut Cx<Clicke>, ink: &Ink, overlays: &mut Vec<El>) -> El {
    let mode = modes::current(s);
    let content = match mode {
        ModeId::STYLE => style_inspector(s, cx, ink, overlays),
        ModeId::CROP => crop::inspector(s, ink),
        ModeId::TEXT => live_text::inspector(s, ink),
        // Annotate's color wells and font picker open popovers over the window.
        ModeId::ANNOTATE if s.annotate.session.is_some() => crate::annotate::inspector_page(s, cx, ink, overlays),
        other => match modes::spec(other) {
            Some(spec) => (spec.inspector)(s, cx),
            None => el(),
        },
    };
    let page = el()
        .key(format!("inspector-mode-{}", mode.0))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .transition_motion(crossfade(), crossfade())
        .child(content);
    el().w(INSPECTOR_WIDTH)
        .h_full()
        .fill(ink.section)
        .border_sides([0.0, 0.0, 0.0, 1.0], ink.separator)
        .border_layout()
        .clip_rounded(0.0)
        .role("group")
        .label(tr("Inspector"))
        .child(page)
}

/// The Style inspector: the page bar, the page, the export card.
fn style_inspector(s: &Clicke, cx: &mut Cx<Clicke>, ink: &Ink, overlays: &mut Vec<El>) -> El {
    let page = s.editor.studio.inspector.page();
    let index = Page::ALL.iter().position(|p| *p == page);
    let bar = controls::segmented(
        ink,
        "inspector-pages",
        "Inspector",
        Page::ALL.iter().map(|p| Segment::title(tr(p.title()))).collect(),
        index,
        true,
        32.0,
        true,
        |s, i, tx| show_page(s, Page::ALL[i], tx),
    );
    let sections: Vec<El> = match page {
        Page::Background => background::sections(s, cx, ink, overlays),
        Page::Frame => style::sections(s, ink, overlays),
        Page::Canvas => canvas::sections(s, ink),
    };
    let body = controls::stack(ink, format!("inspector-page-{}", page.raw()), sections).pb(8.0);
    let mut out = col()
        .w_full()
        .h_full()
        .child(row().key("inspector-page-bar").w_full().px(controls::PADDING).py(12.0).child(bar))
        .child(controls::divider(ink).key("inspector-page-bar-edge"))
        .child(col().key("inspector-scroll").w_full().grow(1.0).shrink().scroll(ScrollSpec::default()).scroll_edge_fade(12.0).child(body));
    if let Some(card) = export_card::view(s, ink) {
        out = out.child(card);
    }
    out
}

/// A mode's page (`ModeInspectorFooter`): its sections, scrolling, and a footer bar with an
/// optional secondary button on the leading side and the primary one on the trailing side.
pub fn mode_page(ink: &Ink, key: &str, sections: Vec<El>, secondary: Option<El>, primary: El) -> El {
    let body = controls::stack(ink, "sections", sections).pb(8.0);
    let mut footer = row().key("footer").w_full().px(controls::PADDING).py(12.0).gap(10.0).items_center();
    if let Some(secondary) = secondary {
        footer = footer.child(secondary);
    }
    footer = footer.child(el().grow(1.0)).child(primary);
    col().key(key.to_string())
        .w_full()
        .h_full()
        .child(col().key("scroll").w_full().grow(1.0).shrink().scroll(ScrollSpec::default()).scroll_edge_fade(12.0).child(body))
        .child(controls::divider(ink).key("footer-edge"))
        .child(footer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_keep_the_swift_raw_values() {
        for page in Page::ALL {
            assert_eq!(Page::from_raw(page.raw()), Some(page));
        }
        assert_eq!(Page::from_raw("frame"), Some(Page::Frame));
        assert_eq!(Page::from_raw("style"), None);
    }
}
