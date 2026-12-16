//! The tools' part of Settings ▸ Shortcuts (Swift `ToolsSettingsView`): per category, each
//! tool's glyph, title, summary, place in the menu bar and shortcut (the kit's recorder, its
//! keys as mono keycaps); then the capture sound, a footer and "Restore Defaults".

use clicke_core::hotkey::Hotkey;
use clicke_core::tool_settings::MenuPlacement;
use clicke_core::tools::menu::{grouped, placement, placement_options};
use clicke_core::tools::shortcuts::{self as plan, Recording, ShortcutIssue};
use clicke_core::tools::{ToolDescriptor, ToolSurfaces};
use rune::{Cx, El, PopupMenu, Shortcut, ShortcutError, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, ShortcutRecorder, ShortcutRecorderState};

use super::shortcuts::{capture_owners, hotkey_of, shortcut_of};
use super::{glyphs, registry};
use crate::app::Clicke;
use crate::i18n::{tr, trf};
use crate::settings::form::{self, Paint};

pub fn section(s: &Clicke, cx: &mut Cx<Clicke>) -> El {
    let p = Paint::new(cx);
    let descriptors = registry::descriptors();
    let all: Vec<&ToolDescriptor> = descriptors.iter().collect();
    let mut root = col().key("tools-settings").w_full().gap(22.0);
    for group in grouped(&all) {
        let Some(category) = group.header.or_else(|| group.tools.first().map(|d| d.category)) else { continue };
        let rows: Vec<El> = group.tools.iter().map(|d| tool_row(s, d, &descriptors, &p)).collect();
        root = root.child(form::section(&p, &format!("tools-{}", category.title()), Some(tr(category.title())), rows, None));
    }
    let sound = form::toggle_row(
        &p,
        "tools-sound",
        &tr("Play sound when a tool takes a screenshot"),
        None,
        s.tools.settings.plays_capture_sound,
        true,
        |s: &mut Clicke, tx: &mut Tx| {
            let mut new = s.tools.settings.clone();
            new.plays_capture_sound = !new.plays_capture_sound;
            super::set_settings(s, new, tx);
        },
    );
    let can_restore = !plan::uses_defaults(&s.tools.settings, &descriptors) || !s.tools.recording_issues.is_empty();
    let footer = row()
        .key("tools-footer")
        .w_full()
        .gap(12.0)
        .items_start()
        .child(
            form::footnote(&p, "tools-help", tr("Tools in More Tools or not shown in the menu bar stay available in the preview and the editor."))
                .grow(1.0)
                .shrink(),
        )
        .child(
            Button::new(tr("Restore Defaults"))
                .variant(ButtonVariant::Neutral)
                .disabled(!can_restore)
                .on_press(|s: &mut Clicke, tx: &mut Tx| {
                    let mut new = s.tools.settings.clone();
                    plan::restore_defaults(&mut new, &registry::descriptors());
                    s.tools.recording_issues.clear();
                    s.tools.recorders.clear();
                    super::set_settings(s, new, tx);
                })
                .build(&p.k),
        );
    root.child(form::section(&p, "tools-sound-section", None, vec![sound], Some(footer)))
}

/// "[glyph] Capture Text          [⌥⇧1]", its summary and its place in the menu bar.
fn tool_row(s: &Clicke, d: &ToolDescriptor, descriptors: &[ToolDescriptor], p: &Paint) -> El {
    let id = d.id;
    let issue = s.tools.recording_issues.get(id).cloned().or_else(|| {
        plan::saved_issue(&s.tools.settings, descriptors, &capture_owners(s), &s.tools.inactive_shortcuts, d).map(|i| issue_message(&i))
    });
    let current = plan::shortcut(&s.tools.settings, d).and_then(shortcut_of);
    let fresh = ShortcutRecorderState::new(current.clone());
    let state = s.tools.recorders.get(id).filter(|r| r.is_recording() || r.shortcut() == current.as_ref()).unwrap_or(&fresh);
    let title = tr(d.title);
    let recorder = ShortcutRecorder::new(format!("tool-shortcut-{id}"), state, move |s: &mut Clicke| recorder_state(s, id))
        .label(title.clone())
        .width(150.0)
        .on_change(move |s: &mut Clicke, shortcut: Option<&Shortcut>, tx: &mut Tx| record(s, id, shortcut, tx))
        .error_message(|error, _| match error {
            ShortcutError::Backend(message) => message.clone(),
            other => other.to_string(),
        })
        .build(&p.k);
    let mut details = col()
        .grow(1.0)
        .shrink()
        .gap(2.0)
        .child(text(title).font(form::BODY).color(p.label))
        .child(text(tr(d.summary)).font(form::SUBTITLE).color(p.secondary).wrap());
    if d.surfaces.contains(ToolSurfaces::MENU_BAR) {
        details = details.child(placement_picker(s, d, p));
    }
    let main = row()
        .w_full()
        .gap(10.0)
        .child(el().w(20.0).h(18.0).center().child(icon(glyphs::for_symbol(d.symbol), 16.0).color(p.icon_muted)).a11y_hidden())
        .child(details)
        .child(recorder);
    col()
        .key(format!("tool-row-{id}"))
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(8.0)
        .child(main)
        .children(issue.map(|message| {
            row()
                .pl(30.0)
                .gap(6.0)
                .items_start()
                .child(el().pt(1.5).child(form::warning_glyph(p, 13.0)))
                .child(text(message).font(form::CALLOUT).color(p.secondary).wrap().grow(1.0).shrink())
        }))
}

