//! Redact's main area (`RedactionCanvasView.swift`): the image with its marked areas, fitted in
//! the view or zoomed and scrolled. Drag across the image to mark an area; click one to select
//! it, drag it or its corners to change it; right-click one for its style. What was found but
//! isn't hidden is outlined in orange. Pinch or use the zoom control to zoom, scroll to move.

use clicke_core::document::choices::SliderUnit;
use clicke_core::redact::RedactionStyle;
use clicke_core::redact::model::{Corner, HitTarget, InteractionKind};
use clicke_core::redact::viewport::{CanvasLayout, Viewport};
use clicke_core::text::Rect;
use rune::{Color, Cursor, Cx, Drag, El, Icon, MagnifyEvent, Phase, PointerEvent, PopupItem, PopupMenu, Tx, WheelEvent, el, icon, row, text};

use super::{Session, Zoom, adopt_draft_patch, changed, edit, session_mut, status_message, zoom};
use crate::app::Clicke;
use crate::editor::canvas::{gray, srgb};
use crate::editor::inspector::controls::{self as c, BODY, Ink};
use rune_theme_opencode::icons;
use crate::editor::studio::crossfade;
use crate::i18n::tr;

const HANDLE_SIZE: f64 = 11.0;
const HANDLE_HIT_RADIUS: f64 = 10.0;
/// Smallest region side, in points, kept when drawing or resizing.
const MINIMUM_SIDE_POINTS: f64 = 4.0;

/// The canvas, `size` points large.
pub fn view(s: &Clicke, cx: &mut Cx<Clicke>, size: [f32; 2]) -> El {
    let Some(session) = &s.redact.session else { return el() };
    let ink = Ink::new(cx);
    let container = [size[0] as f64, size[1] as f64];
    session.container.set(container);
    let editor = &session.editor;
    let layout = session.viewport.layout(editor.pixel_size(), editor.pixels_per_point(), container);
    let offset = session.viewport.offset(&layout);
    let t = layout.transform;
    // Content points to the canvas's points.
    let place = |rect: Rect| rect.offset(-offset[0], -offset[1]);
    let device_scale = cx.env().scale.max(1.0) as f64;

    let mut root = el()
        .key("redact-canvas")
        .w_full()
        .h_full()
        .clip_rounded(0.0)
        .role("group")
        .label(tr("Image"))
        .help(tr("Drag across the image to hide an area."))
        .on_drag(drag)
        .on_pointer_move_local(|s: &mut Clicke, e: PointerEvent, _tx: &mut Tx| hover(s, Some([e.x as f64, e.y as f64])))
        .on_hover_change(|s: &mut Clicke, inside: bool, _tx: &mut Tx| {
            if !inside {
                hover(s, None);
            }
        })
        .on_secondary_press_local(context_menu)
        .on_wheel(|s: &mut Clicke, w: WheelEvent, _tx: &mut Tx| scroll(s, [w.dx as f64, w.dy as f64]))
        .on_magnify(magnify)
        .cursor(cursor(session));

    // The image: the working copy, or the full-resolution pixels when zoomed in further than
    // the copy can show.
    let image_rect = place(t.image_rect);
    let copy_scale = session.copy.as_ref().map_or(1.0, |c| c.scale);
    let pixels = match &session.display {
        Some(display) if t.scale * device_scale <= copy_scale * 1.05 => display,
        _ => &session.full,
    };
    root = root
        .child(boxed(el().key("image-shadow"), image_rect).fill(crate::ui::tone::window_bg(ink.dark)).shadow(4.0, 24.0, Color::BLACK.alpha(0.22)))
        .child(boxed(el().key("image"), image_rect).pixels(pixels));

    // The live preview of each region's effect.
    for region in editor.preview_regions() {
        let key = format!("effect-{}", region.id);
        if region.style == RedactionStyle::Solid {
            root = root.child(boxed(el().key(key), place(t.view_rect(&region.rect))).fill(gray(region.fill.white_level(), 1.0)));
        } else if let Some(patch) = session.patches.get(&region.id) {
            root = root.child(boxed(el().key(key), place(t.view_rect(&patch.preview.source_rect))).pixels(&patch.pixels));
        }
    }

    // What was found but is shown: a dashed orange outline, so it can be reviewed.
    let orange = if ink.dark { srgb(1.0, 0.624, 0.039, 1.0) } else { srgb(1.0, 0.584, 0.0, 1.0) };
    for finding in editor.findings().iter().filter(|f| !editor.is_hidden(f.id)) {
        let lit = editor.highlighted == Some(finding.id);
        let rect = place(t.view_rect(&finding.rect));
        root = root.child(
            boxed(el().key(format!("finding-{}", finding.id)), rect)
                .border(if lit { 2.5 } else { 1.5 }, orange)
                .border_dash(5.0, 3.0)
                .fill(orange.alpha(if lit { 0.18 } else { 0.06 }))
                .inert(),
        );
    }

    // Region outlines, the draft's outline and the selection's handles.
    let hovered = hovered_region(session).or(editor.highlighted);
    for region in editor.ordered_regions() {
        let rect = place(t.view_rect(&region.rect));
        let selected = editor.selected_id() == Some(region.id);
        root = root.child(outline(&ink, format!("outline-{}", region.id), rect, selected, hovered == Some(region.id)));
    }
    if let Some(draft) = editor.draft() {
        let rect = place(t.view_rect(&draft.rect));
        // Ink dashes on a solid halo of the inverse color: visible on any image.
        root = root.child(
            boxed(el().key("draft"), rect)
                .border(4.0, ink.on_ink.alpha(0.85))
                .inert()
                .child(el().absolute(1.0, 1.0).size((rect.w as f32 - 2.0).max(0.0), (rect.h as f32 - 2.0).max(0.0)).border(2.0, ink.ink).border_dash(6.0, 3.0)),
        );
    }
    if let Some(selected) = editor.selected_region() {
        let rect = place(t.view_rect(&selected.rect));
        for corner in Corner::ALL {
            let [x, y] = corner.point(&rect);
            let half = HANDLE_SIZE / 2.0;
            root = root.child(
                boxed(el().key(format!("handle-{corner:?}")), Rect::new(x - half, y - half, HANDLE_SIZE, HANDLE_SIZE))
                    .radius(HANDLE_SIZE as f32 / 2.0)
                    .fill(ink.on_ink)
                    .border(2.0, ink.ink)
                    .shadow(0.0, 3.0, Color::BLACK.alpha(0.3))
                    .inert(),
            );
        }
    }

    // How to start, or what went wrong (what was found is reported in the inspector).
    if let Some(banner) = banner(session, &ink) {
        root = root.child(banner);
    }
    if editor.can_edit() && !editor.is_applying() && !crate::editor::modes::is_finishing(s) {
        root = root.child(
            row()
                .key("redact-zoom-row")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .items_end()
                .justify_center()
                .pb(18.0)
                .child(zoom_control(&ink, &layout)),
        );
    }
    root
}

