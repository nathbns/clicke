//! The History window, in OpenCode's language: a top bar in the titlebar band with the library's
//! filters as a segmented control, the apps the captures came from in a menu and the search;
//! under one hairline, the captures of the chosen filter by day (`HistoryBrowserViews`,
//! `HistoryGridViewController`, `HistoryViews`), the thumbnail size beside the title, and the
//! selection's actions and the "History is off" note floating at the bottom.
//!
//! The Swift app shows this in the Studio window's sidebar; here the editor keeps its fixed
//! layout and the history has a window of its own ([`library_view`] is its content).

use clicke_core::library::layout::{self, CardAction, Filter, GridMetrics};
use clicke_core::settings::CaptureMode;
use clicke_mac::library_store::StoreKind;
use rune::{
    Align, Color, Cx, El, GridSection, GridSectionItem, Icon, Key, KeyEvent, PopupItem, PopupMenu, ScrollSpec, SharedWindowSpec, TextStyle,
    Titlebar, Tx, col, el, icon, row, text,
};
use rune_kit::{Button, ButtonVariant, ControlSize, SegmentedControl, SegmentedMetrics, Slider, Spinner, TextInput};
use rune_theme_opencode::icons as oc;

use super::card::{self, Look};
use super::{actions, browser, format, glyphs, store, thumbs};
use crate::app::Clicke;
use crate::i18n::{tr, trf};
use crate::settings::form::{self, Paint};
use crate::settings::glyphs as settings_glyphs;

pub const KEY: &str = "history";
/// The top bar, the window's titlebar band: the traffic lights sit at its start.
const TOOLBAR_HEIGHT: f32 = 52.0;
/// Room for the traffic lights at the top bar's start.
const LIGHTS_WIDTH: f32 = 84.0;
/// `HistoryTitleView.height` (84) less what the first header gains below.
const TITLE_HEIGHT: f32 = 78.0;
/// A day's header row. Swift's is 50 pt, with 2 pt above the cards and 30 pt under the last
/// row of the day before; the grid here has one spacing (24 pt) around every row, so the header
/// is shorter and its words sit lower, at the same place.
const HEADER_HEIGHT: f32 = 34.0;
const HEADER_DROP: f32 = 10.0;
/// Room under the last row (30 pt, then `HistoryFooterSpacer`'s 76), so the selection's bar
/// never covers it.
const FOOTER_HEIGHT: f32 = 106.0;
const SEARCH_KEY: &str = "history-search";
const GRID_KEY: &str = "history-grid";
const APPS_KEY: &str = "history-apps";
/// The search field's width: at least, and at most.
const SEARCH_WIDTH: (f32, f32) = (150.0, 300.0);
/// Room for a count beside a filter's name (mono digits and the gap before them).
const COUNT_WIDTH: f32 = 26.0;

pub(crate) fn spec() -> SharedWindowSpec<Clicke> {
    SharedWindowSpec::new(KEY, tr("Capture History"), (1080.0, 720.0), view)
        .min_size((720.0, 460.0))
        .centered()
        .titlebar(Titlebar::new(TOOLBAR_HEIGHT).traffic_lights(18.0, 19.0))
        .on_key(on_key)
        .on_focus(focused)
        .on_close(closed)
}

/// Opens the History window, or brings it to the front (`ProLibrary.showHistory`).
pub fn show(s: &mut Clicke, tx: &mut Tx) {
    clicke_mac::system::activate_app();
    if s.history.is_open {
        tx.focus_window(KEY);
        return;
    }
    s.history.is_open = true;
    browser::rebuild(s);
    store::measure_disk_usage(s, tx);
    tx.open_shared_window(spec());
    crate::settings::dock::update(s);
}

fn focused(s: &mut Clicke, focused: bool, tx: &mut Tx) {
    if focused {
        // "Today" may have become "Yesterday".
        browser::rebuild(s);
        store::measure_disk_usage(s, tx);
    } else {
        s.history.browser.hovered = None;
    }
}

fn closed(s: &mut Clicke, _tx: &mut Tx) {
    s.history.is_open = false;
    s.history.browser.hovered = None;
    crate::settings::dock::update(s);
}

fn view(s: &Clicke, cx: &mut Cx<Clicke>) -> El { library_view(s, cx) }

