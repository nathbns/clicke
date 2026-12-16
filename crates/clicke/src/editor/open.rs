//! Opening images (`CaptureController`'s opening functions, `ScreenshotEditorWindow.show(with:)`
//! and the import half of `ScreenshotEditorViewModel`): a new document with the default look,
//! or new layers of the open one. Large images are decoded and downsampled off the UI thread.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use clicke_core::document::import::{ImportError, bounded_longest_side};
use clicke_core::document::{LayerImage, Session};
use clicke_core::image::Bitmap;
use rune::{FileDialogFilesResult, FileDialogOptions, Tx};

use super::actions::present_alert;
use super::{assets, default_look, document_changed, prune_images, set_session, show};
use crate::app::Clicke;
use crate::i18n::{tr_app as tr, trf_app as trf};
use crate::toast::{self, Toast};

/// Image types the Open panel offers. The Swift app takes any image type (`UTType.image`); this
/// lists the ones ImageIO reads that people meet.
pub(crate) const IMAGE_EXTENSIONS: [&str; 19] = [
    "png", "jpg", "jpeg", "heic", "heif", "tiff", "tif", "gif", "bmp", "webp", "jp2", "avif", "ico", "icns", "psd", "tga", "exr", "dng", "jxl",
];

/// Opens bitmaps already in memory (a capture, the clipboard's image).
pub fn open_bitmaps(s: &mut Clicke, images: Vec<Bitmap>, tx: &mut Tx) {
    let needs_work = images.iter().any(|b| bounded_longest_side(b.width, b.height) < b.width.max(b.height));
    match super::worker_handle(s).cloned().filter(|_| needs_work) {
        Some(handle) => {
            let _ = rune::task::spawn("clicke-import", move || {
                let results: Vec<_> = images.into_iter().map(clicke_mac::import::prepare).collect();
                handle.update(move |s, tx| finish_bitmaps(s, results, tx));
            });
        }
        None => {
            let results = images.into_iter().map(clicke_mac::import::prepare).collect();
            finish_bitmaps(s, results, tx);
        }
    }
}

fn finish_bitmaps(s: &mut Clicke, results: Vec<Result<Bitmap, ImportError>>, tx: &mut Tx) {
    let mut layers = Vec::new();
    for result in results {
        match result {
            Ok(bitmap) => layers.push(bitmap),
            Err(error) => present_import_error(s, tx, error, None),
        }
    }
    open_layers(s, layers, tx);
}

/// Opens image files: decoded off the UI thread; files that aren't images are reported.
pub fn open_files(s: &mut Clicke, paths: &[PathBuf], tx: &mut Tx) {
    let paths: Vec<PathBuf> = paths.to_vec();
    if paths.is_empty() {
        return;
    }
    let work = move || paths.iter().map(|p| (p.clone(), clicke_mac::import::load_file(p))).collect::<Vec<_>>();
    match super::worker_handle(s).cloned() {
        Some(handle) => {
            let _ = rune::task::spawn("clicke-open", move || {
                let results = work();
                handle.update(move |s, tx| finish_files(s, results, tx));
            });
        }
        None => finish_files(s, work(), tx),
    }
}

fn finish_files(s: &mut Clicke, results: Vec<(PathBuf, Result<Bitmap, ImportError>)>, tx: &mut Tx) {
    let mut layers = Vec::new();
    let mut failures = Vec::new();
    for (path, result) in results {
        let name = display_name(&path);
        match result {
            Ok(bitmap) => layers.push(bitmap),
            Err(ImportError::TooLarge) => present_import_error(s, tx, ImportError::TooLarge, Some(&name)),
            Err(ImportError::Unreadable) if clicke_mac::wallpaper::is_image_extension(&path) => failures.push(trf("Couldn’t Open “%@”", &[&name])),
            Err(ImportError::Unreadable) => failures.push(trf("“%@” Isn’t an Image", &[&name])),
        }
    }
    open_layers(s, layers, tx);
    if let Some(first) = failures.first() {
        let message = if failures.len() == 1 { first.clone() } else { tr("Some Files Couldn’t Be Opened") };
        toast::show(s, tx, Toast::error(message));
    }
}

