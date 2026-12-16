//! What the notch island needs from the Mac: the screens with their camera housing, text widths
//! in the system font, the drag pasteboard, workspace notifications (Spaces, apps, screens
//! asleep), full-screen apps and VoiceOver. Ports the AppKit parts of `IslandGeometry.swift`
//! (`IslandScreen.current`, `IslandFullScreen`), `IslandController.swift` (observers, drag
//! pasteboard) and `IslandActivityMetrics.width(of:font:)`.

use std::ptr::NonNull;

use block2::RcBlock;
use clicke_core::island::{IslandGeometry, IslandScreen};
use clicke_core::selection::Rect;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{MainThreadMarker, msg_send};
use objc2_app_kit::{
    NSApplicationDidChangeScreenParametersNotification, NSFont, NSFontAttributeName, NSFontWeightMedium, NSFontWeightRegular,
    NSFontWeightSemibold, NSPasteboard, NSScreen, NSStringDrawing, NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification,
    NSWorkspaceDidActivateApplicationNotification, NSWorkspaceScreensDidSleepNotification, NSWorkspaceScreensDidWakeNotification,
};
use objc2_core_graphics::{CGDisplayBounds, CGDisplayIsBuiltin};
use objc2_foundation::{NSDictionary, NSNotification, NSNotificationCenter, NSNotificationName, NSNumber, NSOperationQueue, NSString};

use crate::{windows, workspace};

fn rect(r: objc2_core_foundation::CGRect) -> Rect {
    Rect::new(r.origin.x, r.origin.y, r.size.width, r.size.height)
}

// MARK: - Screens

/// Every connected screen as the island sees it, the main display (with the menu bar) first.
/// Main thread; empty elsewhere.
pub fn screens() -> Vec<IslandScreen> {
    let Some(mtm) = MainThreadMarker::new() else { return Vec::new() };
    let key = NSString::from_str("NSScreenNumber");
    NSScreen::screens(mtm)
        .iter()
        .enumerate()
        .filter_map(|(index, screen)| {
            let number = screen.deviceDescription().objectForKey(&key)?;
            let display_id = number.downcast_ref::<NSNumber>()?.unsignedIntValue();
            let left = screen.auxiliaryTopLeftArea();
            let right = screen.auxiliaryTopRightArea();
            let has_areas = left.size.width > 0.0 && right.size.width > 0.0;
            Some(IslandScreen {
                display_id,
                frame: rect(screen.frame()),
                visible_frame: rect(screen.visibleFrame()),
                safe_area_top: screen.safeAreaInsets().top,
                auxiliary_top_left_width: has_areas.then_some(left.size.width),
                auxiliary_top_right_width: has_areas.then_some(right.size.width),
                is_built_in: CGDisplayIsBuiltin(display_id),
                is_main: index == 0,
            })
        })
        .collect()
}

// MARK: - Text

/// The width of `text` in the system font (SF Pro) of `size` points and `weight` (CSS-like:
/// 400 regular, 500 medium, 600 semibold), rounded up, as `NSString.size(withAttributes:)`
/// measures it. `monospaced_digits`: digits of equal width (clocks).
pub fn text_width(text: &str, size: f64, weight: f64, monospaced_digits: bool) -> f64 {
    // SAFETY: the font weight constants are immutable statics AppKit exports.
    let weight = unsafe {
        if weight >= 600.0 {
            NSFontWeightSemibold
        } else if weight >= 500.0 {
            NSFontWeightMedium
        } else {
            NSFontWeightRegular
        }
    };
    let font = if monospaced_digits {
        NSFont::monospacedDigitSystemFontOfSize_weight(size, weight)
    } else {
        NSFont::systemFontOfSize_weight(size, weight)
    };
    // SAFETY: `NSFontAttributeName` is an immutable static; the dictionary maps it to an NSFont,
    // the type `sizeWithAttributes:` expects for that key.
    unsafe {
        let attributes: Retained<NSDictionary<NSString, AnyObject>> =
            NSDictionary::from_slices(&[NSFontAttributeName], &[&*Retained::into_super(Retained::into_super(font))]);
        NSString::from_str(text).sizeWithAttributes(Some(&attributes)).width.ceil()
    }
}

