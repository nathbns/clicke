//! Reading a capture (`CaptureReader.swift`): its lines of text, the colors around them, its
//! salient parts and what's sensitive in it become a [`CaptureSheet`]. Pure: the text, saliency
//! and sensitive parts are read on the Mac (`clicke_mac::vision`) and passed in.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use super::palette::resampled;
use super::rect::Rect;
use super::sheet::{CaptureElement, CaptureSheet, Kind, Role};
use crate::image::Bitmap;

/// A line of text read on the capture.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    /// 0…1 of the image.
    pub rect: Rect,
}

impl Line {
    pub fn new(text: &str, rect: Rect) -> Line { Line { text: text.to_owned(), rect } }

    fn words(&self) -> usize { word_count(&self.text) }
    fn letters(&self) -> usize { self.text.chars().filter(|c| c.is_alphabetic()).count() }
}

/// Words separated by spaces (Swift's `split(separator: " ").count`).
pub fn word_count(text: &str) -> usize { text.split(' ').filter(|w| !w.is_empty()).count() }

/// An icon read as a character before a label ("9 Account", "2o Team", "• Notifications").
pub fn without_icon_noise(text: &str) -> String {
    let mut parts = text.trim_start_matches(' ').splitn(2, ' ');
    let (Some(first), Some(second)) = (parts.next(), parts.next()) else { return text.to_owned() };
    if second.is_empty() {
        return text.to_owned();
    }
    let noisy = first.chars().count() <= 2 && first.chars().any(|c| !c.is_alphabetic() || c.is_numeric());
    if noisy && second.chars().next().is_some_and(char::is_uppercase) { second.to_owned() } else { text.to_owned() }
}

/// Case and accents dropped, every other sign a space, spaces collapsed ("Mot de passe :" is
/// "mot de passe").
pub fn fold(text: &str) -> String {
    let lowered: String = text.chars().flat_map(char::to_lowercase).collect();
    let unmarked: String = lowered.nfd().filter(|&c| !unicode_normalization::char::is_combining_mark(c)).collect();
    let spaced: String = unmarked.nfc().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    spaced.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The first of the largest (Swift's `max(by:)`: ties keep the first).
pub(crate) fn first_max<T>(items: impl IntoIterator<Item = T>, key: impl Fn(&T) -> f64) -> Option<T> {
    let mut best: Option<(T, f64)> = None;
    for item in items {
        let k = key(&item);
        if best.as_ref().is_none_or(|(_, b)| *b < k) {
            best = Some((item, k));
        }
    }
    best.map(|(item, _)| item)
}

/// The first of the smallest (Swift's `min(by:)`).
pub(crate) fn first_min<T>(items: impl IntoIterator<Item = T>, key: impl Fn(&T) -> f64) -> Option<T> {
    let mut best: Option<(T, f64)> = None;
    for item in items {
        let k = key(&item);
        if best.as_ref().is_none_or(|(_, b)| k < *b) {
            best = Some((item, k));
        }
    }
    best.map(|(item, _)| item)
}

fn regex(pattern: &str) -> Regex { Regex::new(pattern).expect("a valid pattern") }

static CODE: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"[{};]\s*$|^\s*(import|func|let|var|const|def|class|struct|return|if|for|while|public|private|#include)\b|=>|->|\(\)|^\s*//|^\s*#\s|\w+\(.*\)\s*\{?$")
});
static DELTA: LazyLock<Regex> = LazyLock::new(|| regex(r"^[+-]\s?\d+([.,]\d+)?\s?%$"));
static FIGURE: LazyLock<Regex> = LazyLock::new(|| regex(r"[$€£]\s?\d|\d[\d,. ]{2,}|\d+([.,]\d+)?\s?%"));
static TIME: LazyLock<Regex> = LazyLock::new(|| regex(r"^\d{1,2}:\d{2}$"));
static EXPIRY: LazyLock<Regex> = LazyLock::new(|| regex(r"^\s*\d{1,2}\s*/\s*\d{2,4}\s*$|^\s*\d{3,4}\s*$"));
static PROMPT: LazyLock<Regex> = LazyLock::new(|| regex(r"^(\$|%|~ ?%|>|➜)\s"));

