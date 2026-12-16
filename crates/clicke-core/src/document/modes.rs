//! The image editor's modes (`EditorModes.swift`): which modes exist, in picker order, and how
//! the editor goes from one to another while a mode applies its work.
//!
//! Style is the default. Crop and Select Text are views over the composed canvas; Redact and
//! the edition's modes (Annotate…) run sessions with their own canvas and inspector. Leaving a
//! mode applies its work, which may take a moment: while it finishes, a new request replaces
//! the one waiting, and the picker shows it.

/// A mode's identity ("style", "crop"…).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ModeId(pub &'static str);

impl ModeId {
    pub const STYLE: ModeId = ModeId("style");
    pub const CROP: ModeId = ModeId("crop");
    pub const REDACT: ModeId = ModeId("redact");
    pub const TEXT: ModeId = ModeId("text");
    pub const ANNOTATE: ModeId = ModeId("annotate");
}

/// What the editor does for a mode request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing: the editor is already in that mode.
    Stay,
    /// Starts the mode right away (Style has nothing to finish).
    Enter(ModeId),
    /// Finishes the current mode, then asks [`ModeTransitions::finished`] where to go.
    FinishCurrent,
    /// A mode is finishing: the request waits for it.
    Wait,
}

/// Plans the editor's mode changes (`EditorModeTransitions`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModeTransitions {
    pending: Option<ModeId>,
}

impl ModeTransitions {
    /// Where the editor goes once the current mode finished.
    pub fn pending(&self) -> Option<ModeId> { self.pending }

    /// The current mode is finishing (commands wait for it).
    pub fn is_finishing(&self) -> bool { self.pending.is_some() }

    /// Goes to `target` from `current`. `restarting` starts the current mode over (on another
    /// layer).
    pub fn request(&mut self, target: ModeId, current: ModeId, restarting: bool) -> Step {
        if self.is_finishing() {
            self.pending = Some(target);
            return Step::Wait;
        }
        if target == current && (!restarting || target == ModeId::STYLE) {
            return Step::Stay;
        }
        if current == ModeId::STYLE {
            return Step::Enter(target);
        }
        self.pending = Some(target);
        Step::FinishCurrent
    }

    /// The current mode finished: the mode to start, or `None` to stay in Style.
    pub fn finished(&mut self) -> Option<ModeId> { self.pending.take().filter(|m| *m != ModeId::STYLE) }

    /// The mode the picker shows: the one being entered while the current one finishes.
    pub fn displayed(&self, current: ModeId) -> ModeId { self.pending.unwrap_or(current) }

    /// Where a toggle (⌘K, ⇧⌘T, choosing the current mode again) goes.
    pub fn toggled(mode: ModeId, current: ModeId) -> ModeId { if current == mode { ModeId::STYLE } else { mode } }
}

/// A mode as the picker and the menus show it. `title` and `help` are English source strings
/// (localization keys).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModeItem {
    pub id: ModeId,
    pub title: &'static str,
    /// The SF Symbol name.
    pub symbol: &'static str,
    /// Picker position (core modes first among equals).
    pub order: i32,
    /// What the mode is for (without its shortcut).
    pub help: &'static str,
}

/// The core modes and the help tags of the picker (`EditorModeCatalog`).
pub mod catalog {
    use super::{ModeId, ModeItem};

    pub const STYLE: ModeItem = ModeItem { id: ModeId::STYLE, title: "Style", symbol: "paintbrush", order: 0, help: "Background, frame, shadow and canvas size" };
    pub const CROP: ModeItem = ModeItem { id: ModeId::CROP, title: "Crop", symbol: "crop", order: 20, help: "Crop the selected image" };
    pub const REDACT: ModeItem = ModeItem { id: ModeId::REDACT, title: "Redact", symbol: "eye.slash", order: 30, help: "Hide sensitive information in the selected image" };
    pub const TEXT: ModeItem = ModeItem { id: ModeId::TEXT, title: "Text", symbol: "text.viewfinder", order: 40, help: "Select and copy text in the selected image" };

