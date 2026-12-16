//! Small system services Settings, the welcome guide and alerts need: the Screen Recording
//! permission, the alert beep, sounds, bringing Clické to the front, and the shortcuts enabled in
//! System Settings > Keyboard > Keyboard Shortcuts.

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::NonNull;

use clicke_core::hotkey::Hotkey;
use clicke_core::reserved_shortcuts::modifiers_from_carbon;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::msg_send;
use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect};
use objc2_foundation::NSString;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    fn NSBeep();
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn CopySymbolicHotKeys(out: *mut *const c_void) -> i32;
}

/// Asked once already ("ScreenRecordingAccessRequested", as the Swift app).
const ASKED_KEY: &str = "ScreenRecordingAccessRequested";

/// The Screen & System Audio Recording pane of System Settings.
pub const SCREEN_RECORDING_SETTINGS_URL: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

/// Whether Clické may capture the screen. Doesn't ask.
pub fn has_screen_recording_access() -> bool {
    // SAFETY: no arguments; CoreGraphics reads the TCC state.
    unsafe { CGPreflightScreenCaptureAccess() }
}

/// The single entry point for asking for Screen Recording access. The first time, only the
/// system prompt appears; afterwards (macOS never asks again) it returns `true` so the caller
/// opens [`SCREEN_RECORDING_SETTINGS_URL`].
pub fn request_screen_recording_access() -> bool {
    let already_asked = crate::prefs::bool(ASKED_KEY).unwrap_or(false);
    crate::prefs::set_bool(ASKED_KEY, true);
    // SAFETY: no arguments. Also adds Clické to the list in System Settings.
    let granted = unsafe { CGRequestScreenCaptureAccess() };
    !granted && already_asked
}

/// The alert sound (a refused shortcut).
pub fn beep() {
    // SAFETY: no arguments; plays the user's alert sound.
    unsafe { NSBeep() }
}

thread_local! {
    /// The sound playing (an `NSSound` plays asynchronously while retained).
    static PLAYING: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
}

/// Plays the sound file at `path` at `volume` (0–1), stopping the one playing. Main thread.
pub fn play_sound(path: &str, volume: f64) {
    let Some(class) = AnyClass::get(c"NSSound") else { return };
    let path = NSString::from_str(path);
    // SAFETY: `+alloc` then `-initWithContentsOfFile:byReference:` (NSString, BOOL) returns a
    // retained NSSound or nil; `-setVolume:` takes a float; `-play`/`-stop` return BOOL.
    unsafe {
        let allocated: Allocated<AnyObject> = msg_send![class, alloc];
        let sound: Option<Retained<AnyObject>> = msg_send![allocated, initWithContentsOfFile: &*path, byReference: true];
        let Some(sound) = sound else { return };
        let _: () = msg_send![&*sound, setVolume: volume.clamp(0.0, 1.0) as f32];
        PLAYING.with(|playing| {
            if let Some(previous) = playing.borrow_mut().take() {
                let _: bool = msg_send![&*previous, stop];
            }
            let _: bool = msg_send![&*sound, play];
            *playing.borrow_mut() = Some(sound);
        });
    }
}

/// Brings Clické in front of the other apps (it may run without a Dock icon). Main thread.
pub fn activate_app() {
    let Some(class) = AnyClass::get(c"NSApplication") else { return };
    // SAFETY: `+sharedApplication` returns the app object; `-activateIgnoringOtherApps:` takes a
    // BOOL and works on every supported macOS.
    unsafe {
        let app: Retained<AnyObject> = msg_send![class, sharedApplication];
        let _: () = msg_send![&*app, activateIgnoringOtherApps: true];
    }
}

/// Whether Reduce Motion is on (System Settings ▸ Accessibility ▸ Display).
pub fn reduces_motion() -> bool {
    let Some(class) = AnyClass::get(c"NSWorkspace") else { return false };
    // SAFETY: `+sharedWorkspace` returns the workspace; `accessibilityDisplayShouldReduceMotion`
    // returns a BOOL (macOS 10.12+).
    unsafe {
        let workspace: Retained<AnyObject> = msg_send![class, sharedWorkspace];
        msg_send![&*workspace, accessibilityDisplayShouldReduceMotion]
    }
}

