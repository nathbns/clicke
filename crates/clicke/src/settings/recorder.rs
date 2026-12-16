//! The shortcut recorder (`ShortcutRecorder.swift`): a field showing the shortcut's keycaps; a
//! click (or Space/Return when focused) records: the field shows the modifiers held so far,
//! Escape cancels, Delete turns the shortcut off, Tab moves on, a chord without ⌘, ⌥ or ⌃ (other
//! than an F-key) beeps and stays listening. Global shortcuts are off while it listens, so the
//! typed chord doesn't capture. Clicking elsewhere, switching windows or closing cancels.
//!
//! Tools' rows use it too: [`recorder`] reports what happened through `on_event`.

use std::rc::Rc;

use clicke_core::hotkey::{Hotkey, flags, key_code};
use rune::{El, Mods, PhysicalInput, PhysicalKeyCode, Shortcut, Tx, el, icon, row, text};

use crate::app::Clicke;
use crate::i18n::{tr, trf};
use crate::settings::form::{self, Paint};
use crate::settings::hotkey_label;
use crate::shortcuts;

/// The field's width (the tools' kit recorders are as wide).
const WIDTH: f32 = 150.0;
const HEIGHT: f32 = 32.0;

/// What the user did with a recorder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Recording began (the row clears its last message).
    Started,
    /// A valid chord.
    Recorded(Hotkey),
    /// Delete, or the clear button.
    Cleared,
    /// A chord without ⌘, ⌥ or ⌃: refused, still listening.
    Rejected(Hotkey),
}

type Handler = Rc<dyn Fn(&mut Clicke, Event, &mut Tx)>;

/// Whether the recorder `key` is listening.
pub fn is_recording(s: &Clicke, key: &str) -> bool {
    s.settings_window.recording.as_deref() == Some(key)
}

/// Starts listening (ending another recorder first, so they never overlap).
pub fn start(s: &mut Clicke, key: &str, tx: &mut Tx) -> bool {
    if is_recording(s, key) {
        return false;
    }
    stop(s, tx);
    s.settings_window.recording = Some(key.to_string());
    s.settings_window.held = 0;
    shortcuts::set_suspended(s, true, tx);
    tx.announce(tr("Recording"), rune::LiveRegion::Polite);
    true
}

/// Stops listening, if a recorder is (shortcuts come back).
pub fn stop(s: &mut Clicke, tx: &mut Tx) {
    if s.settings_window.recording.take().is_some() {
        s.settings_window.held = 0;
        shortcuts::set_suspended(s, false, tx);
    }
}

/// A shortcut's keys, one keycap each: "⇧", "⌘", "4".
pub fn keycaps_of(hotkey: Hotkey) -> Vec<String> {
    hotkey.modifier_symbols().into_iter().map(String::from).chain([crate::settings::key_label(hotkey.key_code)]).collect()
}

/// `NSEvent.ModifierFlags` bits of Rune's modifiers.
pub fn modifier_flags(mods: Mods) -> u64 {
    let mut bits = 0;
    if mods.ctrl { bits |= flags::CONTROL; }
    if mods.alt { bits |= flags::OPTION; }
    if mods.shift { bits |= flags::SHIFT; }
    if mods.cmd || mods.logo { bits |= flags::COMMAND; }
    bits
}

/// The `kVK_*` code of a physical key, `None` for keys Clické can't register.
pub fn virtual_key(key: PhysicalKeyCode) -> Option<u16> {
    let name = Shortcut::from_physical_key(key, Mods::default()).ok()?.to_string();
    key_code(name.rsplit('+').next().unwrap_or(&name))
}

