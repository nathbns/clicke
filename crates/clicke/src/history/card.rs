//! A capture in the grid (`HistoryCardView`), as a flat card: its thumbnail in a well, the time
//! and where it came from (in mono) under it; under the pointer, a star and a small bar of
//! actions fade in.

use clicke_core::library::layout::{CardAction, GridMetrics};
use clicke_core::library::{Item, ItemId, ItemKind};
use clicke_mac::library_store::media::THUMBNAIL_MAX_ASPECT_RATIO;
use rune::{
    Color, Curve, DragItem, Easing, El, Icon, PixelsWrap, PointerPress, Span, TextStyle, Tx, col, el, icon, row, text,
};

use super::{actions, browser, format, glyphs, store, thumbs};
use crate::app::Clicke;
use crate::i18n::tr;
use crate::ui;

const RADIUS: f32 = 8.0;
const IMAGE_INSET: f32 = 14.0;
const CONTROL_INSET: f32 = 8.0;
const BAR_PADDING: f32 = 3.0;
const BUTTON: f32 = 28.0;
const STAR: f32 = 26.0;
const TITLE: TextStyle = TextStyle::new(13.0, 530.0).lh(18.0).tracking(-0.04);
/// Where it came from and its size, in mono.
const DETAILS: TextStyle = TextStyle::new(11.5, 400.0).mono().lh(16.0);
/// The words found in its text.
const EXCERPT: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
const ICON_SIZE: f32 = 14.0;

/// Controls fade in quickly and out a little faster.
fn fade_in() -> Curve { Curve::tween(0.16, Easing::EASE_OUT) }
fn fade_out() -> Curve { Curve::tween(0.12, Easing::EASE_OUT) }

/// The selection ring's color: the interactive accent.
pub(crate) fn ink(dark: bool) -> Color { ui::tone::accent(dark) }

/// What a card needs from the window.
#[derive(Clone, Copy)]
pub(crate) struct Look {
    pub(crate) dark: bool,
    pub(crate) metrics: GridMetrics,
    /// The grid has the keyboard (selection in the accent, else gray).
    pub(crate) emphasized: bool,
}

/// A capture as a flat card: its thumbnail in a well, a hairline, the time and where it came
/// from (in mono) under it, one border around it all.
pub(crate) fn card(s: &Clicke, item: &Item, look: Look) -> El {
    let id = item.id;
    let b = &s.history.browser;
    let selected = b.selection.contains(&id);
    let hovered = b.hovered == Some(id);
    let query = b.matches.as_ref().map(|_| &b.query).filter(|q| !q.is_empty());
    let matches_text = b.matches.as_ref().and_then(|m| m.get(&id)).is_some_and(|m| m.matches_text);
    let caption = format::caption(s, item, query, matches_text);
    let width = look.metrics.card_width as f32;
    let height = look.metrics.card_height() as f32;
    let thumbnail_height = look.metrics.thumbnail_height() as f32;
    let k = rune_theme_opencode::kit(look.dark);
    let c = &k.c;

    let mut tile = el()
        .key("tile")
        .size(width, thumbnail_height)
        .fill(if look.dark { c.bg_deep } else { c.layer_02 })
        .child(image(s, item, width, thumbnail_height, look.dark));
    if hovered || item.is_favorite {
        tile = tile.child(star(item, look.dark).absolute(width - CONTROL_INSET - STAR, CONTROL_INSET));
    }
    if hovered {
        tile = tile.child(action_bar(s, item, width, thumbnail_height, look.dark));
    }

    let mut subtitle_row = row().key("subtitle-row").w_full().gap(6.0).center_y();
    if let Some(app) = item.source_app.as_deref()
        && let Some(app_icon) = thumbs::app_icon(s, app)
    {
        subtitle_row = subtitle_row.child(el().key("app-icon").size(ICON_SIZE, ICON_SIZE).pixels(&app_icon).a11y_hidden());
    }
    subtitle_row = subtitle_row.child(subtitle(&caption, c.text_muted, c.text_base, look.dark));

    // The border over everything, so the thumbnail's well never covers it; the selection's ring
    // in the accent (gray when the grid doesn't have the keyboard).
    let outline = if selected {
        el().border(2.0, if look.emphasized { ink(look.dark) } else { c.text_faint })
    } else {
        el().border(1.0, if hovered { ui::tone::border_strong(look.dark) } else { c.border_base })
    };

    col()
        .key(browser::card_key(id))
        .size(width, height)
        .radius(RADIUS)
        .fill(c.bg_base)
        .clip_rounded(RADIUS)
        .role("gridcell")
        .label(caption.accessibility.clone())
        .a11y_selected(selected)
        .child(tile)
        .child(el().key("hairline").w_full().h(1.0).fill(c.border_muted).a11y_hidden())
        .child(
            col()
                .key("caption")
                .w_full()
                .grow(1.0)
                .px(12.0)
                .gap(3.0)
                .justify_center()
                .child(text(caption.title).key("title").font(TITLE).color(c.text_base).truncate().a11y_hidden())
                .child(subtitle_row.a11y_hidden()),
        )
        .child(outline.key("outline").absolute(0.0, 0.0).size(width, height).radius(RADIUS).inert().a11y_hidden())
        .on_press(move |s: &mut Clicke, tx: &mut Tx| {
            browser::click(s, id, tx);
            tx.focus("history-grid", false);
        })
        .on_double_press(move |s: &mut Clicke, tx: &mut Tx| {
            if let Some(item) = s.history.library.item(id).cloned() {
                actions::open(s, &[item], tx);
            }
        })
        .on_secondary_press(move |s: &mut Clicke, at: PointerPress, tx: &mut Tx| actions::context_menu(s, id, at, tx))
        .on_hover_change(move |s: &mut Clicke, inside: bool, _tx: &mut Tx| hover(s, id, inside))
        .drag_out(move |s: &Clicke| {
            let item = s.history.library.item(id)?;
            Some(DragItem::new().file(store::file_path(s, item)?))
        })
}

