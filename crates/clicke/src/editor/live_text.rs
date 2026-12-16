//! Select Text mode (`TextSelectionSession.swift`, `LiveTextAnalyzer.swift`, `TextInspector` in
//! `ModeInspectors.swift`): the layer straight and in front, its text read by Vision off the UI
//! thread, and an invisible selectable text over it (one box per character), as Live Text does.
//! ⌘C copies the selection, ⌘A selects everything; links, email addresses and phone numbers
//! open when clicked. Nothing here changes the document.

use std::ops::Range;

use clicke_core::cancel::Cancel;
use clicke_core::document::modes::ModeId;
use clicke_core::document::{CanvasGeometry, CanvasItem, LayerCrop};
use clicke_core::privacy::DataDetectionKind;
use clicke_core::text::TextRecognitionOptions;
use clicke_core::text::live_text::{LiveTextLayout, web_links};
use rune::{El, Key, KeyEvent, Link, PositionedText, Tx, el, icon, positioned_text, row, text};

use super::inspector::controls::{self as c, BODY, CALLOUT, Ink};
use super::inspector::mode_page;
use super::{glyphs, modes};
use crate::app::Clicke;
use crate::i18n::tr_app as tr;
use crate::toast::{self, Toast};

/// The selectable text's key (⌘A selects all of it).
pub const TEXT_KEY: &str = "live-text";

/// Where the analysis is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Analyzing,
    Ready,
    NoText,
    Failed,
}

/// Select Text, while it's on (`s.editor.studio.text`).
pub struct TextSelection {
    /// The layer whose text is selectable.
    pub item_id: u64,
    pub status: Status,
    /// The pixels analyzed: the layer's image and crop.
    source: Option<(u64, LayerCrop)>,
    /// The text over the image (image pixels), once read.
    text: Option<PositionedText>,
    /// The links in the text: byte ranges and the address each opens.
    links: Vec<(Range<usize>, String)>,
    cancel: Cancel,
}

impl TextSelection {
    fn new(item_id: u64) -> TextSelection {
        TextSelection { item_id, status: Status::Analyzing, source: None, text: None, links: Vec::new(), cancel: Cancel::new() }
    }

    /// The text found, if any.
    pub fn recognized_text(&self) -> Option<&str> { self.text.as_ref().map(PositionedText::text).filter(|t| !t.is_empty()) }
}

/// What the analysis of a layer gives.
struct Analysis {
    layout: LiveTextLayout,
    size: [f32; 2],
    links: Vec<(Range<usize>, String)>,
}

// MARK: - Session

/// Turns Select Text on for `item_id` (the selected or front-most layer).
pub fn begin(s: &mut Clicke, item_id: Option<u64>, tx: &mut Tx) {
    let Some(session) = &mut s.editor.session else { return };
    let Some(id) = item_id.filter(|id| session.doc.item(*id).is_some()) else { return };
    session.selected = Some(id);
    s.editor.studio.text = Some(TextSelection::new(id));
    analyze(s, tx);
}

/// Turns Select Text off.
pub fn end(s: &mut Clicke, tx: &mut Tx) {
    if let Some(selection) = s.editor.studio.text.take() {
        selection.cancel.cancel();
        tx.clear_text_selection();
    }
}

/// Follows the document: the selected layer (another layer selected), its pixels (undo, a
/// crop); ends when the layer is gone.
pub fn refresh(s: &mut Clicke, tx: &mut Tx) {
    let Some(selection) = &s.editor.studio.text else { return };
    let Some(session) = &s.editor.session else { return end(s, tx) };
    let selected = session.selected.filter(|id| session.doc.item(*id).is_some());
    match selected {
        Some(id) if id != selection.item_id => {
            end(s, tx);
            begin(s, Some(id), tx);
        }
        _ if session.doc.item(selection.item_id).is_none() => end(s, tx),
        _ => analyze(s, tx),
    }
}

