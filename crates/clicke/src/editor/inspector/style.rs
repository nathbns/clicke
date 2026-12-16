//! The Frame page (`StyleInspector.swift`): the layers (with several images), the frame as
//! close-ups of the selected layer's corner, its shadow and corners, then padding and position.

use clicke_core::document::choices::{self, FrameChoice, SliderUnit};
use clicke_core::document::{CanvasGeometry, CanvasItem, Document, LayerCrop};
use clicke_core::style::{GlassStyle, LayerShadow, LayerStyle, Mockup};
use rune::{El, PointerPress, SurfaceFit, Tx, col, el, icon, row, text};

use super::controls::{self as c, BODY, CAPTION, Ink, Segment};
use super::{edit, edit_live, toggle_color};
use crate::app::Clicke;
use crate::editor::canvas::{self, Paint};
use crate::editor::{actions, glyphs};
use crate::i18n::{tr_app as tr, trf_app as trf};

/// Size of a frame tile.
const TILE_HEIGHT: f32 = 44.0;
const TILE_RADIUS: f32 = 11.0;

pub fn sections(s: &Clicke, ink: &Ink, overlays: &mut Vec<El>) -> Vec<El> {
    let Some(session) = &s.editor.session else { return Vec::new() };
    let mut out = Vec::new();
    if session.doc.items.len() > 1 {
        out.push(layers(s, ink));
    }
    match session.selected_item() {
        Some(item) => {
            out.push(frame(s, ink, item, overlays));
            out.push(shadow_and_corners(ink, &item.style));
            out.push(position(ink, &session.doc, Some(item)));
        }
        None => {
            out.push(no_selection(ink));
            out.push(position(ink, &session.doc, None));
        }
    }
    out
}

/// Changes the selected layer.
fn edit_item(s: &mut Clicke, tx: &mut Tx, change: impl FnOnce(&mut CanvasItem)) {
    edit(s, tx, |doc, selected| {
        if let Some(item) = selected.and_then(|id| doc.item_mut(id)) {
            change(item);
        }
    });
}

/// A slider's edit of the selected layer.
fn edit_item_live(s: &mut Clicke, key: &str, done: bool, tx: &mut Tx, change: impl FnOnce(&mut CanvasItem)) {
    edit_live(s, key, done, tx, |doc, selected| {
        if let Some(item) = selected.and_then(|id| doc.item_mut(id)) {
            change(item);
        }
    });
}

// MARK: - Layers

/// The layers, front to back (`LayersSection`): a thumbnail and "Layer 2", then arranging.
fn layers(s: &Clicke, ink: &Ink) -> El {
    let Some(session) = &s.editor.session else { return el() };
    let doc = &session.doc;
    let mut rows = Vec::new();
    for item in doc.items_by_z().into_iter().rev() {
        let number = doc.index(item.id).map_or(0, |i| i + 1);
        let selected = session.selected == Some(item.id);
        let id = item.id;
        let bitmap = item.image.bitmap_for_display(112.0, &item.crop);
        let pixels = s.editor.images.pixels(&item.image, bitmap);
        let thumbnail = el()
            .size(52.0, 34.0)
            .radius(4.0)
            .clip_rounded(4.0)
            .fill(ink.tile)
            .child(el().w_full().h_full().pixels_fit(&pixels, SurfaceFit::Fit))
            .child(el().absolute(0.0, 0.0).w_full().h_full().radius(4.0).border(1.0, ink.border).inert());
        let title = trf("Layer %lld", &[&number]);
        let mut r = row()
            .key(format!("layer-row-{number}"))
            .w_full()
            .h(44.0)
            .px(6.0)
            .gap(10.0)
            .items_center()
            .radius(c::RADIUS)
            .role("radio")
            .checked(selected)
            .label(title.clone())
            .child(thumbnail)
            .child(text(title).font(if selected { c::BODY_MEDIUM } else { BODY }).color(c::chip_fg(ink, selected)).grow(1.0))
            .on_press(move |s: &mut Clicke, tx: &mut Tx| actions::select(s, Some(id), tx))
            .on_secondary_press(move |s: &mut Clicke, at: PointerPress, tx: &mut Tx| actions::layer_menu(s, id, at, tx));
        if selected {
            r = r.fill(ink.tile_hover).border(1.0, ink.border_strong).child(icon(&glyphs::CHECKMARK, 13.0).color(ink.label));
        } else {
            r = ink.k.interactive(r);
        }
        rows.push(r);
    }
    let has_selection = session.selected_item().is_some();
    let can_delete = session.can_delete_selection();
    let arrange = row()
        .key("layer-buttons")
        .w_full()
        .gap(6.0)
        .pt(8.0)
        .flex_wrap()
        .child(c::button(ink, "layer-front", "Bring to Front", None, has_selection, Some("Bring the selected layer to the front"), |s, tx| {
            if let Some(id) = s.editor.session.as_ref().and_then(|x| x.selected) {
                actions::bring_to_front(s, id, tx);
            }
        }))
        .child(c::button(ink, "layer-back", "Send to Back", None, has_selection, Some("Send the selected layer to the back"), |s, tx| {
            if let Some(id) = s.editor.session.as_ref().and_then(|x| x.selected) {
                actions::send_to_back(s, id, tx);
            }
        }))
        .child(c::button(ink, "layer-apply-all", "Apply Style to All", None, has_selection, Some("Give every layer the frame, corners and shadow of the selected one"), |s, tx| {
            let Some(style) = s.editor.session.as_ref().and_then(|x| x.selected_item()).map(|i| i.style.clone()) else { return };
            edit(s, tx, |doc, _| doc.apply_style_to_all(&style));
        }))
        .child(
            c::button(ink, "layer-delete", "Delete", Some(&glyphs::TRASH), can_delete, Some("Delete the selected layer (⌫)"), |s, tx| {
                actions::delete_selected(s, tx);
            })
            .label(tr("Delete Layer")),
        );
    rows.push(arrange);
    c::section(ink, "layers", Some(c::header(ink, "Layers", None)), rows, None)
}

