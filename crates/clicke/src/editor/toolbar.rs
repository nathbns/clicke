//! The Studio's toolbar (`StudioToolbar` in `StudioView.swift`, `EditorToolbar.swift`): Undo and
//! Redo, then Templates, Add Image, Copy, Share and Export…. It's the window's titlebar, flat on
//! the window's page with a hairline under it: the band drags the window, the traffic lights sit
//! at its leading edge. The modes float in a vertical rail at the canvas's left edge
//! ([`mode_rail`]).

use clicke_core::document::modes::ModeId;
use clicke_core::tools::{ToolCategory, ToolSurfaces};
use rune::{Cx, El, Icon, PopupItem, PopupMenu, Tx, col, el, icon, row};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant};
use rune_theme_opencode::icons;

use super::inspector::controls::Ink;
use super::studio::{TOOLBAR_HEIGHT, mode_help};
use super::{actions, glyphs, modes, share};
use crate::app::Clicke;
use crate::i18n::tr_app as tr;

/// The mode rail's key (the tour's first target).
pub const MODE_PICKER_KEY: &str = "studio-mode-picker";
/// The Export… button's key (the tour's last target).
pub const EXPORT_KEY: &str = "studio-export";
/// The Share button's key (the share picker shows under it).
pub const SHARE_KEY: &str = "studio-share";

/// OpenCode's glyphs the set lacks, drawn the same way (16-point grid, one-point strokes).
static REDO: Icon = Icon {
    name: "studio-oc-redo",
    view: 16.0,
    body: r#"<path d="M13.5 6.5H3.5C2.94772 6.5 2.5 6.94772 2.5 7.5V10.5C2.5 11.0523 2.94772 11.5 3.5 11.5H7.5M10.5 9.5L13.5 6.5L10.5 3.5" stroke-linecap="round" stroke-linejoin="round" stroke="currentColor"/>"#,
};
static ADD_IMAGE: Icon = Icon {
    name: "studio-oc-add-image",
    view: 16.0,
    body: r#"<path d="M8.5 2.5H2.5V13.5H13.5V7.5" stroke-linecap="round" stroke-linejoin="round" stroke="currentColor"/><path d="M2.5 11L5.5 8L8 10.5L9.5 9L13.5 13" stroke-linecap="round" stroke-linejoin="round" stroke="currentColor"/><path d="M12.5 1.5V5.5M10.5 3.5H14.5" stroke-linecap="round" stroke="currentColor"/>"#,
};
static PAINTBRUSH: Icon = Icon {
    name: "studio-oc-paintbrush",
    view: 16.0,
    body: r#"<path d="M14.5 1.5L7.5 8.5L9 10L14.5 1.5Z" stroke-linejoin="round" stroke="currentColor"/><path d="M6.5 9.5C4.5 9.5 3.5 10.5 3.5 12.5C3.5 13.5 2.5 14 1.5 14.5H6C7.5 14.5 8.5 13.5 8.5 12V11.5" stroke-linecap="round" stroke-linejoin="round" stroke="currentColor"/>"#,
};
static CROP: Icon = Icon {
    name: "studio-oc-crop",
    view: 16.0,
    body: r#"<path d="M4.5 1.5V11.5H14.5M1.5 4.5H11.5V14.5" stroke-linecap="round" stroke-linejoin="round" stroke="currentColor"/>"#,
};

/// A mode's glyph: OpenCode's where it has one.
fn mode_glyph(symbol: &str) -> &'static Icon {
    match symbol {
        "paintbrush" => &PAINTBRUSH,
        "pencil.tip.crop.circle" => &icons::PENCIL_LINE,
        "crop" => &CROP,
        "eye.slash" => &icons::OUTLINE_EYE_SLASH,
        "text.viewfinder" => &icons::OUTLINE_TEXT,
        other => glyphs::sf(other),
    }
}

