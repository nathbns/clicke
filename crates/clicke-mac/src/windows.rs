//! The on-screen windows (`CGWindowListCopyWindowInfo`), for picking a window while selecting
//! and for knowing when Clické's own menus have closed.

use clicke_core::selection::windows::{self, WindowCandidate, WindowInfo, level};
use clicke_core::selection::{DisplayGeometry, Rect};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_graphics::{CGWindowListCopyWindowInfo, CGWindowListOption};

use crate::{displays, workspace};

type Entry = CFDictionary<CFString, CFType>;

fn number(entry: &Entry, key: &str) -> Option<f64> {
    entry.get(&CFString::from_str(key))?.downcast_ref::<CFNumber>()?.as_f64()
}

fn string(entry: &Entry, key: &str) -> Option<String> {
    Some(entry.get(&CFString::from_str(key))?.downcast_ref::<CFString>()?.to_string())
}

fn bounds(entry: &Entry) -> Option<Rect> {
    let value = entry.get(&CFString::from_str("kCGWindowBounds"))?;
    let dictionary = value.downcast_ref::<CFDictionary>()?;
    // SAFETY: the window list's bounds are a dictionary of CFNumbers keyed by CFStrings
    // (`X`, `Y`, `Width`, `Height`); every value read is still type-checked by `downcast_ref`.
    let dictionary: &Entry = unsafe { dictionary.cast_unchecked() };
    Some(Rect::new(number(dictionary, "X")?, number(dictionary, "Y")?, number(dictionary, "Width")?, number(dictionary, "Height")?))
}

/// The on-screen windows right now (about 5 ms), front to back, in Quartz coordinates.
pub fn on_screen() -> Vec<WindowInfo> {
    listed().into_iter().map(|(info, _)| info).collect()
}

/// The window list, with whether each window is left out of screen sharing and captures
/// (`kCGWindowSharingState` none: Clické's overlays).
fn listed() -> Vec<(WindowInfo, bool)> {
    let options = CGWindowListOption(CGWindowListOption::OptionOnScreenOnly.0 | CGWindowListOption::ExcludeDesktopElements.0);
    let Some(list) = CGWindowListCopyWindowInfo(options, 0) else { return Vec::new() };
    // SAFETY: `CGWindowListCopyWindowInfo` returns an array of dictionaries keyed by CFStrings;
    // every value read is still type-checked by `downcast_ref`.
    let list: CFRetained<CFArray<Entry>> = unsafe { CFRetained::cast_unchecked(list) };
    list.iter()
        .filter_map(|entry| {
            let info = WindowInfo {
                window_id: number(&entry, "kCGWindowNumber")? as u32,
                layer: number(&entry, "kCGWindowLayer")? as i64,
                owner_pid: number(&entry, "kCGWindowOwnerPID")? as i32,
                bounds: bounds(&entry)?,
                alpha: number(&entry, "kCGWindowAlpha").unwrap_or(1.0),
                owner_name: string(&entry, "kCGWindowOwnerName").unwrap_or_default(),
            };
            Some((info, number(&entry, "kCGWindowSharingState") == Some(0.0)))
        })
        .collect()
}

/// The windows the selection can pick, front to back (AppKit coordinates). Clické's own
/// document windows (the editor, Settings) can be picked; its overlays (left out of captures,
/// or floating above the normal level) and `excluded` can't.
pub fn candidates(displays: &[DisplayGeometry], excluded: &[u32]) -> Vec<WindowCandidate> {
    let own = workspace::own_pid();
    let info: Vec<WindowInfo> = listed()
        .into_iter()
        .filter(|(w, unshared)| !(w.owner_pid == own && (*unshared || (w.layer != 0 && w.layer != level::STATUS))))
        .map(|(w, _)| w)
        .collect();
    let mut policies = std::collections::HashMap::new();
    windows::candidates(&info, excluded, None, displays::primary_height(), displays, |pid| {
        // Clické's own windows are regular windows even while it's a menu-bar app.
        pid != own && *policies.entry(pid).or_insert_with(|| workspace::is_background_app(pid))
    })
}

/// Whether one of Clické's menus (the status menu) is still on screen: a capture started from
/// it waits until it has faded out.
pub fn own_menu_open() -> bool {
    let own = workspace::own_pid();
    on_screen().iter().any(|w| w.owner_pid == own && w.layer == level::POP_UP_MENU)
}

/// Waits (up to 400 ms) until Clické's menus have closed. Off the main thread, or the menu
/// can't close.
pub fn wait_until_menus_closed() {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(400);
    while own_menu_open() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
}

/// Clické's overlays on screen (its windows left out of captures: previews, the island,
/// toasts…), to leave out explicitly: not every capture path honors a window's sharing type.
pub fn own_overlays() -> Vec<u32> {
    let own = workspace::own_pid();
    listed().into_iter().filter(|(w, unshared)| w.owner_pid == own && *unshared).map(|(w, _)| w.window_id).collect()
}
