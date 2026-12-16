//! Copies captures to the clipboard and writes them to disk (port of `CaptureExporter` and the
//! naming in `ScreenCapture`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use clicke_core::capture::{MAX_FILE_NAME_ATTEMPTS, name_parts, numbered_file_name};
use clicke_core::image::Bitmap;
use clicke_core::style::ExportFormat;
use rune::{FileDialogOptions, MessageButton, MessageDialog, Tx};

use crate::app::Clicke;
use crate::i18n::{tr, trf};
use crate::toast::{self, Toast};

/// A finished capture: its pixels, its PNG (encoded once, reused for the clipboard, files and
/// drags), its thumbnail and its default name.
#[derive(Clone)]
pub struct Shot {
    pub bitmap: Bitmap,
    pub png: Arc<Vec<u8>>,
    /// At most 640 pixels on its longest side, for the preview card.
    pub thumbnail: Bitmap,
    /// "Clické 2026-10-14 at 11.32.05" (without extension).
    pub base_name: String,
    /// The app the capture was taken in.
    pub source_app: Option<String>,
}

impl Shot {
    /// Encodes `bitmap` and makes its thumbnail (slow: off the UI thread). `None` if it couldn't
    /// be encoded.
    pub fn make(bitmap: Bitmap, source_app: Option<String>) -> Option<Shot> {
        let png = clicke_mac::imageio::encode(&bitmap, ExportFormat::Png, 1.0).ok()?;
        let thumbnail = clicke_mac::capture::thumbnail(&bitmap, clicke_core::capture::preview::THUMBNAIL_MAX_PIXELS)?;
        Some(Shot { bitmap, png: Arc::new(png), thumbnail, base_name: base_file_name(), source_app })
    }

    /// "Clické 2026-10-14 at 11.32.05.png".
    pub fn file_name(&self) -> String {
        format!("{}.png", self.base_name)
    }
}

/// The app-wide default file name (without extension) for an image made now: "Clické
/// 2026-10-14 at 11.32.05", localized.
pub fn base_file_name() -> String {
    let (year, month, day, hour, minute, second) = clicke_mac::workspace::local_now();
    let (day, time) = name_parts(year, month, day, hour, minute, second);
    trf("Clické %@ at %@", &[&day, &time])
}

/// Puts the capture on the clipboard: its PNG, and a TIFF only if an app asks for one.
pub fn copy_to_clipboard(shot: &Shot) -> bool {
    clicke_mac::pasteboard::write_png_lazy_tiff(&shot.png, &shot.bitmap)
}

/// Writes `png` in `folder` under `base` without overwriting anything ("… (2).png", …),
/// creating the folder if needed. Blocking.
pub fn write_unique(png: &[u8], base: &str, folder: &Path) -> std::io::Result<PathBuf> {
    use std::io::Write;
    std::fs::create_dir_all(folder)?;
    for attempt in 1..=MAX_FILE_NAME_ATTEMPTS {
        let path = folder.join(numbered_file_name(base, "png", attempt));
        // `create_new` makes the existence check and the creation one atomic step.
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(png).and_then(|()| file.sync_all()) {
                    let _ = std::fs::remove_file(&path);
                    return Err(error);
                }
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists))
}

/// The folder chosen in Settings (the Desktop by default).
pub fn default_folder(s: &Clicke) -> PathBuf {
    PathBuf::from(s.settings.save_directory(&clicke_mac::workspace::desktop_path()))
}

/// The folder's name as the Finder shows it ("Desktop", localized).
pub fn display_name(folder: &Path) -> String {
    clicke_mac::workspace::display_name(&folder.to_string_lossy())
}

/// "Saved to “Desktop”".
pub fn saved_message(folder: &Path) -> String {
    trf("Saved to “%@”", &[&display_name(folder)])
}

/// Saves the capture in the Settings folder and confirms it with a toast (the preview's "Save
/// to “Desktop”"). `true` once saved.
pub fn save_to_default_folder(s: &mut Clicke, shot: &Shot, tx: &mut Tx) -> bool {
    let folder = default_folder(s);
    match write_unique(&shot.png, &shot.base_name, &folder) {
        Ok(_) => {
            toast::show(s, tx, Toast::success(saved_message(&folder), "checkmark.circle.fill"));
            true
        }
        Err(error) => {
            eprintln!("clické: couldn't save the capture: {error}");
            present_folder_save_failure(s, &folder, tx);
            false
        }
    }
}

/// Asks where to save the capture (default name and folder from Settings), then writes it.
/// `done` gets `true` once saved, `false` if cancelled or failed.
pub fn present_save_panel(s: &mut Clicke, shot: &Shot, tx: &mut Tx, done: impl FnOnce(&mut Clicke, bool, &mut Tx) + 'static) {
    let options = FileDialogOptions {
        title: tr("Save Screenshot"),
        directory: Some(default_folder(s)),
        file_name: Some(shot.file_name()),
        ..FileDialogOptions::new()
    }
    .filter("PNG", &["png"]);
    let png = shot.png.clone();
    clicke_mac::workspace::activate_from(clicke_mac::workspace::frontmost_other_app());
    tx.save_file(options, move |s: &mut Clicke, answer, tx| {
        let Ok(Some(path)) = answer else {
            done(s, false, tx);
            return;
        };
        let written = std::fs::write(&path, png.as_slice());
        match written {
            Ok(()) => {
                let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
                toast::show(s, tx, Toast::success(saved_message(&folder), "checkmark.circle.fill"));
                done(s, true, tx);
            }
            Err(error) => {
                eprintln!("clické: couldn't save the capture: {error}");
                toast::show(s, tx, Toast::error(tr("Couldn’t Save the Screenshot")));
                done(s, false, tx);
            }
        }
    });
}

/// Saving to the Settings folder failed: an alert offering to choose another folder the first
/// time in the session, a toast afterwards.
pub fn present_folder_save_failure(s: &mut Clicke, folder: &Path, tx: &mut Tx) {
    if s.capture.folder_alert_shown {
        toast::show(s, tx, Toast::error(tr("Couldn’t Save the Screenshot")));
        return;
    }
    s.capture.folder_alert_shown = true;
    let detail = trf(
        "Clické couldn’t save to “%@”. The folder may have been moved, or Clické may not have permission to write to it.",
        &[&display_name(folder)],
    );
    clicke_mac::workspace::activate_from(clicke_mac::workspace::frontmost_other_app());
    let alert = MessageDialog::warning(tr("Couldn’t Save the Screenshot"))
        .detail(detail)
        .button(MessageButton::default_action(tr("Choose Folder…")))
        .button(MessageButton::cancel(tr("OK")));
    if alert.show() == Some(0) {
        crate::settings::show(s, tx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_never_overwrites() {
        let folder = std::env::temp_dir().join(format!("clicke-export-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let first = write_unique(b"one", "Shot", &folder).expect("first");
        let second = write_unique(b"two", "Shot", &folder).expect("second");
        assert_eq!(first.file_name().and_then(|n| n.to_str()), Some("Shot.png"));
        assert_eq!(second.file_name().and_then(|n| n.to_str()), Some("Shot (2).png"));
        assert_eq!(std::fs::read(&first).ok().as_deref(), Some(&b"one"[..]));
        let _ = std::fs::remove_dir_all(&folder);
    }
}
