//! The open island (ports `IslandHomeView`): the strip (the name of what's under the pointer ·
//! history · settings), one row of quick captures hanging from the notch, then the shelf of
//! recent captures.

use clicke_core::island::{
    ActionStyle, ActivityMetrics, IslandActivity, IslandButtonSize, IslandLayout, IslandShapeKind, center_out_order,
};
use clicke_core::selection::Size;
use rune::{
    Color, DragItem, El, PointerPress, PopupAnchor, PopupItem, PopupMenu, SurfaceFit, Tx, col, el, icon, row, text,
};

use super::ShelfAction;
use super::glyphs::glyph;
use super::overlay::{IslandView, QuickItem, ShelfItem};
use super::style::{self, IslandButton, Palette};
use crate::i18n::{tr, trf};

pub(super) fn view(v: &IslandView, palette: Palette, reduce_motion: bool) -> El {
    let notch = v.geometry.notch_size();
    let size = IslandLayout::body_size(IslandShapeKind::Home, notch);
    let status = status(v.activity.as_ref(), palette);
    let strip = style::top_strip(
        size.width,
        notch,
        IslandLayout::CONTENT_INSET,
        style::caption_line(v, palette, style::kit().ty.text_xsmall_medium, status),
        strip_buttons(v, notch, reduce_motion),
    );
    col()
        .key("home")
        .size(size.width as f32, size.height as f32)
        .items_center()
        .child(strip)
        .child(quick_captures(v, reduce_motion).h(IslandLayout::quick_captures_height() as f32).mt(IslandLayout::QUICK_CAPTURES_TOP as f32))
        .child(shelf(v, palette, reduce_motion).w(IslandLayout::shelf_width() as f32).mt(IslandLayout::SHELF_TOP as f32))
        .label(tr("Clické Notch"))
}

/// History and settings, quiet buttons in the menu bar's strip.
fn strip_buttons(v: &IslandView, notch: Size, reduce_motion: bool) -> El {
    // A virtual notch follows the menu bar, which can be shorter than the hardware notch.
    let side = ActivityMetrics::compact_control_size(IslandButtonSize::Small.diameter(), notch.height);
    let mut buttons = row().key("strip-buttons").gap(IslandLayout::GRID as f32).items_center();
    if let Some(shortcut) = &v.home.history {
        let history = IslandButton::new("clock.arrow.circlepath", tr("Capture History"))
            .detail(shortcut.clone())
            .small()
            .diameter(side)
            .build("history", |v: &mut IslandView, tx: &mut Tx| {
                v.close(tx);
                v.app_do(super::show_history);
            });
        buttons = buttons.child(style::reveal(history, 1, 0.16, 0.04, reduce_motion));
    }
    let settings = IslandButton::new("gearshape", tr("Notch Settings")).small().diameter(side).build("settings", |v: &mut IslandView, tx: &mut Tx| {
        v.close(tx);
        v.app_do(|s, tx| crate::settings::show_pane(s, crate::settings::Pane::Notch, tx));
    });
    buttons.child(style::reveal(settings, 0, 0.16, 0.04, reduce_motion))
}

/// The strip's leading side when nothing is under the pointer: what's going on (a message and
/// its button, like Undo), else nothing, like the Dynamic Island.
fn status(activity: Option<&IslandActivity>, palette: Palette) -> El {
    let Some(activity) = activity else { return el() };
    let mut line = row()
        .gap(IslandLayout::GRID as f32)
        .items_center()
        .child(super::activity_view::glyph(activity, 14.0))
        .child(text(activity.title.clone()).font(style::kit().ty.text_xsmall_medium).color(palette.primary()).truncate());
    if activity.is_banner()
        && let Some(action) = activity.actions.first()
    {
        line = line.child(super::activity_view::action_button(activity, action, IslandButtonSize::Small, None));
    }
    line
}

// MARK: - Quick Captures

