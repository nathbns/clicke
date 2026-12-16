//! What a template builds on (`ScreenshotAnalysis` in `ScreenshotTemplates.swift`): the
//! screenshot's colors, the part that draws the eye, two parts for a pair, its own words, and
//! the sheet of what it is. Pure: the Mac reads the text and the salient parts.

use super::director::TemplatePlan;
use super::guide::glyphs;
use super::palette::ScreenshotPalette;
use super::reader::{first_max, word_count};
use super::rect::Rect;
use super::sheet::{CaptureSheet, Kind, Role};

/// What a template builds on.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenshotAnalysis {
    pub palette: ScreenshotPalette,
    /// 0…1 from the visible image's top left: the part that draws the eye most.
    pub focus: Rect,
    /// Two distinct parts, for a pair.
    pub pair: (Rect, Rect),
    pub title: Option<String>,
    pub subtitle: Option<String>,
    /// The lines of text, 0…1 (crops never cut them).
    pub lines: Vec<Rect>,
    /// What the capture is and what's on it.
    pub sheet: Option<CaptureSheet>,
    /// Other wallpapers, colors and frames ("Other Styles").
    pub wallpaper_step: i64,
    /// The art director's choices, when one was asked.
    pub plan: Option<TemplatePlan>,
}

/// What the Mac read on the capture, for [`ScreenshotAnalysis::of`].
#[derive(Clone, Debug, Default)]
pub struct Reading {
    /// Every line of text, its words and rect (0…1).
    pub lines: Vec<(String, Rect)>,
    /// Where attention goes, the most salient first (0…1).
    pub attention: Vec<Rect>,
    /// Salient objects, the most salient first (0…1).
    pub objects: Vec<Rect>,
}

impl ScreenshotAnalysis {
    /// A plain analysis (tests, scenes).
    pub fn new(palette: ScreenshotPalette, focus: Rect, pair: (Rect, Rect), sheet: Option<CaptureSheet>) -> ScreenshotAnalysis {
        ScreenshotAnalysis { palette, focus, pair, title: None, subtitle: None, lines: Vec::new(), sheet, wallpaper_step: 0, plan: None }
    }

