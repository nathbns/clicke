//! The Studio window (`StudioView.swift`, `ScreenshotEditorView.swift`,
//! `ScreenshotEditorWindow.swift`), laid out as a tool window: a flat toolbar across the top (the
//! titlebar, a hairline under it), the canvas fitted on the deepest layer, the inspector docked
//! on the right (a hairline on its edge). Only what floats over the canvas (the modes' rail at
//! its left edge, the status pills) has a shadow. The layout never changes: no sidebar, no panning or zooming.

use clicke_core::document::modes::{ModeId, catalog};
use rune::{Cx, Easing, El, Key, KeyEvent, Tx, col, el, row, text};

use super::inspector::controls::{self, CALLOUT, Ink};
use super::inspector::{self, Inspector};
use super::{actions, crop, export_card, live_text, modes, stage, toolbar};
use crate::app::Clicke;
use crate::i18n::tr_app as tr;
use crate::onboarding::tour;
use crate::ui;

/// Height of the toolbar band (`StudioToolbar`), in points: the window's titlebar.
pub const TOOLBAR_HEIGHT: f32 = 46.0;
/// Width of the inspector panel, its hairline included.
pub const INSPECTOR_WIDTH: f32 = 340.0;
/// The inspector panel's key (the tour's second target).
pub const INSPECTOR_KEY: &str = "studio-inspector";
/// How long a mode change crossfades (sober motion: a short fade, nothing else).
pub const CROSSFADE: f32 = 0.2;

/// The Studio's state besides the document (`s.editor.studio`).
#[derive(Default)]
pub struct Studio {
    pub modes: modes::Modes,
    /// Select Text, while it's on.
    pub text: Option<live_text::TextSelection>,
    /// A crop frame being dragged.
    pub crop_gesture: Option<crop::Gesture>,
    pub inspector: Inspector,
    pub export_card: export_card::ExportCard,
    /// Where the Share button is, in window points (the share picker shows under it).
    pub share_anchor: Option<[f32; 4]>,
}

/// The fade of a mode change (and of the pills).
pub fn crossfade() -> rune::Curve { rune::Curve::tween(CROSSFADE, Easing::EASE_OUT) }

/// The window's content.
pub fn view(s: &Clicke, cx: &mut Cx<Clicke>) -> El {
    let ink = Ink::new(cx);
    let dark = ink.dark;
    let mut overlays: Vec<El> = Vec::new();
    let has_document = s.editor.session.is_some();
    let band = toolbar::view(s, cx, &ink);
    let mut content = row().key("studio-content").w_full().grow(1.0).shrink().child(main_area(s, cx, &ink));
    if has_document {
        content = content.child(
            el().key("studio-inspector-column")
                .w(INSPECTOR_WIDTH)
                .h_full()
                .child(inspector::panel(s, cx, &ink, &mut overlays).key(INSPECTOR_KEY)),
        );
    }
    let base = col().key("studio").w_full().h_full().fill(ui::tone::window_bg(dark)).child(band).child(content);
    overlays.extend(crate::templates::view(s, cx, &ink));
    if let Some(tour) = tour_overlay(s, cx, &ink) {
        overlays.push(tour.absolute(0.0, 0.0).key("studio-tour"));
    }
    rune_kit::root(base, overlays)
}

/// The canvas (or the running mode's own canvas) on the deepest layer, the modes' rail floating
/// at its left edge (the canvas fits beside it, never under it), the mode's pills over it.
fn main_area(s: &Clicke, cx: &mut Cx<Clicke>, ink: &Ink) -> El {
    let mut stage_area = el().key("studio-stage").grow(1.0).shrink().h_full().child(stage::view(s, cx));
    if s.editor.session.is_some() {
        stage_area = stage_area.ml(toolbar::RAIL_INSET + toolbar::RAIL_WIDTH);
    }
    let mut area = el().key("studio-main").grow(1.0).shrink().h_full().fill(ui::tone::under_page_bg(ink.dark)).child(stage_area);
    if s.editor.session.is_some() {
        area = area.child(col().key("studio-mode-rail").absolute(toolbar::RAIL_INSET, 0.0).h_full().justify_center().child(toolbar::mode_rail(s, ink)));
    }
    if modes::is_finishing(s) {
        area = area.child(pill(ink, "studio-applying", tr("Applying…"), true));
    } else if let Some(status) = live_text::status_pill(s) {
        let (message, busy) = status;
        area = area.child(pill(ink, "studio-text-status", message, busy));
    }
    area
}

