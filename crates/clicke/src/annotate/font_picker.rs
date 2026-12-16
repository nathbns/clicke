//! The font picker (`FontPickerView.swift`): a search field, then the recent fonts, the
//! suggested ones and every installed family, each name in its own face; a search shows one
//! list of results (the suggested first). Opens in a popover beside the inspector.

use std::sync::OnceLock;

use clicke_core::annotate::typography::{FontFamily, FontWeight};
use rune::{El, Family, ScrollSpec, TextEdit, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Placement, Popover};

use super::{canvas, edit, glyphs};
use crate::app::Clicke;
use crate::editor::inspector::controls::{self as c, BODY, Ink};
use crate::i18n::{tr_pro as tr, trf};

/// The font row the popover points at.
pub const ANCHOR_KEY: &str = "annotate-font-family";
const POPOVER_KEY: &str = "annotate-font-picker";
const SEARCH_KEY: &str = "annotate-font-search";
const SIZE: [f32; 2] = [310.0, 470.0];

/// The picker's state, while it's open.
pub struct Picker {
    pub query: TextEdit,
}

/// A family as the picker lists it.
#[derive(Clone)]
pub struct Entry {
    pub family: FontFamily,
    pub name: String,
    /// Its letters can write its name (not a symbol font): shown in its own face.
    pub own_face: bool,
}

/// Installed families, looked up once.
fn installed() -> &'static [Entry] {
    static INSTALLED: OnceLock<Vec<Entry>> = OnceLock::new();
    INSTALLED.get_or_init(|| clicke_mac::annotation_text::installed_families().into_iter().map(entry).collect())
}

fn entry(family: FontFamily) -> Entry {
    let name = clicke_mac::annotation_text::display_name(&family);
    let own_face = clicke_mac::annotation_text::can_write(&name, &family);
    Entry { family, name, own_face }
}

/// Opens or closes the picker.
pub fn toggle(s: &mut Clicke) {
    s.annotate.fonts = match s.annotate.fonts {
        Some(_) => None,
        None => Some(Picker { query: TextEdit::default() }),
    };
}

/// The family's name in its own face (SF Pro for a symbol font or a missing family).
pub fn face(family: &FontFamily, weight: FontWeight, size: f32, name: &str) -> TextStyle {
    let style = TextStyle::new(size, (weight as usize + 1) as f32 * 100.0);
    let installed = clicke_mac::annotation_text::is_installed(family);
    if !installed || (family.system_design().is_none() && !clicke_mac::annotation_text::can_write(name, family)) {
        return style;
    }
    style.family(canvas::family(family))
}

/// A group of the list.
pub struct Group {
    pub title: &'static str,
    pub families: Vec<Entry>,
}

