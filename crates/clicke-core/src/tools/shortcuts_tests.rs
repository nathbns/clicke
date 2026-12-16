use super::*;
use crate::hotkey::flags;
use crate::tool_settings::MenuPlacement;
use crate::tools::{ToolCategory, ToolSurfaces};

const OPTION_SHIFT: u64 = flags::OPTION | flags::SHIFT;
// Carbon virtual key codes.
const K1: u16 = 0x12;
const K4: u16 = 0x15;
const KI: u16 = 0x22;
const KQ: u16 = 0x0C;
const KB: u16 = 0x0B;
const KT: u16 = 0x11;

fn hk(key: u16) -> Hotkey { Hotkey::new(key, OPTION_SHIFT) }

fn capture_text() -> ToolDescriptor {
    ToolDescriptor { default_hotkey: Some(hk(K1)), ..ToolDescriptor::new("text.copy", "Capture Text", "Copies the text of an area", "text.viewfinder", ToolCategory::Text) }
}
fn scan_codes() -> ToolDescriptor {
    ToolDescriptor { sort_order: 3, ..ToolDescriptor::new("text.scanCodes", "Scan QR Code", "Reads QR codes and barcodes", "qrcode.viewfinder", ToolCategory::Text) }
}
fn translate() -> ToolDescriptor {
    ToolDescriptor {
        surfaces: ToolSurfaces::EDITOR.union(ToolSurfaces::PREVIEW),
        sort_order: 5,
        ..ToolDescriptor::new("text.translate", "Translate Area…", "Translates the text of an area", "translate", ToolCategory::Text)
    }
}
fn other_tool() -> ToolDescriptor {
    ToolDescriptor { default_hotkey: Some(hk(KI)), ..ToolDescriptor::new("test.paidTool", "Paid Tool", "Needs a license", "star", ToolCategory::Privacy) }
}
fn tools() -> Vec<ToolDescriptor> { vec![capture_text(), scan_codes(), translate(), other_tool()] }
fn captures() -> Vec<ShortcutOwner> { vec![ShortcutOwner { title: "Capture Area".into(), hotkey: hk(K4) }] }

#[test]
fn tools_use_their_default_shortcut() {
    let s = ToolSettings::default();
    assert_eq!(shortcut(&s, &capture_text()), Some(hk(K1)));
    assert_eq!(shortcut(&s, &scan_codes()), None);
    assert!(uses_defaults(&s, &tools()));
}

#[test]
fn recording_saves_the_shortcut() {
    let mut s = ToolSettings::default();
    assert_eq!(record(&mut s, &tools(), &captures(), &scan_codes(), hk(KQ)), Recording::Saved);
    assert_eq!(s.hotkeys.get("text.scanCodes"), Some(&hk(KQ)));
    assert!(!uses_defaults(&s, &tools()));
    assert_eq!(record(&mut s, &tools(), &captures(), &scan_codes(), hk(KQ)), Recording::Unchanged);
}

#[test]
fn recording_the_default_again_forgets_the_custom_shortcut() {
    let mut s = ToolSettings::default();
    record(&mut s, &tools(), &captures(), &capture_text(), hk(KQ));
    assert_eq!(record(&mut s, &tools(), &captures(), &capture_text(), hk(K1)), Recording::Saved);
    assert!(s.hotkeys.is_empty());
    assert!(uses_defaults(&s, &tools()));
}

#[test]
fn capture_and_tool_shortcuts_cant_be_reused() {
    let mut s = ToolSettings::default();
    assert_eq!(
        record(&mut s, &tools(), &captures(), &scan_codes(), hk(K4)),
        Recording::Refused(ShortcutIssue::Conflict(hk(K4), "Capture Area".into()))
    );
    assert_eq!(record(&mut s, &tools(), &captures(), &scan_codes(), hk(KI)), Recording::Refused(ShortcutIssue::Conflict(hk(KI), "Paid Tool".into())));
    assert_eq!(s, ToolSettings::default());
    assert_eq!(tool_using(&s, &tools(), hk(KI), None), Some("Paid Tool"));
    assert_eq!(tool_using(&s, &tools(), hk(KI), Some("test.paidTool")), None);
}

#[test]
fn clearing_a_default_shortcut_turns_it_off() {
    let mut s = ToolSettings::default();
    clear(&mut s, &other_tool());
    assert_eq!(shortcut(&s, &other_tool()), None);
    assert!(s.disabled_hotkeys.contains("test.paidTool"));
    // Recording again turns it back on.
    assert_eq!(record(&mut s, &tools(), &captures(), &other_tool(), hk(KI)), Recording::Saved);
    assert!(s.disabled_hotkeys.is_empty());
}

#[test]
fn clearing_a_custom_shortcut_removes_it() {
    let mut s = ToolSettings::default();
    record(&mut s, &tools(), &captures(), &scan_codes(), hk(KQ));
    clear(&mut s, &scan_codes());
    assert!(s.hotkeys.is_empty());
    assert!(s.disabled_hotkeys.is_empty());
}

