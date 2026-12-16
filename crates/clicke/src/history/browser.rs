//! The History window's state (`HistoryModel`): the sidebar row (filter), the search, the
//! captures shown by day, the selection and the size of the cards.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use clicke_core::cancel::Cancel;
use clicke_core::library::layout::{self, AppEntry, Direction, Filter, Navigator};
use clicke_core::library::search::{DateWords, Keywords, Match, Query, Record, search};
use clicke_core::library::settings::card_width;
use clicke_core::library::time::Day;
use clicke_core::library::{Item, ItemId};
use clicke_mac::library_store::system::{self, SystemZone};
use rune::{TextEdit, Tx};

use super::{format, store};
use crate::app::Clicke;
use crate::i18n::tr;

/// The search waits this long for more typing.
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(80);

/// A day of the grid.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Section {
    pub(crate) day: Day,
    /// "Today", "Monday, October 12"…
    pub(crate) title: String,
    pub(crate) ids: Vec<ItemId>,
}

pub(crate) struct Browser {
    pub(crate) filter: Filter,
    pub(crate) search: TextEdit,
    /// The query the matches are for.
    pub(crate) query: Query,
    /// Search results; `None` without a search.
    pub(crate) matches: Option<HashMap<ItemId, Match>>,
    pub(crate) is_searching: bool,
    search_generation: u64,
    search_cancel: Option<Cancel>,
    pub(crate) sections: Vec<Section>,
    pub(crate) shown_count: usize,
    /// Captures per sidebar row, and the apps they came from.
    pub(crate) counts: HashMap<Filter, usize>,
    pub(crate) apps: Vec<AppEntry>,
    pub(crate) selection: HashSet<ItemId>,
    /// Where arrow keys move from, and where Shift extends from.
    pub(crate) focused: Option<ItemId>,
    pub(crate) anchor: Option<ItemId>,
    /// The card under the pointer.
    pub(crate) hovered: Option<ItemId>,
    /// The smallest a card gets (`Pro.Library.StudioCardWidth`).
    pub(crate) card_width: f64,
    /// Columns of the grid as last drawn (for Up and Down).
    pub(crate) columns: Cell<usize>,
}

impl Default for Browser {
    fn default() -> Browser {
        Browser {
            filter: Filter::All,
            search: TextEdit::default(),
            query: Query::default(),
            matches: None,
            is_searching: false,
            search_generation: 0,
            search_cancel: None,
            sections: Vec::new(),
            shown_count: 0,
            counts: HashMap::new(),
            apps: Vec::new(),
            selection: HashSet::new(),
            focused: None,
            anchor: None,
            hovered: None,
            card_width: card_width::stored(clicke_mac::prefs::number(card_width::STORAGE_KEY)),
            columns: Cell::new(1),
        }
    }
}

impl Browser {
    /// A search is typed (results or not).
    pub(crate) fn is_showing_search(&self) -> bool { !Query::new(&self.search.text).is_empty() }

    /// Shown captures, in order.
    pub(crate) fn shown_ids(&self) -> Vec<ItemId> { self.sections.iter().flat_map(|s| s.ids.iter().copied()).collect() }
}

/// The selected captures, in the grid's order.
pub(crate) fn selected_items(s: &Clicke) -> Vec<Item> {
    let b = &s.history.browser;
    b.shown_ids().into_iter().filter(|id| b.selection.contains(id)).filter_map(|id| s.history.library.item(id).cloned()).collect()
}

/// The library changed: counts, then the search again or the grid.
pub(crate) fn library_changed(s: &mut Clicke, tx: &mut Tx) {
    let (counts, apps) = layout::tally(s.history.library.items(), |id| s.history.thumbs.app_name(id));
    let b = &mut s.history.browser;
    b.counts = counts;
    b.apps = apps;
    if b.is_showing_search() {
        run_search(s, false, tx);
    } else {
        rebuild(s);
    }
}

/// The grid's sections from the library, the filter and the search results.
pub(crate) fn rebuild(s: &mut Clicke) {
    let history = &mut s.history;
    let b = &mut history.browser;
    let matches = b.matches.as_ref();
    let shown: Vec<&Item> = history.library.items().iter().filter(|item| b.filter.includes(item) && matches.is_none_or(|m| m.contains_key(&item.id))).collect();
    let now = store::now();
    b.sections = layout::sections(shown.iter().copied(), &SystemZone)
        .into_iter()
        .map(|section| Section { day: section.day, title: format::day_title(section.day, now), ids: section.ids })
        .collect();
    b.shown_count = shown.len();
    let shown: HashSet<ItemId> = shown.iter().map(|i| i.id).collect();
    b.selection.retain(|id| shown.contains(id));
    if b.hovered.is_some_and(|id| !shown.contains(&id)) {
        b.hovered = None;
    }
}

/// A sidebar row was chosen.
pub(crate) fn set_filter(s: &mut Clicke, filter: Filter) {
    if s.history.browser.filter == filter {
        return;
    }
    s.history.browser.filter = filter;
    rebuild(s);
}

// MARK: - Search

/// The search field changed.
pub(crate) fn search_changed(s: &mut Clicke, tx: &mut Tx) {
    if s.history.browser.is_showing_search() {
        run_search(s, true, tx);
        return;
    }
    let b = &mut s.history.browser;
    if let Some(cancel) = b.search_cancel.take() {
        cancel.cancel();
    }
    b.search_generation += 1;
    b.is_searching = false;
    if b.matches.take().is_some() {
        b.query = Query::default();
        rebuild(s);
    }
}