/// A line of code (a terminal's or an editor's).
pub fn is_code(text: &str) -> bool { CODE.is_match(text) }

pub(crate) const IMPERATIVES: &[&str] = &[
    "press", "click", "tap", "choose", "select", "open", "drag", "type", "enter", "go", "add", "create", "save", "turn", "set", "use", "pick", "scroll", "swipe",
    "hold", "appuyez", "cliquez", "touchez", "choisissez", "selectionnez", "ouvrez", "glissez", "tapez", "saisissez", "allez", "ajoutez", "creez", "enregistrez",
    "activez", "utilisez",
];
const TUTORIAL_WORDS: &[&str] = &[
    "welcome", "get started", "getting started", "step", "continue", "next", "skip", "tutorial", "how to", "your turn", "tour", "learn", "bienvenue", "commencer",
    "etape", "suivant", "continuer", "passer", "tutoriel", "a vous",
];
const SETTINGS_WORDS: &[&str] = &[
    "settings", "preferences", "general", "appearance", "notifications", "privacy", "account", "accounts", "advanced", "security", "billing", "reglages",
    "preferences", "general", "confidentialite", "compte",
];
const DASHBOARD_WORDS: &[&str] = &[
    "revenue", "users", "active", "sales", "growth", "total", "overview", "analytics", "this month", "this year", "today", "churn", "conversion", "usage",
    "chiffre", "ventes", "utilisateurs", "aujourd hui", "ce mois",
];
/// Fields whose value is a secret: true for a solid bar (it could be read back through a blur).
pub const SECRET_FIELDS: &[(&str, bool)] = &[
    ("email", false), ("e mail", false), ("phone", false), ("telephone", false), ("address", false), ("billing address", false), ("adresse", false),
    ("card", true), ("card number", true), ("carte", true), ("numero de carte", true), ("expiry", true), ("expiration", true), ("cvc", true), ("cvv", true),
    ("password", true), ("mot de passe", true), ("api key", true), ("cle api", true), ("token", true), ("secret", true), ("iban", true),
];
const FIELD_WORDS: &[&str] = &[
    "name", "full name", "email", "e mail", "phone", "password", "card", "card number", "expiry", "cvc", "address", "billing address", "city", "zip", "country",
    "username", "company", "api key", "nom", "mot de passe", "adresse", "telephone", "carte", "ville",
];

// MARK: - Pixels

/// A small copy of the image to look at colors around text (is it on a button?).
#[derive(Clone, Debug)]
pub struct PixelSampler {
    width: usize,
    height: usize,
    bytes: Vec<u8>,
}

/// The colors of a part of the image.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    /// The dominant color (each channel's median).
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub spread: f64,
    pub count: usize,
    /// The share of pixels close to the dominant color (1: a plain fill).
    pub share: f64,
}

impl Stats {
    pub fn luminance(&self) -> f64 { 0.2126 * self.red + 0.7152 * self.green + 0.0722 * self.blue }

    pub fn saturation(&self) -> f64 {
        let high = self.red.max(self.green).max(self.blue);
        let low = self.red.min(self.green).min(self.blue);
        if high == 0.0 { 0.0 } else { (high - low) / high }
    }

    pub fn distance(&self, other: &Stats) -> f64 {
        ((self.red - other.red).powi(2) + (self.green - other.green).powi(2) + (self.blue - other.blue).powi(2)).sqrt()
    }
}

impl PixelSampler {
    /// `image` at most 1400 pixels long.
    pub fn new(image: &Bitmap) -> PixelSampler {
        let longest = image.width.max(image.height).max(1) as f64;
        let scale = (1400.0 / longest).min(1.0);
        let width = ((image.width as f64 * scale) as usize).max(1);
        let height = ((image.height as f64 * scale) as usize).max(1);
        let bytes = if width == image.width as usize && height == image.height as usize {
            image.rgba.to_vec()
        } else {
            resampled(image, width as u32, height as u32).into_iter().map(|v| v.round().clamp(0.0, 255.0) as u8).collect()
        };
        PixelSampler { width, height, bytes }
    }

