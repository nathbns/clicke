//! A preview card: the thumbnail on a floating panel (OpenCode's: a solid layer, a hairline,
//! radius 8); on hover the thumbnail dims and Close, Edit, Copy and Save… fade in.

use clicke_core::capture::preview::SPACING;
use rune::{Color, Curve, Cx, DragItem, DragOutcome, Easing, El, Icon, PointerPress, PopupItem, PopupMenu, Tx, col, el};
use rune_kit::{Button, ButtonSkin, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as oc;

use super::{Card, Cards};
use crate::i18n::{tr, trf};
use crate::ui;

/// The controls' fade.
const CONTROLS_FADE: f32 = 0.18;

/// The thumbnail's corners inside the card.
const THUMBNAIL_RADIUS: f32 = 4.0;

pub(super) fn view(cards: &Cards, cx: &mut Cx<Cards>) -> El {
    let k = ui::kit(cx);
    // Newest at the bottom, right-aligned.
    col()
        .w_full()
        .h_full()
        .justify_end()
        .items_end()
        .gap(SPACING as f32)
        .children(cards.cards.iter().map(|card| card_view(card, &k)))
}

fn fade() -> Curve {
    Curve::tween(CONTROLS_FADE, Easing::EASE_OUT)
}

fn card_view(card: &Card, k: &Kit) -> El {
    let id = card.id;
    let [width, height] = card.card_size;
    let [image_width, image_height] = card.image_size;
    let mut thumbnail = el().size(image_width as f32, image_height as f32).radius(THUMBNAIL_RADIUS).pixels(&card.thumbnail);
    if card.hovered {
        thumbnail = thumbnail.child(el().w_full().h_full().radius(THUMBNAIL_RADIUS).fill(Color::BLACK.alpha(0.35)).transition_motion(fade(), fade()));
    }
    // The capture's own edge, a hairline over its pixels.
    thumbnail = thumbnail.child(el().absolute(0.0, 0.0).w_full().h_full().radius(THUMBNAIL_RADIUS).border(1.0, k.c.border_base).a11y_hidden());
    let mut body = ui::overlay::panel(k, el().key(format!("card-{id}")).size(width as f32, height as f32))
        .center()
        .hit()
        .label(tr("Screenshot preview"))
        .help(tr("Click to edit the screenshot, or drag it into another app."))
        .child(thumbnail)
        .on_hover_change(move |cards: &mut Cards, inside: bool, tx: &mut Tx| {
            let clock = tx.clock();
            if let Some(card) = cards.card(id) {
                card.hovered = inside;
                if inside {
                    card.pause(clock);
                } else {
                    card.resume(clock, tx);
                }
            }
        })
        .on_press(move |cards: &mut Cards, _: &mut Tx| cards.send(id, super::edit))
        .on_secondary_press(move |cards: &mut Cards, at: PointerPress, tx: &mut Tx| context_menu(cards, id, at, tx))
        .drag_out(move |cards: &Cards| {
            let card = cards.cards.iter().find(|c| c.id == id)?;
            let item = DragItem::new().png(card.png.as_slice());
            Some(match &card.drag_file {
                Some(path) => item.file(path.clone()),
                None => item,
            })
        })
        .on_drag_start(move |cards: &mut Cards, tx: &mut Tx| {
            let clock = tx.clock();
            if let Some(card) = cards.card(id) {
                card.busy = true;
                card.pause(clock);
            }
        })
        .on_drag_end(move |cards: &mut Cards, outcome: DragOutcome, tx: &mut Tx| {
            let clock = tx.clock();
            if let Some(card) = cards.card(id) {
                card.busy = false;
                card.resume(clock, tx);
            }
            let dropped = matches!(outcome, DragOutcome::Copied | DragOutcome::Moved | DragOutcome::Linked);
            cards.send(id, if dropped { super::dropped } else { super::not_dropped });
        });
    if card.hovered {
        body = body.child(controls(id, k));
    }
    body
}

/// Close (top-left, like notifications) and the quick actions (centered, equal widths).
fn controls(id: u64, k: &Kit) -> El {
    let close = IconButton::new(&oc::CLOSE)
        .variant(IconButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .skin_with(solid(k))
        .label(tr("Close"))
        .help(tr("Close"))
        .on_press(move |cards: &mut Cards, _: &mut Tx| cards.send(id, super::close))
        .build(k);
    let actions = col()
        .gap(6.0)
        .child(action(k, &oc::PENCIL_LINE, tr("Edit"), id, super::edit))
        .child(action(k, &oc::COPY, tr("Copy"), id, super::copy))
        .child(action(k, &oc::DOWNLOAD, tr("Save…"), id, super::save));
    el().key("controls")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .transition_motion(fade(), fade())
        .child(close.absolute(8.0, 8.0))
        .child(actions)
}

/// Buttons on the dimmed thumbnail: solid, on the panel's layer with its hairline.
fn solid(k: &Kit) -> impl FnOnce(ButtonSkin) -> ButtonSkin + 'static {
    let (fill, edge) = (k.c.layer_01, k.c.border_base);
    move |s| s.fill(fill).ring(Some((0.5, edge)))
}

/// A solid button with a symbol and a title, 96 points wide.
fn action(k: &Kit, glyph: &'static Icon, title: String, id: u64, run: fn(&mut crate::app::Clicke, u64, &mut Tx)) -> El {
    Button::new(title)
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Large)
        .icon(glyph)
        .skin_with(solid(k))
        .on_press(move |cards: &mut Cards, _: &mut Tx| cards.send(id, run))
        .build(k)
        .w(96.0)
}