/// Clears the search (Esc, the field's clear button).
pub(crate) fn clear_search(s: &mut Clicke, tx: &mut Tx) {
    s.history.browser.search = TextEdit::default();
    search_changed(s, tx);
}

fn run_search(s: &mut Clicke, debounce: bool, tx: &mut Tx) {
    let query = Query::new(&s.history.browser.search.text);
    let records = s.history.library.records(|id| s.history.thumbs.app_name(id));
    let b = &mut s.history.browser;
    if let Some(cancel) = b.search_cancel.take() {
        cancel.cancel();
    }
    b.search_generation += 1;
    b.is_searching = true;
    let generation = b.search_generation;
    let cancel = Cancel::new();
    b.search_cancel = Some(cancel.clone());
    let locale = format::locale();
    let now = store::now();
    let handle = s.handle.clone().filter(|_| !rune::is_headless() && !cfg!(test));
    let Some(handle) = handle else {
        let found = find(&records, &query, now, &locale, &cancel);
        search_done(s, generation, query, found, tx);
        return;
    };
    let delay = if debounce { SEARCH_DEBOUNCE } else { Duration::ZERO };
    let _ = rune::task::spawn_after("clicke history search", delay, move || {
        if cancel.is_cancelled() {
            return;
        }
        let found = find(&records, &query, now, &locale, &cancel);
        if !cancel.is_cancelled() {
            handle.update(move |s, tx| search_done(s, generation, query, found, tx));
        }
    });
}

/// The search itself (`LibrarySearch.search`), off the UI thread.
fn find(records: &[Record], query: &Query, now: f64, locale: &str, cancel: &Cancel) -> HashMap<ItemId, Match> {
    let keywords = Keywords::new(tr);
    let names = system::date_names(locale).into_iter().collect();
    let zone = SystemZone;
    let mut words = DateWords::new(now, &zone, names, &keywords);
    search(records, query, &mut words, &keywords, cancel)
}

fn search_done(s: &mut Clicke, generation: u64, query: Query, found: HashMap<ItemId, Match>, _tx: &mut Tx) {
    let b = &mut s.history.browser;
    if b.search_generation != generation {
        return;
    }
    b.search_cancel = None;
    b.matches = Some(found);
    b.query = query;
    b.is_searching = false;
    rebuild(s);
}

// MARK: - Selection

/// The key of a card in the grid (`Tx::scroll_into_view`).
pub(crate) fn card_key(id: ItemId) -> String { format!("card-{id}") }

/// A click on a card: alone, ⌘ to add or remove it, ⇧ to extend from the anchor.
pub(crate) fn click(s: &mut Clicke, id: ItemId, tx: &mut Tx) {
    let mods = tx.mods();
    let b = &mut s.history.browser;
    if mods.cmd {
        if !b.selection.remove(&id) {
            b.selection.insert(id);
        }
        b.focused = Some(id);
        b.anchor = Some(id);
    } else if mods.shift && let Some(anchor) = b.anchor {
        let order = b.shown_ids();
        if let (Some(from), Some(to)) = (order.iter().position(|x| *x == anchor), order.iter().position(|x| *x == id)) {
            b.selection = order[from.min(to)..=from.max(to)].iter().copied().collect();
        }
        b.focused = Some(id);
    } else {
        b.selection = HashSet::from([id]);
        b.focused = Some(id);
        b.anchor = Some(id);
    }
}

/// The selection before a context menu or a card's button: the card joins it unless it's in.
pub(crate) fn select_for_action(s: &mut Clicke, id: ItemId) {
    let b = &mut s.history.browser;
    if !b.selection.contains(&id) {
        b.selection = HashSet::from([id]);
        b.focused = Some(id);
        b.anchor = Some(id);
    }
}

/// Arrow keys (with Shift, the selection grows from its anchor).
pub(crate) fn move_selection(s: &mut Clicke, direction: Direction, extending: bool, tx: &mut Tx) {
    let b = &s.history.browser;
    let navigator = Navigator::new(&b.sections.iter().map(|s| layout::Section { day: s.day, ids: s.ids.clone() }).collect::<Vec<_>>(), b.columns.get());
    let current = b.focused.filter(|id| b.selection.contains(id)).or_else(|| selected_items(s).last().map(|i| i.id));
    let Some(target) = navigator.target(current, direction) else { return };
    let b = &mut s.history.browser;
    b.focused = Some(target);
    match b.anchor.or(current).filter(|_| extending) {
        Some(anchor) => {
            let order = b.shown_ids();
            if let (Some(from), Some(to)) = (order.iter().position(|x| *x == anchor), order.iter().position(|x| *x == target)) {
                b.selection = order[from.min(to)..=from.max(to)].iter().copied().collect();
            }
            b.anchor = Some(anchor);
        }
        None => {
            b.anchor = Some(target);
            b.selection = HashSet::from([target]);
        }
    }
    tx.scroll_into_view(card_key(target));
}

/// ⌘A.
pub(crate) fn select_all(s: &mut Clicke) {
    let b = &mut s.history.browser;
    let ids = b.shown_ids();
    b.focused = ids.last().copied();
    b.anchor = ids.first().copied();
    b.selection = ids.into_iter().collect();
}

// MARK: - Card Size

pub(crate) fn set_card_width(s: &mut Clicke, width: f64) {
    let width = width.clamp(card_width::MIN, card_width::MAX);
    s.history.browser.card_width = width;
    clicke_mac::prefs::set_number(card_width::STORAGE_KEY, width);
}
