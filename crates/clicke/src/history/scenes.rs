//! Headless scenes of the history (`clicke --scene history --window history --snap OUT.png`):
//! the samples of the Swift `LibrarySampleData`, drawn here (never a real screen) and kept in
//! memory only (no stores: nothing is written).

use clicke_core::image::Bitmap;
use clicke_core::library::layout::Filter;
use clicke_core::library::{Item, ItemId, ItemKind, Size};
use clicke_mac::library_store::{StoreKind, media};
use rune::{SharedWindowSpec, TextEdit, col};

use super::{browser, store};
use crate::app::Clicke;
use crate::settings::form::{self, Paint};

#[allow(clippy::type_complexity)]
pub const SCENES: &[(&str, fn(&mut Clicke))] = &[
    ("history", |s| open(s, |_| {})),
    ("history-search", |s| {
        open(s, |s| {
            s.history.browser.search = TextEdit::new("boarding".to_string());
            browser::search_changed(s, &mut rune::Tx::default());
        })
    }),
    ("history-selection", |s| {
        open(s, |s| {
            let ids: Vec<ItemId> = s.history.library.items().iter().take(3).map(|i| i.id).collect();
            s.history.browser.selection = ids.iter().copied().collect();
            s.history.browser.hovered = ids.get(1).copied();
        })
    }),
    ("history-favorites", |s| open(s, |s| browser::set_filter(s, Filter::Favorites))),
    ("history-app", |s| open(s, |s| browser::set_filter(s, Filter::App("com.apple.Safari".into())))),
    ("history-no-favorites", |s| {
        open(s, |s| {
            for id in s.history.library.items().iter().map(|i| i.id).collect::<Vec<_>>() {
                s.history.library.set_favorite(id, false);
            }
            browser::set_filter(s, Filter::Favorites);
        })
    }),
    ("history-empty", |s| {
        open(s, |s| {
            s.history.library.clear();
            s.history.disk_usage = Some(0);
        })
    }),
    ("history-off", |s| {
        open(s, |s| {
            s.history.storage = StoreKind::Session;
            s.history.settings.keeps_history = false;
            let keep: Vec<ItemId> = s.history.library.items().iter().skip(3).map(|i| i.id).collect();
            s.history.library.forget(&keep.into_iter().collect());
        })
    }),
    ("history-settings", |s| {
        fill(s);
        settings(s);
    }),
    ("history-settings-off", |s| {
        fill(s);
        s.history.settings.keeps_history = false;
        s.history.storage = StoreKind::Session;
        settings(s);
    }),
];

struct Sample {
    title: &'static str,
    lines: &'static [&'static str],
    app: &'static str,
    app_name: &'static str,
    size: (u32, u32),
    hue: f32,
    days_ago: f64,
}

const LONG_ARTICLE: &[&str] = &[
    "Paragraph 1: screenshots, history and search, all on this Mac.",
    "Paragraph 2: screenshots, history and search, all on this Mac.",
    "Paragraph 3: screenshots, history and search, all on this Mac.",
];