    /// The analysis of a capture of `aspect` (width / height): its `palette`, what was read on
    /// it, and its `sheet`.
    pub fn of(palette: ScreenshotPalette, reading: &Reading, sheet: CaptureSheet, aspect: f64) -> ScreenshotAnalysis {
        let lines: Vec<Rect> = reading.lines.iter().map(|(_, r)| *r).collect();
        let (title, subtitle, title_block) = words(&reading.lines);

        // The focus: where the eye goes (attention), else a salient object; neither tiny nor
        // most of the image, and never cutting a line of text.
        let candidates: Vec<Rect> = reading.attention.iter().chain(&reading.objects).copied().collect();
        // A visual element (little text in it) draws the eye more than a block of words.
        let text_share = |rect: &Rect| {
            let area = rect.area().max(0.0001);
            lines.iter().map(|l| l.intersection(rect).map_or(0.0, |s| s.area())).sum::<f64>() / area
        };
        let sized: Vec<Rect> = candidates.iter().filter(|r| r.area() > 0.015 && r.area() < 0.4).copied().collect();
        let visual = super::reader::first_min(sized.iter().filter(|r| text_share(r) < 0.12), |r| text_share(r)).copied();
        let focus = visual.or(sized.first().copied()).map_or(Rect::new(0.3, 0.3, 0.4, 0.4), |r| whole(expanded(r, 0.12), &lines));

        // A pair: the title's block of text and the focus, when apart; else two salient parts;
        // else the two halves. Never cutting a line of text.
        let distinct: Vec<Rect> = candidates.iter().filter(|r| r.area() > 0.04).copied().collect();
        let block = title_block.map(|b| whole(expanded(b, 0.18), &lines));
        let mut pair = match block {
            // A card worth showing: not just a title.
            Some(block) if block.area() >= 0.05 && block.h >= 0.12 && overlap(&block, &focus) < 0.15 => (block, focus),
            _ if distinct.len() >= 2 && overlap(&distinct[0], &distinct[1]) < 0.2 => (whole(expanded(distinct[0], 0.06), &lines), whole(expanded(distinct[1], 0.06), &lines)),
            _ if aspect >= 1.0 => (whole(Rect::new(0.0, 0.0, 0.5, 1.0), &lines), whole(Rect::new(0.5, 0.0, 0.5, 1.0), &lines)),
            _ => (whole(Rect::new(0.0, 0.0, 1.0, 0.5), &lines), whole(Rect::new(0.0, 0.5, 1.0, 0.5), &lines)),
        };
        // Left to right (or top to bottom).
        if pair.0.min_x() > pair.1.min_x() + 0.05 || ((pair.0.min_x() - pair.1.min_x()).abs() <= 0.05 && pair.0.min_y() > pair.1.min_y()) {
            pair = (pair.1, pair.0);
        }
        // What the capture is says what matters: a form's main button, a dashboard's figure.
        let mut chosen = focus;
        match sheet.kind {
            Kind::Form | Kind::Dialog | Kind::Settings | Kind::WebPage => {
                if let Some(primary) = sheet.first(Role::PrimaryButton) {
                    let r = primary.rect;
                    chosen = whole(r.inset(-r.w * 0.9, -r.h * 2.2).clipped(&Rect::UNIT), &lines);
                }
            }
            Kind::Dashboard => {
                if let Some(figure) = sheet.first(Role::Figure) {
                    let r = figure.rect;
                    chosen = whole(r.inset(-r.w * 0.6, -r.h * 1.6).clipped(&Rect::UNIT), &lines);
                }
            }
            _ => {}
        }
        // A subtitle is a sentence, not a field's name; shortcut glyphs read back ("^#H" is ⌃⌘H).
        let subtitle = subtitle.filter(|s| word_count(s) >= 4).map(|s| glyphs(&s));
        ScreenshotAnalysis { palette, focus: chosen, pair, title, subtitle, lines, sheet: Some(sheet), wallpaper_step: 0, plan: None }
    }

    /// The part that matters is a detail worth enlarging, not most of the screenshot.
    pub fn focus_is_detail(&self) -> bool { self.focus.area() < 0.3 }

    /// Both parts of the pair show something: lines of text over a good part of it (not just a
    /// tab bar along its edge), or a picture.
    pub fn pair_is_filled(&self) -> bool {
        [self.pair.0, self.pair.1].iter().all(|part| {
            let inside: Vec<&Rect> = self.lines.iter().filter(|l| part.contains_point(l.mid_x(), l.mid_y())).collect();
            let top = inside.iter().map(|l| l.min_y()).fold(f64::INFINITY, f64::min);
            let bottom = inside.iter().map(|l| l.max_y()).fold(f64::NEG_INFINITY, f64::max);
            let span = if inside.is_empty() { 0.0 } else { bottom - top };
            (inside.len() >= 2 && span >= part.h * 0.25)
                || self.sheet.as_ref().is_some_and(|s| s.elements.iter().any(|e| matches!(e.role, Role::Visual | Role::Figure) && part.intersects(&e.rect)))
        })
    }

    /// The analysis with `plan`'s choices: its headline, the element it features first in focus.
    pub fn directed(&self, plan: &TemplatePlan) -> ScreenshotAnalysis {
        let mut analysis = self.clone();
        analysis.plan = Some(plan.clone());
        if let Some(headline) = &plan.headline {
            analysis.title = Some(headline.clone());
            analysis.subtitle = plan.subtitle.clone();
        }
        if let Some(sheet) = &self.sheet
            && let Some(element) = plan.featured.first().and_then(|&i| sheet.element(i))
        {
            let r = element.rect;
            let grown = r.inset(-(r.w * 0.6).max(0.06), -(r.h * 1.2).max(0.06)).clipped(&Rect::UNIT);
            analysis.focus = whole(grown, &self.lines);
        }
        analysis
    }
}

