//! Annotate's canvas (`AnnotationCanvasView.swift`, `AnnotateCanvasArea.swift`): the image and
//! its annotations at the viewport's zoom, the selection's chrome, the text field, the zoom
//! control; the pointer (drawing, selecting, moving), scrolling and zooming (scroll, pinch,
//! Space or the middle button to pan, ⌘-scroll to zoom), the context menu.

use clicke_core::annotate::geometry::{self, AnnotationHandle};
use clicke_core::annotate::model::{AnnotationModel, Modifiers};
use clicke_core::annotate::object::{AnnotationKind, AnnotationShape, Arrangement};
use clicke_core::annotate::text::TextLayout;
use clicke_core::annotate::tool::AnnotationTool;
use clicke_core::annotate::typography::{FontFamily, SystemDesign, TextAlignment};
use clicke_core::annotate::viewport::Viewport;
use rune::{
    Align, Color, Cursor, Cx, Drag, El, Family, MagnifyEvent, Mods, Phase, PointerButton, PointerEvent, PopupItem, PopupMenu, Tx, WheelEvent, el, row,
};

use super::chrome::{self, Colors};
use super::render::{self, Paint, TextColors};
use super::{Session, edit, keys};
use crate::app::Clicke;
use crate::editor::canvas::gray;
use crate::editor::inspector::controls::{self as c, Ink};
use rune_theme_opencode::icons;
use crate::i18n::tr_pro as tr;

pub const CANVAS_KEY: &str = "annotate-canvas";
pub const FIELD_KEY: &str = "annotate-text-field";
const ZOOM_MENU_KEY: &str = "annotate-zoom-level";

/// The zoom levels of the zoom control's menu.
const ZOOM_LEVELS: [f64; 4] = [0.5, 1.0, 2.0, 4.0];

pub fn view(s: &Clicke, cx: &mut Cx<Clicke>, size: [f32; 2]) -> El {
    let ink = Ink::new(cx);
    let dark = ink.dark;
    let background = crate::ui::tone::under_page_bg(dark);
    let Some(session) = s.annotate.session.as_deref() else {
        return el().w_full().h_full().fill(background).items_center().justify_center().child(preparing(&ink));
    };
    session.view_size.set([size[0] as f64, size[1] as f64]);
    let viewport = session.viewport();
    let zoom = viewport.zoom();
    let device_scale = cx.env().scale.max(1.0) as f64;
    let model = &session.model;
    let canvas_size = model.canvas_size();
    // Past the preview's sharpness, the image itself.
    let preview_density = session.preview.width as f64 / canvas_size[0].max(1.0);
    let shows_full = session.preview.width != session.base.width && zoom * device_scale > preview_density * 1.05;
    let base = if shows_full { &session.base_pixels } else { &session.preview_pixels };
    let patches = session.patches.borrow_mut().get(model.objects(), &session.preview, canvas_size, zoom * device_scale, crate::editor::worker_handle(s));
    let image_rect = viewport.image_rect();
    let image = render::compose(&Paint { objects: model.objects(), canvas_size, zoom, device_scale, base: Some(base), draws_base: true, patches: &patches })
        .absolute(image_rect.x as f32, image_rect.y as f32)
        .inert();
    let mut children = vec![image, chrome::view(model, &viewport, Colors { ink: ink.k.c.bg_accent, on_ink: Color::WHITE })];
    if let Some(field) = text_field(session, &viewport) {
        children.push(field);
    }
    children.push(zoom_control(&ink, &viewport));
    el().key(CANVAS_KEY)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(background)
        .clip_rounded(0.0)
        .focusable(true)
        .role("group")
        .label(tr("Annotations"))
        .cursor(cursor(session, &viewport))
        .pointer_buttons([PointerButton::Middle])
        .on_drag(drag)
        .on_pointer_move_local(pointer_moved)
        .on_hover_change(|s: &mut Clicke, inside: bool, _: &mut Tx| {
            if !inside && let Some(session) = &mut s.annotate.session {
                session.pointer = None;
                session.model.hovered_id = None;
            }
        })
        .on_wheel(wheel)
        .on_magnify(magnify)
        .on_smart_magnify(smart_magnify)
        .on_secondary_press_local(context_menu)
        .on_key_up(keys::key_up)
        .children(children)
}