// MARK: - Drag Pasteboard

fn drag_pasteboard() -> Retained<NSPasteboard> {
    // SAFETY: `NSPasteboardNameDrag` is an immutable static AppKit exports.
    NSPasteboard::pasteboardWithName(unsafe { objc2_app_kit::NSPasteboardNameDrag })
}

/// The drag pasteboard's change count: it changes when a drag starts anywhere.
pub fn drag_change_count() -> i64 {
    drag_pasteboard().changeCount() as i64
}

/// Whether the drag pasteboard holds image files. (Image data dragged without a file isn't
/// taken by the island in this build: the drop reaches it as files only.)
pub fn drag_has_images() -> bool {
    !drag_image_files().is_empty()
}

/// The image files on the drag pasteboard.
pub fn drag_image_files() -> Vec<std::path::PathBuf> {
    let pasteboard = drag_pasteboard();
    let Some(items) = pasteboard.pasteboardItems() else { return Vec::new() };
    let file_url = NSString::from_str("public.file-url");
    items
        .iter()
        .filter_map(|item| item.stringForType(&file_url))
        .filter_map(|url| objc2_foundation::NSURL::URLWithString(&url))
        .filter_map(|url| url.path().map(|p| std::path::PathBuf::from(p.to_string())))
        .filter(|path| is_image_file(path))
        .collect()
}

/// Whether `path` names a picture (by its extension, as the drop targets accept them).
pub fn is_image_file(path: &std::path::Path) -> bool {
    const IMAGES: [&str; 11] = ["png", "jpg", "jpeg", "heic", "heif", "tif", "tiff", "gif", "bmp", "webp", "jp2"];
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| IMAGES.iter().any(|i| i.eq_ignore_ascii_case(e)))
}

/// Whether the window under `point` (global AppKit coordinates) is one of Clické's: a press
/// there starts Clické's own drag (the capture card, the editor), not one from another app.
/// Main thread; `false` elsewhere.
pub fn is_own_window_at(point: clicke_core::selection::Point) -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let location = objc2_core_foundation::CGPoint::new(point.x, point.y);
    // SAFETY: `+[NSWindow windowNumberAtPoint:belowWindowWithWindowNumber:]` takes an NSPoint
    // in screen coordinates and a window number (0: from the top) and returns an NSInteger.
    let number: isize = unsafe {
        msg_send![objc2::class!(NSWindow), windowNumberAtPoint: location, belowWindowWithWindowNumber: 0isize]
    };
    if number <= 0 {
        return false;
    }
    let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
    app.windowWithWindowNumber(number).is_some()
}

/// Whether the trackpad scrolls content with the fingers ("natural" scrolling, the default).
pub fn natural_scrolling() -> bool {
    let defaults = objc2_foundation::NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str("com.apple.swipescrolldirection");
    if defaults.objectForKey(&key).is_none() {
        return true;
    }
    defaults.boolForKey(&key)
}

// MARK: - Full Screen

/// The displays of `geometries` showing a full-screen app now (another app's window filling
/// the screen). Reads the windows' bounds only (no permission needed); call it when the Space
/// or the active app changes, not continuously.
pub fn displays_showing_full_screen_apps(geometries: &[IslandGeometry]) -> Vec<u32> {
    if geometries.is_empty() {
        return Vec::new();
    }
    let own = workspace::own_pid();
    let mut result = Vec::new();
    for window in windows::on_screen().into_iter().filter(|w| w.layer == 0 && w.owner_pid != own) {
        for geometry in geometries {
            if result.contains(&geometry.display_id) {
                continue;
            }
            let display = rect(CGDisplayBounds(geometry.display_id));
            let notch_height = if geometry.has_notch { geometry.notch_rect.height } else { 0.0 };
            if clicke_core::island::geometry::is_full_screen_window(window.bounds, display, notch_height) {
                result.push(geometry.display_id);
            }
        }
    }
    result
}

// MARK: - Accessibility