/// The history's filters, search and grid, for the History window (or another window that
/// embeds the library, as the Swift Studio did).
pub fn library_view(s: &Clicke, cx: &mut Cx<Clicke>) -> El {
    let p = Paint::new(cx);
    let width = cx.window_width().max(320.0);
    col()
        .key("history")
        .w_full()
        .h_full()
        .fill(p.window)
        .child(toolbar(s, &p, width))
        .child(el().key("toolbar-separator").w_full().h(1.0).fill(p.section_border).a11y_hidden())
        .child(main(s, &p, width))
}

// MARK: - Top Bar

/// Nothing to show at all: the size slider and the search are off.
fn is_empty(s: &Clicke) -> bool { s.history.library.is_empty() && !s.history.is_loading }

/// The filters, the apps and the search, in the band that moves the window. The filters keep
/// their counts while the search keeps its room; narrower, they drop them and hug their names.
fn toolbar(s: &Clicke, p: &Paint, width: f32) -> El {
    let b = &s.history.browser;
    let labels: Vec<String> = Filter::library().iter().map(|f| format::filter_title(s, f)).collect();
    let apps_title = apps_title(s);
    let fixed = LIGHTS_WIDTH + 14.0 + 3.0 * 8.0 + text_width(p, &apps_title) + 24.0 + 18.0 + if matches!(b.filter, Filter::App(_)) { 22.0 } else { 0.0 };
    let shape = FilterShape::new(p, &labels);
    let counts = fixed + shape.with_counts + SEARCH_WIDTH.1 * 0.8 <= width;
    let filters_width = if counts { shape.with_counts } else { shape.hugging };
    let search_width = (width - fixed - filters_width).clamp(SEARCH_WIDTH.0, SEARCH_WIDTH.1);
    row()
        .key("toolbar")
        .w_full()
        .h(TOOLBAR_HEIGHT)
        .pl(LIGHTS_WIDTH)
        .pr(14.0)
        .gap(8.0)
        .center_y()
        .window_drag()
        .child(filters(s, p, labels, if counts { None } else { Some(shape.hugging) }))
        .child(apps_picker(s, p, apps_title))
        .child(el().grow(1.0).h_full().window_drag())
        .child(search_field(s, p, search_width))
}

/// A line's width in the kit's interface font.
fn text_width(p: &Paint, line: &str) -> f32 { rune::text::measure(line, &[], p.k.ty.ui, None).0.ceil() }

/// How wide the filters are: equal segments with their counts, or segments hugging their names.
struct FilterShape {
    with_counts: f32,
    hugging: f32,
}

impl FilterShape {
    fn new(p: &Paint, labels: &[String]) -> FilterShape {
        let m = p.k.metrics.segmented.unwrap_or_else(|| SegmentedMetrics::kit(&p.k));
        let needs: Vec<f32> = labels.iter().map(|l| text_width(p, l) + 2.0 * m.padding_x).collect();
        let n = needs.len().max(1) as f32;
        let frame = 2.0 * m.inset + m.gap * (n - 1.0) + 2.0;
        let widest = needs.iter().copied().fold(0.0, f32::max);
        FilterShape { with_counts: (widest + COUNT_WIDTH) * n + frame, hugging: needs.iter().sum::<f32>() + n * 2.0 + frame }
    }
}

/// All Captures, Screenshots, Favorites: one of them, or none while an app is chosen. With a
/// width, the segments hug their names and show no counts.
fn filters(s: &Clicke, p: &Paint, labels: Vec<String>, hugging: Option<f32>) -> El {
    let b = &s.history.browser;
    let library = Filter::library();
    let selected = library.iter().position(|f| *f == b.filter);
    let mut k = p.k.clone();
    let mut control = SegmentedControl::new(&labels, selected).label(tr("Library"));
    match hugging {
        Some(width) => {
            k.segments_fit_labels = true;
            control = control.width(Some(width));
        }
        None => {
            control = control.fit();
            for (i, filter) in library.iter().enumerate() {
                let Some(count) = b.counts.get(filter).copied().filter(|c| *c > 0) else { continue };
                let on = selected == Some(i);
                control = control.trailing(i, text(count.to_string()).font(form::MONO).color(if on { p.secondary } else { p.faint }).a11y_hidden());
            }
        }
    }
    control
        .on_pick(move |s: &mut Clicke, i: usize, _tx: &mut Tx| {
            if let Some(filter) = Filter::library().into_iter().nth(i) {
                browser::set_filter(s, filter);
            }
        })
        .build(&k)
        .key("filters")
}