/// While the image is prepared.
fn preparing(ink: &Ink) -> El {
    rune_kit::Spinner::new().size(28.0).color(ink.secondary).build(&ink.k).role("progressbar").label(tr("Preparing the image"))
}

fn modifiers(mods: Mods) -> Modifiers { Modifiers { shift: mods.shift, option: mods.alt, command: mods.cmd } }

// MARK: - Pointer

fn drag(s: &mut Clicke, d: &mut Drag, tx: &mut Tx) {
    let Some(session) = s.annotate.session.as_deref_mut() else { return };
    session.view_size.set([d.w as f64, d.h as f64]);
    session.fit_view();
    let view = [d.x as f64, d.y as f64];
    let point = session.image_point(view);
    let mods = modifiers(tx.mods());
    match d.phase {
        Phase::Down => {
            let middle = tx.button() == PointerButton::Middle;
            if middle || (session.space_down && !session.model.is_creating()) {
                session.pan = Some(view);
                return;
            }
            let clicks = d.clicks;
            edit(s, tx, |m| m.pointer_down(point, mods, clicks));
            if s.annotate.session.as_ref().is_some_and(|x| x.model.editing_text_id().is_none()) {
                tx.focus(CANVAS_KEY, false);
            }
        }
        Phase::Move => {
            if let Some(last) = session.pan {
                session.viewport.pan(view[0] - last[0], view[1] - last[1]);
                session.pan = Some(view);
                return;
            }
            session.pointer = Some(view);
            edit(s, tx, |m| m.pointer_dragged(point, mods));
        }
        Phase::Up => {
            if session.pan.take().is_some() {
                return;
            }
            if d.cancelled() {
                edit(s, tx, |m| m.cancel());
            } else {
                edit(s, tx, |m| m.pointer_up(point, mods));
            }
        }
    }
}

fn pointer_moved(s: &mut Clicke, e: PointerEvent, _: &mut Tx) {
    let Some(session) = s.annotate.session.as_deref_mut() else { return };
    if e.pressing {
        return;
    }
    session.pointer = Some([e.x as f64, e.y as f64]);
    let point = session.image_point([e.x as f64, e.y as f64]);
    let hit = geometry::topmost(session.model.objects(), point, session.model.metrics.tolerance).map(|o| o.id);
    session.model.hovered_id = hit;
}

/// The pointer's shape at the last pointer position.
fn cursor(session: &Session, viewport: &Viewport) -> Cursor {
    let model = &session.model;
    if session.pan.is_some() {
        return Cursor::Grabbing;
    }
    if session.space_down && !model.is_creating() {
        return Cursor::Grab;
    }
    let Some(view) = session.pointer else { return Cursor::Default };
    let point = viewport.image_point(geometry::Point::new(view[0], view[1]));
    if let Some(selected) = model.single_selection()
        && let Some(handle) = geometry::handle_at(selected, point, model.metrics.handle_radius)
    {
        return match handle {
            AnnotationHandle::TopLeft | AnnotationHandle::BottomRight => Cursor::ResizeNwse,
            AnnotationHandle::TopRight | AnnotationHandle::BottomLeft => Cursor::ResizeNesw,
            AnnotationHandle::Top | AnnotationHandle::Bottom => Cursor::ResizeNs,
            AnnotationHandle::Left | AnnotationHandle::Right => Cursor::ResizeEw,
            AnnotationHandle::Start | AnnotationHandle::End | AnnotationHandle::Bend => Cursor::Crosshair,
        };
    }
    if model.is_dragging() {
        return if model.is_creating() { Cursor::Crosshair } else { Cursor::Default };
    }
    if geometry::topmost(model.objects(), point, model.metrics.tolerance).is_some() {
        return Cursor::Default;
    }
    match model.tool() {
        AnnotationTool::Select => Cursor::Default,
        AnnotationTool::Text => Cursor::Text,
        _ => Cursor::Crosshair,
    }
}