/// One button per way to capture, in a row hanging from the notch: the captures (Area,
/// Window, Screen, Text), a wider gap, then the tools this build has (Scroll). No names under
/// the icons: the strip names the one under the pointer.
fn quick_captures(v: &IslandView, reduce_motion: bool) -> El {
    let count = v.home.captures.len() + v.home.tools.len();
    let mut groups = row().key("quick-captures").gap(IslandLayout::QUICK_GROUP_SPACING as f32).items_center();
    groups = groups.child(group(&v.home.captures, 0, count, reduce_motion));
    if !v.home.tools.is_empty() {
        groups = groups.child(group(&v.home.tools, v.home.captures.len(), count, reduce_motion));
    }
    groups
}

fn group(items: &[QuickItem], offset: usize, count: usize, reduce_motion: bool) -> El {
    let side = IslandLayout::quick_capture_diameter() as f32;
    row().gap(IslandLayout::QUICK_SPACING as f32).children(items.iter().enumerate().map(|(index, item)| {
        let action = item.action.clone();
        let button = IslandButton::new(&item.symbol, item.title.clone()).detail(item.shortcut.clone()).build(
            &format!("quick-{}", item.id),
            move |v: &mut IslandView, tx: &mut Tx| {
                // The island closes before the screen is captured.
                v.close(tx);
                let action = action.clone();
                v.app_do(move |s, tx| super::run_quick_action(s, action, tx));
            },
        );
        el().size(side, side).child(style::reveal_default(button, center_out_order(offset + index, count), reduce_motion))
    }))
}

// MARK: - Shelf

/// The latest captures, as thumbnails in a row that scrolls sideways: three in view, the edges
/// fading where there's more.
fn shelf(v: &IslandView, palette: Palette, reduce_motion: bool) -> El {
    let height = IslandLayout::SHELF_CARD_SIZE.height as f32;
    if v.home.shelf.is_empty() {
        return el().key("shelf").h(height).child(style::entrance(empty_shelf(v, palette), 0.12, reduce_motion));
    }
    let more = v.home.shelf.len() > IslandLayout::SHELF_VISIBLE_CARDS;
    let mut cards = row()
        .key("shelf")
        .h(height)
        .gap(IslandLayout::SHELF_SPACING as f32)
        .scroll_x()
        .label(tr("Recent Captures"))
        .children(v.home.shelf.iter().enumerate().map(|(index, item)| {
            let card = shelf_card(v, item, palette, reduce_motion);
            if index < IslandLayout::SHELF_VISIBLE_CARDS {
                style::entrance(card, 0.1 + 0.035 * index as f64, reduce_motion)
            } else {
                card
            }
        }));
    if more {
        cards = cards.clip_fade_x_edges(0.0, 24.0);
    }
    cards
}

/// What the shelf says before the first capture.
fn empty_shelf(v: &IslandView, palette: Palette) -> El {
    let hint = match &v.home.area_shortcut {
        Some(shortcut) => trf("Press %@ to capture an area, then drag it anywhere from the notch.", &[shortcut]),
        None => tr("Capture an area, then drag it anywhere from the notch."),
    };
    row()
        .key("empty-shelf")
        .w_full()
        .h_full()
        .px(IslandLayout::CONTENT_INSET as f32)
        .gap(IslandLayout::CONTENT_INSET as f32)
        .items_center()
        .justify_center()
        .radius(IslandLayout::SHELF_CORNER_RADIUS as f32)
        .fill(style::plate())
        .border(1.0, palette.edge(false))
        // The one Clické mark in the notch: the empty shelf's picture in the brand color.
        .child(icon(glyph("photo.on.rectangle.angled"), 24.0).color(crate::ui::tone::brand(true)).a11y_hidden())
        .child(
            col()
                .gap(2.0)
                .shrink()
                .child(text(tr("Your captures land here.")).font(style::kit().ty.ui_medium).color(palette.primary()))
                .child(text(hint).font(style::kit().ty.small).color(palette.secondary()).max_lines(2).wrap()),
        )
}