/// A status floating at the bottom of the canvas ("Applying…", "Analyzing…"), with a spinner
/// while busy (`ApplyingPill`, `TextSelectionStatusPill`).
fn pill(ink: &Ink, key: &str, message: String, busy: bool) -> El {
    let mut content = row().px(12.0).h(32.0).gap(8.0).items_center().role("status").label(message.clone());
    if busy {
        content = content.child(rune_kit::Spinner::new().size(14.0).color(ink.secondary).build(&ink.k));
    }
    content = content.child(text(message).font(CALLOUT).color(ink.label).nowrap());
    row().key(key.to_string())
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .items_end()
        .justify_center()
        .pb(20.0)
        .inert()
        .transition_motion(crossfade(), crossfade())
        .child(controls::floating(ink, content))
}

/// The editor tour over the window, pointing at the real controls.
fn tour_overlay(s: &Clicke, cx: &mut Cx<Clicke>, ink: &Ink) -> Option<El> {
    let step = s.onboarding.tour.step?;
    let key = match step {
        tour::Step::Modes => toolbar::MODE_PICKER_KEY,
        tour::Step::Inspector => INSPECTOR_KEY,
        tour::Step::Export => toolbar::EXPORT_KEY,
    };
    let target = cx.window_layout(key);
    let (w, h) = cx.window_size();
    let kit = crate::ui::kit(cx);
    tour::overlay(s, &kit, target, (w, h), ink.dark, !rune::is_headless())
}

// MARK: - Keys

/// The Studio's keys (`ScreenshotEditorWindow`): the tour first, then the modes' shortcuts
/// (⌘K Crop, ⇧⌘T Select Text, ⌘1…⌘9), the current mode's keys, then the editor's.
pub fn on_key(s: &mut Clicke, key: &KeyEvent, tx: &mut Tx) -> bool {
    if tour::is_running(s) && tour::handle_key(s, key, tx) {
        return true;
    }
    if s.editor.session.is_none() || s.templates.gallery.is_some() {
        return false;
    }
    let m = key.mods;
    if let Key::Command(c) = key.key
        && m.cmd
        && !m.alt
        && !m.ctrl
    {
        let c = c.to_ascii_lowercase();
        match c {
            'k' if !m.shift => {
                modes::toggle(s, ModeId::CROP, tx);
                return true;
            }
            't' if m.shift => {
                modes::toggle(s, ModeId::TEXT, tx);
                return true;
            }
            '1'..='9' if !m.shift => {
                let index = (c as u8 - b'1') as usize;
                if let Some(item) = modes::items().get(index) {
                    modes::select(s, item.id, modes::Start::default(), tx);
                    return true;
                }
                // Past the modes, the current mode's (⌘9: Redact's Zoom to Fit).
            }
            'c' if !m.shift && live_text::copy_selection(s, tx) => return true,
            'a' if !m.shift && modes::current(s) == ModeId::TEXT => {
                live_text::select_all(s, tx);
                return true;
            }
            'z' => {
                let taken = if m.shift { modes::redo(s, tx) } else { modes::undo(s, tx) };
                if let Some(done) = taken {
                    if !done {
                        crate::settings::beep();
                    }
                    return true;
                }
            }
            _ => {}
        }
    }
    if modes::handle_key(s, key, tx) {
        return true;
    }
    actions::handle_key(s, key, tx)
}

/// The mode picker's tooltip for the mode at `index` ("Crop the selected image (⌘2)").
pub fn mode_help(help: &str, index: usize) -> String { catalog::help(&tr(help), index) }
