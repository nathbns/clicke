//! A new capture dropped out of the notch, and the drop targets (ports `IslandCardViews`): its
//! size and Close in the strip, its thumbnail (click to edit, drag to drop it anywhere), then the
//! floating preview's actions as one row of buttons: Copy · Save… · Edit, a wider gap, the tools.

use std::path::PathBuf;

use clicke_core::island::{ActionStyle, ActivityMetrics, IslandButtonSize, IslandLayout, IslandShapeKind, center_out_order};
use rune::{
    Color, DragItem, DragOutcome, Effect, El, PointerPress, PopupItem, PopupMenu, SpringPair, SurfaceFit, Transition, Tx, Vec2,
    col, el, icon, row, text,
};

use super::CardAction;
use super::glyphs::glyph;
use super::overlay::{CaptureCard, IslandView};
use super::style::{self, IslandButton, Palette};
use crate::i18n::{tr, trf};

const THUMBNAIL_CAPTION: &str = "thumbnail";

pub(super) fn capture_view(v: &IslandView, card: &CaptureCard, palette: Palette, reduce_motion: bool) -> El {
    let notch = v.geometry.notch_size();
    let size = IslandLayout::body_size(IslandShapeKind::Capture { thumbnail: card.thumbnail_size }, notch);
    let (width, height) = card.pixel_size;
    let dimensions = text(format!("{width} × {height}"))
        .font(crate::ui::overlay::mono(12.0))
        .color(palette.secondary())
        .truncate()
        .label(trf("%lld by %lld pixels", &[&width, &height]));
    let close_side = ActivityMetrics::compact_control_size(IslandButtonSize::Small.diameter(), notch.height);
    let id = card.id;
    let close = IslandButton::new(ActionStyle::Close.symbol_name(), tr(ActionStyle::Close.title()))
        .small()
        .diameter(close_side)
        .build("close", move |v: &mut IslandView, tx: &mut Tx| v.card_action(id, CardAction::Close, tx));
    let strip = style::top_strip(
        size.width,
        notch,
        IslandLayout::CONTENT_INSET,
        style::caption_line(v, palette, style::kit().ty.text_xsmall_medium, dimensions),
        close,
    );
    col()
        .key("capture-card")
        .size(size.width as f32, size.height as f32)
        .items_center()
        .child(strip)
        .child(thumbnail(card, palette, reduce_motion).mt(IslandLayout::CAPTURE_THUMBNAIL_TOP as f32))
        .child(actions_row(v, card.id, reduce_motion).mt(IslandLayout::CAPTURE_SPACING as f32))
        .role("group")
        .label(tr("New Screenshot"))
}

/// The capture: click to edit, drag to drop it anywhere, right-click for everything. It drops
/// out of the notch.
fn thumbnail(card: &CaptureCard, palette: Palette, reduce_motion: bool) -> El {
    let size = card.thumbnail_size;
    let id = card.id;
    let radius = IslandLayout::CAPTURE_CORNER_RADIUS as f32;
    let image = el()
        .w_full()
        .h_full()
        .pixels_fit(&card.thumbnail, SurfaceFit::Fit)
        // Leans in a little under the pointer, inside its frame.
        .scale(if card.hovered && !reduce_motion { 1.02 } else { 1.0 })
        .motion(style::spring(0.3, 0.8));
    let mut thumbnail = el()
        .key("thumbnail")
        .size(size.width as f32, size.height as f32)
        .radius(radius)
        .fill(style::plate())
        .clip_rounded(radius)
        .border(1.0, palette.edge(card.hovered))
        .child(image)
        .role("button")
        .label(tr("Screenshot. Click to edit it, or drag it into another app."))
        .on_hover_change(|v: &mut IslandView, hovered: bool, _: &mut Tx| {
            if let Some(card) = v.card.as_mut() {
                card.hovered = hovered;
            }
            // What a click and a drag do, in the strip.
            if hovered {
                v.caption.show(THUMBNAIL_CAPTION, &tr("Click to edit, drag to drop anywhere"), None);
            } else {
                v.caption.hide(THUMBNAIL_CAPTION);
            }
        })
        .on_press(move |v: &mut IslandView, tx: &mut Tx| v.card_action(id, CardAction::Edit, tx))
        .on_secondary_press(move |v: &mut IslandView, at: PointerPress, tx: &mut Tx| menu(v, id, at, tx))
        .drag_out(|v: &IslandView| {
            let card = v.card.as_ref()?;
            let item = DragItem::new().png(card.png.as_slice());
            Some(match &card.drag_file {
                Some(path) => item.file(path.clone()),
                None => item,
            })
        })
        .on_drag_start(|v: &mut IslandView, tx: &mut Tx| v.set_busy(true, tx))
        .on_drag_end(|v: &mut IslandView, outcome: DragOutcome, tx: &mut Tx| {
            v.set_busy(false, tx);
            // Dropped somewhere: the card has done its job (like the macOS thumbnail).
            if matches!(outcome, DragOutcome::Copied | DragOutcome::Moved | DragOutcome::Linked) {
                v.dismiss_card(tx);
            }
        });
    if !reduce_motion {
        let insertion = Effect {
            offset: Vec2::new(0.0, -(size.height * 0.35) as f32),
            scale: 0.82,
            anchor: Vec2::new(0.5, 0.0),
            small_scale: true,
            ..Effect::IDENTITY
        };
        let landing = style::spring(0.5, 0.72);
        thumbnail = thumbnail
            .transition(Transition { insertion, removal: Effect::IDENTITY, pop_layout: true, springs: SpringPair::new(landing, landing) })
            .enter_delay(0.04);
    }
    thumbnail
}

