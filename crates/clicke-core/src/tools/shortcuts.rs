//! The tools' global shortcuts: which ones get registered (HotkeyPlan) and the rules of their
//! Settings rows (ToolsSettingsModel): record, clear, conflicts, defaults.
//!
//! Captures come first: their shortcuts are registered before any tool's. A shortcut shared by
//! two tools (older settings) works for the first one in menu order.

use super::ToolDescriptor;
use super::menu::default_pins;
use crate::hotkey::Hotkey;
use crate::tool_settings::ToolSettings;

/// A shortcut and what it's used for ("Capture Area", localized).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutOwner {
    pub title: String,
    pub hotkey: Hotkey,
}

/// What's wrong with a shortcut. Conflicts carry the owner's title: a capture's (localized by the
/// caller) or a tool's (English source, pass it through `tr()`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShortcutIssue {
    /// Not usable as a global shortcut (needs ⌘, ⌥ or ⌃, unless it's a function key).
    Invalid(Hotkey),
    /// Already assigned to another capture or tool.
    Conflict(Hotkey, String),
    /// Saved, but not active: another app already uses it.
    Unavailable(Hotkey),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Recording {
    Saved,
    /// The tool already had this shortcut.
    Unchanged,
    Refused(ShortcutIssue),
}

/// The shortcut in effect for a tool (its default unless the user changed or removed it).
pub fn shortcut(settings: &ToolSettings, descriptor: &ToolDescriptor) -> Option<Hotkey> { settings.hotkey(descriptor.id, descriptor.default_hotkey) }

/// The tools' shortcuts to register, in menu order, and the tools left without theirs because a
/// capture or an earlier tool has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShortcutPlan {
    pub tools: Vec<(&'static str, Hotkey)>,
    pub duplicate_tools: Vec<&'static str>,
}

impl ShortcutPlan {
    pub fn new(captures: &[ShortcutOwner], settings: &ToolSettings, descriptors: &[ToolDescriptor]) -> ShortcutPlan {
        let mut plan = ShortcutPlan::default();
        for descriptor in descriptors {
            let Some(hotkey) = shortcut(settings, descriptor) else { continue };
            if !hotkey.is_valid_global_shortcut() {
                continue;
            }
            if captures.iter().any(|c| c.hotkey == hotkey) || plan.tools.iter().any(|(_, h)| *h == hotkey) {
                plan.duplicate_tools.push(descriptor.id);
            } else {
                plan.tools.push((descriptor.id, hotkey));
            }
        }
        plan
    }

    pub fn hotkey(&self, id: &str) -> Option<Hotkey> { self.tools.iter().find(|(t, _)| *t == id).map(|(_, h)| *h) }
}

/// The capture or tool already using `hotkey` (captures first: they're registered first).
pub fn owner(settings: &ToolSettings, descriptors: &[ToolDescriptor], captures: &[ShortcutOwner], hotkey: Hotkey, excluding: Option<&str>) -> Option<String> {
    if let Some(capture) = captures.iter().find(|c| c.hotkey == hotkey) {
        return Some(capture.title.clone());
    }
    tool_using(settings, descriptors, hotkey, excluding).map(str::to_string)
}

/// The title of the tool using `hotkey`.
pub fn tool_using(settings: &ToolSettings, descriptors: &[ToolDescriptor], hotkey: Hotkey, excluding: Option<&str>) -> Option<&'static str> {
    descriptors.iter().find(|d| Some(d.id) != excluding && shortcut(settings, d) == Some(hotkey)).map(|d| d.title)
}

/// Saves `hotkey` for `descriptor` unless a capture or another tool has it.
pub fn record(settings: &mut ToolSettings, descriptors: &[ToolDescriptor], captures: &[ShortcutOwner], descriptor: &ToolDescriptor, hotkey: Hotkey) -> Recording {
    if shortcut(settings, descriptor) == Some(hotkey) {
        return Recording::Unchanged;
    }
    if let Some(owner) = owner(settings, descriptors, captures, hotkey, Some(descriptor.id)) {
        return Recording::Refused(ShortcutIssue::Conflict(hotkey, owner));
    }
    let key = descriptor.id.to_string();
    if Some(hotkey) == descriptor.default_hotkey {
        settings.hotkeys.remove(&key);
    } else {
        settings.hotkeys.insert(key.clone(), hotkey);
    }
    settings.disabled_hotkeys.remove(&key);
    Recording::Saved
}

/// Removes a tool's shortcut: a default one is turned off, a custom one forgotten.
pub fn clear(settings: &mut ToolSettings, descriptor: &ToolDescriptor) {
    let key = descriptor.id.to_string();
    settings.hotkeys.remove(&key);
    if descriptor.default_hotkey.is_some() {
        settings.disabled_hotkeys.insert(key);
    } else {
        settings.disabled_hotkeys.remove(&key);
    }
}

/// Whether every tool of this build has its default shortcut and its default place in the status
/// menu (nothing for "Restore Defaults" to do).
pub fn uses_defaults(settings: &ToolSettings, descriptors: &[ToolDescriptor]) -> bool {
    descriptors.iter().all(|d| {
        !settings.hotkeys.contains_key(d.id)
            && !settings.disabled_hotkeys.contains(d.id)
            && !settings.hidden_from_menu_bar.contains(d.id)
            && settings.is_pinned(d.id, d.pinned_by_default) == d.pinned_by_default
    })
}

/// Gives every tool of this build its default shortcut and place in the status menu. The settings
/// of tools that aren't in this build are kept.
pub fn restore_defaults(settings: &mut ToolSettings, descriptors: &[ToolDescriptor]) {
    for d in descriptors {
        settings.hotkeys.remove(d.id);
        settings.disabled_hotkeys.remove(d.id);
    }
    let ids: Vec<&str> = descriptors.iter().map(|d| d.id).collect();
    settings.restore_menu_placements(&ids);
}

/// Moves a tool in the status menu (see `ToolSettings::set_menu_placement`).
pub fn set_menu_placement(settings: &mut ToolSettings, descriptors: &[ToolDescriptor], descriptor: &ToolDescriptor, placement: crate::tool_settings::MenuPlacement) {
    settings.set_menu_placement(placement, descriptor.id, &default_pins(descriptors));
}

/// What's wrong with a tool's saved shortcut, if anything. `inactive` lists the tools whose
/// shortcut couldn't be registered (duplicates of the plan, refused by macOS).
pub fn saved_issue(settings: &ToolSettings, descriptors: &[ToolDescriptor], captures: &[ShortcutOwner], inactive: &[&str], descriptor: &ToolDescriptor) -> Option<ShortcutIssue> {
    let hotkey = shortcut(settings, descriptor)?;
    if !hotkey.is_valid_global_shortcut() {
        return Some(ShortcutIssue::Invalid(hotkey));
    }
    if !inactive.contains(&descriptor.id) {
        return None;
    }
    if let Some(capture) = captures.iter().find(|c| c.hotkey == hotkey) {
        return Some(ShortcutIssue::Conflict(hotkey, capture.title.clone()));
    }
    // A duplicated shortcut works for the first tool.
    let earlier = descriptors.iter().take_while(|d| d.id != descriptor.id);
    if let Some(other) = earlier.into_iter().find(|d| shortcut(settings, d) == Some(hotkey)) {
        return Some(ShortcutIssue::Conflict(hotkey, other.title.to_string()));
    }
    Some(ShortcutIssue::Unavailable(hotkey))
}

#[cfg(test)]
#[path = "shortcuts_tests.rs"]
mod tests;