const SAMPLES: &[Sample] = &[
    Sample { title: "Invoice #2026-104", lines: &["Billed to: Northwind Studio", "Design system audit — 12 h", "Total due: 4 280,00 €", "Payment within 30 days"], app: "com.apple.Preview", app_name: "Preview", size: (1600, 1100), hue: 0.58, days_ago: 0.02 },
    Sample { title: "Quarterly review", lines: &["Revenue up 12% quarter over quarter", "Churn down to 1.8%", "Next: launch the notch island"], app: "com.apple.iWork.Keynote", app_name: "Keynote", size: (2880, 1800), hue: 0.08, days_ago: 0.05 },
    Sample { title: "LibraryDiskStore.swift", lines: &["func loadOnQueue() -> LoadedLibrary {", "    prepareOnQueue()", "    let fileManager = FileManager.default", "}"], app: "com.apple.dt.Xcode", app_name: "Xcode", size: (2560, 1600), hue: 0.66, days_ago: 0.1 },
    Sample { title: "Flight AF 1234", lines: &["Paris CDG → New York JFK", "Boarding 10:45 · Gate K32", "Seat 14A"], app: "com.apple.Safari", app_name: "Safari", size: (1440, 900), hue: 0.55, days_ago: 0.3 },
    Sample { title: "Design review notes", lines: &["Cards: softer shadow, 12 pt radius", "Search should find text in screenshots", "Ship the History window"], app: "com.apple.Notes", app_name: "Notes", size: (1200, 1500), hue: 0.13, days_ago: 1.1 },
    Sample { title: "Pull request #482", lines: &["Add persistent capture history", "✓ All checks have passed", "Approved by 2 reviewers"], app: "com.apple.Safari", app_name: "Safari", size: (2400, 1500), hue: 0.33, days_ago: 1.3 },
    Sample { title: "Weekly metrics", lines: &["Captures per day: 38", "Searches per day: 11", "Average OCR time: 0.9 s"], app: "com.apple.Numbers", app_name: "Numbers", size: (1800, 1200), hue: 0.42, days_ago: 2.2 },
    Sample { title: "Error: disk full", lines: &["Couldn’t write the file", "Free up space and try again"], app: "com.apple.finder", app_name: "Finder", size: (900, 560), hue: 0.0, days_ago: 3.4 },
    Sample { title: "Onboarding mockup", lines: &["Welcome to Clické Pro", "Your captures land in the notch", "Press ⌥⇧4 to start"], app: "com.figma.Desktop", app_name: "Figma", size: (2880, 1800), hue: 0.78, days_ago: 4.6 },
    Sample { title: "Release checklist", lines: &["Notarize the build", "Update the appcast", "Write the release notes"], app: "com.apple.reminders", app_name: "Reminders", size: (1000, 1300), hue: 0.25, days_ago: 6.2 },
    Sample { title: "Terminal", lines: &["$ xcodebuild test", "Test run with 646 tests passed", "** TEST SUCCEEDED **"], app: "com.apple.Terminal", app_name: "Terminal", size: (1600, 1000), hue: 0.0, days_ago: 9.5 },
    Sample { title: "Recipe: tarte tatin", lines: &["6 apples, 120 g sugar, 50 g butter", "Bake 35 minutes at 190 °C"], app: "com.apple.Safari", app_name: "Safari", size: (1300, 900), hue: 0.05, days_ago: 12.8 },
    Sample { title: "Long article (scrolling capture)", lines: LONG_ARTICLE, app: "com.apple.Safari", app_name: "Safari", size: (1200, 7200), hue: 0.6, days_ago: 15.1 },
    Sample { title: "Calendar", lines: &["Mon 26 · Studio standup 9:30", "Tue 27 · Design critique 14:00"], app: "com.apple.iCal", app_name: "Calendar", size: (2000, 1300), hue: 0.95, days_ago: 21.0 },
];

fn open(s: &mut Clicke, edit: fn(&mut Clicke)) {
    fill(s);
    edit(s);
    browser::library_changed(s, &mut rune::Tx::default());
    browser::rebuild(s);
    s.history.is_open = true;
    rune::scene_window(super::window::spec());
}

/// Settings ▸ General (`--window settings`), and the history's sections alone in a window of
/// their own (`--window history-settings`), since they're below the fold of the pane.
fn settings(s: &mut Clicke) {
    rune::scene_window(SharedWindowSpec::new("history-settings", "History", (560.0, 520.0), |s: &Clicke, cx| {
        let p = Paint::new(cx);
        col().key("history-settings-scene").w_full().h_full().fill(p.window).child(form::form([super::settings_ui::section(s, &p, cx)]))
    }));
    let w = &mut s.settings_window;
    w.is_open = true;
    w.pane = crate::settings::Pane::General;
    w.has_screen_access = true;
    w.login_item = Some(rune::LoginItemStatus::Disabled);
    rune::scene_window(crate::settings::spec(crate::settings::Pane::General));
}

/// The samples in the library, with their text and thumbnails (`LibrarySampleData.addSamples`).
pub(crate) fn fill(s: &mut Clicke) {
    let now = store::now();
    let h = &mut s.history;
    h.storage = StoreKind::Persistent;
    h.settings.keeps_history = true;
    let mut bytes = 0;
    for (index, sample) in SAMPLES.iter().enumerate() {
        let id = ItemId(0x5A_0000 + index as u128);
        let date = now - sample.days_ago * 86_400.0 - index as f64 * 60.0;
        let mut item = Item::new(id, ItemKind::Screenshot, date, format!("{}.png", sample.title.replace([':', '/'], " ")));
        item.pixel_size = Size::new(f64::from(sample.size.0), f64::from(sample.size.1));
        item.point_size = Size::new(f64::from(sample.size.0) / 2.0, f64::from(sample.size.1) / 2.0);
        item.source_app = Some(sample.app.to_string());
        item.is_favorite = index == 1 || index == 9;
        let size = i64::from(sample.size.0 * sample.size.1 / 6);
        item.file_size = Some(size);
        bytes += size as u64;
        h.library.insert(item);
        h.library.set_text(id, std::iter::once(sample.title).chain(sample.lines.iter().copied()).collect::<Vec<_>>().join("\n"));
        h.thumbs.set_app_name(sample.app, sample.app_name);
        if let Some(thumbnail) = media::thumbnail_of_bitmap(&render(sample)) {
            h.thumbs.insert(id, &thumbnail);
        }
    }
    h.disk_usage = Some(bytes);
}