/// The card's actions in the island's order: Copy · Save… · Edit · Annotate · Pin · Post (Close
/// is at the top). Short names: the strip they show in is narrow.
fn items(v: &IslandView) -> Vec<(ActionStyle, CardAction)> {
    let mut items = vec![(ActionStyle::Copy, CardAction::Copy), (ActionStyle::Save, CardAction::Save), (ActionStyle::Edit, CardAction::Edit)];
    items.extend(v.card_tools.iter().map(|tool| (tool.style, CardAction::Tool(tool.id))));
    items
}

/// Copy · Save… · Edit, then the tools, spilling out of the middle.
fn actions_row(v: &IslandView, id: u64, reduce_motion: bool) -> El {
    let items = items(v);
    let side = IslandLayout::capture_button_size() as f32;
    let count = items.len();
    let mut row_el = row().key("card-actions").gap(IslandLayout::CAPTURE_BUTTON_SPACING as f32).items_center();
    for (index, (style, action)) in items.into_iter().enumerate() {
        if matches!(action, CardAction::Tool(_)) && index == 3 {
            // The gap between the floating preview's actions and the tools.
            let gap = IslandLayout::CAPTURE_GROUP_SPACING - 2.0 * IslandLayout::CAPTURE_BUTTON_SPACING;
            row_el = row_el.child(el().w(gap as f32).h(1.0));
        }
        let button = IslandButton::new(style.symbol_name(), tr(style.title()))
            .build(&format!("card-{style:?}"), move |v: &mut IslandView, tx: &mut Tx| v.card_action(id, action, tx));
        row_el = row_el.child(el().size(side, side).child(style::reveal(
            button,
            center_out_order(index, count),
            0.14,
            clicke_core::island::REVEAL_INTERVAL,
            reduce_motion,
        )));
    }
    row_el
}

/// Everything the card does, as a menu: its actions (tools by their full names), "Save to
/// “Desktop”" after Save…, then Close.
fn menu(v: &mut IslandView, id: u64, at: PointerPress, tx: &mut Tx) {
    let mut menu = PopupMenu::new();
    let mut actions = Vec::new();
    for (style, action) in items(v) {
        let title = match action {
            CardAction::Tool(tool) => v.card_tools.iter().find(|t| t.id == tool).map(|t| t.menu_title.clone()).unwrap_or_else(|| tr(style.title())),
            _ => tr(style.title()),
        };
        menu = menu.item(PopupItem::new(format!("{}", actions.len()), title));
        actions.push(action);
        if style == ActionStyle::Save {
            menu = menu.item(PopupItem::new(format!("{}", actions.len()), trf("Save to “%@”", &[&v.folder_name])));
            actions.push(CardAction::SaveToFolder);
        }
    }
    menu = menu.separator().item(PopupItem::new("close", tr(ActionStyle::Close.title())));
    v.set_busy(true, tx);
    tx.popup_menu(menu, at, move |v: &mut IslandView, pick: Option<&str>, tx: &mut Tx| {
        v.set_busy(false, tx);
        let action = match pick {
            Some("close") => CardAction::Close,
            Some(index) => match index.parse::<usize>().ok().and_then(|i| actions.get(i)) {
                Some(action) => *action,
                None => return,
            },
            None => return,
        };
        v.card_action(id, action, tx);
    });
}

