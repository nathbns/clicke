//! The library in memory (`CaptureLibrary`'s state): items newest first, the text recognized in
//! screenshots (and folded for search), and the items the automatic cleanup leaves alone. The
//! app keeps it on the UI thread and writes the files through its stores.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::item::{Item, ItemId, ItemKind};
use super::search::{Record, fold};
use super::settings::Retention;
use super::time::Zone;

#[derive(Clone, Debug, Default)]
pub struct Library {
    /// Newest first.
    items: Vec<Item>,
    /// Recognized text by item (an entry means the screenshot was read; it may be empty).
    texts: BTreeMap<ItemId, String>,
    folded: HashMap<ItemId, String>,
    /// Items listed again from their files when the history was read (their date is only the
    /// file's): the automatic cleanup leaves them alone until Clické quits.
    exempt: HashSet<ItemId>,
    /// Changes whenever recognized text changes (search results may change with it).
    pub text_revision: u64,
}

impl Library {
    pub fn items(&self) -> &[Item] { &self.items }

    pub fn is_empty(&self) -> bool { self.items.is_empty() }

    pub fn item(&self, id: ItemId) -> Option<&Item> { self.items.iter().find(|i| i.id == id) }

    pub fn contains(&self, id: ItemId) -> bool { self.items.iter().any(|i| i.id == id) }

    /// Inserts an item at its place (newest first; after items of the same date).
    pub fn insert(&mut self, item: Item) {
        let index = self.items.iter().position(|i| i.date <= item.date).unwrap_or(self.items.len());
        self.items.insert(index, item);
    }

    /// Replaces an item kept under the same id (its file name or size changed).
    pub fn replace(&mut self, item: Item) {
        if let Some(slot) = self.items.iter_mut().find(|i| i.id == item.id) {
            *slot = item;
        }
    }

    /// Takes items out of memory, with their text. Returns whether text was forgotten (the text
    /// index must be written again).
    pub fn forget(&mut self, ids: &HashSet<ItemId>) -> bool {
        self.items.retain(|i| !ids.contains(&i.id));
        let had_text = ids.iter().any(|id| self.texts.contains_key(id));
        if had_text {
            for id in ids {
                self.texts.remove(id);
                self.folded.remove(id);
            }
            self.text_revision += 1;
        }
        had_text
    }

    /// Sets an item's favorite flag; `false` if it's gone or already so.
    pub fn set_favorite(&mut self, id: ItemId, is_favorite: bool) -> bool {
        match self.items.iter_mut().find(|i| i.id == id) {
            Some(item) if item.is_favorite != is_favorite => {
                item.is_favorite = is_favorite;
                true
            }
            _ => false,
        }
    }

    /// Everything, forgotten (History turned off, or cleared).
    pub fn clear(&mut self) {
        self.items.clear();
        self.texts.clear();
        self.folded.clear();
        self.exempt.clear();
        self.text_revision += 1;
    }

    /// The history read from disk joins what this session kept (session items win), newest
    /// first. `adopted` items are exempt from the cleanup.
    pub fn merge_loaded(&mut self, loaded: Vec<Item>, texts: BTreeMap<ItemId, String>, adopted: impl IntoIterator<Item = ItemId>) {
        let session: Vec<Item> = std::mem::take(&mut self.items);
        let session_ids: HashSet<ItemId> = session.iter().map(|i| i.id).collect();
        let mut seen = HashSet::new();
        let mut merged: Vec<Item> = loaded.into_iter().filter(|i| !session_ids.contains(&i.id) && seen.insert(i.id)).collect();
        merged.extend(session);
        merged.sort_by(|a, b| b.date.total_cmp(&a.date));
        self.items = merged;
        for (id, text) in texts {
            if !self.texts.contains_key(&id) {
                self.folded.insert(id, fold(&text));
                self.texts.insert(id, text);
            }
        }
        self.exempt.extend(adopted);
        self.text_revision += 1;
    }

    // MARK: Text

    /// The text read in a screenshot (empty if it has none); `None` until it's read.
    pub fn text(&self, id: ItemId) -> Option<&str> { self.texts.get(&id).map(String::as_str) }

    pub fn texts(&self) -> &BTreeMap<ItemId, String> { &self.texts }

    pub fn has_texts(&self) -> bool { !self.texts.is_empty() }