    /// A sampler of `width × height` RGBA pixels (tests).
    pub fn from_pixels(width: usize, height: usize, bytes: Vec<u8>) -> PixelSampler { PixelSampler { width, height, bytes } }

    /// The colors in `outer` but not in `inner` (unit rects, top left origin).
    pub fn ring(&self, outer: Rect, inner: Option<Rect>) -> Stats {
        let mut stats = Stats::default();
        let (w, h) = (self.width as f64, self.height as f64);
        let x0 = ((outer.min_x() * w) as i64).max(0);
        let x1 = ((outer.max_x() * w) as i64).min(self.width as i64 - 1);
        let y0 = ((outer.min_y() * h) as i64).max(0);
        let y1 = ((outer.max_y() * h) as i64).min(self.height as i64 - 1);
        if x1 <= x0 || y1 <= y0 {
            return stats;
        }
        let step = ((x1 - x0) * (y1 - y0) / 1500).max(1);
        let mut index = 0i64;
        let mut colors: Vec<[f64; 3]> = Vec::new();
        let mut values: Vec<f64> = Vec::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                index += 1;
                if index % step != 0 {
                    continue;
                }
                let point = ((x as f64 + 0.5) / w, (y as f64 + 0.5) / h);
                if inner.is_some_and(|r| r.contains_point(point.0, point.1)) {
                    continue;
                }
                let offset = (y as usize * self.width + x as usize) * 4;
                let c = [self.bytes[offset] as f64 / 255.0, self.bytes[offset + 1] as f64 / 255.0, self.bytes[offset + 2] as f64 / 255.0];
                values.push(0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]);
                colors.push(c);
            }
        }
        if colors.is_empty() {
            return stats;
        }
        stats.count = colors.len();
        let count = colors.len() as f64;
        let median = |channel: usize| {
            let mut v: Vec<f64> = colors.iter().map(|c| c[channel]).collect();
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        stats.red = median(0);
        stats.green = median(1);
        stats.blue = median(2);
        let mean = values.iter().sum::<f64>() / count;
        stats.spread = (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / count).sqrt();
        let close = colors.iter().filter(|c| (c[0] - stats.red).abs() + (c[1] - stats.green).abs() + (c[2] - stats.blue).abs() < 0.18).count();
        stats.share = close as f64 / count;
        stats
    }

    /// The image's brightness (its dominant color's).
    pub fn luminance(&self) -> f64 { self.ring(Rect::UNIT, None).luminance() }
}

// MARK: - Analysis

/// What a capture's lines say once looked at together.
pub struct LineAnalysis<'a> {
    pub lines: &'a [Line],
    pub pixels: &'a PixelSampler,
    /// Salient parts, 0…1.
    pub salient: &'a [Rect],
    /// What the detectors found sensitive, 0…1.
    pub sensitive: &'a [Rect],
    /// Height over width.
    pub aspect: f64,
}