/// Shows an Open panel for images, then opens the selection.
pub fn present_open_panel(_s: &mut Clicke, tx: &mut Tx) {
    let mut options = FileDialogOptions::new();
    options.title = tr("Open Image");
    // macOS Open panels don't show the filter's name.
    options = options.filter(tr("Image"), &IMAGE_EXTENSIONS);
    tx.open_files(options, |s: &mut Clicke, answer: FileDialogFilesResult, tx: &mut Tx| {
        if let Ok(Some(paths)) = answer {
            open_files(s, &paths, tx);
        }
    });
}

/// Add Image: an Open panel whose images become new layers.
pub fn present_add_panel(_s: &mut Clicke, tx: &mut Tx) {
    let mut options = FileDialogOptions::new();
    options.title = tr("Choose images to add to the canvas.");
    options.confirm_label = Some(tr("Add"));
    options = options.filter(tr("Image"), &IMAGE_EXTENSIONS);
    tx.open_files(options, |s: &mut Clicke, answer: FileDialogFilesResult, tx: &mut Tx| {
        if let Ok(Some(paths)) = answer {
            open_files(s, &paths, tx);
        }
    });
}

/// Opens the clipboard image. An image file copied in Finder opens the file itself (Finder also
/// puts the file's icon on the clipboard, which isn't what the user wants).
pub fn open_clipboard_image(s: &mut Clicke, tx: &mut Tx) {
    if let Some(path) = clicke_mac::pasteboard::image_file() {
        open_files(s, &[path], tx);
    } else if let Some(image) = clicke_mac::pasteboard::read_image() {
        open_bitmaps(s, vec![image], tx);
    } else {
        toast::show(s, tx, Toast { message: tr("No Image on the Clipboard"), icon: "doc.on.clipboard", success: false });
    }
}

/// Opens the most recent capture.
pub fn open_last_capture(s: &mut Clicke, tx: &mut Tx) {
    if let Some(image) = s.capture.last.clone() {
        super::open_image(s, image, tx);
    }
}

/// Opens `bitmaps` as a new document, or adds them as layers of the open one.
pub fn open_layers(s: &mut Clicke, bitmaps: Vec<Bitmap>, tx: &mut Tx) {
    if bitmaps.is_empty() {
        return;
    }
    let images: Vec<Arc<LayerImage>> = bitmaps.into_iter().map(|b| Arc::new(LayerImage::new(b))).collect();
    assets::make_previews(images.clone(), super::worker_handle(s));
    let added = images.len();
    if let Some(session) = &mut s.editor.session {
        for image in images {
            session.add_layer(image);
        }
        prune_images(s);
        document_changed(s, tx);
        show(s, tx);
        let message = if added == 1 { tr("Added as a New Layer") } else { tr("Added as New Layers") };
        toast::show(s, tx, Toast::success(message, "square.2.layers.3d.top.filled"));
        return;
    }
    // Every capture starts from the default look, never the last one's.
    let session = Session::new(&default_look(), images);
    set_session(s, Some(session), now_ms());
    tx.set_document_edited(false);
    show(s, tx);
}

/// "This image is too large to edit.", or "The image couldn’t be added.".
fn present_import_error(s: &mut Clicke, tx: &mut Tx, error: ImportError, file_name: Option<&str>) {
    match error {
        ImportError::TooLarge => {
            let detail = file_name.map(|name| trf("“%@” has too many pixels to be edited.", &[&name]));
            present_alert(s, tx, &tr("This image is too large to edit."), detail.as_deref());
        }
        ImportError::Unreadable => match file_name {
            Some(name) => present_alert(s, tx, &trf("“%@” couldn’t be added.", &[&name]), Some(&tr("Only image files can be added to the canvas."))),
            None => present_alert(s, tx, &tr("The image couldn’t be added."), None),
        },
    }
}

/// The file's name as Finder shows it.
fn display_name(path: &Path) -> String { path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}