/// "Apps", or the chosen app's name.
fn apps_title(s: &Clicke) -> String {
    match &s.history.browser.filter {
        Filter::App(bundle_id) => s.history.thumbs.app_name(bundle_id),
        _ => tr("Apps"),
    }
}

/// The apps the captures came from, most used first, in a menu; the chosen one's name and icon.
fn apps_picker(s: &Clicke, p: &Paint, title: String) -> El {
    let b = &s.history.browser;
    let chosen = match &b.filter {
        Filter::App(bundle_id) => Some(bundle_id.clone()),
        _ => None,
    };
    let mut button = Button::new(title)
        .control_size(ControlSize::Regular)
        .variant(if chosen.is_some() { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
        .trailing_with(|ink| icon(&oc::CHEVRON_DOWN, 14.0).color(ink).ml(-2.0).mr(-4.0))
        .disabled(b.apps.is_empty());
    if let Some(pixels) = chosen.as_deref().and_then(|id| thumbs::app_icon(s, id)) {
        button = button.leading(el().size(16.0, 16.0).pixels(&pixels));
    }
    button
        .on_press(|s: &mut Clicke, tx: &mut Tx| {
            let b = &s.history.browser;
            let items = b.apps.iter().map(|app| {
                let filter = Filter::App(app.bundle_id.clone());
                PopupItem::new(filter.row_id(), app.name.clone()).checked(b.filter == filter)
            });
            tx.popup_menu(PopupMenu::new().items(items), APPS_KEY, |s: &mut Clicke, id: Option<&str>, _tx: &mut Tx| {
                if let Some(filter) = id.and_then(Filter::from_row_id) {
                    browser::set_filter(s, filter);
                }
            });
        })
        .build(&p.k)
        .has_popup(rune::HasPopup::Menu)
        .key(APPS_KEY)
}

fn search_field(s: &Clicke, p: &Paint, width: f32) -> El {
    let b = &s.history.browser;
    // Never off while it holds a search: it could no longer be cleared.
    let search_enabled = !is_empty(s) || b.is_showing_search();
    let mut field = TextInput::new(&b.search).label(tr("Search")).placeholder(tr("Search text, apps, dates")).leading_icon(&oc::MAGNIFYING_GLASS);
    if !b.search.text.is_empty() {
        field = field.clear_button().clear_button_label(tr("Clear Search"));
    }
    field
        .width(Some(width))
        .disabled(!search_enabled)
        .on_edit(|s: &mut Clicke| &mut s.history.browser.search)
        .on_change(|s: &mut Clicke, tx: &mut Tx| browser::search_changed(s, tx))
        .on_action(|s: &mut Clicke, tx: &mut Tx| browser::clear_search(s, tx))
        .on_submit(|_s: &mut Clicke, tx: &mut Tx| tx.focus(GRID_KEY, true))
        .on_key(search_key)
        .build(&p.k)
        .key(SEARCH_KEY)
}

/// Down arrow or Return moves to the results; Esc clears the search.
fn search_key(s: &mut Clicke, key: &KeyEvent, tx: &mut Tx) -> bool {
    match key.key {
        Key::Down => {
            tx.focus(GRID_KEY, true);
            true
        }
        Key::Escape if !s.history.browser.search.text.is_empty() => {
            browser::clear_search(s, tx);
            true
        }
        _ => false,
    }
}

/// The thumbnails' size: smaller on the left, larger on the right.
fn size_control(s: &Clicke, p: &Paint) -> El {
    let b = &s.history.browser;
    let slider = Slider::new("history-size", b.card_width as f32)
        .range(clicke_core::library::settings::card_width::MIN as f32..=clicke_core::library::settings::card_width::MAX as f32)
        .label(tr("Thumbnail size"))
        .hide_label()
        .fill()
        .on_change_tx(|s: &mut Clicke, value: f32, _done: bool, _tx: &mut Tx| browser::set_card_width(s, f64::from(value)))
        .build(&p.k);
    row()
        .key("size")
        .gap(8.0)
        .center_y()
        .help(tr("Thumbnail size"))
        .child(icon(&glyphs::GRID_3X3, 14.0).color(p.icon_muted).a11y_hidden())
        .child(el().key("slider").w(120.0).child(slider))
        .child(icon(&glyphs::GRID_2X2, 14.0).color(p.icon_muted).a11y_hidden())
}

// MARK: - Main

fn main(s: &Clicke, p: &Paint, width: f32) -> El {
    let content = if s.history.is_loading {
        col().key("loading").w_full().grow(1.0).center().child(Spinner::new().build(&p.k))
    } else if s.history.browser.shown_count == 0 {
        empty_state(s, p)
    } else {
        grid(s, p, width)
    };
    col().key("main").w_full().grow(1.0).min_h(0.0).child(content).child(bottom_bar(s, p, width))
}

/// Above the days: the filter's name and what it holds (`HistoryTitleView`), the size on the
/// right.
fn title_view(s: &Clicke, p: &Paint) -> El {
    let b = &s.history.browser;
    let history = &s.history;
    let total = if is_empty(s) { 0 } else { history.library.items().len() };
    let usage = if history.storage == StoreKind::Persistent { history.disk_usage } else { None };
    let reading = history.indexer.pending_count() > 0 && !history.indexer.is_paused;
    let parts = layout::subtitle(&b.filter, b.is_showing_search(), b.shown_count, total, usage, reading);
    let subtitle = format::subtitle(&parts);
    let title = format::filter_title(s, &b.filter);
    let label = if subtitle.is_empty() { title.clone() } else { format!("{title}, {subtitle}") };
    let words = col()
        .key("words")
        .gap(4.0)
        .grow(1.0)
        .shrink()
        .role("heading")
        .label(label)
        .child(text(title).key("name").font(TextStyle::new(20.0, 600.0).lh(26.0).tracking(-0.3)).color(p.label).truncate().a11y_hidden())
        .child(text(subtitle).key("subtitle").font(form::MONO).color(p.secondary).truncate().a11y_hidden());
    row()
        .key("title")
        .w_full()
        .h(TITLE_HEIGHT)
        .pt(18.0)
        .px(GridMetrics::MARGIN as f32 + 2.0)
        .gap(16.0)
        .items_start()
        .child(words)
        .child(size_control(s, p).mt(4.0))
}

fn grid(s: &Clicke, p: &Paint, width: f32) -> El {
    let b = &s.history.browser;
    let metrics = GridMetrics::new(f64::from(width), b.card_width);
    b.columns.set(metrics.columns);
    let look = Look { dark: p.dark, metrics, emphasized: true };
    let sections: Vec<GridSection> = b.sections.iter().map(|section| GridSection::new(section.ids.len()).header_height(HEADER_HEIGHT)).collect();
    let cell = (metrics.card_width as f32, metrics.card_height() as f32);
    let colors = (p.label, p.faint, p.separator);
    let grid = col()
        .key("grid")
        .w_full()
        .px(GridMetrics::MARGIN as f32)
        .gaps(GridMetrics::ROW_SPACING as f32, GridMetrics::SPACING as f32)
        .virtual_grid_cols(metrics.columns)
        .virtual_grid_sections(
            sections,
            cell,
            |s: &Clicke, item| match item {
                GridSectionItem::Header(section) => format!("day-{}", s.history.browser.sections.get(section).map_or(0, |d| d.day)).into(),
                GridSectionItem::Tile { section, index } => tile_id(s, section, index).map_or_else(|| format!("tile-{section}-{index}"), browser::card_key).into(),
            },
            move |s: &Clicke, item| match item {
                GridSectionItem::Header(section) => header(s, section, colors),
                GridSectionItem::Tile { section, index } => match tile_id(s, section, index).and_then(|id| s.history.library.item(id)) {
                    Some(item) => card::card(s, item, look),
                    None => el().size(cell.0, cell.1),
                },
            },
        );
    col()
        .key(GRID_KEY)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .focusable(true)
        .role("grid")
        .label(tr("Capture History"))
        .scroll(ScrollSpec { stick_bottom: false })
        .on_background_press(|s: &mut Clicke, _tx: &mut Tx| s.history.browser.selection.clear())
        .child(title_view(s, p))
        .child(grid)
        .child(el().key("footer").w_full().h(FOOTER_HEIGHT))
}

fn tile_id(s: &Clicke, section: usize, index: usize) -> Option<clicke_core::library::ItemId> {
    s.history.browser.sections.get(section)?.ids.get(index).copied()
}

/// "Today", how many captures, and a hairline to the edge, above each day (`HistoryHeaderView`).
fn header(s: &Clicke, section: usize, (label, faint, line): (Color, Color, Color)) -> El {
    let Some(day) = s.history.browser.sections.get(section) else { return el().h(HEADER_HEIGHT) };
    let count = format::captures(day.ids.len());
    row()
        .key("header")
        .w_full()
        .h(HEADER_HEIGHT)
        .px(2.0)
        .offset(0.0, HEADER_DROP)
        .gap(10.0)
        .center_y()
        .role("heading")
        .label(format!("{}, {count}", day.title))
        .child(text(day.title.clone()).key("day").font(form::BODY_BOLD).color(label).a11y_hidden())
        .child(text(count).key("count").font(form::MONO).color(faint).a11y_hidden())
        .child(el().key("rule").grow(1.0).h(1.0).fill(line).a11y_hidden())
}

// MARK: - Empty States

/// What the grid shows when it has nothing to show (`HistoryEmptyStateView`).
fn empty_state(s: &Clicke, p: &Paint) -> El {
    let b = &s.history.browser;
    if b.is_showing_search() {
        if b.is_searching {
            return col().key("searching").w_full().grow(1.0);
        }
        // SwiftUI's `ContentUnavailableView.search(text:)`, as the system words it.
        let (title, description) = if crate::settings::is_french() {
            (format!("Aucun résultat pour « {} »", b.search.text.trim()), "Vérifiez l’orthographe ou lancez une nouvelle recherche.".to_string())
        } else {
            (format!("No Results for “{}”", b.search.text.trim()), "Check the spelling or try a new search.".to_string())
        };
        return unavailable(p, "no-results", Some(&oc::MAGNIFYING_GLASS), title, Some(description), None);
    }
    if s.history.library.is_empty() {
        let description = match s.settings.hotkey(CaptureMode::Area) {
            Some(hotkey) => trf("Screenshots you take are kept here, on this Mac. Press %@ to capture an area.", &[&hotkey.display(None)]),
            None => tr("Screenshots you take are kept here, on this Mac."),
        };
        let capture = Button::new(tr("Capture Area"))
            .variant(ButtonVariant::Contrast)
            .control_size(ControlSize::Regular)
            .on_press(|s: &mut Clicke, tx: &mut Tx| s.capture(CaptureMode::Area, tx))
            .build(&p.k)
            .key("capture-area");
        return unavailable(p, "no-captures", Some(&settings_glyphs::CLOCK_ARROW), tr("No Captures Yet"), Some(description), Some(capture));
    }
    match b.filter {
        Filter::Favorites => unavailable(
            p,
            "no-favorites",
            Some(&glyphs::STAR),
            tr("No Favorites"),
            Some(tr("Click the star on a capture to keep it here. Favorites are never deleted automatically.")),
            None,
        ),
        Filter::Screenshots => unavailable(p, "no-screenshots", Some(&settings_glyphs::CAMERA_VIEWFINDER), tr("No Screenshots"), None, None),
        _ => unavailable(p, "no-captures-here", Some(&glyphs::GRID_2X2), tr("No Captures"), None, None),
    }
}

/// `ContentUnavailableView`, flat: a glyph in a bordered tile, a title, a line, an action.
fn unavailable(p: &Paint, key: &str, glyph: Option<&'static Icon>, title: String, description: Option<String>, action: Option<El>) -> El {
    let mut out = col().key(key.to_string()).w_full().grow(1.0).center().gap(6.0).px(40.0).pb(TOOLBAR_HEIGHT);
    if let Some(glyph) = glyph {
        let tile = el().size(44.0, 44.0).center().radius(8.0).fill(p.section).border(1.0, p.section_border).child(icon(glyph, 20.0).color(p.icon_muted));
        out = out.child(tile.mb(10.0).a11y_hidden());
    }
    out = out.child(text(title).key("title").font(TextStyle::new(15.0, 600.0).lh(20.0)).color(p.label).align(Align::Center).wrap().role("heading"));
    if let Some(description) = description {
        out = out.child(text(description).key("description").font(form::BODY).color(p.secondary).align(Align::Center).wrap().max_w(400.0));
    }
    if let Some(action) = action {
        out = out.child(action.mt(12.0));
    }
    out
}

// MARK: - Bottom Bar

/// Floats at the bottom: the note that History is off, and the selection's actions.
fn bottom_bar(s: &Clicke, p: &Paint, width: f32) -> El {
    let mut bar = col().key("bottom").absolute(0.0, 0.0).w(width).h_full().justify_end().items_center().gap(10.0).pb(16.0);
    if s.history.storage == StoreKind::Session && !s.history.is_loading {
        bar = bar.child(banner(p));
    }
    if !s.history.browser.selection.is_empty() {
        bar = bar.child(selection_bar(s, p, width));
    }
    bar
}

/// A flat panel floating over the grid: the panel color, a border, the kit's floating shadow.
fn floating(p: &Paint, e: El) -> El {
    form::elevate(e.radius(10.0).fill(p.section).border(1.0, p.section_border), &p.k.elevation.floating).hit()
}

/// "History is off" (`HistoryBannerView`).
fn banner(p: &Paint) -> El {
    let turn_on = Button::new(tr("Turn On"))
        .variant(ButtonVariant::Contrast)
        .control_size(ControlSize::Regular)
        .on_press(|s: &mut Clicke, tx: &mut Tx| {
            let mut settings = s.history.settings;
            settings.keeps_history = true;
            super::set_settings(s, settings, tx);
        })
        .build(&p.k)
        .key("turn-on");
    let content = row()
        .key("banner")
        .gap(12.0)
        .pl(14.0)
        .pr(10.0)
        .py(10.0)
        .center_y()
        .child(icon(&glyphs::CLOCK_BADGE_XMARK, 18.0).color(p.icon_muted).a11y_hidden())
        .child(
            col()
                .key("words")
                .gap(2.0)
                .child(text(tr("History is off")).key("title").font(form::BODY_BOLD).color(p.label))
                .child(text(tr("These captures are kept until Clické quits.")).key("note").font(form::CALLOUT).color(p.secondary)),
        )
        .child(turn_on);
    floating(p, content)
}

/// How many buttons keep their names as the window gets narrower.
#[derive(Clone, Copy, PartialEq)]
enum Titles {
    All,
    Main,
    None,
}

/// "3 selected", then Copy · Save… · Edit · tools · Favorite · Move to Trash (`HistorySelectionBar`).
fn selection_bar(s: &Clicke, p: &Paint, width: f32) -> El {
    let items = browser::selected_items(s);
    let refs: Vec<&clicke_core::library::Item> = items.iter().collect();
    let entries = layout::selection_actions(&refs, &actions::available_tools(), &[]);
    let estimate = |titles: Titles| -> f32 {
        let count = 130.0;
        entries
            .iter()
            .map(|e| {
                let shows = titles == Titles::All || (titles == Titles::Main && e.is_main());
                if shows { 40.0 + tr(e.title).chars().count() as f32 * 7.2 } else { 32.0 }
            })
            .sum::<f32>()
            + count
            + 4.0 * entries.len() as f32
    };
    let titles = [Titles::All, Titles::Main].into_iter().find(|t| estimate(*t) <= width - 40.0).unwrap_or(Titles::None);
    let count = row()
        .key("count")
        .pl(8.0)
        .pr(10.0)
        .h(30.0)
        .center_y()
        .child(text(trf("%lld selected", &[&items.len()])).font(form::BODY_BOLD).color(p.label));
    let mut bar = row()
        .key("selection")
        .gap(4.0)
        .padding(6.0)
        .center_y()
        .role("toolbar")
        .label(tr("Selection"))
        .child(count)
        .child(el().key("divider").w(1.0).h(18.0).mr(4.0).fill(p.section_border).a11y_hidden());
    for entry in entries {
        let shows = titles == Titles::All || (titles == Titles::Main && entry.is_main());
        bar = bar.child(selection_button(p, entry.action, tr(entry.title), entry.symbol, entry.is_primary(), shows));
    }
    floating(p, bar)
}

fn selection_button(p: &Paint, action: CardAction, title: String, symbol: &str, primary: bool, shows_title: bool) -> El {
    let c = &p.k.c;
    // The kit's contrast fill for the main action: the text color as its background.
    let color = if primary {
        p.section
    } else if action == CardAction::Trash {
        c.danger.fg
    } else {
        p.label
    };
    let icon_color = if primary || action == CardAction::Trash { color } else { p.icon };
    let mut b = row()
        .key(format!("selection-{}", symbol))
        .h(30.0)
        .px(if shows_title { 10.0 } else { 7.0 })
        .gap(6.0)
        .center_y()
        .radius(6.0)
        .role("button")
        .label(title.clone())
        .help(title.clone())
        .on_press(move |s: &mut Clicke, tx: &mut Tx| {
            let items = browser::selected_items(s);
            actions::perform(s, action, items, tx);
        });
    b = if primary { b.fill(p.label).hover(c.contrast_hover) } else { b.hover(p.hover) };
    if let Some(glyph) = glyphs::drawn(symbol) {
        b = b.child(icon(glyph, 16.0).color(icon_color).a11y_hidden());
    }
    if shows_title {
        b = b.child(text(title).font(form::BODY_BOLD).color(color).a11y_hidden());
    }
    b
}

// MARK: - Keys

/// Keys of the grid (`HistoryCollectionView`): Return opens, ⌘⌫ moves to the Trash, Esc
/// deselects, arrows move (⇧ extends), ⌘A, ⌘C, ⌘Z and ⇧⌘Z, ⌘F, ⌘+ and ⌘−.
fn on_key(s: &mut Clicke, key: &KeyEvent, tx: &mut Tx) -> bool {
    let m = key.mods;
    if m.cmd && !m.alt && !m.ctrl && key.key == Key::Command('f') {
        tx.focus(SEARCH_KEY, true);
        return true;
    }
    // The search field keeps its own keys (Copy, Undo, Select All and arrows edit the text).
    if tx.focus_within(SEARCH_KEY) {
        return false;
    }
    if m.cmd && !m.alt && !m.ctrl {
        return match key.key {
            Key::Command('a') if !m.shift => {
                browser::select_all(s);
                true
            }
            Key::Command('c') if !m.shift => {
                let items = browser::selected_items(s);
                !items.is_empty() && {
                    actions::copy(s, &items, tx);
                    true
                }
            }
            Key::Command('z') if m.shift => actions::redo(s, tx),
            Key::Command('z') => actions::undo(s, tx),
            Key::Command('+') | Key::Command('=') => {
                browser::set_card_width(s, clicke_core::library::settings::card_width::zoomed_in(s.history.browser.card_width));
                true
            }
            Key::Command('-') => {
                browser::set_card_width(s, clicke_core::library::settings::card_width::zoomed_out(s.history.browser.card_width));
                true
            }
            Key::Command('0') => {
                browser::set_card_width(s, clicke_core::library::settings::card_width::DEFAULT);
                true
            }
            Key::Backspace | Key::Delete => trash_selection(s, tx),
            _ => false,
        };
    }
    if m.alt || m.ctrl {
        return false;
    }
    match key.key {
        Key::Enter => {
            let items = browser::selected_items(s);
            actions::open(s, &items, tx);
            !items.is_empty()
        }
        Key::Backspace | Key::Delete if !m.shift => trash_selection(s, tx),
        Key::Escape => {
            let had = !s.history.browser.selection.is_empty();
            s.history.browser.selection.clear();
            had
        }
        Key::Left => arrow(s, layout::Direction::Left, m.shift, tx),
        Key::Right => arrow(s, layout::Direction::Right, m.shift, tx),
        Key::Up => arrow(s, layout::Direction::Up, m.shift, tx),
        Key::Down => arrow(s, layout::Direction::Down, m.shift, tx),
        // Not ported yet: Space opens Quick Look (the system preview panel).
        _ => false,
    }
}

fn arrow(s: &mut Clicke, direction: layout::Direction, extending: bool, tx: &mut Tx) -> bool {
    browser::move_selection(s, direction, extending, tx);
    true
}

fn trash_selection(s: &mut Clicke, tx: &mut Tx) -> bool {
    let ids: Vec<_> = browser::selected_items(s).iter().map(|i| i.id).collect();
    if ids.is_empty() {
        return false;
    }
    actions::trash(s, ids, tx);
    true
}