impl LineAnalysis<'_> {
    fn median_height(&self) -> f64 {
        let mut heights: Vec<f64> = self.lines.iter().map(|l| l.rect.h).collect();
        heights.sort_by(f64::total_cmp);
        if heights.is_empty() { 0.0 } else { heights[heights.len() / 2] }
    }

    /// Text is thinner than wide: horizontal margins scale with the image's shape.
    fn aspect_fix(&self) -> f64 { self.aspect.clamp(0.3, 3.0) }

    /// The sheet: what each line is, the merged instructions, the visual parts, what's
    /// sensitive, in reading order, and what kind of screen it is.
    pub fn sheet(&self) -> CaptureSheet {
        let lines = self.lines;
        let n = lines.len();
        let mut roles: Vec<Option<Role>> = vec![None; n];
        let median = self.median_height();
        let folded: Vec<String> = lines.iter().map(|l| fold(&l.text)).collect();

        // The title: the tallest short line, clearly taller than the others.
        let candidates = (0..n).filter(|&i| lines[i].letters() >= 3 && lines[i].text.chars().count() <= 60);
        if let Some(title) = first_max(candidates, |&i| lines[i].rect.h)
            && lines[title].rect.h >= median * 1.4
        {
            roles[title] = Some(Role::Title);
        }

        self.find_buttons(&mut roles);
        for i in 0..n {
            if roles[i].is_none() && FIELD_WORDS.contains(&folded[i].as_str()) {
                roles[i] = Some(Role::FieldLabel);
            }
        }
        self.find_navigation(&mut roles);
        self.find_text_roles(&mut roles, &folded, median);
        let secret_values = self.find_field_values(&mut roles, &folded);
        self.find_messages(&mut roles);

        let mut elements = self.merged_elements(&roles);
        self.add_visuals(&mut elements);
        let (sensitive, solid) = self.sensitive_parts(&secret_values);
        for rect in &sensitive {
            elements.push(CaptureElement { role: Role::Sensitive, text: None, rect: *rect });
        }
        reading_order(&mut elements);

        let is_mobile = self.aspect >= 1.6 || lines.iter().any(|l| l.text == "9:41" && l.rect.min_y() < 0.06);
        let scores = self.score(&elements, &folded, is_mobile);
        let priority = [Kind::Code, Kind::Chat, Kind::Tutorial, Kind::Form, Kind::Dashboard, Kind::Settings, Kind::WebPage, Kind::Document, Kind::Dialog, Kind::Mobile, Kind::Other];
        let score_of = |kind: Kind| scores.iter().find(|(k, _)| *k == kind).map_or(0.0, |(_, s)| *s);
        let kind = first_max(priority, |&k| score_of(k)).unwrap_or(Kind::Other);
        CaptureSheet {
            kind: if score_of(kind) >= 2.0 { kind } else { Kind::Other },
            scores,
            elements,
            is_dark: self.pixels.luminance() < 0.45,
            is_mobile,
            sensitive,
            solid,
            is_french: false,
        }
    }

    /// Buttons: a short text on a plain fill that stands out from what's around it. The main
    /// one is the most colorful (or the most contrasted).
    fn find_buttons(&self, roles: &mut [Option<Role>]) {
        let fix = self.aspect_fix();
        let mut buttons: Vec<(usize, f64)> = Vec::new();
        for (i, line) in self.lines.iter().enumerate() {
            if roles[i].is_some() {
                continue;
            }
            // Initials in a circle ("JA") are an avatar, not a button.
            let is_initials = line.text.chars().count() <= 3 && line.text == line.text.to_uppercase() && line.text != "OK";
            if line.words() > 4 || line.text.chars().count() > 30 || line.letters() < 2 || is_initials {
                continue;
            }
            let h = line.rect.h;
            // Just around the letters (the button's fill), and well beyond a button's edges.
            let text = line.rect.inset(-h * 0.12 * fix, -h * 0.12);
            let far = line.rect.inset(-h * 2.4 * fix, -h * 1.6);
            let beyond = line.rect.inset(-h * 1.5 * fix, -h * 0.95);
            // A tight button: the closer ring is all fill.
            let wide = self.pixels.ring(line.rect.inset(-h * 0.5 * fix, -h * 0.3), Some(text));
            let tight = self.pixels.ring(line.rect.inset(-h * 0.32 * fix, -h * 0.2), Some(text));
            let fill = if tight.share > wide.share { tight } else { wide };
            let around = self.pixels.ring(far, Some(beyond));
            // A colored fill is allowed a little of the letters' edges.
            if fill.count <= 8 || around.count <= 8 || fill.share <= 0.7 || around.share <= 0.5 || fill.distance(&around) <= 0.12 {
                continue;
            }
            let contrast = if fill.luminance() > 0.85 && around.luminance() < 0.4 { 0.6 } else { 0.0 };
            buttons.push((i, fill.saturation() * 1.5 + fill.distance(&around) + contrast));
        }
        // The main one: colorful (an accent) or bright on dark; the others are buttons too.
        if let Some(&(main, _)) = first_max(buttons.iter().filter(|b| b.1 >= 0.75), |b| b.1) {
            roles[main] = Some(Role::PrimaryButton);
        }
        for (i, _) in buttons {
            if roles[i].is_none() {
                roles[i] = Some(Role::Button);
            }
        }
    }

    /// A navigation: short lines one under the other at the same left edge, on the left. Its
    /// items end before a third of the width, nothing else sits between them at their left
    /// edge, and the page's content is to their right.
    fn find_navigation(&self, roles: &mut [Option<Role>]) {
        let lines = self.lines;
        let mut short: Vec<usize> =
            (0..lines.len()).filter(|&i| roles[i].is_none() && lines[i].words() <= 3 && lines[i].rect.max_x() < 0.32 && lines[i].letters() >= 3).collect();
        short.sort_by(|&a, &b| lines[a].rect.min_x().total_cmp(&lines[b].rect.min_x()));
        // Columns: left edges within about 3% of each other.
        let mut columns: Vec<Vec<usize>> = Vec::new();
        for i in short {
            match columns.last_mut() {
                Some(column) if lines[i].rect.min_x() - lines[*column.last().expect("never empty")].rect.min_x() < 0.03 => column.push(i),
                _ => columns.push(vec![i]),
            }
        }
        // Only the leftmost such column: a sidebar is at the window's edge.
        let Some(column) = columns.into_iter().find(|c| c.len() >= 4) else { return };
        if self.aspect >= 1.6 {
            return;
        }
        let mut ys: Vec<f64> = column.iter().map(|&i| lines[i].rect.min_y()).collect();
        ys.sort_by(f64::total_cmp);
        let (top, bottom) = (ys[0], ys[ys.len() - 1]);
        if bottom - top <= 0.1 {
            return;
        }
        let left = column.iter().map(|&i| lines[i].rect.min_x()).fold(f64::INFINITY, f64::min);
        let right = column.iter().map(|&i| lines[i].rect.max_x()).fold(f64::NEG_INFINITY, f64::max);
        // The selected item looks like a button: it's one of the items.
        let selected: Vec<usize> = (0..lines.len())
            .filter(|&i| {
                let r = lines[i].rect;
                matches!(roles[i], Some(Role::Button | Role::PrimaryButton)) && (r.min_x() - left).abs() < 0.03 && r.max_x() < 0.34 && r.min_y() > top - 0.08 && r.min_y() < bottom + 0.08
            })
            .collect();
        let between = (0..lines.len()).any(|i| {
            let r = lines[i].rect;
            !column.contains(&i) && !selected.contains(&i) && (r.min_x() - left).abs() < 0.02 && r.min_y() > top && r.min_y() < bottom
        });
        let content = lines.iter().filter(|l| l.rect.min_x() > right + 0.04 && l.rect.mid_y() > top - 0.05 && l.rect.mid_y() < bottom + 0.2).count();
        if between || content < 3 {
            return;
        }
        for i in column.into_iter().chain(selected) {
            roles[i] = Some(Role::Navigation);
        }
    }

    fn find_text_roles(&self, roles: &mut [Option<Role>], folded: &[String], median: f64) {
        for (i, line) in self.lines.iter().enumerate() {
            if roles[i].is_some() {
                continue;
            }
            // A list's number or bullet ("2 Drag…", "• Open…") isn't the first word.
            let first_word = folded[i].split(' ').find(|w| w.chars().count() > 1 && !w.chars().all(char::is_numeric)).unwrap_or("");
            let is_initials = line.text.chars().count() <= 3 && line.text == line.text.to_uppercase();
            let words = line.words();
            roles[i] = if is_code(&line.text) {
                Some(Role::Code)
            } else if words >= 4 && (IMPERATIVES.contains(&first_word) || line.text.chars().any(|c| "⌘⌥⌃⇧".contains(c))) {
                Some(Role::Instruction)
            } else if is_initials {
                None
            } else if DELTA.is_match(&line.text) {
                Some(Role::Delta)
            } else if words <= 3 && FIGURE.is_match(&line.text) && line.rect.h >= median * 1.3 {
                Some(Role::Figure)
            } else if words >= 9 {
                Some(Role::Paragraph)
            } else if line.rect.h >= median * 1.25 && words <= 8 {
                Some(Role::Heading)
            } else {
                None
            };
        }
    }

    /// A field's value: right under its label, or beside it. A secret field's value is
    /// sensitive, whatever the detectors read in it.
    fn find_field_values(&self, roles: &mut [Option<Role>], folded: &[String]) -> Vec<(Rect, bool)> {
        let lines = self.lines;
        let mut secret = Vec::new();
        for i in 0..lines.len() {
            if roles[i] != Some(Role::FieldLabel) {
                continue;
            }
            let label = lines[i].rect;
            let candidates = (0..lines.len()).filter(|&c| matches!(roles[c], None | Some(Role::Text | Role::Heading | Role::Paragraph)));
            let Some(value) = first_min(candidates, |&c| distance(label, lines[c].rect)) else { continue };
            if distance(label, lines[value].rect) < label.h * 3.0 {
                roles[value] = Some(Role::FieldValue);
                if let Some((_, solid)) = SECRET_FIELDS.iter().find(|(name, _)| *name == folded[i]) {
                    secret.push((lines[value].rect, *solid));
                }
            }
        }
        secret
    }

    /// Messages: lines with a time under them, in bubbles to the left and the right.
    fn find_messages(&self, roles: &mut [Option<Role>]) {
        let lines = self.lines;
        let times: Vec<usize> = (0..lines.len()).filter(|&i| TIME.is_match(&lines[i].text)).collect();
        if times.len() < 3 {
            return;
        }
        for time in times {
            let above = (0..lines.len()).filter(|&i| roles[i].is_none() && lines[i].rect.max_y() <= lines[time].rect.min_y() + 0.005);
            if let Some(message) = first_max(above, |&i| lines[i].rect.max_y()) {
                roles[message] = Some(Role::Message);
            }
        }
    }

    /// The elements, an instruction's next lines (same left edge, just under it) joined to it:
    /// they're the same sentence.
    fn merged_elements(&self, roles: &[Option<Role>]) -> Vec<CaptureElement> {
        let lines = self.lines;
        let mut elements = Vec::new();
        let mut merged: HashSet<usize> = HashSet::new();
        for i in 0..lines.len() {
            if merged.contains(&i) {
                continue;
            }
            let mut element = CaptureElement { role: roles[i].unwrap_or(Role::Text), text: Some(lines[i].text.clone()), rect: lines[i].rect };
            if element.role == Role::Instruction {
                let mut bottom = lines[i].rect;
                while let Some(next) = (0..lines.len()).find(|&c| {
                    let r = lines[c].rect;
                    !merged.contains(&c)
                        && c != i
                        && !matches!(roles[c], Some(Role::Instruction | Role::PrimaryButton | Role::Button))
                        && (r.min_x() - bottom.min_x()).abs() < 0.015
                        && r.min_y() >= bottom.mid_y()
                        && r.min_y() - bottom.max_y() < bottom.h * 0.8
                }) {
                    merged.insert(next);
                    element.text = Some(format!("{} {}", element.text.unwrap_or_default(), lines[next].text));
                    element.rect = element.rect.union(&lines[next].rect);
                    bottom = lines[next].rect;
                }
            }
            elements.push(element);
        }
        elements
    }

    /// Visual parts: salient, with little text in them.
    fn add_visuals(&self, elements: &mut Vec<CaptureElement>) {
        for &rect in self.salient {
            let area = rect.area();
            if area <= 0.01 || area >= 0.6 {
                continue;
            }
            let text_area: f64 = self.lines.iter().map(|l| l.rect.intersection(&rect).map_or(0.0, |s| s.area())).sum();
            // Not a panel of words (a title, instructions or buttons in it).
            let holds_words = elements
                .iter()
                .any(|e| matches!(e.role, Role::Title | Role::Instruction | Role::PrimaryButton | Role::Heading | Role::Navigation) && rect.intersects(&e.rect));
            // Something drawn in it, not an empty stretch of the page.
            let content = self.pixels.ring(rect, None);
            let is_empty = content.share > 0.9 && content.spread < 0.06;
            if text_area / area < 0.08 && !holds_words && !is_empty {
                elements.push(CaptureElement { role: Role::Visual, text: None, rect });
            }
        }
    }

    /// The sensitive parts: the detectors', the secret fields' values, and an expiry date or a
    /// short code beside a secret on its row ("4242 … 4242   08/29").
    fn sensitive_parts(&self, secret_values: &[(Rect, bool)]) -> (Vec<Rect>, Vec<bool>) {
        let mut sensitive = self.sensitive.to_vec();
        let mut solid = vec![false; sensitive.len()];
        for &(rect, is_solid) in secret_values {
            // A detected part of the value: the whole value then.
            if let Some(i) = sensitive.iter().position(|s| s.intersects(&rect)) {
                sensitive[i] = sensitive[i].union(&rect);
                solid[i] = solid[i] || is_solid;
            } else {
                sensitive.push(rect);
                solid.push(is_solid);
            }
        }
        for line in self.lines.iter().filter(|l| EXPIRY.is_match(&l.text)) {
            let row = (0..sensitive.len()).filter(|&i| (sensitive[i].mid_y() - line.rect.mid_y()).abs() < line.rect.h * 0.6 && !sensitive[i].intersects(&line.rect));
            let Some(i) = first_min(row, |&i| (sensitive[i].max_x() - line.rect.min_x()).abs()) else { continue };
            if line.rect.min_x() - sensitive[i].max_x() >= 0.12 {
                continue;
            }
            sensitive.push(line.rect);
            solid.push(true);
        }
        (sensitive, solid)
    }

    fn score(&self, elements: &[CaptureElement], folded: &[String], is_mobile: bool) -> Vec<(Kind, f64)> {
        let lines = self.lines;
        let count = |role: Role| elements.iter().filter(|e| e.role == role).count() as f64;
        let text = format!(" {} ", folded.join(" "));
        let words = |list: &[&str]| list.iter().filter(|w| text.contains(&format!(" {w} "))).count() as f64;
        let line_count = lines.len().max(1) as f64;
        let has_primary = if elements.iter().any(|e| e.role == Role::PrimaryButton) { 1.0 } else { 0.0 };
        let code_lines = count(Role::Code);
        let prompts = lines.iter().filter(|l| PROMPT.is_match(&l.text)).count() as f64;
        let code = if code_lines >= 4.0 || prompts >= 2.0 { (code_lines + prompts * 1.5) / line_count * 12.0 } else { 0.0 };
        let chat = if count(Role::Message) >= 3.0 { count(Role::Message) * 1.5 } else { 0.0 };
        let tutorial = count(Role::Instruction) * 2.0 + words(TUTORIAL_WORDS) * 1.2 + has_primary;
        let form = count(Role::FieldLabel) * 1.2 + self.sensitive.len() as f64 * 0.8 + has_primary;
        let dashboard = count(Role::Figure) * 1.5 + count(Role::Delta) + words(DASHBOARD_WORDS) * 0.8;
        let settings = if count(Role::Navigation) >= 4.0 { 6.0 } else { 0.0 } + words(SETTINGS_WORDS) * 1.2;
        let mut rows: HashMap<i64, usize> = HashMap::new();
        for line in lines.iter().filter(|l| l.rect.min_y() < 0.15 && l.words() <= 2) {
            *rows.entry((line.rect.mid_y() * 80.0).round() as i64).or_default() += 1;
        }
        let nav_row = rows.values().copied().max().unwrap_or(0);
        let has_nav_row = if nav_row >= 4 { 3.0 } else { 0.0 };
        let has_address = if ["http", "www", " com ", " dev "].iter().any(|w| text.contains(w)) { 1.0 } else { 0.0 };
        let has_hero = if elements.iter().any(|e| e.role == Role::Title) && nav_row >= 4 { 1.0 } else { 0.0 };
        let document = if count(Role::Paragraph) >= 4.0 { count(Role::Paragraph) * 0.8 } else { 0.0 };
        let buttons = elements.iter().filter(|e| matches!(e.role, Role::Button | Role::PrimaryButton)).count();
        let dialog = if lines.len() <= 8 && buttons >= 2 { 3.0 } else { 0.0 };
        vec![
            (Kind::Code, code),
            (Kind::Chat, chat),
            (Kind::Tutorial, tutorial),
            (Kind::Form, form),
            (Kind::Dashboard, dashboard),
            (Kind::Settings, settings),
            (Kind::WebPage, has_nav_row + has_address + has_hero),
            (Kind::Document, document),
            (Kind::Dialog, dialog),
            (Kind::Mobile, if is_mobile { 2.5 } else { 0.0 }),
        ]
    }
}