/// `rect` grown to hold every line of text it cuts (a crop shows whole words).
pub fn whole(rect: Rect, lines: &[Rect]) -> Rect {
    let mut result = rect;
    for _ in 0..3 {
        let mut grown = result;
        for line in lines.iter().filter(|l| l.intersects(&result) && !result.contains(l)) {
            let shared = line.clipped(&result);
            // A line barely touched is left out (the crop stops before it).
            if shared.area() < 0.25 * line.area() {
                if line.mid_y() < result.mid_y() && line.max_y() > result.min_y() && line.max_y() - result.min_y() < line.h * 0.6 {
                    grown = Rect::new(grown.min_x(), line.max_y() + 0.002, grown.w, grown.max_y() - line.max_y() - 0.002);
                } else if line.mid_y() > result.mid_y() && result.max_y() - line.min_y() < line.h * 0.6 {
                    grown = Rect::new(grown.min_x(), grown.min_y(), grown.w, line.min_y() - 0.002 - grown.min_y());
                }
                continue;
            }
            grown = grown.union(&line.inset(-0.01, -0.006));
        }
        if grown == result {
            break;
        }
        result = grown;
    }
    result.clipped(&Rect::UNIT)
}

pub(crate) fn expanded(rect: Rect, ratio: f64) -> Rect { rect.inset(-rect.w * ratio, -rect.h * ratio).clipped(&Rect::UNIT) }

/// How much `a` and `b` share, of the smaller one.
pub fn overlap(a: &Rect, b: &Rect) -> f64 {
    match a.intersection(b) {
        Some(shared) => shared.area() / a.area().min(b.area()).max(0.0001),
        None => 0.0,
    }
}

/// The tallest short line (the screenshot's title), the paragraph under it (its first
/// sentence), and the block of the title and its paragraph.
fn words(all: &[(String, Rect)]) -> (Option<String>, Option<String>, Option<Rect>) {
    let lines: Vec<&(String, Rect)> = all.iter().filter(|(t, _)| t.chars().filter(|c| c.is_alphabetic()).count() >= 3).collect();
    let mut heights: Vec<f64> = lines.iter().map(|(_, r)| r.h).collect();
    heights.sort_by(f64::total_cmp);
    let median = if heights.is_empty() { 0.0 } else { heights[heights.len() / 2] };
    let Some(title_line) = first_max(lines.iter().copied().filter(|(t, _)| t.chars().count() <= 40), |l| l.1.h) else {
        return (None, None, None);
    };
    let (title, title_rect) = (&title_line.0, title_line.1);
    if title_rect.h < 1.4 * median {
        return (None, None, None);
    }
    // The lines under it, one after the other, aligned with it: its paragraph.
    let mut sorted = lines.clone();
    sorted.sort_by(|a, b| a.1.min_y().total_cmp(&b.1.min_y()));
    let mut paragraph: Vec<&(String, Rect)> = Vec::new();
    let mut bottom = title_rect.max_y();
    for line in sorted {
        let r = line.1;
        if !(r.min_y() >= bottom - r.h * 0.5 && r.min_y() > title_rect.min_y()) {
            continue;
        }
        let gap = r.min_y() - bottom;
        let limit = if paragraph.is_empty() { title_rect.h * 1.6 } else { r.h * 0.9 };
        if gap >= limit || (r.min_x() - title_rect.min_x()).abs() >= title_rect.h * 1.5 {
            break;
        }
        paragraph.push(line);
        bottom = r.max_y();
    }
    let mut text = paragraph.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join(" ");
    // Its first sentence, when it's long.
    if text.chars().count() > 90
        && let Some((end, _)) = text.char_indices().find(|(_, c)| ".!?".contains(*c))
        && text[..end].chars().count() >= 20
    {
        text.truncate(end + 1);
    }
    let block = paragraph.iter().fold(title_rect, |b, (_, r)| b.union(r));
    (Some(title.clone()), (!text.is_empty()).then_some(text), Some(block))
}