/// The height of the menu bar (and notch) at the top of the screen under the pointer, in
/// points: how far a toast sits below the top of the display. Main thread.
pub fn top_inset_under_pointer() -> Option<f64> {
    let (event, screen) = (AnyClass::get(c"NSEvent")?, AnyClass::get(c"NSScreen")?);
    // SAFETY: `+[NSEvent mouseLocation]` returns an NSPoint; `+[NSScreen screens]` an NSArray of
    // NSScreen whose `frame` / `visibleFrame` return NSRects (CGRect layout).
    unsafe {
        let pointer: CGPoint = msg_send![event, mouseLocation];
        let screens: Retained<AnyObject> = msg_send![screen, screens];
        let count: usize = msg_send![&*screens, count];
        let mut fallback = None;
        for index in 0..count {
            let screen: Retained<AnyObject> = msg_send![&*screens, objectAtIndex: index];
            let frame: CGRect = msg_send![&*screen, frame];
            let visible: CGRect = msg_send![&*screen, visibleFrame];
            let inset = (frame.origin.y + frame.size.height) - (visible.origin.y + visible.size.height);
            if index == 0 {
                fallback = Some(inset);
            }
            let inside = pointer.x >= frame.origin.x && pointer.x <= frame.origin.x + frame.size.width
                && pointer.y >= frame.origin.y && pointer.y <= frame.origin.y + frame.size.height;
            if inside {
                return Some(inset);
            }
        }
        fallback
    }
}

/// Whether a display has a notch (`safeAreaInsets.top > 0` on some screen): its
/// `auxiliaryTopLeftArea` is the menu bar part left of the notch, empty elsewhere.
pub fn has_notch() -> bool {
    let Some(screen) = AnyClass::get(c"NSScreen") else { return false };
    // SAFETY: `+[NSScreen screens]` returns an NSArray of NSScreen; `auxiliaryTopLeftArea`
    // (macOS 12+) returns an NSRect (CGRect layout), zero-sized without a notch.
    unsafe {
        let screens: Retained<AnyObject> = msg_send![screen, screens];
        let count: usize = msg_send![&*screens, count];
        (0..count).any(|index| {
            let screen: Retained<AnyObject> = msg_send![&*screens, objectAtIndex: index];
            let area: CGRect = msg_send![&*screen, auxiliaryTopLeftArea];
            area.size.width > 0.0 && area.size.height > 0.0
        })
    }
}

/// The bundle's `CFBundleShortVersionString` ("4.0"), `None` for a bare executable.
pub fn short_version() -> Option<String> {
    let bundle = objc2_foundation::NSBundle::mainBundle();
    let value = bundle.objectForInfoDictionaryKey(&NSString::from_str("CFBundleShortVersionString"))?;
    value.downcast::<NSString>().ok().map(|s| s.to_string())
}

/// The shortcuts enabled in System Settings > Keyboard > Keyboard Shortcuts ("symbolic hot
/// keys"), or `None` when they can't be read.
pub fn enabled_system_shortcuts() -> Option<Vec<Hotkey>> {
    let mut out: *const c_void = std::ptr::null();
    // SAFETY: `out` receives a +1 CFArray of CFDictionaries on success.
    let status = unsafe { CopySymbolicHotKeys(&mut out) };
    if status != 0 {
        return None;
    }
    // SAFETY: a CFArray we own (Create/Copy rule).
    let array: CFRetained<CFArray> = unsafe { CFRetained::from_raw(NonNull::new(out.cast_mut().cast::<CFArray>())?) };
    // SAFETY: the array's elements are CF objects.
    let array: &CFArray<CFType> = unsafe { array.cast_unchecked() };
    let (code_key, modifiers_key, enabled_key) =
        (CFString::from_str("kHISymbolicHotKeyCode"), CFString::from_str("kHISymbolicHotKeyModifiers"), CFString::from_str("kHISymbolicHotKeyEnabled"));
    let mut shortcuts = Vec::new();
    for entry in array.iter() {
        let Some(entry) = entry.downcast_ref::<CFDictionary>() else { continue };
        // SAFETY: the entries map CFString keys to CF objects.
        let entry: &CFDictionary<CFString, CFType> = unsafe { entry.cast_unchecked() };
        let enabled = entry.get(&enabled_key).and_then(|v| v.downcast_ref::<CFBoolean>().map(CFBoolean::as_bool));
        let code = entry.get(&code_key).and_then(|v| v.downcast_ref::<CFNumber>().and_then(CFNumber::as_i64));
        let modifiers = entry.get(&modifiers_key).and_then(|v| v.downcast_ref::<CFNumber>().and_then(CFNumber::as_i64));
        if let (Some(true), Some(code), Some(modifiers)) = (enabled, code, modifiers)
            && let Ok(code) = u16::try_from(code)
        {
            shortcuts.push(Hotkey::new(code, modifiers_from_carbon(modifiers)));
        }
    }
    Some(shortcuts)
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_system_shortcuts() {
        // Every Mac has some (Spotlight, Mission Control…), possibly all turned off.
        assert!(super::enabled_system_shortcuts().is_some());
    }
}