/// Whether VoiceOver is running.
pub fn voice_over_enabled() -> bool {
    let workspace = NSWorkspace::sharedWorkspace();
    // SAFETY: `-[NSWorkspace isVoiceOverEnabled]` (macOS 10.13+) takes no argument and returns
    // a BOOL.
    unsafe { msg_send![&*workspace, isVoiceOverEnabled] }
}

/// Whether the island is wanted at all on this Mac: false only when AppKit isn't there.
pub fn is_available() -> bool {
    AnyClass::get(c"NSScreen").is_some()
}

// MARK: - Notifications

/// What the island hears about the Mac.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemEvent {
    /// Another Space (desktop or full-screen app) is shown.
    ActiveSpaceChanged,
    /// Another app came to the front.
    AppActivated,
    /// The displays went to sleep, or woke.
    ScreensSlept,
    ScreensWoke,
    /// Screens were added, removed, rearranged or changed resolution.
    ScreenParametersChanged,
}

/// A registration with a notification center.
type Token = (Retained<NSNotificationCenter>, Retained<ProtocolObject<dyn NSObjectProtocol>>);

/// Notification observers; dropping it removes them.
pub struct SystemObserver {
    tokens: Vec<Token>,
}

impl Drop for SystemObserver {
    fn drop(&mut self) {
        for (center, token) in &self.tokens {
            // SAFETY: `token` was returned by this center's `addObserverForName:…usingBlock:`.
            unsafe { center.removeObserver(token.as_ref()) };
        }
    }
}

/// Calls `handler` on the main thread for each [`SystemEvent`] until the result is dropped.
/// Main thread; `None` elsewhere.
pub fn observe(handler: impl Fn(SystemEvent) + 'static) -> Option<SystemObserver> {
    MainThreadMarker::new()?;
    let handler = std::rc::Rc::new(handler);
    let workspace_center = NSWorkspace::sharedWorkspace().notificationCenter();
    let default_center = NSNotificationCenter::defaultCenter();
    let queue = NSOperationQueue::mainQueue();
    // SAFETY: the notification names are immutable statics AppKit exports.
    let names: [(&Retained<NSNotificationCenter>, &NSNotificationName, SystemEvent); 5] = unsafe {
        [
            (&workspace_center, NSWorkspaceActiveSpaceDidChangeNotification, SystemEvent::ActiveSpaceChanged),
            (&workspace_center, NSWorkspaceDidActivateApplicationNotification, SystemEvent::AppActivated),
            (&workspace_center, NSWorkspaceScreensDidSleepNotification, SystemEvent::ScreensSlept),
            (&workspace_center, NSWorkspaceScreensDidWakeNotification, SystemEvent::ScreensWoke),
            (&default_center, NSApplicationDidChangeScreenParametersNotification, SystemEvent::ScreenParametersChanged),
        ]
    };
    let mut tokens = Vec::new();
    for (center, name, event) in names {
        let handler = handler.clone();
        let block = RcBlock::new(move |_: NonNull<NSNotification>| handler(event));
        // SAFETY: the block runs on the main queue (`mainQueue`), the thread `handler` lives on;
        // no object filter is given.
        let token = unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, Some(&queue), &block) };
        tokens.push((center.clone(), token));
    }
    Some(SystemObserver { tokens })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_text_in_the_system_font() {
        let short = text_width("Copied", 13.0, 600.0, false);
        let long = text_width("Copied to Clipboard", 13.0, 600.0, false);
        assert!(short > 20.0 && long > short);
        assert_eq!(long, long.ceil());
        // Semibold is wider than regular.
        assert!(text_width("Copied to Clipboard", 13.0, 400.0, false) <= long);
        // Clock digits have one width.
        assert_eq!(text_width("11:11", 13.0, 600.0, true), text_width("00:00", 13.0, 600.0, true));
    }

    #[test]
    fn image_files_by_extension() {
        assert!(is_image_file(std::path::Path::new("/tmp/Shot.PNG")));
        assert!(is_image_file(std::path::Path::new("photo.heic")));
        assert!(!is_image_file(std::path::Path::new("notes.txt")));
        assert!(!is_image_file(std::path::Path::new("folder")));
    }
}