/// Reads the layer's text, unless these pixels were read already.
fn analyze(s: &mut Clicke, tx: &mut Tx) {
    let Some(session) = &s.editor.session else { return };
    let Some(selection) = &mut s.editor.studio.text else { return };
    let Some(item) = session.doc.item(selection.item_id) else { return };
    let source = (item.image.id, item.crop);
    if selection.source == Some(source) {
        return;
    }
    selection.cancel.cancel();
    selection.cancel = Cancel::new();
    selection.source = Some(source);
    selection.status = Status::Analyzing;
    selection.text = None;
    selection.links.clear();
    tx.clear_text_selection();
    let (image, crop, cancel, item_id) = (item.image.clone(), item.crop, selection.cancel.clone(), selection.item_id);
    let work = move || -> Option<Analysis> {
        let bitmap = image.cropped(&crop);
        let vision = clicke_mac::vision::VisionImage::new(&bitmap)?;
        let options = TextRecognitionOptions { includes_word_boxes: true, ..TextRecognitionOptions::prose() };
        let document = clicke_mac::vision::recognize_text(&vision, &options, &cancel).ok()?;
        let layout = LiveTextLayout::new(&document);
        let mut links = web_links(&layout.text);
        if let Ok(found) = clicke_mac::data_detector::detect(&layout.text, &cancel) {
            for (range, kind) in found {
                if kind == DataDetectionKind::PhoneNumber && !links.iter().any(|(r, _)| r.start < range.end && range.start < r.end) {
                    let digits: String = layout.text[range.clone()].chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
                    links.push((range, format!("tel:{digits}")));
                }
            }
        }
        links.sort_by_key(|(r, _)| r.start);
        Some(Analysis { layout, size: [bitmap.width as f32, bitmap.height as f32], links })
    };
    match super::worker_handle(s).cloned() {
        Some(handle) => {
            let _ = rune::task::spawn("clicke-live-text", move || {
                let result = work();
                handle.update(move |s, _| finish(s, item_id, source, result));
            });
        }
        None => finish(s, item_id, source, work()),
    }
}

fn finish(s: &mut Clicke, item_id: u64, source: (u64, LayerCrop), result: Option<Analysis>) {
    let Some(selection) = &mut s.editor.studio.text else { return };
    // Another layer or other pixels were asked for meanwhile.
    if selection.item_id != item_id || selection.source != Some(source) {
        return;
    }
    match result {
        None => selection.status = Status::Failed,
        Some(analysis) if analysis.layout.is_empty() => selection.status = Status::NoText,
        Some(analysis) => {
            let [w, h] = analysis.size;
            selection.text = Some(PositionedText::new(analysis.layout.text, analysis.layout.rects).view_box(w, h));
            selection.links = analysis.links;
            selection.status = Status::Ready;
        }
    }
}

// MARK: - Commands

/// ⌘C in Select Text mode with text selected: copies it. `false` otherwise (the image is
/// copied instead).
pub fn copy_selection(s: &mut Clicke, tx: &mut Tx) -> bool {
    if s.editor.studio.text.is_none() {
        return false;
    }
    let Some(selected) = tx.text_selection().map(|t| t.text().to_string()).filter(|t| !t.is_empty()) else { return false };
    if clicke_mac::pasteboard::write_text(&selected) {
        toast::show(s, tx, Toast::success(tr("Copied to Clipboard"), "doc.on.clipboard.fill"));
    }
    true
}

/// Copy All Text.
pub fn copy_all(s: &mut Clicke, tx: &mut Tx) {
    let Some(all) = s.editor.studio.text.as_ref().and_then(|t| t.recognized_text()).map(str::to_string) else {
        crate::settings::beep();
        return;
    };
    if clicke_mac::pasteboard::write_text(&all) {
        toast::show(s, tx, Toast::success(tr("Copied to Clipboard"), "doc.on.clipboard.fill"));
    }
}

/// ⌘A and Select All.
pub fn select_all(s: &mut Clicke, tx: &mut Tx) {
    if s.editor.studio.text.as_ref().is_some_and(|t| t.recognized_text().is_some()) {
        tx.select_all_text(TEXT_KEY);
    } else {
        crate::settings::beep();
    }
}

/// Esc leaves Select Text.
pub fn handle_key(s: &mut Clicke, key: &KeyEvent, tx: &mut Tx) -> bool {
    let m = key.mods;
    if key.key == Key::Escape && !(m.cmd || m.alt || m.ctrl || m.shift) {
        modes::select(s, ModeId::STYLE, modes::Start::default(), tx);
        return true;
    }
    false
}

// MARK: - Canvas

/// The layer as Select Text shows it: straight (no rotation or tilt) and in front of the others.
pub fn displayed_items(items: &[CanvasItem], item_id: u64) -> Vec<CanvasItem> {
    let front = items.iter().map(|i| i.z_index).fold(0.0, f64::max) + 1.0;
    items
        .iter()
        .map(|item| {
            let mut item = item.clone();
            if item.id == item_id {
                item.rotation = 0.0;
                item.rotation_x = 0.0;
                item.rotation_y = 0.0;
                item.z_index = front;
            }
            item
        })
        .collect()
}