/// The space between a card's edge and its thumbnail: room for the thumbnail to lean in, and
/// concentric corners.
const THUMBNAIL_INSET: f64 = 3.0;

/// A recent capture: its thumbnail; hovering brings out Copy · Edit · More and names it in the
/// strip; a click shows it in Quick Look; dragging drops a copy elsewhere; More and a right-click
/// list everything.
fn shelf_card(v: &IslandView, item: &ShelfItem, palette: Palette, reduce_motion: bool) -> El {
    let size = IslandLayout::SHELF_CARD_SIZE;
    let hovered = v.caption.current().is_some_and(|c| c.id == caption_id(item));
    let id = item.id.clone();
    let mut thumbnail = el().w_full().h_full().fill(style::plate()).center();
    thumbnail = match &item.thumbnail {
        // Rounded itself, a little inside the card: letterboxed, its corners would otherwise
        // show square against the card's (and still when it leans in under the pointer).
        Some(pixels) => thumbnail.child(
            el().size((size.width - 2.0 * THUMBNAIL_INSET) as f32, (size.height - 2.0 * THUMBNAIL_INSET) as f32)
                .radius((IslandLayout::SHELF_CORNER_RADIUS - THUMBNAIL_INSET) as f32)
                .pixels_fit(pixels, SurfaceFit::Fit)
                .scale(if hovered && !reduce_motion { 1.04 } else { 1.0 })
                .motion(style::spring(0.4, 0.85)),
        ),
        None => thumbnail.child(icon(glyph("photo"), 24.0).color(palette.tertiary())),
    };
    let mut card = el()
        .key(format!("shelf-{id}"))
        .size(size.width as f32, size.height as f32)
        .radius(IslandLayout::SHELF_CORNER_RADIUS as f32)
        .clip_rounded(IslandLayout::SHELF_CORNER_RADIUS as f32)
        .border(1.0, palette.edge(hovered))
        .child(thumbnail.absolute(0.0, 0.0))
        .role("button")
        .label(item.title.clone())
        .help(item.title.clone());
    if hovered || item.badge.is_some() {
        card = card.child(
            el().absolute(0.0, (size.height * 0.4) as f32)
                .w_full()
                .h((size.height * 0.6) as f32)
                .linear_gradient(std::f32::consts::PI, [(0.0, Color::BLACK.alpha(0.0)), (1.0, Color::BLACK.alpha(0.45))]),
        );
    }
    if let Some(badge) = item.badge.as_ref().filter(|_| !hovered) {
        card = card.child(
            row()
                .absolute((size.width - IslandLayout::GRID - 40.0) as f32, (size.height - IslandLayout::GRID - 14.0) as f32)
                .w(40.0)
                .justify_end()
                .child(text(badge.clone()).font(crate::ui::overlay::mono_medium(11.0)).color(Color::WHITE).nowrap()),
        );
    }
    if hovered {
        card = card.child(shelf_actions(&id, reduce_motion));
    }
    let (caption, title, detail) = (caption_id(item), item.title.clone(), item.detail.clone());
    let file = item.file.clone();
    let menu_id = id.clone();
    card.on_hover_change(move |v: &mut IslandView, hovered: bool, _: &mut Tx| {
        if hovered {
            v.caption.show(&caption, &title, detail.as_deref());
        } else {
            v.caption.hide(&caption);
        }
    })
    .on_press({
        let id = id.clone();
        move |v: &mut IslandView, _: &mut Tx| {
            let id = id.clone();
            v.app_do(move |s, tx| super::shelf_action(s, &id, ShelfAction::QuickLook, tx));
        }
    })
    .on_secondary_press(move |v: &mut IslandView, at: PointerPress, tx: &mut Tx| shelf_menu(v, &menu_id, at.into(), tx))
    .drag_out(move |_: &IslandView| file.clone().map(|path| DragItem::new().file(path)))
}

