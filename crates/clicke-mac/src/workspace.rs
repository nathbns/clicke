//! The apps around Clické and the Finder: which app is in front, handing activation over and
//! back (`FocusReturn`), revealing files, accessibility display options, the local time.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSArray, NSFileManager, NSString, NSURL};

/// This process.
pub fn own_pid() -> i32 {
    std::process::id() as i32
}

/// The frontmost app's bundle identifier.
pub fn frontmost_bundle_id() -> Option<String> {
    NSWorkspace::sharedWorkspace().frontmostApplication()?.bundleIdentifier().map(|s| s.to_string())
}

/// The frontmost app's process identifier.
pub fn frontmost_pid() -> Option<i32> {
    NSWorkspace::sharedWorkspace().frontmostApplication().map(|a| a.processIdentifier())
}

/// Whether Clické is the frontmost app (only then can it change the cursor).
pub fn is_frontmost() -> bool {
    frontmost_pid() == Some(own_pid())
}

/// The frontmost app if it isn't Clické: record it before activating Clické.
pub fn frontmost_other_app() -> Option<i32> {
    frontmost_pid().filter(|pid| *pid != own_pid())
}

/// Activates Clické, handed over by the app the user is in (`previous`): a plain activation
/// from a shortcut is refused by cooperative activation. Main thread.
pub fn activate_from(previous: Option<i32>) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    if let Some(app) = previous.and_then(NSRunningApplication::runningApplicationWithProcessIdentifier) {
        NSRunningApplication::currentApplication().activateFromApplication_options(&app, NSApplicationActivationOptions::empty());
    } else {
        NSApplication::sharedApplication(mtm).activate();
    }
}

/// Gives the keyboard back to `pid` (the app the user was in), unless it's Clické, it quit or
/// it's already in front. Main thread.
pub fn reactivate(pid: i32) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    if pid == own_pid() || frontmost_pid() == Some(pid) {
        return;
    }
    let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else { return };
    if app.isTerminated() {
        return;
    }
    NSApplication::sharedApplication(mtm).yieldActivationToApplication(&app);
    app.activateWithOptions(NSApplicationActivationOptions::empty());
}

/// Whether `pid` isn't a regular app (a menu-bar utility, an agent).
pub fn is_background_app(pid: i32) -> bool {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        .is_none_or(|app| app.activationPolicy() != objc2_app_kit::NSApplicationActivationPolicy::Regular)
}

/// Shows `path` selected in a Finder window.
pub fn reveal_in_finder(path: &std::path::Path) {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[url]));
}

/// Opens `url` (a web page, a System Settings pane…). `false` if nothing opened it.
pub fn open_url(url: &str) -> bool {
    NSURL::URLWithString(&NSString::from_str(url)).is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url))
}

/// The user's Desktop folder.
pub fn desktop_path() -> String {
    let home = NSFileManager::defaultManager().homeDirectoryForCurrentUser();
    let home = home.path().map(|p| p.to_string()).unwrap_or_else(|| std::env::var("HOME").unwrap_or_default());
    format!("{}/Desktop", home.trim_end_matches('/'))
}

/// The name the Finder shows for `path` (localized, without a hidden extension).
pub fn display_name(path: &str) -> String {
    NSFileManager::defaultManager().displayNameAtPath(&NSString::from_str(path)).to_string()
}

/// Reduce Motion is on (System Settings ▸ Accessibility ▸ Display).
pub fn reduce_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// Increase Contrast is on.
pub fn increase_contrast() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldIncreaseContrast()
}

/// The local date and time now: `(year, month, day, hour, minute, second)`.
pub fn local_now() -> (i32, u32, u32, u32, u32, u32) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as libc::time_t;
    // SAFETY: `tm` is plain data, zeroed then filled by `localtime_r`, which reads `now` and
    // writes only `tm` (reentrant).
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        tm
    };
    (tm.tm_year + 1900, (tm.tm_mon + 1) as u32, tm.tm_mday as u32, tm.tm_hour as u32, tm.tm_min as u32, tm.tm_sec as u32)
}
