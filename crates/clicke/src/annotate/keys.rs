//! Annotate's keys (`AnnotationCanvasView.handleKeyDown`): Space pans, ⌫ deletes, Esc cancels,
//! Return edits the selected text, the arrows nudge (⇧ by 10), Tab selects the next annotation,
//! `[` `]` `{` `}` change the size, a tool's letter picks it; ⌘↩ is Done, ⌘D duplicates, ⌘] ⌘[
//! (⌥ to the front or back) arrange; ⌘X ⌘C ⌘V and ⌘A work on the annotations; ⌘+ ⌘− ⌘0 zoom.
//! Without a selection, the editor's commands apply.

use std::cell::RefCell;

use clicke_core::annotate::model::{AnnotationModel, Modifiers};
use clicke_core::annotate::object::{AnnotationKind, Arrangement};
use clicke_core::annotate::tool::AnnotationTool;
use clicke_core::document::modes::ModeId;
use rune::{Key, KeyEvent, Tx};

use super::{canvas, edit};
use crate::app::Clicke;
use crate::editor::modes;

/// The pasteboard type of copied annotations (Swift's).
pub const PASTEBOARD_TYPE: &str = "com.clicke.annotations";

pub fn handle_key(s: &mut Clicke, key: &KeyEvent, tx: &mut Tx) -> bool {
    if s.annotate.session.is_none() {
        return false;
    }
    let m = key.mods;
    if let Key::Modifier { .. } = key.key {
        // Shift and Option change a gesture at once; the editor still gets the key.
        let mods = Modifiers { shift: m.shift, option: m.alt, command: m.cmd };
        edit(s, tx, |model| model.modifiers_changed(mods));
        return false;
    }
    if m.cmd {
        return command_key(s, key, tx);
    }
    if m.ctrl {
        return false;
    }
    let step = if m.shift { 10.0 } else { 1.0 };
    match &key.key {
        Key::Text(t) if t == " " => {
            set_space_down(s, true);
            true
        }
        Key::Backspace | Key::Delete => {
            // Never the layer's: the annotations are what's being edited.
            if s.annotate.session.as_ref().is_some_and(|x| x.model.selection().is_empty()) {
                crate::settings::beep();
            } else {
                edit(s, tx, AnnotationModel::delete_selection);
            }
            true
        }
        // Nothing to cancel: the editor decides (it may leave the mode).
        Key::Escape => edit(s, tx, AnnotationModel::cancel).unwrap_or(false),
        Key::Enter => {
            let text = s.annotate.session.as_ref().and_then(|x| x.model.single_selection()).filter(|o| o.kind == AnnotationKind::Text);
            let Some(id) = text.map(|o| o.id) else {
                return false;
            };
            edit(s, tx, |model| model.begin_text_editing(id));
            true
        }
        Key::Left | Key::Right | Key::Up | Key::Down => {
            let (dx, dy) = match key.key {
                Key::Left => (-step, 0.0),
                Key::Right => (step, 0.0),
                Key::Up => (0.0, -step),
                _ => (0.0, step),
            };
            // Without a selection, nothing moves (not the layer either).
            edit(s, tx, |model| model.nudge(dx, dy));
            true
        }
        Key::Tab => {
            let backward = m.shift;
            edit(s, tx, |model| model.select_next(backward));
            true
        }
        Key::Text(t) => {
            let steps = match t.as_str() {
                "[" => Some(-1),
                "]" => Some(1),
                "{" => Some(-3),
                "}" => Some(3),
                _ => None,
            };
            if let Some(steps) = steps {
                edit(s, tx, |model| model.adjust_size(steps));
                return true;
            }
            let mut chars = t.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else { return false };
            if m.shift || m.alt {
                return false;
            }
            let Some(tool) = AnnotationTool::for_key(c) else { return false };
            edit(s, tx, |model| model.select_tool(tool));
            true
        }
        _ => false,
    }
}

