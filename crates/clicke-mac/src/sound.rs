//! The capture sound (port of `SoundManager.swift`): one sound at a time, at a volume.

use std::cell::RefCell;

use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2_app_kit::NSSound;
use objc2_foundation::{NSString, NSURL};

thread_local! {
    /// The sound playing: kept alive until the next one (AppKit doesn't retain it while it plays).
    static CURRENT: RefCell<Option<Retained<NSSound>>> = const { RefCell::new(None) };
}

/// Plays the sound file at `path` at `volume` (0…1), stopping the one before. `false` if the
/// file couldn't be loaded. Call it from one thread (the main thread).
pub fn play(path: &str, volume: f64) -> bool {
    let url = NSURL::fileURLWithPath(&NSString::from_str(path));
    let Some(sound) = NSSound::initWithContentsOfURL_byReference(NSSound::alloc(), &url, true) else { return false };
    sound.setVolume(volume.clamp(0.0, 1.0) as f32);
    CURRENT.with(|current| {
        if let Some(previous) = current.borrow_mut().take() {
            previous.stop();
        }
        let played = sound.play();
        *current.borrow_mut() = Some(sound);
        played
    })
}
