use std::sync::Arc;

use super::*;
use crate::document::LayerImage;
use crate::image::Bitmap;
use crate::templates::blocks::{CaptureParts, grid};
use crate::templates::guide::{clauses, steps};
use crate::templates::marks::EstimatedMeasure;
use crate::templates::palette::ScreenshotPalette;
use crate::templates::sheet::{CaptureElement, CaptureSheet, Kind, Role};
use crate::templates::{ScreenshotAnalysis, TemplatePlan};

fn element(role: Role, text: Option<&str>, rect: [f64; 4]) -> CaptureElement { CaptureElement::new(role, text, Rect::from_array(rect)) }

fn cx() -> Context<'static> { Context { measure: &EstimatedMeasure, app_french: false } }

fn layer() -> CanvasItem {
    let image = Bitmap::new(1440, 900, 2.0, vec![200u8; 1440 * 900 * 4]).unwrap();
    CanvasItem::new(Arc::new(LayerImage::new(image)), crate::style::LayerStyle::default())
}

/// A tutorial with a title, an instruction, a picture and a main button.
fn tutorial() -> CaptureSheet {
    CaptureSheet::new(
        Kind::Tutorial,
        vec![
            element(Role::Title, Some("Welcome to Clické"), [0.1, 0.08, 0.4, 0.06]),
            element(Role::Instruction, Some("Press ⌘K to search, or click Search"), [0.1, 0.2, 0.5, 0.03]),
            element(Role::Visual, None, [0.1, 0.4, 0.4, 0.3]),
            element(Role::PrimaryButton, Some("Search"), [0.7, 0.8, 0.1, 0.04]),
        ],
        Vec::new(),
    )
}

fn analysis(sheet: CaptureSheet) -> ScreenshotAnalysis {
    let mut analysis = ScreenshotAnalysis::new(ScreenshotPalette::fallback(), Rect::new(0.6, 0.7, 0.3, 0.2), (Rect::new(0.0, 0.0, 0.5, 1.0), Rect::new(0.5, 0.0, 0.5, 1.0)), Some(sheet));
    analysis.title = Some("Find anything in a keystroke".into());
    analysis.subtitle = Some("Search every capture you ever took, by its words.".into());
    analysis
}

#[test]
fn an_instructions_things_to_do() {
    assert_eq!(clauses("Press ^#H in any app, or click Capture Area. It opens in the editor, with a quick tour."), ["Press ⌃⌘H in any app", "Click Capture Area"]);
    assert_eq!(clauses("2 Drag an image into the note to add it"), ["Drag an image into the note to add it"]);
    assert!(clauses("Get started in three steps.").is_empty());
    assert_eq!(super::super::guide::glyphs("Press #K or ^⇧A"), "Press ⌘K or ⌃⇧A");
}

#[test]
fn a_tutorial_gets_the_guide_first() {
    let sheet = CaptureSheet::new(
        Kind::Tutorial,
        vec![element(Role::Instruction, Some("Press ⌘K to search, or click Search"), [0.1, 0.2, 0.5, 0.03]), element(Role::PrimaryButton, Some("Search"), [0.7, 0.8, 0.1, 0.04])],
        Vec::new(),
    );
    let steps = steps(&sheet);
    assert_eq!(steps.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["Press ⌘K to search", "Click Search"]);
    assert_eq!(steps.last().unwrap().target, Rect::new(0.7, 0.8, 0.1, 0.04));
    assert_eq!(Template::recommended_for(Some(&sheet)).first(), Some(&Template::Guide));
    // In French, the way on is French.
    let mut french = sheet.clone();
    french.elements[0].text = Some("Appuyez sur ⌘K pour chercher".into());
    french.is_french = true;
    assert_eq!(steps_of(&french).last().unwrap(), "Cliquez sur « Search »");
}

fn steps_of(sheet: &CaptureSheet) -> Vec<String> { steps(sheet).into_iter().map(|s| s.text).collect() }

/// A Bento's cards stay on the canvas, side by side, the capture's at its own shape.
#[test]
fn bento_cards_fill_the_canvas_without_overlapping() {
    let canvas = Rect::new(0.0, 0.0, 1200.0, 675.0);
    for parts in 2..=4 {
        let cells = grid([1200.0, 675.0], 1.6, parts);
        assert_eq!(cells.len(), parts + 1);
        assert!((cells[0].w / cells[0].h - 1.6).abs() < 0.01);
        for (index, cell) in cells.iter().enumerate() {
            assert!(canvas.contains(cell));
            for other in &cells[index + 1..] {
                assert!(!cell.inset(1.0, 1.0).intersects(other));
            }
        }
    }
}

/// A card's window moves off a line of text it would cut.
#[test]
fn a_card_doesnt_cut_the_text() {
    let line = Rect::new(0.42, 0.5, 0.2, 0.04);
    let part = Rect::new(0.3, 0.45, 0.1, 0.1);
    let window = CaptureParts::framed(part, 1.0, [1000.0, 1000.0], &[line]);
    assert!(window.contains(&part));
    assert!(window.contains(&line) || !window.intersects(&line));
}

/// A headline and its line get one ink, the one that reads where they are; a colored word keeps
/// its color.
#[test]
fn texts_next_to_each_other_share_the_ink_of_their_background() {
    let style = MarkStyle::text(TextPreset::Plain, colors::WHITE, 24.0);
    let accent = MarkStyle { color: colors::BLUE, ..style };
    let marks = [
        TemplateMark::text(Rect::new(60.0, 300.0, 400.0, 60.0), style, "Title"),
        TemplateMark::text(Rect::new(60.0, 370.0, 300.0, 24.0), style, "Line"),
        TemplateMark::text(Rect::new(900.0, 40.0, 100.0, 24.0), style, "Far"),
        TemplateMark::text(Rect::new(60.0, 600.0, 100.0, 24.0), accent, "Blue"),
    ];
    // Light on the left half, dark on the right.
    let inked = inked(&marks, [1200.0, 675.0], |r| Some(if r.min_x() < 0.5 { 0.8 } else { 0.2 }));
    assert_eq!(inked[0].style.color, colors::INK);
    assert_eq!(inked[1].style.color, colors::INK);
    assert_eq!(inked[2].style.color, colors::WHITE);
    assert_eq!(inked[3].style.color, colors::BLUE);
}