/// Nothing selected (`ContentUnavailableView`).
fn no_selection(ink: &Ink) -> El {
    col()
        .key("no-selection")
        .w_full()
        .px(c::PADDING)
        .py(24.0)
        .gap(6.0)
        .items_center()
        .child(icon(&glyphs::CURSOR_CLICK, 24.0).color(ink.faint))
        .child(text(tr("No Image Selected")).font(c::BODY_MEDIUM).color(ink.label))
        .child(text(tr("Click an image on the canvas to change its frame, shadow and position.")).font(c::CALLOUT).color(ink.secondary).wrap().align(rune::Align::Center))
}

// MARK: - Frame

fn frame(s: &Clicke, ink: &Ink, item: &CanvasItem, overlays: &mut Vec<El>) -> El {
    let current = FrameChoice::of(&item.style);
    let tiles: Vec<El> = FrameChoice::ALL.into_iter().map(|choice| frame_tile(s, ink, item, choice, current == choice)).collect();
    let mut rows = vec![row().key("frame-tiles").w_full().gap(4.0).py(4.0).children(tiles)];
    let style = &item.style;
    match style.mockup {
        Mockup::Glass => {
            let glass = c::segmented(
                ink,
                "glass-style",
                "Glass",
                vec![Segment::title(tr("Frosted")), Segment::title(tr("Clear"))],
                Some(usize::from(style.glass == GlassStyle::Clear)),
                false,
                c::CHIP_HEIGHT,
                true,
                |s, i, tx| edit_item(s, tx, |item| item.style.glass = if i == 1 { GlassStyle::Clear } else { GlassStyle::Frosted }),
            );
            rows.push(c::labeled(ink, "glass-row", "Glass", glass));
            rows.push(frame_width(ink, style));
        }
        Mockup::Border => {
            rows.push(frame_width(ink, style));
            let open = s.editor.studio.inspector.color_open.as_deref() == Some("border-color");
            let well = c::color_well(
                ink,
                overlays,
                "border-color",
                tr("Border Color"),
                style.border_color,
                open,
                |s, open, tx| toggle_color(s, "border-color", open, tx),
                |s, color, done, tx| edit_item_live(s, "border-color", done, tx, |item| item.style.border_color = color),
            );
            rows.push(c::labeled(ink, "border-color-row", "Border Color", well));
        }
        Mockup::None | Mockup::Window => {}
    }
    c::section(ink, "frame", Some(c::header(ink, "Frame", Some(tr(current.title())))), rows, None)
}

fn frame_width(ink: &Ink, style: &LayerStyle) -> El {
    c::slider(ink, "frame-width", "Width", style.frame_width, (1.0, 40.0), Some(1.0), SliderUnit::Points, Some(LayerStyle::default().frame_width), true, |s, v, done, tx| {
        edit_item_live(s, "frame-width", done, tx, |item| item.style.frame_width = v)
    })
}