fn caption_id(item: &ShelfItem) -> String {
    format!("card|{}", item.id)
}

/// Copy · Edit · More, along the bottom of the hovered card.
fn shelf_actions(id: &str, reduce_motion: bool) -> El {
    let side = IslandLayout::shelf_action_size() as f32;
    let action = |order: usize, symbol: &str, title: String, key: &str, run: ShelfAction| {
        let id = id.to_string();
        let button = IslandButton::new(symbol, title).small().build(key, move |v: &mut IslandView, tx: &mut Tx| {
            if run == ShelfAction::Edit {
                v.close(tx);
            }
            let id = id.clone();
            v.app_do(move |s, tx| super::shelf_action(s, &id, run, tx));
        });
        el().size(side, side).child(style::reveal(button, order, 0.0, 0.03, reduce_motion))
    };
    let more_id = id.to_string();
    let more_key = format!("more-{id}");
    let anchor = more_key.clone();
    let more = IslandButton::new("ellipsis", tr("More")).small().build(&more_key, move |v: &mut IslandView, tx: &mut Tx| {
        shelf_menu(v, &more_id, PopupAnchor::Key(anchor.clone()), tx);
    });
    row()
        .key("shelf-actions")
        .absolute(0.0, (IslandLayout::SHELF_CARD_SIZE.height - IslandLayout::SHELF_ACTION_MARGIN) as f32 - side)
        .w_full()
        .gap(IslandLayout::SHELF_ACTION_SPACING as f32)
        .justify_center()
        .child(action(1, ActionStyle::Copy.symbol_name(), tr(ActionStyle::Copy.title()), "copy", ShelfAction::Copy))
        .child(action(0, ActionStyle::Edit.symbol_name(), tr(ActionStyle::Edit.title()), "edit", ShelfAction::Edit))
        .child(el().size(side, side).child(style::reveal(more, 2, 0.0, 0.03, reduce_motion)))
}

/// Quick Look, the card's actions (Copy · Save… · Edit · the tools), Move to Trash.
fn shelf_menu(v: &mut IslandView, id: &str, anchor: PopupAnchor, tx: &mut Tx) {
    let mut menu = PopupMenu::new().item(PopupItem::new("quick-look", tr(ActionStyle::QuickLook.title()))).separator();
    for style in [ActionStyle::Copy, ActionStyle::Save, ActionStyle::Edit] {
        menu = menu.item(PopupItem::new(format!("{style:?}"), tr(style.title())));
    }
    for tool in &v.card_tools {
        menu = menu.item(PopupItem::new(tool.id, tr(tool.style.title())));
    }
    menu = menu.separator().item(PopupItem::new("trash", tr(ActionStyle::MoveToTrash.title())));
    v.set_busy(true, tx);
    let id = id.to_string();
    let tools: Vec<&'static str> = v.card_tools.iter().map(|t| t.id).collect();
    tx.popup_menu(menu, anchor, move |v: &mut IslandView, pick: Option<&str>, tx: &mut Tx| {
        v.set_busy(false, tx);
        let action = match pick {
            Some("quick-look") => ShelfAction::QuickLook,
            Some("Copy") => ShelfAction::Copy,
            Some("Save") => ShelfAction::Save,
            Some("Edit") => ShelfAction::Edit,
            Some("trash") => ShelfAction::MoveToTrash,
            Some(other) => match tools.iter().find(|t| **t == other) {
                Some(tool) => ShelfAction::Tool(tool),
                None => return,
            },
            None => return,
        };
        if matches!(action, ShelfAction::Edit | ShelfAction::Tool(_)) {
            v.close(tx);
        }
        let id = id.clone();
        v.app_do(move |s, tx| super::shelf_action(s, &id, action, tx));
    });
}