/// Every template composes the capture onto a canvas it stays in, the screenshot's layer first.
#[test]
fn every_template_composes_the_capture() {
    let base = layer();
    let analysis = analysis(tutorial());
    for template in Template::ALL {
        let c = template.compose(&base, &CanvasStyle::default(), &analysis, None, &cx());
        let canvas = c.geometry().canvas_size;
        assert!(canvas[0] > 0.0 && canvas[1] > 0.0, "{template:?}");
        assert!(Arc::ptr_eq(&c.items[0].image, &base.image), "{template:?}");
        assert!(c.items.iter().all(|i| i.scale >= 10.0), "{template:?}");
        assert_eq!(c.config.background_type, BackgroundType::Image);
        assert!(c.wallpaper.is_none());
        match template {
            Template::Guide => assert!(c.marks.iter().any(|m| m.kind == MarkKind::Counter), "numbered steps"),
            Template::Hero => assert!(c.marks.iter().any(|m| m.text.contains("Find anything")), "the headline"),
            Template::Focus => assert_eq!(c.marks[0].kind, MarkKind::Spotlight),
            Template::Sketch => assert!(c.marks.iter().any(|m| m.kind == MarkKind::Pen)),
            Template::Bento => assert!(c.items.len() >= 3),
            Template::Duo => assert_eq!(c.items.len(), 2),
            _ => {}
        }
        // The words stay on the canvas.
        for mark in c.marks.iter().filter(|m| m.kind == MarkKind::Text) {
            let r = mark.rect().unwrap();
            assert!(r.min_x() >= -1.0 && r.max_x() <= canvas[0] + 1.0, "{template:?} {r:?}");
        }
    }
}

#[test]
fn a_wallpaper_look_uses_the_macos_wallpaper_and_inks_the_words() {
    let base = layer();
    let analysis = analysis(tutorial());
    let wallpaper = WallpaperChoice { path: "/System/Library/Desktop Pictures/Sky.heic".into(), brightness: 0.9, sampled: None };
    // Studio's first look is a sharp wallpaper in glass.
    let c = Template::Studio.compose(&base, &CanvasStyle::default(), &analysis, Some(&wallpaper), &cx());
    assert_eq!(c.wallpaper.as_deref(), Some("/System/Library/Desktop Pictures/Sky.heic"));
    assert_eq!(c.config.effects.blur, 0.0);
    assert_eq!(c.items[0].style.mockup, Mockup::Glass);
    // Hero's third look is a wallpaper: its words are dark on a light one.
    let mut hero = analysis.clone();
    hero.wallpaper_step = 2;
    let c = Template::Hero.compose(&base, &CanvasStyle::default(), &hero, Some(&wallpaper), &cx());
    assert!(c.marks.iter().filter(|m| m.kind == MarkKind::Text).all(|m| m.style.color.red < 0.2));
    // A drawn look ignores the wallpaper.
    let c = Template::Focus.compose(&base, &CanvasStyle::default(), &analysis, Some(&wallpaper), &cx());
    assert!(c.wallpaper.is_none());
}

#[test]
fn the_plan_puts_its_words_on_the_elements() {
    let base = layer();
    let sheet = tutorial();
    let mut analysis = analysis(sheet);
    let plan = TemplatePlan {
        headline: Some("Search like never before".into()),
        notes: vec![crate::templates::director::PlanMark { element: 3, text: "Right here".into() }],
        featured: vec![3],
        ..TemplatePlan::default()
    };
    analysis = analysis.directed(&plan);
    assert_eq!(analysis.title.as_deref(), Some("Search like never before"));
    assert!(analysis.focus.contains(&Rect::new(0.7, 0.8, 0.1, 0.04)));
    let c = Template::Sketch.compose(&base, &CanvasStyle::default(), &analysis, None, &cx());
    assert!(c.marks.iter().any(|m| m.text.replace('\n', " ") == "Right here"));
}

#[test]
fn a_tilted_layer_stays_in_the_canvas() {
    let mut item = layer();
    item.rotation_y = -16.0;
    item.rotation_x = 7.0;
    let config = CanvasStyle { padding: 100.0, ..CanvasStyle::default() };
    fit(&mut item, &config, &[], 0.8);
    let geometry = CanvasGeometry::new(&config, std::slice::from_ref(&item));
    let size = geometry.layer_size(&item);
    let center = geometry.center(&item, 1.0);
    let bounds = projected(Rect::new(center[0] - size[0] / 2.0, center[1] - size[1] / 2.0, size[0], size[1]), &item, &geometry);
    let canvas = Rect::new(0.0, 0.0, geometry.canvas_size[0], geometry.canvas_size[1]);
    assert!(canvas.inset(-1.0, -1.0).contains(&bounds), "{bounds:?} in {canvas:?}");
    assert!((bounds.mid_x() - canvas.mid_x()).abs() < 1.0);
}

#[test]
fn a_crop_shows_the_part() {
    let base = layer();
    let part = cropped(&base, Rect::new(0.5, 0.5, 0.25, 0.5));
    assert_eq!(part.crop.pixel_rect(base.image.pixel_size()), [720.0, 450.0, 360.0, 450.0]);
    assert_ne!(part.id, base.id);
}