pub fn view(s: &Clicke, cx: &mut Cx<Clicke>, ink: &Ink) -> El {
    let inset = cx.titlebar_inset().max(76.0);
    let session = s.editor.session.as_ref();
    let has_layers = session.is_some_and(|session| !session.doc.items.is_empty());
    let finishing = modes::is_finishing(s);
    // The sides share what the picker leaves (their insets are spacers, so it stays centered).
    let leading = row().key("studio-toolbar-leading").grow(1.0).flex_basis(0.0).items_center().child(el().key("inset").w(inset)).children(history_buttons(s, ink));
    let mut trailing = row().key("studio-toolbar-trailing").grow(1.0).flex_basis(0.0).items_center().justify_end().gap(2.0);
    if session.is_some() {
        trailing = trailing.child(crate::templates::toolbar_button(ink, has_layers && !finishing));
        if let Some(extra) = modes::running_toolbar(s, cx) {
            trailing = trailing.child(extra);
        }
        trailing = trailing
            .child(separator(ink, "studio-toolbar-separator"))
            .children(export_buttons(ink, has_layers, finishing))
            .child(export_button(ink, has_layers && !finishing).ml(8.0));
    }
    trailing = trailing.child(el().key("inset").w(10.0));
    row()
        .key("studio-toolbar")
        .w_full()
        .h(TOOLBAR_HEIGHT)
        .items_center()
        .gap(12.0)
        .fill(crate::ui::tone::window_bg(ink.dark))
        .border_sides([0.0, 0.0, 1.0, 0.0], ink.separator)
        .window_drag()
        .child(leading)
        .child(trailing)
}

// MARK: - Buttons

/// A short upright hairline between groups of buttons.
fn separator(ink: &Ink, key: &str) -> El { el().key(key.to_string()).w(1.0).h(16.0).mx(6.0).fill(ink.separator).a11y_hidden() }

/// A glyph button of the toolbar: muted, lit under the pointer.
fn tool_button(ink: &Ink, key: &str, glyph: &'static Icon, title: &str, help: &str, enabled: bool, press: impl Fn(&mut Clicke, &mut Tx) + 'static) -> El {
    let mut b = IconButton::new(glyph).variant(IconButtonVariant::GhostMuted).control_size(ControlSize::Large).label(tr(title)).help(tr(help)).disabled(!enabled);
    if enabled {
        b = b.on_press(press);
    }
    b.build(&ink.k).key(key.to_string())
}

fn history_buttons(s: &Clicke, ink: &Ink) -> Vec<El> {
    let session = s.editor.session.as_ref();
    let can_undo = session.is_some_and(|session| session.can_undo()) || modes::running_handles_history(s);
    let can_redo = session.is_some_and(|session| session.can_redo()) || modes::running_handles_history(s);
    let undo = tool_button(ink, "studio-undo", &icons::OUTLINE_UNDO, "Undo", "Undo (⌘Z)", can_undo, |s, tx| {
        if !super::undo(s, tx) {
            crate::settings::beep();
        }
    });
    let redo = tool_button(ink, "studio-redo", &REDO, "Redo", "Redo (⇧⌘Z)", can_redo, |s, tx| {
        if !super::redo(s, tx) {
            crate::settings::beep();
        }
    });
    vec![row().key("studio-history").gap(2.0).items_center().child(undo).child(redo)]
}

fn export_buttons(ink: &Ink, has_layers: bool, finishing: bool) -> Vec<El> {
    let add = tool_button(ink, "studio-add-image", &ADD_IMAGE, "Add Image", "Add an image as a new layer", !finishing, |s, tx| super::open::present_add_panel(s, tx));
    let copy = tool_button(ink, "studio-copy", &icons::COPY, "Copy", "Copy the image to the clipboard (⌘C)", has_layers, actions::copy);
    let share = tool_button(
        ink,
        SHARE_KEY,
        &icons::OUTLINE_SHARE,
        "Share",
        "Send the image somewhere, or run a tool on the selected image",
        has_layers && !finishing,
        share_menu,
    )
    .on_layout(|s: &mut Clicke, rect: [f32; 4]| s.editor.studio.share_anchor = Some(rect));
    vec![row().key("studio-export-group").gap(2.0).items_center().child(add).child(copy).child(share)]
}