/// A sample drawn at a quarter of its size: a gradient, and a window of lines of "text".
fn render(sample: &Sample) -> Bitmap {
    let (width, height) = (sample.size.0 / 4, sample.size.1 / 4);
    let mut canvas = Canvas { width, height, rgba: vec![0; (width * height * 4) as usize] };
    let top = hsb(sample.hue, 0.35, 0.98);
    let bottom = hsb(sample.hue + 0.06, 0.55, 0.85);
    for y in 0..height {
        for x in 0..width {
            let t = (x as f32 / width as f32 + y as f32 / height as f32) / 2.0;
            canvas.put(x, y, mix(top, bottom, t));
        }
    }
    let scale = width as f32 / 360.0 * 1.6;
    let margin = (10.0 * scale).round() as u32;
    let long = height > width * 3;
    let window = [margin, margin, width - 2 * margin, if long { height - margin } else { height - 2 * margin }];
    canvas.fill(window[0] + 2, window[1] + 3, window[2], window[3], [0, 0, 0, 40]);
    canvas.fill(window[0], window[1], window[2], window[3], [252, 252, 252, 255]);
    let bar = (7.0 * scale).max(6.0) as u32;
    canvas.fill(window[0], window[1], window[2], bar, [236, 236, 236, 255]);
    for (i, color) in [[255, 95, 87, 255], [254, 188, 46, 255], [40, 200, 64, 255]].into_iter().enumerate() {
        let d = (bar / 2).max(2);
        canvas.fill(window[0] + bar / 2 + i as u32 * (d + d / 2 + 1), window[1] + bar / 4, d, d, color);
    }
    let x = window[0] + (8.0 * scale) as u32;
    let mut y = window[1] + bar + (8.0 * scale) as u32;
    let accent = hsb(sample.hue, 0.6, 0.7);
    let title_height = (5.0 * scale).max(3.0) as u32;
    canvas.fill(x, y, (sample.title.chars().count() as f32 * 3.2 * scale) as u32, title_height, accent);
    y += title_height + (6.0 * scale) as u32;
    let line_height = (3.0 * scale).max(2.0) as u32;
    let lines = if long { 40 } else { sample.lines.len() };
    for i in 0..lines {
        let text = sample.lines[i % sample.lines.len()];
        let w = ((text.chars().count() as f32 * 1.9 * scale) as u32).min(window[2].saturating_sub(16 * scale as u32));
        if y + line_height >= window[1] + window[3] {
            break;
        }
        canvas.fill(x, y, w, line_height, [70, 70, 76, 255]);
        y += line_height * 3;
    }
    Bitmap::new(width, height, 1.0, canvas.rgba).expect("a sample")
}

struct Canvas {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Canvas {
    fn put(&mut self, x: u32, y: u32, c: [u8; 4]) {
        let i = ((y * self.width + x) * 4) as usize;
        self.rgba[i..i + 4].copy_from_slice(&c);
    }

    /// Paints a rectangle over the canvas (straight alpha over opaque pixels).
    fn fill(&mut self, x: u32, y: u32, w: u32, h: u32, c: [u8; 4]) {
        let a = f32::from(c[3]) / 255.0;
        for py in y..(y + h).min(self.height) {
            for px in x..(x + w).min(self.width) {
                let i = ((py * self.width + px) * 4) as usize;
                for (k, channel) in c.iter().take(3).enumerate() {
                    self.rgba[i + k] = (f32::from(*channel) * a + f32::from(self.rgba[i + k]) * (1.0 - a)).round() as u8;
                }
                self.rgba[i + 3] = 255;
            }
        }
    }
}

fn mix(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2]), 255]
}

fn hsb(hue: f32, saturation: f32, brightness: f32) -> [u8; 4] {
    let h = (hue.rem_euclid(1.0)) * 6.0;
    let c = brightness * saturation;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = brightness - c;
    let to = |v: f32| ((v + m) * 255.0).round() as u8;
    [to(r), to(g), to(b), 255]
}