/// "Menu bar: [Show in More Tools ⌄]", a native pop-up menu.
fn placement_picker(s: &Clicke, d: &ToolDescriptor, p: &Paint) -> El {
    let id = d.id;
    let key = format!("tool-placement-{id}");
    let current = placement(&s.tools.settings, d);
    let anchor = key.clone();
    let picker = Button::new(placement_title(current))
        .control_size(ControlSize::Mini)
        .variant(ButtonVariant::Ghost)
        .trailing_with(|ink| icon(&rune_theme_opencode::icons::CHEVRON_DOWN, 12.0).color(ink).ml(-2.0))
        .on_press(move |s: &mut Clicke, tx: &mut Tx| {
            let Some(d) = registry::descriptor(id) else { return };
            let options = placement_options(&d).iter().map(|p| (placement_id(*p), placement_title(*p)));
            let menu = PopupMenu::picker(options, placement_id(placement(&s.tools.settings, &d)));
            tx.popup_menu(menu, anchor.clone(), move |s: &mut Clicke, picked: Option<&str>, tx: &mut Tx| {
                let Some(new) = picked.and_then(placement_from_id) else { return };
                let Some(d) = registry::descriptor(id) else { return };
                let mut settings = s.tools.settings.clone();
                plan::set_menu_placement(&mut settings, &registry::descriptors(), &d, new);
                super::set_settings(s, settings, tx);
            });
        })
        .build(&p.k)
        .has_popup(rune::HasPopup::Menu)
        .help(tr("Menu bar"))
        .key(key);
    row()
        .pt(4.0)
        .gap(4.0)
        .center_y()
        .child(text(tr("Menu bar")).font(form::SUBTITLE).color(p.faint).a11y_hidden())
        .child(picker)
}

fn placement_title(p: MenuPlacement) -> String {
    tr(match p {
        MenuPlacement::TopLevel => "Show at Top Level",
        MenuPlacement::MoreTools => "Show in More Tools",
        MenuPlacement::Hidden => "Don’t Show",
    })
}

fn placement_id(p: MenuPlacement) -> &'static str {
    match p {
        MenuPlacement::TopLevel => "topLevel",
        MenuPlacement::MoreTools => "moreTools",
        MenuPlacement::Hidden => "hidden",
    }
}

fn placement_from_id(id: &str) -> Option<MenuPlacement> {
    [MenuPlacement::TopLevel, MenuPlacement::MoreTools, MenuPlacement::Hidden].into_iter().find(|p| placement_id(*p) == id)
}

fn recorder_state<'a>(s: &'a mut Clicke, id: &'static str) -> &'a mut ShortcutRecorderState {
    let current = registry::descriptor(id).and_then(|d| plan::shortcut(&s.tools.settings, &d)).and_then(shortcut_of);
    let state = s.tools.recorders.entry(id).or_insert_with(|| ShortcutRecorderState::new(current.clone()));
    // Settings changed elsewhere (Restore Defaults, a conflict): start from what's saved.
    if !state.is_recording() && state.shortcut() != current.as_ref() {
        *state = ShortcutRecorderState::new(current);
    }
    state
}

/// Saves a recorded shortcut (or clears it); a refusal keeps the old one and says why.
fn record(s: &mut Clicke, id: &'static str, shortcut: Option<&Shortcut>, tx: &mut Tx) -> Result<(), ShortcutError> {
    let Some(d) = registry::descriptor(id) else { return Err(ShortcutError::UnknownId) };
    let descriptors = registry::descriptors();
    let mut settings = s.tools.settings.clone();
    s.tools.recording_issues.remove(id);
    let Some(shortcut) = shortcut else {
        plan::clear(&mut settings, &d);
        super::set_settings(s, settings, tx);
        return Ok(());
    };
    let Some(hotkey) = hotkey_of(shortcut) else {
        let message = trf("%@ can’t be used. Include ⌘, ⌥ or ⌃, or use a function key.", &[&shortcut.menu_display()]);
        s.tools.recording_issues.insert(id, message.clone());
        return Err(ShortcutError::Backend(message));
    };
    match plan::record(&mut settings, &descriptors, &capture_owners(s), &d, hotkey) {
        Recording::Saved => {
            super::set_settings(s, settings, tx);
            // Registered by `set_settings`; one taken by another app shows its issue.
            if s.tools.inactive_shortcuts.contains(&id) {
                let message = issue_message(&ShortcutIssue::Unavailable(hotkey));
                s.tools.recording_issues.insert(id, message);
            }
            Ok(())
        }
        Recording::Unchanged => Ok(()),
        Recording::Refused(issue) => {
            let message = issue_message(&issue);
            s.tools.recording_issues.insert(id, message.clone());
            Err(ShortcutError::Backend(message))
        }
    }
}

fn issue_message(issue: &ShortcutIssue) -> String {
    let shown = |h: &Hotkey| h.display(None);
    match issue {
        ShortcutIssue::Invalid(h) => trf("%@ can’t be used. Include ⌘, ⌥ or ⌃, or use a function key.", &[&shown(h)]),
        ShortcutIssue::Conflict(h, other) => trf("%@ is already used for “%@”.", &[&shown(h), other]),
        ShortcutIssue::Unavailable(h) => trf("%@ is used by another app. Choose a different shortcut.", &[&shown(h)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placements_round_trip_through_menu_ids() {
        for p in [MenuPlacement::TopLevel, MenuPlacement::MoreTools, MenuPlacement::Hidden] {
            assert_eq!(placement_from_id(placement_id(p)), Some(p));
        }
        assert_eq!(placement_from_id("pinned"), None);
    }
}
