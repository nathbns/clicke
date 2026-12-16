//! The background picture grid (`WallpaperPicker.swift`, `WallpaperLibrary.swift`): the
//! collections as chips (macOS, Clické's generated groups, Imported), then the pictures of the
//! one shown, two rows until "Show All".
//!
//! Thumbnails are real pictures, 320 pixels wide: generated ones rendered, files decoded small,
//! off the UI thread one after the other, and kept for the app's session.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use clicke_core::image::Bitmap;
use clicke_core::style::BackgroundImage;
use clicke_core::wallpaper::render::{Purpose, render};
use clicke_core::wallpaper::{GeneratedWallpaper, Group, current_id};
use clicke_mac::wallpaper::{Locations, SystemWallpaper};
use rune::{El, Pixels, SurfaceFit, Tx, el, icon, row};

use super::controls::{self as c, Ink};
use super::edit;
use crate::app::Clicke;
use crate::editor::canvas::pixels_of;
use crate::editor::glyphs;
use crate::i18n::tr_app as tr;

/// Thumbnails' size, in pixels (16:10, like the generated backgrounds).
pub const THUMBNAIL_SIZE: [u32; 2] = [320, 200];
/// Pictures shown before "Show All" (two rows).
const COLLAPSED_COUNT: usize = 8;
/// Tiles per row.
const COLUMNS: usize = 4;

/// A collection of backgrounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    MacOs,
    Generated(Group),
    Imported,
}

impl Category {
    pub fn title(self) -> String {
        match self {
            Category::MacOs => tr("macOS"),
            Category::Generated(group) => tr(group.name()),
            Category::Imported => tr("Imported"),
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Category::MacOs => "macwindow",
            Category::Generated(group) => group.symbol_name(),
            Category::Imported => "photo.on.rectangle",
        }
    }

    fn key(self) -> String {
        match self {
            Category::MacOs => "macos".into(),
            Category::Generated(group) => group.name().to_lowercase(),
            Category::Imported => "imported".into(),
        }
    }
}

/// What a thumbnail is of.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Thumb {
    Generated(&'static str),
    File(PathBuf),
}

/// A picture of the grid: its name, the background it selects, its thumbnail.
struct Entry {
    name: String,
    source: BackgroundImage,
    thumb: Thumb,
}

/// The picker's state (`s.editor.studio.inspector.wallpapers`); its thumbnails outlive the
/// window.
#[derive(Default)]
pub struct Picker {
    /// The collection chosen with a chip (`None`: the selection's).
    pub browsed: Option<Category>,
    pub shows_all: bool,
    /// Images picked with Choose Image…, newest first (this session only).
    pub imported: Vec<PathBuf>,
    system: RefCell<SystemList>,
    thumbnails: RefCell<Thumbnails>,
}

#[derive(Default)]
enum SystemList {
    #[default]
    Unknown,
    Loading,
    Loaded(Vec<SystemWallpaper>),
}

#[derive(Default)]
struct Thumbnails {
    ready: HashMap<Thumb, Pixels>,
    pending: HashSet<Thumb>,
    failed: HashSet<Thumb>,
}

impl Picker {
    /// The macOS wallpapers, looked up once (off the UI thread).
    fn system(&self, s: &Clicke) -> Option<Vec<SystemWallpaper>> {
        let mut list = self.system.borrow_mut();
        if let SystemList::Unknown = *list {
            match crate::editor::worker_handle(s).cloned() {
                Some(handle) => {
                    *list = SystemList::Loading;
                    let _ = rune::task::spawn("clicke-system-wallpapers", move || {
                        let found = clicke_mac::wallpaper::discover(&Locations::standard());
                        handle.update(move |s, _| *s.editor.studio.inspector.wallpapers.system.borrow_mut() = SystemList::Loaded(found));
                    });
                }
                None => *list = SystemList::Loaded(clicke_mac::wallpaper::discover(&Locations::standard())),
            }
        }
        match &*list {
            SystemList::Loaded(found) => Some(found.clone()),
            _ => None,
        }
    }

    /// The thumbnails of `wanted` that are ready; starts making the others.
    fn thumbnails(&self, s: &Clicke, wanted: &[Thumb]) -> HashMap<Thumb, Pixels> {
        let mut cache = self.thumbnails.borrow_mut();
        let missing: Vec<Thumb> = wanted.iter().filter(|t| !cache.ready.contains_key(*t) && !cache.pending.contains(*t) && !cache.failed.contains(*t)).cloned().collect();
        if !missing.is_empty() {
            let dark = clicke_mac::wallpaper::system_is_dark();
            match crate::editor::worker_handle(s).cloned() {
                Some(handle) => {
                    cache.pending.extend(missing.iter().cloned());
                    // One after the other: the grid fills in without flooding the machine.
                    let _ = rune::task::spawn("clicke-wallpaper-thumbnails", move || {
                        for thumb in missing {
                            let image = make(&thumb, dark);
                            handle.update(move |s, _| s.editor.studio.inspector.wallpapers.finish(thumb, image));
                        }
                    });
                }
                None => {
                    drop(cache);
                    for thumb in missing {
                        let image = make(&thumb, dark);
                        self.finish(thumb, image);
                    }
                    cache = self.thumbnails.borrow_mut();
                }
            }
        }
        wanted.iter().filter_map(|t| cache.ready.get(t).map(|p| (t.clone(), p.clone()))).collect()
    }