/// ⌘ shortcuts: Done, zoom, the clipboard, Select All; for a selection Duplicate and arranging.
fn command_key(s: &mut Clicke, key: &KeyEvent, tx: &mut Tx) -> bool {
    let m = key.mods;
    if key.key == Key::Enter && !m.shift && !m.alt {
        edit(s, tx, AnnotationModel::end_text_editing);
        modes::select(s, ModeId::STYLE, modes::Start::default(), tx);
        return true;
    }
    let Key::Command(c) = key.key else { return false };
    let c = c.to_ascii_lowercase();
    let has_selection = s.annotate.session.as_ref().is_some_and(|x| !x.model.selection().is_empty());
    match (c, m.shift, m.alt) {
        ('+' | '=', _, false) => canvas::zoom_in(s),
        ('-', false, false) => canvas::zoom_out(s),
        ('0', false, false) => canvas::zoom_to_actual_size(s),
        ('c', false, false) if has_selection => copy(s),
        ('x', false, false) if has_selection => {
            cut(s, tx);
            true
        }
        ('v', false, false) if can_paste() => paste(s, tx),
        ('a', false, false) => {
            edit(s, tx, AnnotationModel::select_all);
            true
        }
        _ if !has_selection => false,
        ('d', false, false) => {
            edit(s, tx, AnnotationModel::duplicate_selection);
            true
        }
        (']', false, false) | ('}', true, false) => arrange(s, Arrangement::Forward, tx),
        ('[', false, false) | ('{', true, false) => arrange(s, Arrangement::Backward, tx),
        (']', false, true) => arrange(s, Arrangement::Front, tx),
        ('[', false, true) => arrange(s, Arrangement::Back, tx),
        _ => false,
    }
}

fn arrange(s: &mut Clicke, arrangement: Arrangement, tx: &mut Tx) -> bool {
    if s.annotate.session.as_ref().is_some_and(|x| x.model.can_arrange(arrangement)) {
        edit(s, tx, |m| m.arrange(arrangement));
    } else {
        crate::settings::beep();
    }
    true
}

/// The menu shortcut of an arrangement (⌥⌘], ⌘], ⌘[, ⌥⌘[).
pub fn arrangement_shortcut(arrangement: Arrangement) -> &'static str {
    match arrangement {
        Arrangement::Front => "cmd+alt+]",
        Arrangement::Forward => "cmd+]",
        Arrangement::Backward => "cmd+[",
        Arrangement::Back => "cmd+alt+[",
    }
}

/// Space released: the canvas stops panning.
pub fn key_up(s: &mut Clicke, key: &KeyEvent, _: &mut Tx) -> bool {
    if matches!(&key.key, Key::Text(t) if t == " ") && s.annotate.session.is_some() {
        set_space_down(s, false);
        return true;
    }
    false
}

fn set_space_down(s: &mut Clicke, down: bool) {
    if let Some(session) = s.annotate.session.as_deref_mut() {
        session.space_down = down;
        session.model.set_space_down(down);
    }
}

// MARK: - Clipboard

thread_local! {
    /// Headless runs (tests) keep copied annotations here, not on the real clipboard.
    static HEADLESS_CLIPBOARD: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
}

fn write_clipboard(bytes: Vec<u8>) {
    if rune::is_headless() {
        HEADLESS_CLIPBOARD.with(|c| *c.borrow_mut() = Some(bytes));
    } else {
        clicke_mac::pasteboard::write_data(PASTEBOARD_TYPE, &bytes);
    }
}

fn read_clipboard() -> Option<Vec<u8>> {
    if rune::is_headless() { HEADLESS_CLIPBOARD.with(|c| c.borrow().clone()) } else { clicke_mac::pasteboard::read_data(PASTEBOARD_TYPE) }
}

/// Whether the clipboard holds annotations.
pub fn can_paste() -> bool { read_clipboard().is_some() }

/// Copies the selected annotations. `false` without a selection.
pub fn copy(s: &mut Clicke) -> bool {
    let Some(bytes) = s.annotate.session.as_ref().and_then(|x| x.model.copied_selection()) else { return false };
    write_clipboard(bytes);
    true
}

pub fn cut(s: &mut Clicke, tx: &mut Tx) {
    if copy(s) {
        edit(s, tx, AnnotationModel::delete_selection);
    }
}

pub fn paste(s: &mut Clicke, tx: &mut Tx) -> bool {
    let Some(bytes) = read_clipboard() else { return false };
    edit(s, tx, |m| m.paste(&bytes)).unwrap_or(false)
}