/// `e` at `rect`'s place and size.
fn boxed(e: El, rect: Rect) -> El { e.absolute(rect.x as f32, rect.y as f32).size(rect.w.max(0.0) as f32, rect.h.max(0.0) as f32) }

/// A region's outline: white and dashed when idle, solid ink on a halo of the inverse color
/// when selected (no accent blue).
fn outline(ink: &Ink, key: String, rect: Rect, selected: bool, highlighted: bool) -> El {
    let e = boxed(el().key(key), rect).inert();
    if selected {
        let inner = el().absolute(1.0, 1.0).size((rect.w as f32 - 2.0).max(0.0), (rect.h as f32 - 2.0).max(0.0)).border(2.5, ink.ink);
        return e.border(4.5, ink.on_ink.alpha(0.85)).child(inner);
    }
    // A dark line under the white dashes keeps the outline visible on light content.
    let e = e.border(if highlighted { 3.0 } else { 2.0 }, Color::BLACK.alpha(0.3)).child(
        el().absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .border(if highlighted { 2.5 } else { 1.5 }, Color::WHITE.alpha(if highlighted { 1.0 } else { 0.85 }))
            .border_dash(6.0, 3.0),
    );
    // Mid-gray shows on light and dark content alike.
    if highlighted { e.fill(gray(0.5, 0.2)) } else { e }
}