    fn finish(&self, thumb: Thumb, image: Option<Bitmap>) {
        let mut cache = self.thumbnails.borrow_mut();
        cache.pending.remove(&thumb);
        match image {
            Some(image) => {
                cache.ready.insert(thumb, pixels_of(&image));
            }
            None => {
                cache.failed.insert(thumb);
            }
        }
    }

    /// The thumbnail of one picture (the desktop picture's preview), if it's ready.
    pub fn thumbnail(&self, s: &Clicke, thumb: Thumb) -> Option<Pixels> { self.thumbnails(s, std::slice::from_ref(&thumb)).remove(&thumb) }
}

/// Renders or decodes a thumbnail (blocking).
fn make(thumb: &Thumb, dark: bool) -> Option<Bitmap> {
    let [w, h] = THUMBNAIL_SIZE;
    match thumb {
        Thumb::Generated(id) => GeneratedWallpaper::preset(id).map(|wallpaper| render(wallpaper, w, h, Purpose::Thumbnail)),
        Thumb::File(path) => clicke_mac::wallpaper::load_background(path, [w as f64, h as f64], dark),
    }
}

/// The collections offered: macOS when this Mac has wallpapers (or while they're looked up),
/// the generated groups, Imported once an image was picked.
fn categories(system: Option<&[SystemWallpaper]>, imported: bool) -> Vec<Category> {
    let mut out = Vec::new();
    if system.is_none_or(|list| !list.is_empty()) {
        out.push(Category::MacOs);
    }
    out.extend(Group::ALL.into_iter().map(Category::Generated));
    if imported {
        out.push(Category::Imported);
    }
    out
}

fn entries(category: Category, system: Option<&[SystemWallpaper]>, imported: &[PathBuf]) -> Vec<Entry> {
    match category {
        Category::MacOs => system
            .unwrap_or_default()
            .iter()
            .map(|w| Entry {
                name: w.name.clone(),
                source: BackgroundImage::file_path(&w.image.to_string_lossy()),
                thumb: Thumb::File(w.thumbnail.clone().unwrap_or_else(|| w.image.clone())),
            })
            .collect(),
        Category::Generated(group) => GeneratedWallpaper::presets(group)
            .map(|w| Entry { name: w.name(), source: BackgroundImage::Generated(w.id.to_string()), thumb: Thumb::Generated(w.id) })
            .collect(),
        Category::Imported => imported
            .iter()
            .map(|path| Entry {
                name: path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                source: BackgroundImage::file_path(&path.to_string_lossy()),
                thumb: Thumb::File(path.clone()),
            })
            .collect(),
    }
}

/// The collection `source` belongs to.
fn category_of(source: &BackgroundImage, system: Option<&[SystemWallpaper]>, imported: &[PathBuf]) -> Option<Category> {
    match source {
        BackgroundImage::Generated(id) => GeneratedWallpaper::preset(current_id(id)).map(|w| Category::Generated(w.group)),
        BackgroundImage::DesktopWallpaper => None,
        BackgroundImage::File(_) => {
            let path = PathBuf::from(source.path()?);
            if clicke_mac::wallpaper::is_system_wallpaper(&path, &Locations::standard()) || system.is_some_and(|list| list.iter().any(|w| w.image == path)) {
                Some(Category::MacOs)
            } else if imported.contains(&path) {
                Some(Category::Imported)
            } else {
                None
            }
        }
    }
}

/// A former generated preset's id replaced by its successor's, so an older style selects the
/// right tile.
fn normalized(source: &BackgroundImage) -> BackgroundImage {
    match source {
        BackgroundImage::Generated(id) => BackgroundImage::Generated(current_id(id).to_string()),
        other => other.clone(),
    }
}

/// The name of the background `source` shows ("Aurora"), for the section header.
pub fn name_of(s: &Clicke, source: &BackgroundImage) -> Option<String> {
    let picker = &s.editor.studio.inspector.wallpapers;
    let system = match &*picker.system.borrow() {
        SystemList::Loaded(list) => Some(list.clone()),
        _ => None,
    };
    let source = normalized(source);
    let category = category_of(&source, system.as_deref(), &picker.imported)?;
    entries(category, system.as_deref(), &picker.imported).into_iter().find(|e| e.source == source).map(|e| e.name)
}