/// Folds case and the usual accents, for searching.
fn folded(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' | 'ì' => 'i',
            'ô' | 'ö' | 'ó' | 'ò' | 'õ' => 'o',
            'û' | 'ü' | 'ú' | 'ù' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

/// Recent, Suggested and All Fonts; or the results of a search.
pub fn groups(query: &str, recents: &[Entry], curated: &[Entry], installed: &[Entry]) -> Vec<Group> {
    let trimmed = query.trim();
    if !trimmed.is_empty() {
        let needle = folded(trimmed);
        let mut seen = std::collections::HashSet::new();
        let results: Vec<Entry> = curated.iter().chain(installed).filter(|e| folded(&e.name).contains(&needle) && seen.insert(e.family.clone())).cloned().collect();
        return if results.is_empty() { Vec::new() } else { vec![Group { title: "Results", families: results }] };
    }
    let mut groups = Vec::new();
    if !recents.is_empty() {
        groups.push(Group { title: "Recent", families: recents.to_vec() });
    }
    groups.push(Group { title: "Suggested", families: curated.to_vec() });
    groups.push(Group { title: "All Fonts", families: installed.to_vec() });
    groups
}

/// The popover, beside the font row.
pub fn popover(ink: &Ink, picker: &Picker, selection: &FontFamily, weight: FontWeight, recents: &[FontFamily], overlays: &mut Vec<El>) {
    let is_installed = clicke_mac::annotation_text::is_installed;
    let recents: Vec<Entry> = recents.iter().filter(|f| is_installed(f)).cloned().map(entry).collect();
    let curated: Vec<Entry> = clicke_mac::annotation_text::curated_families().into_iter().filter(|f| is_installed(f)).map(entry).collect();
    let query = picker.query.text.clone();
    let groups = groups(&query, &recents, &curated, installed());
    let mut list = col().key("fonts").w_full().px(6.0).pb(8.0).gap(2.0);
    for group in &groups {
        list = list.child(text(tr(group.title)).key(format!("group-{}", group.title)).font(c::TITLE).color(ink.secondary).px(10.0).pt(10.0).pb(4.0));
        for (i, family) in group.families.iter().enumerate() {
            list = list.child(font_row(ink, &format!("{}-{i}", group.title), family, weight, &family.family == selection));
        }
    }
    if groups.is_empty() {
        list = list.child(text(trf("No font matches “%@”.", &[&query.trim()])).key("empty").font(BODY).color(ink.secondary).w_full().align(rune::Align::Center).py(40.0));
    }
    let first_match = (groups.len() == 1).then(|| groups[0].families.first().map(|e| e.family.clone())).flatten();
    let mut search = row()
        .key("search")
        .w_full()
        .h(32.0)
        .px(10.0)
        .gap(6.0)
        .items_center()
        .radius(c::RADIUS)
        .fill(ink.tile)
        .border(1.0, ink.border)
        .child(icon(&rune_theme_opencode::icons::MAGNIFYING_GLASS, 14.0).color(ink.faint))
        .child(
            rune::text_input(&picker.query, BODY)
                .key(SEARCH_KEY)
                .single_line()
                .placeholder(tr("Search Fonts"), ink.faint)
                .label(tr("Search Fonts"))
                .grow(1.0)
                .shrink()
                .on_edit_opt(|s: &mut Clicke| s.annotate.fonts.as_mut().map(|p| &mut p.query))
                .on_submit(move |s: &mut Clicke, tx: &mut Tx| {
                    if let Some(family) = first_match.clone() {
                        pick(s, family, tx);
                    }
                }),
        );
    if !query.is_empty() {
        search = search.child(
            el().key("clear")
                .role("button")
                .label(tr("Clear the search"))
                .help(tr("Clear the search"))
                .on_press(|s: &mut Clicke, _: &mut Tx| {
                    if let Some(p) = &mut s.annotate.fonts {
                        p.query = TextEdit::default();
                    }
                })
                .child(icon(glyphs::sf("xmark.circle.fill"), 13.0).color(ink.secondary)),
        );
    }
    let content = col()
        .key("font-picker")
        .size(SIZE[0], SIZE[1])
        .child(el().w_full().padding(10.0).child(search))
        .child(c::divider(ink))
        .child(col().key("scroll").w_full().grow(1.0).shrink().scroll(ScrollSpec::default()).child(list));
    Popover::new(POPOVER_KEY)
        .anchor_key(ANCHOR_KEY)
        .label(tr("Font"))
        .open(true)
        .padding(0.0)
        .placement(Placement::Left)
        .child(content)
        .on_close_tx(|s: &mut Clicke, _: &mut Tx| s.annotate.fonts = None)
        .build_overlay(&ink.k, overlays);
}

fn font_row(ink: &Ink, key: &str, entry: &Entry, weight: FontWeight, selected: bool) -> El {
    let mut style = TextStyle::new(17.0, (weight as usize + 1) as f32 * 100.0);
    if entry.own_face {
        style = style.family(canvas::family(&entry.family));
    } else {
        style = style.family(Family::Sans);
    }
    let family = entry.family.clone();
    let mut r = row()
        .key(key.to_string())
        .w_full()
        .min_h(34.0)
        .px(10.0)
        .gap(8.0)
        .items_center()
        .radius(c::RADIUS)
        .role("option")
        .checked(selected)
        .label(entry.name.clone())
        .on_press(move |s: &mut Clicke, tx: &mut Tx| pick(s, family.clone(), tx))
        .child(text(entry.name.clone()).font(style).color(ink.label).truncate().grow(1.0).shrink());
    if selected {
        r = r.fill(ink.tile_hover).child(icon(&rune_theme_opencode::icons::CHECK_SMALL, 16.0).color(ink.label));
    } else {
        r = r.hover(ink.hover);
    }
    r
}

fn pick(s: &mut Clicke, family: FontFamily, tx: &mut Tx) {
    s.annotate.fonts = None;
    edit(s, tx, |m| m.set_font_family(family));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str) -> Entry { Entry { family: FontFamily::new(name), name: name.to_string(), own_face: true } }

    #[test]
    fn searching_lists_suggested_fonts_first_once() {
        let curated = [e("Avenir Next"), e("Menlo")];
        let installed = [e("Arial"), e("Avenir Next"), e("Zapfino")];
        let found = groups("aV", &[], &curated, &installed);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].families.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Avenir Next"]);
        assert!(groups("nothing", &[], &curated, &installed).is_empty());
        assert_eq!(groups("", &[e("Menlo")], &curated, &installed).iter().map(|g| g.title).collect::<Vec<_>>(), ["Recent", "Suggested", "All Fonts"]);
        assert_eq!(folded("Éléphant"), "elephant");
    }
}