/// Export… (the kit's submit button: the window's one primary action).
fn export_button(ink: &Ink, enabled: bool) -> El {
    let mut b = Button::new(tr("Export…")).variant(ButtonVariant::Submit).control_size(ControlSize::Large).help(tr("Save the image as a file (⌘S)")).disabled(!enabled);
    if enabled {
        b = b.on_press(actions::save);
    }
    b.build(&ink.k).key(EXPORT_KEY)
}

// MARK: - Mode rail

/// Side of a mode button in the rail, and of its glyph.
const RAIL_BUTTON: f32 = 34.0;
const RAIL_GLYPH: f32 = 16.0;
/// Space between the rail and the canvas area's left edge.
pub const RAIL_INSET: f32 = 12.0;
/// The rail's width: its buttons and its 4-point padding.
pub const RAIL_WIDTH: f32 = RAIL_BUTTON + 8.0;

/// The modes (`ModePicker`) as a vertical rail floating at the canvas's left edge: one glyph
/// button each, the chosen one in the contrast fill, the title and shortcut in the tooltip.
/// Without a layer, or while a mode finishes, only Style can be picked.
pub fn mode_rail(s: &Clicke, ink: &Ink) -> El {
    let session = s.editor.session.as_ref();
    let enabled = session.is_some_and(|session| !session.doc.items.is_empty()) && !modes::is_finishing(s);
    let current = modes::displayed(s);
    let buttons = modes::items().into_iter().enumerate().map(|(index, item)| {
        let id = item.id;
        let usable = enabled || id == ModeId::STYLE;
        let b = el()
            .key(format!("studio-mode-{}", id.0))
            .size(RAIL_BUTTON, RAIL_BUTTON)
            .radius(super::inspector::controls::RADIUS)
            .items_center()
            .justify_center()
            .role("radio")
            .checked(id == current)
            .label(tr(item.title))
            .help(mode_help(item.help, index));
        let glyph = icon(mode_glyph(item.symbol), RAIL_GLYPH);
        if id == current {
            b.fill(ink.ink).child(glyph.color(ink.on_ink))
        } else if !usable {
            b.child(glyph.color(ink.faint))
        } else {
            ink.k
                .interactive(b.hover_group_pointer())
                .on_press(move |s: &mut Clicke, tx: &mut Tx| {
                    if id != modes::displayed(s) {
                        modes::select(s, id, modes::Start::default(), tx);
                    }
                })
                .child(glyph.color(ink.secondary).group_color(ink.label))
        }
    });
    let rail = col().key(MODE_PICKER_KEY).px(4.0).py(4.0).gap(2.0).role("radiogroup").label(tr("Mode")).children(buttons);
    super::inspector::controls::floating(ink, rail)
}

// MARK: - Share

/// The Share menu: the system's share picker, then the tools offered in the editor, by category
/// (`EditorShareMenu`). With no tool, the share picker shows at once.
fn share_menu(s: &mut Clicke, tx: &mut Tx) {
    let tools: Vec<_> = crate::tools::descriptors().into_iter().filter(|t| t.surfaces.contains(ToolSurfaces::EDITOR)).collect();
    if tools.is_empty() {
        return share::share(s, tx);
    }
    let mut menu = PopupMenu::new().item(PopupItem::new("share", tr("Share")).symbol("square.and.arrow.up"));
    let categories: Vec<ToolCategory> = ToolCategory::ALL.into_iter().filter(|c| tools.iter().any(|t| t.category == *c)).collect();
    for category in &categories {
        menu = menu.separator();
        for tool in tools.iter().filter(|t| t.category == *category) {
            menu = menu.item(PopupItem::new(tool.id, tr(tool.title)).symbol(tool.symbol));
        }
    }
    tx.popup_menu(menu, SHARE_KEY, |s: &mut Clicke, pick: Option<&str>, tx: &mut Tx| match pick {
        Some("share") => share::share(s, tx),
        Some(tool) => share::run_tool(s, tool.to_string(), tx),
        None => {}
    });
}