/// A frame choice as a close-up of the selected layer's top-left corner, framed that way, on
/// the canvas's background, with its name under it.
fn frame_tile(s: &Clicke, ink: &Ink, item: &CanvasItem, choice: FrameChoice, selected: bool) -> El {
    let width = 48.0;
    let title = tr(choice.title());
    let tile = c::picture(ink, format!("frame-{choice:?}").to_lowercase(), title.clone(), [width, TILE_HEIGHT], TILE_RADIUS, selected, close_up(s, item, choice, [width, TILE_HEIGHT]), move |s, tx| {
        edit_item(s, tx, |item| choice.apply(&mut item.style))
    });
    col().key(format!("frame-choice-{choice:?}").to_lowercase())
        .grow(1.0)
        .shrink()
        .flex_basis(0.0)
        .min_w(0.0)
        .gap(4.0)
        .items_center()
        .child(tile)
        .child(text(title).font(CAPTION).color(if selected { ink.label } else { ink.faint }).w_full().align(rune::Align::Center).truncate().a11y_hidden())
}

/// The close-up (`FrameCloseUp`): a canvas just around the corner, with a small shadow.
fn close_up(s: &Clicke, item: &CanvasItem, choice: FrameChoice, tile: [f32; 2]) -> El {
    let Some(session) = &s.editor.session else { return el() };
    let mut shown = item.clone();
    choice.apply(&mut shown.style);
    shown.style.shadow = LayerShadow { enabled: true, radius: 6.0, opacity: 0.3, offset_y: 2.0 };
    let size = item.image_size();
    let corner = choices::close_up_size(size);
    let [ux, uy, uw, uh] = item.crop.unit_rect();
    shown.crop = LayerCrop::from_unit_rect([ux, uy, uw * corner[0] / size[0].max(1.0), uh * corner[1] / size[1].max(1.0)]);
    shown.offset = [0.0, 0.0];
    shown.scale = 100.0;
    shown.rotation = 0.0;
    shown.rotation_x = 0.0;
    shown.rotation_y = 0.0;
    let unit = choices::close_up_unit(tile[0] as f64, &shown.style);
    let mut config = session.doc.config.clone();
    config.canvas_preset_id = None;
    config.padding = 60.0 / unit;
    let items = [shown];
    let geometry = CanvasGeometry::new(&config, &items);
    let background = s.editor.background.borrow().current();
    let paint = Paint {
        config: &config,
        items: &items,
        geometry: &geometry,
        zoom: unit,
        device_scale: 2.0,
        full_resolution: false,
        images: &s.editor.images,
        background: background.as_ref(),
        checkerboard: None,
    };
    let x = tile[0] as f64 * 0.22 - 60.0;
    let y = tile[1] as f64 * 0.26 - 60.0;
    canvas::compose(&paint).absolute(x as f32, y as f32).inert()
}

// MARK: - Shadow & Corners

fn shadow_and_corners(ink: &Ink, style: &LayerStyle) -> El {
    let defaults = LayerStyle::default();
    let shadow = style.shadow;
    let on = shadow.enabled;
    let rows = vec![
        c::slider(ink, "corner-radius", "Corner Radius", style.corner_radius, (0.0, 80.0), Some(1.0), SliderUnit::Points, Some(defaults.corner_radius), true, |s, v, done, tx| {
            edit_item_live(s, "corner-radius", done, tx, |item| item.style.corner_radius = v)
        }),
        c::switch(ink, "shadow", "Shadow", on, true, None, |s, tx| edit_item(s, tx, |item| item.style.shadow.enabled = !item.style.shadow.enabled)),
        c::slider(ink, "shadow-blur", "Blur", shadow.radius, (0.0, 120.0), Some(1.0), SliderUnit::Points, Some(defaults.shadow.radius), on, |s, v, done, tx| {
            edit_item_live(s, "shadow-blur", done, tx, |item| item.style.shadow.radius = v)
        }),
        c::slider(ink, "shadow-opacity", "Opacity", shadow.opacity, (0.0, 1.0), None, SliderUnit::Fraction, Some(defaults.shadow.opacity), on, |s, v, done, tx| {
            edit_item_live(s, "shadow-opacity", done, tx, |item| item.style.shadow.opacity = v)
        }),
        c::slider(ink, "shadow-offset", "Offset", shadow.offset_y, (-60.0, 120.0), Some(1.0), SliderUnit::Points, Some(defaults.shadow.offset_y), on, |s, v, done, tx| {
            edit_item_live(s, "shadow-offset", done, tx, |item| item.style.shadow.offset_y = v)
        }),
    ];
    c::section(ink, "shadow-corners", Some(c::header(ink, "Shadow & Corners", None)), rows, None)
}