/// A message floating at the top of the canvas; presses go through it.
fn banner(session: &Session, ink: &Ink) -> Option<El> {
    let editor = &session.editor;
    let content = match editor.status() {
        Some(status) if status.is_error() => row()
            .gap(8.0)
            .items_center()
            .child(icon(&icons::WARNING, 16.0).color(ink.k.c.warning.icon))
            .child(text(status_message(status)).font(BODY).color(ink.label).wrap().shrink()),
        _ if editor.shows_hint() => row().child(text(tr("Drag over the image to hide an area, or click Find Sensitive Information.")).font(BODY).color(ink.label).wrap().align(rune::Align::Center).shrink()),
        _ => return None,
    };
    let capsule = c::floating(ink, row().max_w(560.0).px(14.0).py(8.0).role("status").child(content));
    Some(
        row()
            .key(format!("redact-banner-{}", editor.status().is_some()))
            .absolute(0.0, 0.0)
            .w_full()
            .justify_center()
            .pt(16.0)
            .px(24.0)
            .inert()
            .transition_motion(crossfade(), crossfade())
            .child(capsule),
    )
}

/// Zoom Out, the zoom (a menu: Zoom to Fit, Actual Size…) and Zoom In, floating over the canvas.
fn zoom_control(ink: &Ink, layout: &CanvasLayout) -> El {
    let percent = SliderUnit::Fraction.format(layout.zoom, ink.french);
    let menu = c::zoom_level(ink, "redact-zoom-menu", percent, tr("Zoom"), tr("Choose a zoom"), |_s: &mut Clicke, tx: &mut Tx| {
        let french = crate::i18n::uses_french();
        let mut menu = PopupMenu::new().item(PopupItem::new("fit", tr("Zoom to Fit"))).item(PopupItem::new("actual", tr("Actual Size"))).separator();
        for value in [0.5, 2.0, 4.0] {
            menu = menu.item(PopupItem::new(value.to_string(), SliderUnit::Fraction.format(value, french)));
        }
        tx.popup_menu(menu, "redact-zoom-menu", |s: &mut Clicke, pick: Option<&str>, tx: &mut Tx| match pick {
            Some("fit") => zoom(s, tx, Zoom::Fit),
            Some("actual") => zoom(s, tx, Zoom::ActualSize),
            Some(value) => {
                if let Ok(value) = value.parse::<f64>() {
                    zoom(s, tx, Zoom::To(value));
                }
            }
            None => {}
        });
    });
    c::zoom_bar(
        ink,
        "redact-zoom",
        zoom_button(ink, "redact-zoom-out", &icons::MINUS, "Zoom Out", "Zoom out", Viewport::can_zoom_out(layout), Zoom::Out),
        menu,
        zoom_button(ink, "redact-zoom-in", &icons::PLUS, "Zoom In", "Zoom in", Viewport::can_zoom_in(layout), Zoom::In),
    )
    .cursor(Cursor::Default)
}

fn zoom_button(ink: &Ink, key: &str, glyph: &'static Icon, title: &str, help: &str, enabled: bool, command: Zoom) -> El {
    c::bar_button(ink, key, glyph, tr(title), tr(help), enabled, move |s: &mut Clicke, tx: &mut Tx| zoom(s, tx, command))
}

// MARK: - Pointer

/// The region the pointer is over (not while dragging).
fn hovered_region(session: &Session) -> Option<u64> {
    if session.editor.interaction_kind().is_some() {
        return None;
    }
    session.hover.and_then(HitTarget::region)
}

/// What is under `point` (the canvas's points).
fn target_at(session: &Session, point: [f64; 2]) -> (HitTarget, [f64; 2]) {
    let layout = session.layout();
    let offset = session.viewport.offset(&layout);
    let content = [point[0] + offset[0], point[1] + offset[1]];
    (session.editor.hit_target(content, &layout.transform, HANDLE_HIT_RADIUS), layout.transform.pixel_point(content))
}

/// Drawing, moving or resizing, from the press to the release.
fn drag(s: &mut Clicke, d: &mut Drag, tx: &mut Tx) {
    let Some(session) = session_mut(s) else { return };
    let editor = &session.editor;
    if !editor.can_edit() || editor.is_applying() {
        return;
    }
    let point = [d.x as f64, d.y as f64];
    match d.phase {
        Phase::Down => {
            let (target, start) = target_at(session, [d.start_x as f64, d.start_y as f64]);
            let minimum = session.layout().transform.pixels(MINIMUM_SIDE_POINTS);
            session.editor.begin_interaction(target, start, minimum);
            session.hover = Some(target);
        }
        Phase::Move => {
            let (_, pixel) = target_at(session, point);
            session.editor.update_interaction(pixel);
        }
        Phase::Up => {
            if !d.cancelled() {
                let (_, pixel) = target_at(session, point);
                session.editor.update_interaction(pixel);
            }
            if let Some(id) = session.editor.end_interaction() {
                adopt_draft_patch(session, id);
            }
            // Hover events pause during a drag: what's under the pointer now.
            session.hover = None;
            hover(s, Some(point));
        }
    }
    changed(s, tx);
}