/// The chips and the pictures of the collection shown.
pub fn view(s: &Clicke, ink: &Ink, selection: &BackgroundImage) -> Vec<El> {
    let picker = &s.editor.studio.inspector.wallpapers;
    let system = picker.system(s);
    let categories = categories(system.as_deref(), !picker.imported.is_empty());
    let selection = normalized(selection);
    let shown = picker
        .browsed
        .filter(|c| categories.contains(c))
        .or_else(|| category_of(&selection, system.as_deref(), &picker.imported).filter(|c| categories.contains(c)))
        .unwrap_or(Category::Generated(GeneratedWallpaper::default_preset().group));
    let chips: Vec<El> = categories
        .iter()
        .map(|&category| {
            let glyph = icon(glyphs::sf(category.symbol()), 13.0).color(c::chip_fg(ink, category == shown));
            c::chip(ink, format!("wallpaper-category-{}", category.key()), category.title(), Some(glyph), category == shown, None, move |s, _tx| {
                let picker = &mut s.editor.studio.inspector.wallpapers;
                picker.browsed = Some(category);
                picker.shows_all = false;
            })
        })
        .collect();
    let all = entries(shown, system.as_deref(), &picker.imported);
    let count = all.len();
    let collapsible = count > COLLAPSED_COUNT + 1;
    let visible: Vec<Entry> = if collapsible && !picker.shows_all { all.into_iter().take(COLLAPSED_COUNT).collect() } else { all };
    let wanted: Vec<Thumb> = visible.iter().map(|e| e.thumb.clone()).collect();
    let thumbnails = picker.thumbnails(s, &wanted);
    // The panel's hairline and the section's padding around the grid.
    let tile_width = ((super::super::studio::INSPECTOR_WIDTH - 1.0 - 2.0 * c::PADDING - c::SPACING * (COLUMNS as f32 - 1.0)) / COLUMNS as f32 - 6.0).floor();
    let tiles: Vec<El> = visible
        .into_iter()
        .enumerate()
        .map(|(i, entry)| {
            let picture = match thumbnails.get(&entry.thumb) {
                Some(pixels) => el().w_full().h_full().pixels_fit(pixels, SurfaceFit::Fill),
                None => el().w_full().h_full(),
            };
            let source = entry.source.clone();
            c::picture(ink, format!("wallpaper-{i}"), entry.name, [tile_width, 40.0], 8.0, entry.source == selection, picture, move |s, tx| {
                let source = source.clone();
                edit(s, tx, move |doc, _| doc.select_wallpaper(source));
                s.editor.studio.inspector.wallpapers.browsed = None;
            })
        })
        .collect();
    let mut out = vec![
        c::flow("wallpaper-categories", chips).label(tr("Collections")),
        row().key(format!("wallpaper-grid-{}", shown.key())).w_full().flex_wrap().gap(c::SPACING).children(tiles).label(shown.title()),
    ];
    if collapsible {
        let title = if picker.shows_all { tr("Show Less") } else { tr("Show All") };
        out.push(
            rune_kit::Button::new(title)
                .variant(rune_kit::ButtonVariant::GhostMuted)
                .control_size(rune_kit::ControlSize::Regular)
                .on_press(|s: &mut Clicke, _: &mut Tx| {
                    let picker = &mut s.editor.studio.inspector.wallpapers;
                    picker.shows_all = !picker.shows_all;
                })
                .build(&ink.k)
                .key("wallpaper-show-all")
                .ml(-8.0),
        );
    }
    if shown == Category::MacOs {
        out.push(c::note(ink, "wallpaper-macos-note", tr("Wallpapers installed with macOS. They may be protected by copyright: check before publishing.")));
    }
    out
}

/// Adds an image picked with Choose Image… (first in Imported) and makes it the background.
pub fn import(s: &mut Clicke, path: PathBuf, tx: &mut Tx) {
    let picker = &mut s.editor.studio.inspector.wallpapers;
    picker.imported.retain(|p| *p != path);
    picker.imported.insert(0, path.clone());
    picker.browsed = None;
    let source = BackgroundImage::file_path(&path.to_string_lossy());
    edit(s, tx, move |doc, _| doc.select_wallpaper(source));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collections_follow_what_this_mac_has() {
        assert_eq!(categories(Some(&[]), false).len(), Group::ALL.len());
        assert_eq!(categories(None, true).first(), Some(&Category::MacOs));
        assert_eq!(categories(None, true).last(), Some(&Category::Imported));
    }

    #[test]
    fn generated_backgrounds_belong_to_their_group() {
        let source = BackgroundImage::Generated("twilight".into());
        let category = category_of(&source, Some(&[]), &[]).expect("a group");
        assert!(entries(category, Some(&[]), &[]).iter().any(|e| e.source == source));
        // A former preset selects its successor.
        assert_eq!(normalized(&BackgroundImage::Generated("borealis".into())), BackgroundImage::Generated("aurora".into()));
    }
}