// MARK: - Zoom and scroll

/// Changes the viewport (after following the canvas's size).
fn zoom_with(s: &mut Clicke, change: impl FnOnce(&mut Viewport)) -> bool {
    let Some(session) = s.annotate.session.as_deref_mut() else { return false };
    session.fit_view();
    change(&mut session.viewport);
    session.fit_view();
    true
}

fn wheel(s: &mut Clicke, e: WheelEvent, _: &mut Tx) -> bool {
    let anchor = geometry::Point::new(e.x as f64, e.y as f64);
    if e.mods.cmd || e.mods.alt {
        // ⌘-scroll (or ⌥-scroll) zooms around the pointer.
        let delta = if e.precise { e.dy as f64 } else { (e.dy as f64).clamp(-40.0, 40.0) * 0.4 };
        return zoom_with(s, |v| v.set_zoom(v.zoom() * (delta * 0.01).exp(), Some(anchor)));
    }
    zoom_with(s, |v| v.pan(e.dx as f64, e.dy as f64))
}

fn magnify(s: &mut Clicke, e: MagnifyEvent, _: &mut Tx) -> bool {
    let anchor = geometry::Point::new(e.x as f64, e.y as f64);
    zoom_with(s, |v| v.set_zoom(v.zoom() * (1.0 + e.delta as f64), Some(anchor)))
}

fn smart_magnify(s: &mut Clicke, x: f32, y: f32, _: &mut Tx) -> bool {
    let anchor = geometry::Point::new(x as f64, y as f64);
    zoom_with(s, |v| {
        if (v.zoom() - v.fit_zoom()).abs() < 0.01 {
            v.set_zoom((v.fit_zoom() * 2.0).max(1.0), Some(anchor));
        } else {
            v.zoom_to_fit();
        }
    })
}

pub fn zoom_in(s: &mut Clicke) -> bool { zoom_with(s, |v| v.set_zoom(v.stepped_zoom(true), None)) }
pub fn zoom_out(s: &mut Clicke) -> bool { zoom_with(s, |v| v.set_zoom(v.stepped_zoom(false), None)) }
pub fn zoom_to_fit(s: &mut Clicke) -> bool { zoom_with(s, |v| v.zoom_to_fit()) }
pub fn zoom_to_actual_size(s: &mut Clicke) -> bool { zoom_with(s, |v| v.set_zoom(1.0, None)) }

/// "100 %", in the app's language.
pub fn percent(zoom: f64) -> String {
    let p = (zoom * 100.0).round() as i64;
    if crate::i18n::uses_french() { format!("{p}\u{202f}%") } else { format!("{p}%") }
}

/// − 100 % +, floating over the bottom of the canvas.
fn zoom_control(ink: &Ink, viewport: &Viewport) -> El {
    let button = |key: &str, glyph: &'static rune::Icon, title: &str, help: &str, press: fn(&mut Clicke) -> bool| {
        c::bar_button(ink, key, glyph, tr(title), tr(help), true, move |s: &mut Clicke, _: &mut Tx| {
            press(s);
        })
    };
    let level = c::zoom_level(ink, ZOOM_MENU_KEY, percent(viewport.zoom()), tr("Zoom"), tr("Choose a zoom level"), show_zoom_menu);
    let bar = c::zoom_bar(
        ink,
        "annotate-zoom",
        button("annotate-zoom-out", &icons::MINUS, "Zoom Out", "Zoom Out (⌘−)", zoom_out),
        level,
        button("annotate-zoom-in", &icons::PLUS, "Zoom In", "Zoom In (⌘+)", zoom_in),
    )
    // Its padding isn't the canvas: no drawing there.
    .on_press(|_: &mut Clicke, _: &mut Tx| {});
    row().absolute(0.0, 0.0).w_full().h_full().items_end().justify_center().pb(18.0).child(bar)
}