fn hover(s: &mut Clicke, id: ItemId, inside: bool) {
    let b = &mut s.history.browser;
    if inside {
        b.hovered = Some(id);
    } else if b.hovered == Some(id) {
        b.hovered = None;
    }
}

/// The thumbnail, centered at its aspect ratio; a long capture's beginning fills the tile.
fn image(s: &Clicke, item: &Item, width: f32, height: f32, dark: bool) -> El {
    let area = (width - 2.0 * IMAGE_INSET, height - 2.0 * IMAGE_INSET);
    let pixels = thumbs::pixels(s, item);
    let size = item.pixel_size;
    let has_size = size.width > 0.0 && size.height > 0.0;
    let ratio = if has_size { (size.width / size.height) as f32 } else { 16.0 / 10.0 };
    let elongated = has_size && (size.width.max(size.height) / size.width.min(size.height)) > THUMBNAIL_MAX_ASPECT_RATIO;
    // Flat: a hairline around the picture, no shadow.
    let hairline = ui::tone::border(dark);
    let image = el().key("image").radius(3.0).border(1.0, hairline).a11y_hidden();
    if elongated {
        // The thumbnail is the capture's beginning (2.4 : 1 at most): it fills from its start.
        let cropped = (ratio.max(1.0 / THUMBNAIL_MAX_ASPECT_RATIO as f32)).min(THUMBNAIL_MAX_ASPECT_RATIO as f32);
        let rect = if cropped < area.0 / area.1 { [0.0, 0.0, area.0, area.0 / cropped] } else { [0.0, 0.0, area.1 * cropped, area.1] };
        return image.absolute(IMAGE_INSET, IMAGE_INSET).size(area.0, area.1).clip_rounded(3.0).pixels_wrap(&pixels, rect, PixelsWrap::Extend);
    }
    let (mut w, mut h) = (area.0, area.0 / ratio);
    if h > area.1 {
        (w, h) = (area.1 * ratio, area.1);
    }
    let (w, h) = (w.round().max(1.0), h.round().max(1.0));
    image.absolute(((width - w) / 2.0).round(), ((height - h) / 2.0).round()).size(w, h).pixels(&pixels)
}