/// How far a field's value is from its label: under it (its left edge near the label's), or on
/// its row to the right.
fn distance(label: Rect, value: Rect) -> f64 {
    let below = if value.min_y() >= label.max_y() - 0.002 && (value.min_x() - label.min_x()).abs() < 0.06 { value.min_y() - label.max_y() } else { f64::MAX };
    let beside = if (value.mid_y() - label.mid_y()).abs() < label.h * 0.6 && value.min_x() > label.max_x() { (value.min_x() - label.max_x()) * 0.5 } else { f64::MAX };
    below.min(beside)
}

/// Reading order: rows top to bottom, left to right; the navigation first. (An insertion sort:
/// "same row" isn't transitive, which a sort may not be given.)
fn reading_order(elements: &mut [CaptureElement]) {
    let before = |a: &CaptureElement, b: &CaptureElement| {
        if (a.role == Role::Navigation) != (b.role == Role::Navigation) {
            return a.role == Role::Navigation;
        }
        if (a.rect.mid_y() - b.rect.mid_y()).abs() < 0.012 {
            return a.rect.min_x() < b.rect.min_x();
        }
        a.rect.mid_y() < b.rect.mid_y()
    };
    for i in 1..elements.len() {
        let mut j = i;
        while j > 0 && before(&elements[j], &elements[j - 1]) {
            elements.swap(j, j - 1);
            j -= 1;
        }
    }
}