fn show_zoom_menu(_: &mut Clicke, tx: &mut Tx) {
    let mut menu = PopupMenu::new().item(PopupItem::new("fit", tr("Zoom to Fit"))).item(PopupItem::new("actual", tr("Actual Size"))).separator();
    for (i, level) in ZOOM_LEVELS.iter().enumerate() {
        menu = menu.item(PopupItem::new(format!("level-{i}"), percent(*level)));
    }
    tx.popup_menu(menu, ZOOM_MENU_KEY, |s: &mut Clicke, picked: Option<&str>, _: &mut Tx| match picked {
        Some("fit") => {
            zoom_to_fit(s);
        }
        Some("actual") => {
            zoom_to_actual_size(s);
        }
        Some(other) => {
            if let Some(level) = other.strip_prefix("level-").and_then(|i| i.parse::<usize>().ok()).and_then(|i| ZOOM_LEVELS.get(i)) {
                zoom_with(s, |v| v.set_zoom(*level, None));
            }
        }
        None => {}
    });
}

// MARK: - Text field

/// The field over the text being typed: the canvas draws the text, the field only its caret and
/// selection (its glyphs are clear), at the same place, size and spacing.
fn text_field(session: &Session, viewport: &Viewport) -> Option<El> {
    let model = &session.model;
    let id = model.editing_text_id()?;
    let object = model.document().object(id)?;
    let AnnotationShape::Box(rect) = object.shape else { return None };
    let layout = TextLayout::make(&object.text, &object.style);
    let zoom = viewport.zoom();
    let origin = viewport.view_point(geometry::Point::new(rect.x + layout.text_origin.x, rect.y + layout.text_origin.y));
    let width = layout.text_size[0] * zoom + 4.0 * zoom + 2.0;
    let height = layout.text_size[1] * zoom;
    let typography = &object.style.typography;
    let css_weight = (typography.weight as usize + 1) as f32 * 100.0;
    let mut style = rune::TextStyle::new((layout.font.size * zoom) as f32, css_weight)
        .family(family(&typography.family))
        .lh((layout.line_height * zoom) as f32)
        .tracking((layout.kern * zoom) as f32);
    if typography.is_italic {
        style = style.italic();
    }
    let colors = TextColors::new(&object.style);
    let align = match typography.alignment {
        TextAlignment::Left => Align::Start,
        TextAlignment::Center => Align::Center,
        TextAlignment::Right => Align::End,
    };
    Some(
        rune::text_input(&session.field, style)
            .key(FIELD_KEY)
            .absolute(origin.x as f32, origin.y as f32)
            .w(width as f32)
            .min_h(height as f32)
            .align(align)
            .color(Color::TRANSPARENT)
            .caret_color(render::color(colors.text))
            .selection_color(gray(0.5, 0.35))
            .return_inserts_newline(true)
            .on_edit_opt(|s: &mut Clicke| s.annotate.session.as_deref_mut().map(|x| &mut x.field))
            .on_input_change(|s: &mut Clicke, tx: &mut Tx| {
                let Some(typed) = s.annotate.session.as_ref().map(|x| x.field.text.clone()) else { return };
                edit(s, tx, |m| m.update_editing_text(&typed));
            })
            .on_submit(|s: &mut Clicke, tx: &mut Tx| {
                edit(s, tx, AnnotationModel::end_text_editing);
            })
            .on_input_key(|s: &mut Clicke, key: &rune::KeyEvent, tx: &mut Tx| {
                if key.key == rune::Key::Escape {
                    edit(s, tx, AnnotationModel::end_text_editing);
                    return true;
                }
                false
            }),
    )
}

/// The family for Rune's text (the field's caret and selection; the font picker's names).
pub fn family(family: &FontFamily) -> Family {
    match family.system_design() {
        Some(SystemDesign::Monospaced) => Family::SystemMono,
        // Not ported yet: SF Pro Rounded and New York for the field (its glyphs are clear).
        Some(_) => Family::Sans,
        None => Family::Named(intern(family.raw())),
    }
}