// MARK: - Padding & Position

fn position(ink: &Ink, doc: &Document, item: Option<&CanvasItem>) -> El {
    let mut rows = vec![padding_slider(ink, doc.config.padding)];
    if let Some(item) = item {
        rows.push(c::slider(ink, "layer-size", "Size", item.scale, CanvasItem::SCALE_RANGE, Some(1.0), SliderUnit::Percent, Some(100.0), true, |s, v, done, tx| {
            edit_item_live(s, "layer-size", done, tx, |item| item.scale = v)
        }));
        let rotation = row()
            .gap(6.0)
            .items_center()
            .child(c::value(ink, ink.format(SliderUnit::Degrees, item.rotation)).min_w(40.0).align(rune::Align::End).mr(4.0))
            .child(c::icon_button(ink, "rotate-left", &glyphs::ROTATE_LEFT, "Rotate Left", "Rotate 90° left", true, |s, tx| {
                edit_item(s, tx, |item| item.rotation = choices::quarter_turn(item.rotation, false))
            }))
            .child(c::icon_button(ink, "rotate-right", &glyphs::ROTATE_RIGHT, "Rotate Right", "Rotate 90° right", true, |s, tx| {
                edit_item(s, tx, |item| item.rotation = choices::quarter_turn(item.rotation, true))
            }));
        rows.push(c::labeled(ink, "rotation", "Rotation", rotation));
        rows.push(c::slider(ink, "tilt-vertical", "Vertical Tilt", item.rotation_x, (-60.0, 60.0), Some(1.0), SliderUnit::Degrees, Some(0.0), true, |s, v, done, tx| {
            edit_item_live(s, "tilt-vertical", done, tx, |item| item.rotation_x = v)
        }));
        rows.push(c::slider(ink, "tilt-horizontal", "Horizontal Tilt", item.rotation_y, (-60.0, 60.0), Some(1.0), SliderUnit::Degrees, Some(0.0), true, |s, v, done, tx| {
            edit_item_live(s, "tilt-horizontal", done, tx, |item| item.rotation_y = v)
        }));
    }
    let mut buttons = row().key("position-buttons").w_full().gap(6.0).pt(8.0).flex_wrap().child(center_button(ink));
    if let Some(item) = item {
        buttons = buttons.child(c::button(ink, "reset-transform", "Reset Transform", Some(&glyphs::COUNTERCLOCKWISE), choices::has_transform(item), Some("Restore the size, rotation and tilt"), |s, tx| {
            edit_item(s, tx, choices::reset_transform)
        }));
    }
    rows.push(buttons);
    if let Some(item) = item.filter(|i| !i.crop.is_full()) {
        let rect = item.crop.pixel_rect(item.image.pixel_size());
        let (w, h) = (rect[2].round() as u32, rect[3].round() as u32);
        let id = item.id;
        let cropped = row()
            .gap(8.0)
            .items_center()
            .child(c::value(ink, format!("{} px", choices::dimensions(w, h))))
            .child(c::button(ink, "reset-crop", "Reset Crop", None, true, Some("Show the whole image again"), move |s, tx| actions::reset_crop(s, id, tx)));
        rows.push(c::labeled(ink, "cropped", "Cropped", cropped));
    }
    c::section(ink, "position", Some(c::header(ink, "Padding & Position", None)), rows, None)
}

fn padding_slider(ink: &Ink, padding: f64) -> El {
    c::slider(ink, "padding", "Padding", padding, (0.0, 400.0), Some(1.0), SliderUnit::Points, Some(80.0), true, |s, v, done, tx| {
        edit_live(s, "padding", done, tx, |doc, _| doc.config.padding = v)
    })
}

fn center_button(ink: &Ink) -> El {
    c::button(ink, "center-layers", "Center Layers", Some(&glyphs::ALIGN_CENTER), true, Some("Move the images to the middle of the canvas"), |s, tx| edit(s, tx, |doc, _| doc.center_layers()))
}