/// The subtitle (in mono), or the excerpt of the text that matched with its words highlighted.
fn subtitle(caption: &format::Caption, secondary: Color, label: Color, dark: bool) -> El {
    let Some(excerpt) = &caption.excerpt else {
        return text(caption.subtitle.clone()).key("subtitle").font(DETAILS).color(secondary).truncate().shrink();
    };
    // The find highlight, softer in the dark.
    let highlight = Color::srgb(0xFFD60A).alpha(if dark { 0.35 } else { 0.45 });
    let spans: Vec<Span> = excerpt.highlights.iter().map(|range| Span::new(range.start, range.end).color(label).weight(600.0).bg(highlight, 2.0)).collect();
    rune::rich(excerpt.text.clone(), spans).key("subtitle").font(EXCERPT).color(secondary).truncate().shrink()
}

/// A small flat panel floating over the thumbnail: the panel color, a border, a raised shadow.
fn floating(e: El, dark: bool, radius: f32) -> El {
    let k = rune_theme_opencode::kit(dark);
    crate::settings::form::elevate(e.radius(radius).fill(k.c.bg_base).border(1.0, k.c.border_base), &k.elevation.raised)
}

/// The star: on hover, and always on a favorite (in the warning amber).
fn star(item: &Item, dark: bool) -> El {
    let id = item.id;
    let favorite = item.is_favorite;
    let title = tr(if favorite { "Remove from Favorites" } else { "Add to Favorites" });
    let k = rune_theme_opencode::kit(dark);
    let color = if favorite { k.c.warning.icon } else { k.c.icon_base };
    let glyph: &'static Icon = if favorite { &glyphs::STAR_FILL } else { &glyphs::STAR };
    let button = row()
        .key("star")
        .size(STAR, STAR)
        .center()
        .hover(k.c.hover)
        .role("button")
        .label(title.clone())
        .help(title)
        .child(icon(glyph, 14.0).color(color).a11y_hidden())
        .on_press(move |s: &mut Clicke, tx: &mut Tx| {
            if let Some(item) = s.history.library.item(id).cloned() {
                actions::toggle_favorite(s, &[item], tx);
            }
        });
    floating(button, dark, 6.0).transition_motion(fade_in(), fade_out())
}

/// The hover bar: as many buttons as fit, Delete always kept.
fn action_bar(s: &Clicke, item: &Item, width: f32, height: f32, dark: bool) -> El {
    let id = item.id;
    let tools = if item.kind == ItemKind::Screenshot { actions::available_tools() } else { Vec::new() };
    let all = CardAction::for_kind(item.kind, &tools);
    let available = width - 2.0 * CONTROL_INSET - 2.0 * BAR_PADDING;
    let mut shown: Vec<CardAction> = all.clone();
    while shown.len() > 2 && shown.len() as f32 * BUTTON > available {
        shown.remove(shown.len() - 2);
    }
    let k = rune_theme_opencode::kit(dark);
    let mut bar = row().key("actions").padding(BAR_PADDING);
    for action in shown {
        let title = tr(action.title());
        let glyph = glyphs::drawn(action.symbol_for(item.kind)).unwrap_or(&glyphs::STAR);
        let destructive = action == CardAction::Trash;
        bar = bar.child(
            row()
                .key(format!("action-{}", action.symbol()))
                .size(BUTTON, BUTTON)
                .center()
                .radius(5.0)
                .hover(k.c.hover)
                .role("button")
                .label(title.clone())
                .help(title)
                .child(icon(glyph, 16.0).color(if destructive { k.c.danger.fg } else { k.c.icon_base }).a11y_hidden())
                .on_press(move |s: &mut Clicke, tx: &mut Tx| {
                    let targets = actions::card_targets(s, id);
                    actions::perform(s, action, targets, tx);
                }),
        );
    }
    // Its border is drawn inside: the bar is as wide as its buttons and padding.
    let bar_width = BAR_PADDING * 2.0 + BUTTON * (bar_count(&all, available) as f32);
    let bar_height = BUTTON + 2.0 * BAR_PADDING;
    let _ = s;
    floating(bar, dark, 8.0).absolute(((width - bar_width) / 2.0).round(), height - CONTROL_INSET - bar_height).transition_motion(fade_in(), fade_out())
}

fn bar_count(all: &[CardAction], available: f32) -> usize {
    let mut count = all.len();
    while count > 2 && count as f32 * BUTTON > available {
        count -= 1;
    }
    count
}