/// Family names live as long as the app (Rune's families are `&'static str`): each once.
fn intern(name: &str) -> &'static str {
    use std::collections::HashSet;
    use std::sync::Mutex;
    static NAMES: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    let names = names.get_or_insert_with(HashSet::new);
    if let Some(known) = names.get(name) {
        return known;
    }
    let leaked: &'static str = Box::leak(name.to_string().into_boxed_str());
    names.insert(leaked);
    leaked
}

// MARK: - Context menu

fn context_menu(s: &mut Clicke, e: PointerEvent, tx: &mut Tx) {
    let Some(session) = s.annotate.session.as_deref_mut() else { return };
    session.fit_view();
    let point = session.image_point([e.x as f64, e.y as f64]);
    edit(s, tx, AnnotationModel::end_text_editing);
    let Some(session) = s.annotate.session.as_deref_mut() else { return };
    let hit = geometry::topmost(session.model.objects(), point, session.model.metrics.tolerance).map(|o| (o.id, o.kind));
    if let Some((id, _)) = hit
        && !session.model.selection().contains(&id)
    {
        session.model.set_selection([id].into_iter().collect());
    }
    let model = &session.model;
    let can_paste = keys::can_paste();
    let item = |id: &str, title: &str, key: Option<&str>, enabled: bool| {
        let item = PopupItem::new(id, tr(title)).enabled(enabled);
        match key.and_then(|k| k.parse().ok()) {
            Some(shortcut) => item.key_equivalent(shortcut),
            None => item,
        }
    };
    let mut menu = PopupMenu::new();
    if hit.is_some() {
        if model.single_selection().is_some_and(|o| o.kind == AnnotationKind::Text) {
            menu = menu.item(item("edit-text", "Edit Text", Some("enter"), true)).separator();
        }
        menu = menu
            .item(item("cut", "Cut", Some("cmd+x"), true))
            .item(item("copy", "Copy", Some("cmd+c"), true))
            .item(item("paste", "Paste", Some("cmd+v"), can_paste))
            .item(item("duplicate", "Duplicate", Some("cmd+d"), true))
            .item(item("delete", "Delete", None, true))
            .separator();
        for (i, arrangement) in Arrangement::ALL.into_iter().enumerate() {
            menu = menu.item(item(&format!("arrange-{i}"), arrangement.title(), Some(keys::arrangement_shortcut(arrangement)), model.can_arrange(arrangement)));
        }
    } else {
        menu = menu.item(item("paste", "Paste", Some("cmd+v"), can_paste)).item(item("select-all", "Select All", Some("cmd+a"), !model.objects().is_empty()));
    }
    tx.popup_menu(menu, (e.window_x, e.window_y), |s: &mut Clicke, picked: Option<&str>, tx: &mut Tx| {
        let Some(picked) = picked else { return };
        match picked {
            "edit-text" => {
                let id = s.annotate.session.as_ref().and_then(|x| x.model.single_selection()).map(|o| o.id);
                if let Some(id) = id {
                    edit(s, tx, |m| m.begin_text_editing(id));
                }
            }
            "cut" => keys::cut(s, tx),
            "copy" => {
                keys::copy(s);
            }
            "paste" => {
                keys::paste(s, tx);
            }
            "duplicate" => {
                edit(s, tx, AnnotationModel::duplicate_selection);
            }
            "delete" => {
                edit(s, tx, AnnotationModel::delete_selection);
            }
            "select-all" => {
                edit(s, tx, AnnotationModel::select_all);
            }
            other => {
                if let Some(arrangement) = other.strip_prefix("arrange-").and_then(|i| i.parse::<usize>().ok()).and_then(|i| Arrangement::ALL.get(i)) {
                    edit(s, tx, |m| m.arrange(*arrangement));
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_names_are_interned_once() {
        let a = intern("Avenir Next");
        let b = intern("Avenir Next");
        assert!(std::ptr::eq(a, b));
    }

    #[test]
    fn percents_are_whole() {
        assert_eq!(percent(0.5), "50%");
        assert_eq!(percent(1.0), "100%");
    }
}