/// Also points the area out in the inspector's list. Only updated when it changes.
fn hover(s: &mut Clicke, point: Option<[f64; 2]>) {
    let Some(session) = session_mut(s) else { return };
    if session.editor.interaction_kind().is_some() {
        return;
    }
    let target = point.map(|p| target_at(session, p).0);
    if target == session.hover {
        return;
    }
    let previous = hovered_region(session);
    session.hover = target;
    match hovered_region(session) {
        Some(current) => session.editor.highlighted = Some(current),
        None if previous.is_some() && session.editor.highlighted == previous => session.editor.highlighted = None,
        None => {}
    }
}

fn cursor(session: &Session) -> Cursor {
    let editor = &session.editor;
    if !editor.can_edit() || editor.is_applying() {
        return Cursor::Default;
    }
    let resize = |corner: Corner| match corner {
        Corner::TopLeft | Corner::BottomRight => Cursor::ResizeNwse,
        Corner::TopRight | Corner::BottomLeft => Cursor::ResizeNesw,
    };
    match editor.interaction_kind() {
        Some(InteractionKind::Drawing) => return Cursor::Crosshair,
        Some(InteractionKind::Moving) => return Cursor::Grabbing,
        Some(InteractionKind::Resizing(corner)) => return resize(corner),
        None => {}
    }
    match session.hover {
        Some(HitTarget::Handle(_, corner)) => resize(corner),
        Some(HitTarget::Region(_)) => Cursor::Grab,
        Some(HitTarget::Image) => Cursor::Crosshair,
        Some(HitTarget::Outside) | None => Cursor::Default,
    }
}

/// A region's menu: its style, and Remove.
fn context_menu(s: &mut Clicke, e: PointerEvent, tx: &mut Tx) {
    let Some(session) = session_mut(s) else { return };
    if !session.editor.can_edit() || session.editor.is_applying() {
        return;
    }
    let Some(id) = target_at(session, [e.x as f64, e.y as f64]).0.region() else { return };
    let Some(current) = session.editor.region(id).map(|r| r.style) else { return };
    let mut menu = PopupMenu::new();
    for style in RedactionStyle::ALL {
        menu = menu.item(PopupItem::new(style.raw_value(), tr(style.title())).checked(style == current));
    }
    menu = menu.separator().item(PopupItem::new("remove", crate::i18n::tr("Remove")).destructive(true));
    tx.popup_menu(menu, e.window(), move |s: &mut Clicke, pick: Option<&str>, tx: &mut Tx| match pick {
        Some("remove") => edit(s, tx, |e| e.delete(id)),
        Some(raw) => {
            if let Some(style) = RedactionStyle::ALL.into_iter().find(|style| style.raw_value() == raw) {
                edit(s, tx, |e| e.set_style_of(id, style));
            }
        }
        None => {}
    });
}

/// Scrolls the zoomed-in image; `false` when it fits (the scroll goes on).
fn scroll(s: &mut Clicke, delta: [f64; 2]) -> bool {
    let Some(session) = session_mut(s) else { return false };
    let layout = session.layout();
    session.viewport.scroll_by(&layout, delta)
}

/// Pinch to zoom, around the pinch.
fn magnify(s: &mut Clicke, m: MagnifyEvent, _tx: &mut Tx) -> bool {
    let Some(session) = session_mut(s) else { return false };
    if !session.editor.can_edit() {
        return false;
    }
    let layout = session.layout();
    let (pixels, ppp) = (session.editor.pixel_size(), session.editor.pixels_per_point());
    let zoom = layout.zoom * (1.0 + m.delta as f64);
    session.viewport.set_zoom(zoom, Some([m.x as f64, m.y as f64]), &layout, pixels, ppp);
    true
}