// MARK: - Drop Targets

/// Shown while images are dragged over the island: where they can go, as buttons with their names
/// (no pointer hovers during a drag to name them).
pub(super) fn drop_view(v: &IslandView, palette: Palette, reduce_motion: bool) -> El {
    let notch = v.geometry.notch_size();
    let size = IslandLayout::body_size(IslandShapeKind::Drop { targets: v.drop_targets.len() }, notch);
    let shown = v.drop_targets.len().min(IslandLayout::MAXIMUM_DROP_TARGETS);
    let tiles = v.drop_targets.iter().take(shown).enumerate().map(|(index, target)| {
        let highlighted = v.highlighted == Some(index);
        tile(index, &target.title, target.symbol, highlighted, center_out_order(index, shown), palette, reduce_motion)
    });
    col()
        .key("drop")
        .size(size.width as f32, size.height as f32)
        .items_center()
        // The menu bar's height: the targets speak for themselves.
        .child(el().h(notch.height as f32))
        .child(row().key("drop-targets").gap(IslandLayout::DROP_TARGET_SPACING as f32).mt(IslandLayout::DROP_TARGET_TOP as f32).children(tiles))
        .role("group")
        .label(tr("Drop Here"))
}

/// A place to drop: the target's symbol on a raised square (OpenCode's icon button), its name
/// under it. Under the drag, the square lights up and a quiet plate marks the whole tile.
fn tile(index: usize, title: &str, symbol: &str, highlighted: bool, order: usize, palette: Palette, reduce_motion: bool) -> El {
    let k = style::kit();
    let side = IslandLayout::drop_target_circle() as f32;
    let target_size = IslandLayout::DROP_TARGET_SIZE;
    let growth = if highlighted { 1.0 + 2.0 * (2.0 + 2.0) / side } else { 1.0 };
    let square = el()
        .size(side, side)
        .radius(k.radius.lg)
        .fill(if highlighted { k.c.layer_03 } else { k.c.layer_01 })
        .border(1.0, palette.edge(highlighted))
        .center()
        .scale(growth)
        .motion(style::spring(0.3, 0.72))
        .child(icon(glyph(symbol), (IslandButtonSize::Large.symbol_size() * 1.2) as f32).color(if highlighted { k.c.text_base } else { k.c.icon_base }).a11y_hidden());
    let name = text(title.to_string())
        .font(if highlighted { k.ty.text_xsmall_medium } else { k.ty.text_xsmall })
        .color(if highlighted { palette.primary() } else { palette.secondary() })
        .truncate()
        .px(6.0);
    col()
        .key(format!("drop-{index}"))
        .size(target_size.width as f32, target_size.height as f32)
        .gap(IslandLayout::GRID as f32)
        .items_center()
        .justify_center()
        .radius(IslandLayout::DROP_TARGET_CORNER_RADIUS as f32)
        .fill(if highlighted { k.c.bg_base } else { Color::TRANSPARENT })
        .motion(style::spring(0.3, 0.72))
        .child(el().size(side, side).child(style::reveal(square, order, 0.06, 0.035, reduce_motion)))
        .child(name)
        .label(title.to_string())
        .accepts_files(clicke_mac::notch::is_image_file)
        .on_drop_hover(move |v: &mut IslandView, inside: bool, tx: &mut Tx| v.drop_hover(index, inside, tx))
        .on_drop_files(move |v: &mut IslandView, paths: &[PathBuf], tx: &mut Tx| v.perform_drop(index, paths, tx))
}
