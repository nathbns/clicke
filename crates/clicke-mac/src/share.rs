//! The system's share menu (`NSSharingServicePicker`): AirDrop, Mail, Messages, Notes… for
//! files, shown next to a control of the key window. Main thread only.

use std::path::Path;

use objc2::{AnyThread, MainThreadMarker};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSApplication, NSSharingServicePicker};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSRectEdge, NSSize, NSString, NSURL};

/// Shows the share picker for `files` under `rect` (`[x, y, w, h]` in points from the key
/// window's top-left corner, as the app lays it out), like a toolbar's share button. Returns
/// `false` without a key window (or off the main thread) or files.
pub fn show_picker(files: &[&Path], rect: [f64; 4]) -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    if files.is_empty() {
        return false;
    }
    let app = NSApplication::sharedApplication(mtm);
    let Some(window) = app.keyWindow().or_else(|| app.mainWindow()) else { return false };
    let Some(view) = window.contentView() else { return false };
    let urls: Vec<Retained<AnyObject>> = files
        .iter()
        .filter_map(|p| p.to_str())
        .map(|p| Retained::into_super(Retained::into_super(NSURL::fileURLWithPath(&NSString::from_str(p)))))
        .collect();
    if urls.is_empty() {
        return false;
    }
    let items = NSArray::from_retained_slice(&urls);
    // SAFETY: the items are file URLs, which conform to NSPasteboardWriting.
    let picker = unsafe { NSSharingServicePicker::initWithItems(NSSharingServicePicker::alloc(), &items) };
    let bounds = view.bounds();
    let y = if view.isFlipped() { rect[1] } else { bounds.size.height - rect[1] - rect[3] };
    let anchor = NSRect::new(NSPoint::new(rect[0], y), NSSize::new(rect[2], rect[3]));
    // Under the button: the edge nearest the bottom of the screen.
    let edge = if view.isFlipped() { NSRectEdge::MaxY } else { NSRectEdge::MinY };
    picker.showRelativeToRect_ofView_preferredEdge(anchor, &view, edge);
    true
}