/// Reads a capture: `lines` (pixels of `image`, with their text), its `salient` parts and the
/// `sensitive` matches' rects (pixels), `prefers_solid` for each match. `is_french`: the
/// capture's words are French (`NLLanguageRecognizer`'s dominant language).
pub fn read(image: &Bitmap, lines: &[(String, Rect)], salient: &[Rect], sensitive: &[(Rect, bool)], is_french: bool) -> CaptureSheet {
    let size = [image.width as f64, image.height as f64];
    let lines: Vec<Line> = lines
        .iter()
        .filter_map(|(text, rect)| {
            let text = without_icon_noise(text.trim());
            (!text.is_empty()).then(|| Line { text, rect: rect.unit_in(size) })
        })
        .collect();
    let unit_sensitive: Vec<Rect> = sensitive.iter().map(|(r, _)| r.unit_in(size)).collect();
    let pixels = PixelSampler::new(image);
    let analysis = LineAnalysis { lines: &lines, pixels: &pixels, salient, sensitive: &unit_sensitive, aspect: size[1] / size[0].max(1.0) };
    let mut sheet = analysis.sheet();
    for (i, (_, solid)) in sensitive.iter().enumerate() {
        if let Some(s) = sheet.solid.get_mut(i) {
            *s = *s || *solid;
        }
    }
    sheet.is_french = is_french;
    sheet
}

#[cfg(test)]
#[path = "reader_tests.rs"]
mod tests;