/// The recorder for one shortcut. `title` names what it does ("Capture Area").
pub fn recorder(
    s: &Clicke,
    p: &Paint,
    key: &str,
    title: &str,
    shortcut: Option<Hotkey>,
    enabled: bool,
    on_event: impl Fn(&mut Clicke, Event, &mut Tx) + 'static,
) -> El {
    let recording = is_recording(s, key);
    let handler: Handler = Rc::new(on_event);
    // The keys shown: the modifiers held so far while it listens, else the shortcut.
    let (keys, placeholder): (Vec<String>, String) = if recording {
        (Hotkey::new(0, s.settings_window.held).modifier_symbols().into_iter().map(String::from).collect(), tr("Type shortcut…"))
    } else {
        (shortcut.map(keycaps_of).unwrap_or_default(), tr("Record shortcut"))
    };
    let value = if recording { tr("Recording") } else { shortcut.map(hotkey_label).unwrap_or_else(|| tr("None")) };
    let shows_clear = !recording && shortcut.is_some() && enabled;
    let shown = if keys.is_empty() {
        text(placeholder).font(form::BODY).color(p.faint).max_lines(1)
    } else {
        form::keycaps(p, &keys)
    };
    let border = if recording { p.k.c.border_focus } else { p.section_border };

    let mut field = row()
        .key(key.to_string())
        .role("button")
        .label(trf("%@ shortcut", &[&title]))
        .a11y_value(value)
        .help(tr("Click to record a new shortcut."))
        .focusable(enabled)
        .w(WIDTH)
        .h(HEIGHT)
        .pl(8.0)
        .pr(if shows_clear { 28.0 } else { 8.0 })
        .center_y()
        .radius(6.0)
        .fill(p.section)
        .border(1.0, border)
        .hover(p.hover)
        .child(shown.a11y_hidden());
    if recording {
        // The kit's focus ring, as the tools' recorders show it while they listen.
        field = field.outline(2.0, 1.0, p.k.c.border_focus.alpha(0.35));
    }
    if shows_clear {
        let h = handler.clone();
        field = field.child(
            el().key("clear")
                .pin(None, Some(7.0), Some(6.0), None)
                .size(18.0, 18.0)
                .center()
                .radius(4.0)
                .hover(p.hover)
                .role("button")
                .label(tr("Clear shortcut"))
                .help(tr("Clear shortcut"))
                .on_press(move |s: &mut Clicke, tx: &mut Tx| {
                    stop(s, tx);
                    h(s, Event::Cleared, tx);
                })
                .child(icon(&rune_theme_opencode::icons::CLOSE, 14.0).color(p.icon_muted)),
        );
    }
    if !enabled {
        return field.opacity(0.45);
    }
    let start_key = key.to_string();
    let h = handler.clone();
    let field = field.on_press(move |s: &mut Clicke, tx: &mut Tx| {
        if start(s, &start_key, tx) {
            h(s, Event::Started, tx);
        }
    });
    let input_key = key.to_string();
    let has_shortcut = shortcut.is_some();
    field
        .on_physical_input(move |s: &mut Clicke, input: &PhysicalInput, tx: &mut Tx| {
            handle_input(s, &input_key, has_shortcut, input, &handler, tx)
        })
        .on_focus_lost(|s: &mut Clicke, tx: &mut Tx| stop(s, tx))
}

fn handle_input(s: &mut Clicke, key: &str, has_shortcut: bool, input: &PhysicalInput, on_event: &Handler, tx: &mut Tx) -> bool {
    let recording = is_recording(s, key);
    match input {
        PhysicalInput::Modifiers(mods) => {
            if recording {
                s.settings_window.held = modifier_flags(*mods);
            }
            false
        }
        PhysicalInput::FocusLost => {
            stop(s, tx);
            false
        }
        PhysicalInput::Key { key: physical, mods, pressed, repeat, .. } => {
            let modifiers = modifier_flags(*mods);
            if !recording {
                // Focused but not listening: Space or Return records, Delete turns it off.
                if !*pressed || modifiers != 0 {
                    return false;
                }
                return match physical {
                    PhysicalKeyCode::Space | PhysicalKeyCode::Enter => {
                        if start(s, key, tx) {
                            on_event(s, Event::Started, tx);
                        }
                        true
                    }
                    PhysicalKeyCode::Backspace | PhysicalKeyCode::Delete if has_shortcut => {
                        on_event(s, Event::Cleared, tx);
                        true
                    }
                    _ => false,
                };
            }
            if !*pressed {
                return true;
            }
            if modifiers == 0 {
                match physical {
                    PhysicalKeyCode::Escape => {
                        stop(s, tx);
                        return true;
                    }
                    PhysicalKeyCode::Backspace | PhysicalKeyCode::Delete => {
                        stop(s, tx);
                        on_event(s, Event::Cleared, tx);
                        return true;
                    }
                    PhysicalKeyCode::Tab => {
                        // Focus moves to the next control.
                        stop(s, tx);
                        return false;
                    }
                    _ => {}
                }
            }
            if *repeat {
                return true;
            }
            let Some(code) = virtual_key(*physical) else {
                crate::settings::beep();
                return true;
            };
            let recorded = Hotkey::new(code, modifiers);
            if !recorded.is_valid_global_shortcut() {
                crate::settings::beep();
                on_event(s, Event::Rejected(recorded), tx);
                return true;
            }
            stop(s, tx);
            on_event(s, Event::Recorded(recorded), tx);
            true
        }
    }
}