    /// `core` then `added`, by `order` (earlier entries first among equals). A mode whose id is
    /// already listed is left out.
    pub fn items(core: &[ModeItem], added: &[ModeItem]) -> Vec<ModeItem> {
        let mut seen: Vec<ModeId> = Vec::new();
        let mut all: Vec<ModeItem> = core
            .iter()
            .chain(added)
            .filter(|item| {
                if seen.contains(&item.id) {
                    return false;
                }
                seen.push(item.id);
                true
            })
            .copied()
            .collect();
        // A stable sort keeps the listing order among equal orders.
        all.sort_by_key(|item| item.order);
        all
    }

    /// The key equivalent of the mode at `index` in picker order: ⌘1 … ⌘9.
    pub fn key_equivalent(index: usize) -> Option<char> { (index < 9).then(|| char::from(b'1' + index as u8)) }

    /// The help tag of a mode: what it does (`help`, localized), and its shortcut.
    pub fn help(help: &str, index: usize) -> String {
        match key_equivalent(index) {
            Some(key) => format!("{help} (⌘{key})"),
            None => help.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_enters_at_once_and_other_modes_finish_first() {
        let mut t = ModeTransitions::default();
        assert_eq!(t.request(ModeId::CROP, ModeId::STYLE, false), Step::Enter(ModeId::CROP));
        assert!(!t.is_finishing());
        assert_eq!(t.request(ModeId::CROP, ModeId::CROP, false), Step::Stay);
        assert_eq!(t.request(ModeId::TEXT, ModeId::CROP, false), Step::FinishCurrent);
        assert!(t.is_finishing());
        assert_eq!(t.displayed(ModeId::CROP), ModeId::TEXT);
        // A request while finishing replaces the one waiting.
        assert_eq!(t.request(ModeId::REDACT, ModeId::CROP, false), Step::Wait);
        assert_eq!(t.finished(), Some(ModeId::REDACT));
        assert!(!t.is_finishing());
        assert_eq!(t.displayed(ModeId::REDACT), ModeId::REDACT);
    }

    #[test]
    fn going_back_to_style_finishes_into_nothing() {
        let mut t = ModeTransitions::default();
        assert_eq!(t.request(ModeId::STYLE, ModeId::TEXT, false), Step::FinishCurrent);
        assert_eq!(t.finished(), None);
        assert_eq!(t.request(ModeId::STYLE, ModeId::STYLE, true), Step::Stay, "Style never restarts");
    }

    #[test]
    fn restarting_the_current_mode_finishes_it() {
        let mut t = ModeTransitions::default();
        assert_eq!(t.request(ModeId::REDACT, ModeId::REDACT, true), Step::FinishCurrent);
        assert_eq!(t.finished(), Some(ModeId::REDACT));
    }

    #[test]
    fn toggles_go_back_to_style() {
        assert_eq!(ModeTransitions::toggled(ModeId::CROP, ModeId::CROP), ModeId::STYLE);
        assert_eq!(ModeTransitions::toggled(ModeId::CROP, ModeId::TEXT), ModeId::CROP);
    }

    #[test]
    fn catalog_orders_and_deduplicates() {
        let annotate = ModeItem { id: ModeId::ANNOTATE, title: "Annotate", symbol: "pencil.tip", order: 10, help: "Draw" };
        let duplicate = ModeItem { title: "Other Crop", ..catalog::CROP };
        let items = catalog::items(&[catalog::STYLE, catalog::CROP, catalog::TEXT], &[annotate, duplicate]);
        let ids: Vec<&str> = items.iter().map(|i| i.id.0).collect();
        assert_eq!(ids, ["style", "annotate", "crop", "text"]);
        assert_eq!(items[2].title, "Crop");
        assert_eq!(catalog::key_equivalent(0), Some('1'));
        assert_eq!(catalog::key_equivalent(8), Some('9'));
        assert_eq!(catalog::key_equivalent(9), None);
        assert_eq!(catalog::help("Crop the selected image", 1), "Crop the selected image (⌘2)");
        assert_eq!(catalog::help("Later", 12), "Later");
    }
}
