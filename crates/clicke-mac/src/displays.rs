//! The connected displays and the pointer (ports `ScreenLocator.swift` and
//! `DisplayGeometry.all`): frames in global AppKit coordinates, backing scale, the area apps
//! use (without the menu bar and the Dock) and how far down the menu bar or the camera housing
//! reach.

use clicke_core::selection::{DisplayGeometry, Point, Rect};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSScreen};
use objc2_core_foundation::CGRect;
use objc2_core_graphics::{CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMode, CGGetActiveDisplayList, CGMainDisplayID};
use objc2_foundation::{NSNumber, NSString};

/// A connected display.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    /// `CGDirectDisplayID`.
    pub id: u32,
    /// Global AppKit coordinates (points, y up, origin at the bottom left of the primary display).
    pub frame: Rect,
    /// The part apps use: without the menu bar and the Dock (AppKit coordinates).
    pub visible_frame: Rect,
    /// Pixels per point.
    pub scale: f64,
    /// How far down from the top the menu bar or the camera housing reach, in points.
    pub top_inset: f64,
}

impl Display {
    pub fn geometry(&self) -> DisplayGeometry {
        DisplayGeometry { display_id: self.id, frame: self.frame, scale: self.scale }
    }
}

fn rect(r: CGRect) -> Rect {
    Rect::new(r.origin.x, r.origin.y, r.size.width, r.size.height)
}

/// Every connected display, the primary one first. On the main thread from AppKit (with the
/// visible frames); elsewhere from Core Graphics (visible frame = frame).
pub fn all() -> Vec<Display> {
    match MainThreadMarker::new() {
        Some(mtm) => from_screens(mtm),
        None => from_core_graphics(),
    }
}

fn from_screens(mtm: MainThreadMarker) -> Vec<Display> {
    let key = NSString::from_str("NSScreenNumber");
    NSScreen::screens(mtm)
        .iter()
        .filter_map(|screen| {
            let number = screen.deviceDescription().objectForKey(&key)?;
            let id = number.downcast_ref::<NSNumber>()?.unsignedIntValue();
            let frame = rect(screen.frame());
            let visible_frame = rect(screen.visibleFrame());
            let top_inset = screen.safeAreaInsets().top.max(frame.max_y() - visible_frame.max_y());
            Some(Display { id, frame, visible_frame, scale: screen.backingScaleFactor(), top_inset })
        })
        .collect()
}

fn from_core_graphics() -> Vec<Display> {
    let mut ids = [0u32; 32];
    let mut count = 0u32;
    // SAFETY: `ids` holds 32 entries and `count` receives how many were written.
    let error = unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) };
    if error.0 != 0 {
        return Vec::new();
    }
    let main = CGMainDisplayID();
    let primary_height = CGDisplayBounds(main).size.height;
    let mut displays: Vec<Display> = ids[..count as usize]
        .iter()
        .map(|&id| {
            let quartz = rect(CGDisplayBounds(id));
            let frame = Rect::new(quartz.x, primary_height - quartz.max_y(), quartz.width, quartz.height);
            let scale = CGDisplayCopyDisplayMode(id)
                .map(|mode| CGDisplayMode::pixel_width(Some(&mode)) as f64 / (CGDisplayMode::width(Some(&mode)).max(1)) as f64)
                .unwrap_or(1.0);
            Display { id, frame, visible_frame: frame, scale, top_inset: 0.0 }
        })
        .collect();
    displays.sort_by_key(|d| d.id != main);
    displays
}

/// The height of the primary display, which both global coordinate spaces are measured from.
pub fn primary_height() -> f64 {
    CGDisplayBounds(CGMainDisplayID()).size.height
}

/// The pointer, in global AppKit coordinates.
pub fn pointer() -> Point {
    let p = NSEvent::mouseLocation();
    Point::new(p.x, p.y)
}

/// The display under the pointer, else the primary one.
pub fn under_pointer() -> Option<Display> {
    let displays = all();
    let pointer = pointer();
    displays.iter().find(|d| contains_inclusive(&d.frame, pointer)).or(displays.first()).copied()
}

/// The display with `id`, if it's connected.
pub fn with_id(id: u32) -> Option<Display> {
    all().into_iter().find(|d| d.id == id)
}

fn contains_inclusive(r: &Rect, p: Point) -> bool {
    p.x >= r.min_x() && p.x <= r.max_x() && p.y >= r.min_y() && p.y <= r.max_y()
}