/// The selectable text over the layer's visible image (`item` as displayed).
pub fn overlay(s: &Clicke, item: &CanvasItem, geometry: &CanvasGeometry, zoom: f64, dark: bool) -> Option<El> {
    let selection = s.editor.studio.text.as_ref().filter(|t| t.item_id == item.id)?;
    let positioned = selection.text.as_ref()?;
    let [x, y, w, h] = geometry.image_frame(item, zoom);
    let tint = crate::ui::tone::system_blue(dark);
    let mut layer = positioned_text(positioned).key(TEXT_KEY).w_full().h_full().selection_color(tint.alpha(0.35)).label(tr("Live Text"));
    for (i, (range, url)) in selection.links.iter().enumerate() {
        layer = layer.link(Link::new(range.clone(), format!("link-{i}")).href(url.clone()));
    }
    let links = selection.links.clone();
    layer = layer.on_link(move |_: &mut Clicke, id: &str, _: &mut Tx| {
        let index = id.strip_prefix("link-").and_then(|i| i.parse::<usize>().ok());
        if let Some((_, url)) = index.and_then(|i| links.get(i)) {
            clicke_mac::workspace::open_url(url);
        }
    });
    Some(el().key("live-text-layer").absolute(x as f32, y as f32).size(w as f32, h as f32).selection_group(true).child(layer))
}

/// The pill under the canvas while the text is read, or when there's none.
pub fn status_pill(s: &Clicke) -> Option<(String, bool)> {
    let selection = s.editor.studio.text.as_ref()?;
    match selection.status {
        Status::Analyzing => Some((tr("Analyzing…"), true)),
        Status::NoText => Some((tr("No Text Found"), false)),
        Status::Failed => Some((tr("The Text Couldn’t Be Read"), false)),
        Status::Ready => None,
    }
}

// MARK: - Inspector

/// Select Text's inspector: what to do, the status, Copy All Text and Select All, then Done.
pub fn inspector(s: &Clicke, ink: &Ink) -> El {
    let Some(selection) = &s.editor.studio.text else { return el() };
    let has_text = selection.recognized_text().is_some();
    let intro = row()
        .key("live-text-intro")
        .w_full()
        .gap(12.0)
        .items_start()
        .child(
            el().size(32.0, 32.0)
                .radius(c::RADIUS)
                .fill(ink.tile)
                .border(1.0, ink.border)
                .items_center()
                .justify_center()
                .child(icon(&rune_theme_opencode::icons::OUTLINE_TEXT, 16.0).color(ink.secondary))
                .a11y_hidden(),
        )
        .child(
            rune::col()
                .gap(4.0)
                .grow(1.0)
                .shrink()
                .pt(1.0)
                .child(text(tr("Select text in the image, then press ⌘C to copy it.")).font(BODY).color(ink.label).wrap())
                .child(text(tr("Links, phone numbers and codes can be clicked.")).font(CALLOUT).color(ink.secondary).wrap()),
        );
    let status: El = match selection.status {
        Status::Analyzing => row()
            .gap(8.0)
            .items_center()
            .child(rune_kit::Spinner::new().size(14.0).color(ink.secondary).build(&ink.k))
            .child(text(tr("Analyzing…")).font(BODY).color(ink.secondary)),
        Status::Ready => text(tr("Text Found")).font(BODY).color(ink.secondary),
        Status::NoText => text(tr("No Text Found")).font(BODY).color(ink.secondary),
        Status::Failed => text(tr("The Text Couldn’t Be Read")).font(BODY).color(ink.secondary),
    };
    let about = c::section(ink, "live-text-about", Some(c::header(ink, "Live Text", None)), vec![intro, c::labeled(ink, "live-text-status", "Status", status)], None);
    let actions = c::section(
        ink,
        "live-text-actions",
        None,
        vec![
            c::button(ink, "live-text-copy-all", "Copy All Text", Some(&glyphs::DOC_ON_DOC), has_text, Some("Copy all the text found in the image"), copy_all).w_full(),
            c::button(ink, "live-text-select-all", "Select All", Some(glyphs::sf("character.cursor.ibeam")), has_text, Some("Select all the text found in the image (⌘A)"), select_all)
                .w_full(),
        ],
        None,
    );
    let done = c::prominent(ink, "live-text-done", "Done", true, Some("Stop selecting text (Esc)"), |s, tx| modes::toggle(s, ModeId::TEXT, tx));
    mode_page(ink, "live-text", vec![about, actions], None, done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_layer_is_straight_and_in_front() {
        let image = std::sync::Arc::new(clicke_core::document::LayerImage::new(clicke_core::image::Bitmap::new(4, 4, 1.0, vec![0; 64]).unwrap()));
        let mut a = CanvasItem::new(image.clone(), Default::default());
        a.rotation = 12.0;
        a.rotation_x = 5.0;
        a.z_index = 3.0;
        let mut b = CanvasItem::new(image, Default::default());
        b.z_index = 1.0;
        let shown = displayed_items(&[a.clone(), b.clone()], b.id);
        let b2 = shown.iter().find(|i| i.id == b.id).unwrap();
        assert!(b2.z_index > 3.0);
        assert_eq!(shown.iter().find(|i| i.id == a.id).unwrap().rotation, 12.0);
        let a2 = displayed_items(&[a.clone(), b], a.id).into_iter().find(|i| i.id == a.id).unwrap();
        assert_eq!((a2.rotation, a2.rotation_x, a2.rotation_y), (0.0, 0.0, 0.0));
    }
}