/// Ids of the Tools submenu's items: the tool's after it.
const TOOL: &str = "tool:";

/// The tools that work on a capture in the preview, by category (headers when there's more
/// than one).
fn tools_menu() -> PopupMenu {
    use clicke_core::tools::{ToolCaptureMode, ToolSurfaces, menu::grouped};
    let descriptors = crate::tools::descriptors();
    let tools: Vec<_> = descriptors.iter().filter(|d| d.surfaces.contains(ToolSurfaces::PREVIEW) && d.capture_mode != ToolCaptureMode::Standalone).collect();
    let mut menu = PopupMenu::new();
    for group in grouped(&tools) {
        if let Some(category) = group.header {
            menu = menu.item(PopupItem::new(format!("header:{}", category.title()), tr(category.title())).enabled(false));
        }
        menu = menu.items(group.tools.iter().map(|d| PopupItem::new(format!("{TOOL}{}", d.id), tr(d.title))));
    }
    menu
}

/// The commands of the macOS screenshot thumbnail.
fn context_menu(cards: &Cards, id: u64, at: PointerPress, tx: &mut Tx) {
    let menu = PopupMenu::new()
        .item(PopupItem::new("edit", tr("Edit")))
        .item(PopupItem::new("copy", tr("Copy")))
        .item(PopupItem::new("save", tr("Save…")))
        .item(PopupItem::new("save-to-folder", trf("Save to “%@”", &[&cards.folder_name])));
    let tools = tools_menu();
    let menu = if tools.entries().is_empty() { menu } else { menu.separator().submenu(tr("Tools"), tools) };
    let menu = menu.separator().item(PopupItem::new("close", tr("Close")));
    tx.popup_menu(menu, at, move |cards: &mut Cards, pick: Option<&str>, _: &mut Tx| {
        if let (Some(tool), Some(app)) = (pick.and_then(|p| p.strip_prefix(TOOL)), &cards.app) {
            let tool = tool.to_owned();
            return app.update(move |s, tx| super::run_tool(s, id, &tool, tx));
        }
        let action = match pick {
            Some("edit") => super::edit,
            Some("copy") => super::copy,
            Some("save") => super::save,
            Some("save-to-folder") => super::save_to_folder,
            Some("close") => super::close,
            _ => return,
        };
        cards.send(id, action);
    });
}