    /// Stores a screenshot's text for search; `false` if the item is gone.
    pub fn set_text(&mut self, id: ItemId, text: String) -> bool {
        if !self.contains(id) {
            return false;
        }
        self.folded.insert(id, fold(&text));
        self.texts.insert(id, text);
        self.text_revision += 1;
        true
    }

    /// "Make text searchable" turned off: no text is kept at all.
    pub fn forget_all_texts(&mut self) {
        self.texts.clear();
        self.folded.clear();
        self.text_revision += 1;
    }

    /// Screenshots whose text is still to be read, newest first.
    pub fn unread_screenshots(&self) -> Vec<ItemId> {
        self.items.iter().filter(|i| i.kind == ItemKind::Screenshot && !self.texts.contains_key(&i.id)).map(|i| i.id).collect()
    }

    // MARK: Search and Cleanup

    /// What the History window searches, for every item (`app_name` gives an app's name).
    pub fn records(&self, app_name: impl Fn(&str) -> String) -> Vec<Record> {
        self.items
            .iter()
            .map(|item| Record {
                id: item.id,
                date: item.date,
                kind: item.kind,
                is_favorite: item.is_favorite,
                app_name: item.source_app.as_deref().map(|id| fold(&app_name(id))).unwrap_or_default(),
                text: self.folded.get(&item.id).cloned().unwrap_or_default(),
            })
            .collect()
    }

    /// The items `retention` removes at `now`: older than its cutoff, not favorites, not listed
    /// again from their files this run.
    pub fn expired(&self, retention: Retention, now: f64, zone: &dyn Zone) -> Vec<ItemId> {
        self.items.iter().filter(|i| !self.exempt.contains(&i.id) && retention.expires(i, now, zone)).map(|i| i.id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::time::{FixedZone, instant_of};
    use super::*;

    fn item(date: f64) -> Item { Item::new(ItemId::random(), ItemKind::Screenshot, date, "Capture.png") }

    #[test]
    fn items_stay_newest_first() {
        let mut library = Library::default();
        let (a, b, c) = (item(10.0), item(30.0), item(20.0));
        library.insert(a.clone());
        library.insert(b.clone());
        library.insert(c.clone());
        let ids: Vec<ItemId> = library.items().iter().map(|i| i.id).collect();
        assert_eq!(ids, [b.id, c.id, a.id]);
    }

    #[test]
    fn forgetting_takes_the_text_too() {
        let mut library = Library::default();
        let a = item(10.0);
        library.insert(a.clone());
        assert!(library.set_text(a.id, "Invoice".into()));
        assert!(!library.set_text(ItemId::random(), "gone".into()));
        assert_eq!(library.records(|n| n.into())[0].text, "invoice");
        assert!(library.forget(&HashSet::from([a.id])));
        assert!(library.is_empty());
        assert_eq!(library.text(a.id), None);
    }

    #[test]
    fn loading_keeps_the_sessions_items_and_exempts_adopted_ones() {
        let zone = FixedZone(0);
        let now = instant_of(2026, 10, 26, 15, 0, &zone);
        let mut library = Library::default();
        let session = item(now - 10.0);
        library.insert(session.clone());
        library.set_text(session.id, "session text".into());
        let old = item(instant_of(2024, 1, 1, 0, 0, &zone));
        let adopted = item(instant_of(2024, 1, 2, 0, 0, &zone));
        let mut stale_copy = session.clone();
        stale_copy.file_name = "older.png".into();
        library.merge_loaded(vec![stale_copy, old.clone(), adopted.clone()], BTreeMap::from([(session.id, "stored".into())]), [adopted.id]);
        assert_eq!(library.items().len(), 3);
        assert_eq!(library.items()[0].file_name, "Capture.png");
        assert_eq!(library.text(session.id), Some("session text"));
        assert_eq!(library.expired(Retention::Month, now, &zone), [old.id]);
        assert_eq!(library.unread_screenshots(), [adopted.id, old.id]);
    }

    #[test]
    fn favorites() {
        let mut library = Library::default();
        let a = item(1.0);
        library.insert(a.clone());
        assert!(library.set_favorite(a.id, true));
        assert!(!library.set_favorite(a.id, true));
        assert!(library.item(a.id).unwrap().is_favorite);
    }
}
