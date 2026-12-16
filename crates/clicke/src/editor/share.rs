//! Share and the tools of the toolbar's Share menu (`ScreenshotEditorViewModel+Tools.swift`,
//! `share(to:)`): the result goes to the system's share picker as a file named like an export;
//! a tool runs on the selected (or front-most) layer.

use std::path::PathBuf;

use clicke_core::document::modes::ModeId;
use rune::Tx;

use super::render::{self, ExportError};
use super::{actions, modes};
use crate::app::Clicke;

/// Renders the result, writes it as "Clické 2026-12-14 at 09.41.07.png" in a folder of its own
/// in the temporary folder, and shows the share picker under the Share button. A crop being
/// edited is applied first.
pub fn share(s: &mut Clicke, tx: &mut Tx) { modes::settle_for_export(s, share_now, tx) }

fn share_now(s: &mut Clicke, tx: &mut Tx) {
    let Some(input) = actions::begin_export(s, tx) else { return };
    let (format, quality) = render::saved_format();
    let name = format!("{}.{}", render::document_name(s.editor.document_date), format.extension());
    // Rendered and written off the UI thread.
    let work = move || {
        let image = render::render(input)?;
        let path = share_folder().ok_or(ExportError::WriteFailed)?.join(&name);
        render::write(&image, &path, format, quality).map(|_| path)
    };
    let shown = |s: &mut Clicke, result: Result<PathBuf, ExportError>, tx: &mut Tx| {
        s.editor.is_exporting = false;
        match result {
            Ok(path) => {
                let anchor = s.editor.studio.share_anchor.unwrap_or([0.0; 4]).map(f64::from);
                if !clicke_mac::share::show_picker(&[path.as_path()], anchor) {
                    crate::settings::beep();
                }
            }
            Err(error) => actions::present_error(s, tx, error, "The image couldn’t be shared."),
        }
    };
    match super::worker_handle(s).cloned() {
        Some(handle) => {
            let _ = rune::task::spawn("clicke-share", move || {
                let result = work();
                handle.update(move |s, tx| shown(s, result, tx));
            });
        }
        None => shown(s, work(), tx),
    }
}

/// A new folder for one shared file (two shares never overwrite each other's file).
fn share_folder() -> Option<PathBuf> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let folder = std::env::temp_dir().join("Clické Share").join(format!("{stamp:x}"));
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

/// Runs tool `id` on the selected (or front-most) layer's visible pixels. Select Text stays on;
/// any other mode applies its work first (`runTool`).
///
/// Not ported yet: a tool's resulting image landing back in the layer (`applyToolImage`) and
/// redaction reviews: the tools engine doesn't hand results back to the editor yet.
pub fn run_tool(s: &mut Clicke, id: String, tx: &mut Tx) {
    if modes::current(s) == ModeId::TEXT {
        run_tool_now(s, &id, tx);
    } else {
        modes::leave_then(s, move |s, tx| run_tool_now(s, &id, tx), tx);
    }
}

fn run_tool_now(s: &mut Clicke, id: &str, tx: &mut Tx) {
    let Some(session) = &mut s.editor.session else { return };
    let Some(item) = session.target_item() else {
        crate::settings::beep();
        return;
    };
    let (item_id, image) = (item.id, item.image.cropped(&item.crop));
    session.selected = Some(item_id);
    crate::tools::run_on_image(s, id, image, tx);
}