#[test]
fn restoring_defaults_keeps_settings_of_tools_not_in_this_build() {
    let mut s = ToolSettings::default();
    s.hotkeys.insert("test.otherBuildTool".into(), hk(KB));
    assert!(uses_defaults(&s, &tools()));
    record(&mut s, &tools(), &captures(), &scan_codes(), hk(KQ));
    clear(&mut s, &other_tool());
    restore_defaults(&mut s, &tools());
    assert_eq!(s.hotkeys.len(), 1);
    assert_eq!(s.hotkeys.get("test.otherBuildTool"), Some(&hk(KB)));
    assert!(s.disabled_hotkeys.is_empty());
    assert!(uses_defaults(&s, &tools()));
}

#[test]
fn restoring_defaults_puts_tools_back_in_the_menu_bar() {
    let mut s = ToolSettings::default();
    set_menu_placement(&mut s, &tools(), &scan_codes(), MenuPlacement::Hidden);
    set_menu_placement(&mut s, &tools(), &capture_text(), MenuPlacement::TopLevel);
    assert!(!uses_defaults(&s, &tools()));
    restore_defaults(&mut s, &tools());
    assert_eq!(s.pinned_tools, None);
    assert!(s.hidden_from_menu_bar.is_empty());
    assert!(uses_defaults(&s, &tools()));
}

#[test]
fn saved_shortcut_issues_are_reported() {
    let mut s = ToolSettings::default();
    // A duplicate from older settings: only the first tool gets it.
    s.hotkeys.insert("text.scanCodes".into(), hk(K1));
    // Not usable as a global shortcut.
    s.hotkeys.insert("text.translate".into(), Hotkey::new(KT, flags::SHIFT));
    let inactive = ["text.scanCodes", "text.translate", "test.paidTool"];
    let issue = |d: &ToolDescriptor, inactive: &[&str]| saved_issue(&s, &tools(), &captures(), inactive, d);
    assert_eq!(issue(&capture_text(), &inactive), None);
    assert_eq!(issue(&scan_codes(), &inactive), Some(ShortcutIssue::Conflict(hk(K1), "Capture Text".into())));
    assert_eq!(issue(&translate(), &inactive), Some(ShortcutIssue::Invalid(Hotkey::new(KT, flags::SHIFT))));
    assert_eq!(issue(&other_tool(), &inactive), Some(ShortcutIssue::Unavailable(hk(KI))));
    // Active shortcuts have no issue; an invalid one never works.
    assert_eq!(issue(&scan_codes(), &["text.translate"]), None);
    assert_eq!(issue(&other_tool(), &["text.translate"]), None);
    assert_eq!(issue(&translate(), &[]), Some(ShortcutIssue::Invalid(Hotkey::new(KT, flags::SHIFT))));
}

#[test]
fn tools_use_their_default_unless_changed_or_removed() {
    let with_default = ToolDescriptor { default_hotkey: Some(hk(K1)), ..ToolDescriptor::new("a", "A", "", "star", ToolCategory::Text) };
    let changed = ToolDescriptor { default_hotkey: Some(hk(K1)), ..ToolDescriptor::new("b", "B", "", "star", ToolCategory::Text) };
    let removed = ToolDescriptor { default_hotkey: Some(hk(KI)), ..ToolDescriptor::new("c", "C", "", "star", ToolCategory::Text) };
    let none = ToolDescriptor::new("d", "D", "", "star", ToolCategory::Text);
    let mut s = ToolSettings::default();
    let custom = Hotkey::new(KB, flags::CONTROL | flags::OPTION);
    s.hotkeys.insert("b".into(), custom);
    s.disabled_hotkeys.insert("c".into());
    let plan = ShortcutPlan::new(&captures(), &s, &[with_default, changed, removed, none]);
    assert_eq!(plan.hotkey("a"), Some(hk(K1)));
    assert_eq!(plan.hotkey("b"), Some(custom));
    assert_eq!(plan.hotkey("c"), None);
    assert_eq!(plan.hotkey("d"), None);
    assert!(plan.duplicate_tools.is_empty());
}

#[test]
fn a_tool_cant_take_another_actions_shortcut() {
    let same_as_capture = ToolDescriptor { default_hotkey: Some(hk(K4)), ..ToolDescriptor::new("a", "A", "", "star", ToolCategory::Text) };
    let first = ToolDescriptor { default_hotkey: Some(hk(K1)), ..ToolDescriptor::new("b", "B", "", "star", ToolCategory::Text) };
    let same_as_first = ToolDescriptor { default_hotkey: Some(hk(K1)), ..ToolDescriptor::new("c", "C", "", "star", ToolCategory::Text) };
    let plan = ShortcutPlan::new(&captures(), &ToolSettings::default(), &[same_as_capture, first, same_as_first]);
    assert_eq!(plan.hotkey("a"), None);
    assert_eq!(plan.hotkey("b"), Some(hk(K1)));
    assert_eq!(plan.hotkey("c"), None);
    assert_eq!(plan.duplicate_tools, ["a", "c"]);
}
