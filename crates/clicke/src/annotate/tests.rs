//! Annotate in the Studio, without a window: starting on the whole image or on a layer, drawing
//! with the pointer, the keys, undo, leaving (on a layer: baked into its pixels at full
//! resolution as one undo step, and editable again; on the whole image: the document's overlay,
//! drawn in every export), the templates' words, the settings' key, and the export's pixels.

use std::sync::{Mutex, MutexGuard};

use clicke_core::annotate::color::AnnotationColor;
use clicke_core::annotate::geometry::{Point, Rect};
use clicke_core::annotate::model::Modifiers;
use clicke_core::annotate::object::{AnnotationKind, AnnotationObject, AnnotationShape};
use clicke_core::annotate::settings::AnnotateSettings;
use clicke_core::annotate::style::{AnnotationStyle, CensorMode};
use clicke_core::annotate::tool::AnnotationTool;
use clicke_core::document::modes::ModeId;
use clicke_core::image::Bitmap;
use clicke_core::templates::{Template, TemplatePlan};
use rune::{Key, KeyEvent, Mods, Tx};

use super::{Scope, Target, edit, export, overlay};
use crate::app::Clicke;
use crate::editor::render::ExportInput;
use crate::editor::{self, modes, studio};

/// The settings are app-wide (`Pro.Annotate`): one test at a time touches them.
fn serial() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// `w × h` pixels at `scale`, white, with a black left half.
fn half_black(w: u32, h: u32, scale: f64) -> Bitmap {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..h {
        for x in 0..w {
            rgba.extend_from_slice(if x < w / 2 { &[0, 0, 0, 255] } else { &[255, 255, 255, 255] });
        }
    }
    Bitmap::new(w, h, scale, rgba).expect("a bitmap")
}

fn pixel(image: &Bitmap, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * image.width + x) * 4) as usize;
    [image.rgba[i], image.rgba[i + 1], image.rgba[i + 2], image.rgba[i + 3]]
}

fn is_red(p: [u8; 4]) -> bool { p[0] > 200 && p[1] < 110 && p[2] < 110 }

/// The Studio on a 400 × 200 px capture at 2×, its layer selected, nothing to save, Annotate
/// started on `scope`.
fn annotating(scope: Scope) -> Clicke {
    let mut s = Clicke::new();
    editor::open_image(&mut s, half_black(400, 200, 2.0), &mut Tx::default());
    s.editor.is_open = true;
    let session = s.editor.session.as_mut().expect("a document");
    session.selected = session.doc.top_item().map(|i| i.id);
    session.mark_exported();
    s.annotate.scope = scope;
    modes::select(&mut s, ModeId::ANNOTATE, modes::Start::default(), &mut Tx::default());
    assert_eq!(modes::current(&s), ModeId::ANNOTATE);
    s
}

fn press(s: &mut Clicke, key: Key, mods: Mods) -> bool { studio::on_key(s, &KeyEvent { key, mods }, &mut Tx::default()) }

/// Drags with the current tool from `a` to `b` (image points).
fn drag(s: &mut Clicke, a: [f64; 2], b: [f64; 2]) {
    let none = Modifiers::default();
    edit(s, &mut Tx::default(), |m| {
        m.pointer_down(Point::new(a[0], a[1]), none, 1);
    });
    edit(s, &mut Tx::default(), |m| m.pointer_dragged(Point::new(b[0], b[1]), none));
    edit(s, &mut Tx::default(), |m| m.pointer_up(Point::new(b[0], b[1]), none));
}

fn objects(s: &Clicke) -> Vec<AnnotationObject> { s.annotate.session.as_ref().map(|x| x.model.objects().to_vec()).unwrap_or_default() }

fn leave(s: &mut Clicke) { modes::select(s, ModeId::STYLE, modes::Start::default(), &mut Tx::default()) }

fn red_rectangle(rect: Rect) -> AnnotationObject {
    AnnotationObject::new(AnnotationKind::Rectangle, AnnotationShape::Box(rect), AnnotationStyle { has_shadow: false, ..AnnotationStyle::new(AnnotationColor::RED, 6.0) })
}

/// Pastes `objects` into the session, as copied from another image.
fn put(s: &mut Clicke, objects: &[AnnotationObject]) { edit(s, &mut Tx::default(), |m| assert!(m.paste(&AnnotationObject::list_to_json(objects)))); }

// MARK: - On a layer

#[test]
fn a_layer_gets_its_annotations_at_full_resolution_and_they_come_back() {
    let _serial = serial();
    let mut s = annotating(Scope::Layer);
    let session = s.annotate.session.as_ref().expect("a session");
    assert_eq!(session.target, Target::Layer);
    assert_eq!(session.model.canvas_size(), [200.0, 100.0], "the layer's points");
    // R picks the rectangle; a drag draws one.
    assert!(press(&mut s, Key::Text("r".into()), Mods::default()));
    assert_eq!(s.annotate.session.as_ref().map(|x| x.model.tool()), Some(AnnotationTool::Rectangle));
    drag(&mut s, [120.0, 20.0], [180.0, 80.0]);
    assert_eq!(objects(&s).len(), 1);
    // Leaving bakes it into the layer, at the layer's density, as one undo step.
    let before = s.editor.session.as_ref().expect("a document").doc.clone();
    leave(&mut s);
    assert_eq!(modes::current(&s), ModeId::STYLE);
    assert!(s.annotate.session.is_none());
    let doc = &s.editor.session.as_ref().expect("a document").doc;
    let image = doc.items[0].image.full.clone();
    assert_eq!((image.width, image.height, image.scale), (400, 200, 2.0));
    // The rectangle's left edge (x = 120 pt: pixel 240), halfway down, is red; inside it isn't.
    assert!((236..246).any(|x| is_red(pixel(&image, x, 100))), "{:?}", pixel(&image, 240, 100));
    assert_eq!(pixel(&image, 300, 100), [255, 255, 255, 255]);
    assert!(doc.overlays.is_empty());
    // Annotating it again brings the rectangle back, over the original pixels.
    modes::select(&mut s, ModeId::ANNOTATE, modes::Start::default(), &mut Tx::default());
    assert_eq!(objects(&s).len(), 1);
    let base = &s.annotate.session.as_ref().expect("a session").base;
    assert_eq!(pixel(base, 240, 100), [255, 255, 255, 255], "the original");
    modes::discard_run(&mut s, &mut Tx::default());
    // Undo in the Studio: the layer's original pixels.
    assert!(editor::undo(&mut s, &mut Tx::default()));
    assert!(s.editor.session.as_ref().expect("a document").doc == before);
}

#[test]
fn keys_pick_tools_delete_nudge_and_undo_inside_the_mode() {
    let _serial = serial();
    let mut s = annotating(Scope::Layer);
    assert!(press(&mut s, Key::Text("a".into()), Mods::default()));
    drag(&mut s, [20.0, 20.0], [100.0, 60.0]);
    assert_eq!(objects(&s)[0].kind, AnnotationKind::Arrow);
    // The new arrow is selected: → moves it a point, ⇧→ ten.
    let start = |s: &Clicke| match objects(s)[0].shape {
        AnnotationShape::Segment { start, .. } => start.x,
        _ => f64::NAN,
    };
    let x = start(&s);
    assert!(press(&mut s, Key::Right, Mods::default()));
    assert_eq!(start(&s), x + 1.0);
    assert!(press(&mut s, Key::Right, Mods { shift: true, ..Mods::default() }));
    assert_eq!(start(&s), x + 11.0);
    // ⌫ deletes it; ⌘Z (the mode's own undo) brings it back.
    assert!(press(&mut s, Key::Backspace, Mods::default()));
    assert!(objects(&s).is_empty());
    assert!(editor::undo(&mut s, &mut Tx::default()));
    assert_eq!(objects(&s).len(), 1);
    // ⌘A selects everything.
    assert!(press(&mut s, Key::Command('a'), Mods { cmd: true, ..Mods::default() }));
    assert_eq!(s.annotate.session.as_ref().map(|x| x.model.selection().len()), Some(1));
    modes::discard_run(&mut s, &mut Tx::default());
    assert!(s.annotate.session.is_none());
}

// MARK: - On the whole image

#[test]
fn the_whole_image_keeps_its_annotations_editable_and_exports_draw_them() {
    let _serial = serial();
    let mut s = annotating(Scope::Canvas);
    let geometry = s.editor.session.as_ref().expect("a document").doc.geometry();
    let session = s.annotate.session.as_ref().expect("a session");
    assert!(matches!(session.target, Target::Canvas { .. }));
    // The composition: the canvas's points, at the export's density.
    assert_eq!(session.model.canvas_size(), geometry.canvas_size);
    assert!((session.base.scale - geometry.pixel_scale).abs() < 1e-9);
    // A rectangle in the canvas's top left corner: over the background, off the layer.
    let rect = Rect::new(4.0, 4.0, 24.0, 24.0);
    put(&mut s, &[red_rectangle(rect)]);
    let before = s.editor.session.as_ref().expect("a document").doc.clone();
    leave(&mut s);
    // Not baked: kept in the document, one undo step.
    let doc = s.editor.session.as_ref().expect("a document").doc.clone();
    assert!(doc.items == before.items, "the layer's pixels are untouched");
    let overlay = doc.overlay(ModeId::ANNOTATE).expect("Annotate's overlay");
    assert_eq!(overlay.objects.len(), 1);
    assert_eq!(overlay.canvas_size, geometry.canvas_size);
    assert!(overlay.backdrop.is_none(), "nothing reads the pixels under it");
    // Every export draws it.
    let at = |image: &Bitmap| (0..8).map(|d| pixel(image, (4.0 * geometry.pixel_scale) as u32 + d, (16.0 * geometry.pixel_scale) as u32)).any(is_red);
    let exported = editor::render::render(ExportInput::new(&doc, || None, false)).expect("an export");
    assert!(at(&exported));
    let mut plain = ExportInput::new(&doc, || None, false);
    plain.overlay = None;
    assert!(!at(&editor::render::render(plain).expect("an export")));
    // Back in Annotate: the rectangle, editable.
    modes::select(&mut s, ModeId::ANNOTATE, modes::Start::default(), &mut Tx::default());
    assert_eq!(objects(&s).iter().map(|o| o.shape.clone()).collect::<Vec<_>>(), vec![AnnotationShape::Box(rect)]);
    modes::discard_run(&mut s, &mut Tx::default());
    // Undo: no overlay.
    assert!(editor::undo(&mut s, &mut Tx::default()));
    assert!(s.editor.session.as_ref().expect("a document").doc.overlay(ModeId::ANNOTATE).is_none());
}

#[test]
fn switching_to_the_screenshot_applies_first_then_starts_on_the_layer() {
    let _serial = serial();
    let mut s = annotating(Scope::Canvas);
    put(&mut s, &[red_rectangle(Rect::new(4.0, 4.0, 24.0, 24.0))]);
    super::inspector::change_scope(&mut s, Scope::Layer, &mut Tx::default());
    assert_eq!(modes::current(&s), ModeId::ANNOTATE);
    assert_eq!(s.annotate.session.as_ref().map(|x| x.target), Some(Target::Layer));
    assert!(objects(&s).is_empty(), "the layer has no annotations of its own");
    assert!(s.editor.session.as_ref().expect("a document").doc.overlay(ModeId::ANNOTATE).is_some(), "the whole image's were applied");
    modes::discard_run(&mut s, &mut Tx::default());
}

// MARK: - Templates

#[test]
fn a_templates_words_become_the_images_annotations_in_its_undo_step() {
    let _serial = serial();
    let folder = std::env::temp_dir().join(format!("clicke-annotate-tests-{}-template", std::process::id()));
    let mut s = Clicke::new();
    s.templates.backgrounds_folder = Some(folder.clone());
    s.templates.annotations_hook = Some(overlay::take_template_annotations);
    let mut tx = Tx::default();
    editor::open_image(&mut s, super::scenes::page(), &mut tx);
    s.editor.is_open = true;
    crate::templates::open(&mut s, &mut tx);
    let gallery = s.templates.gallery.as_mut().expect("the gallery is open");
    gallery.plan = Some(TemplatePlan { headline: Some("Sign up in seconds".to_owned()), ..TemplatePlan::default() });
    crate::templates::choose(&mut s, Template::Hero, &mut tx);
    let doc = s.editor.session.as_ref().expect("a document").doc.clone();
    let overlay = doc.overlay(ModeId::ANNOTATE).expect("the template's words");
    let words = |o: &AnnotationObject| o.kind == AnnotationKind::Text && o.text.replace('\n', " ") == "Sign up in seconds";
    assert!(overlay.objects.iter().any(words), "{:?}", overlay.objects);
    assert!(overlay.content_scale > 0.0 && overlay.canvas_size[0] > 0.0);
    // Exports draw them: the export differs from the composition alone.
    let exported = editor::render::render(ExportInput::new(&doc, || None, false)).expect("an export");
    let mut plain = ExportInput::new(&doc, || None, false);
    plain.overlay = None;
    assert!(exported.rgba != editor::render::render(plain).expect("an export").rgba);
    // Editable in Annotate, on the whole image.
    s.annotate.scope = Scope::Canvas;
    modes::select(&mut s, ModeId::ANNOTATE, modes::Start::default(), &mut Tx::default());
    assert!(objects(&s).iter().any(words));
    modes::discard_run(&mut s, &mut Tx::default());
    // One undo step takes the template and its words away.
    let template = doc.config.clone();
    assert!(editor::undo(&mut s, &mut Tx::default()));
    let undone = &s.editor.session.as_ref().expect("a document").doc;
    assert!(undone.overlay(ModeId::ANNOTATE).is_none());
    assert!(undone.config != template);
    let _ = std::fs::remove_dir_all(&folder);
}

// MARK: - Settings and pixels

#[test]
fn the_tools_styles_are_kept_under_swifts_key() {
    let _serial = serial();
    let mut s = annotating(Scope::Layer);
    edit(&mut s, &mut Tx::default(), |m| {
        m.select_tool(AnnotationTool::Rectangle);
        m.set_color(AnnotationColor::GREEN, false);
        m.save_settings_now();
    });
    assert_eq!(AnnotateSettings::DEFAULTS_KEY, "Pro.Annotate");
    let data = clicke_mac::prefs::data(AnnotateSettings::DEFAULTS_KEY).expect("saved");
    let settings = AnnotateSettings::from_data(Some(&data));
    assert_eq!(settings.style(AnnotationTool::Rectangle).color, AnnotationColor::GREEN);
    modes::discard_run(&mut s, &mut Tx::default());
    clicke_mac::prefs::remove(AnnotateSettings::DEFAULTS_KEY);
}

#[test]
fn the_export_scrambles_hidden_areas_and_dims_around_spotlights() {
    let base = half_black(200, 100, 1.0);
    // A pixelated band across the black and white halves: scrambled, not what was there.
    let censor = AnnotationObject::new(
        AnnotationKind::Censor,
        AnnotationShape::Box(Rect::new(40.0, 20.0, 120.0, 40.0)),
        AnnotationStyle { censor_mode: CensorMode::Pixelate, has_shadow: false, ..AnnotationStyle::new(AnnotationColor::INK, 24.0) },
    );
    let image = export::render(&base, &[censor]).expect("rendered");
    assert_eq!((image.width, image.height), (200, 100));
    let changed = (24..56).flat_map(|y| (44..156).map(move |x| (x, y))).filter(|&(x, y)| pixel(&image, x, y) != pixel(&base, x, y)).count();
    assert!(changed > 112 * 32 / 10, "{changed} pixels changed");
    assert_eq!(pixel(&image, 10, 10), [0, 0, 0, 255], "outside: untouched");
    // A spotlight darkens the white half outside it, not inside.
    let spotlight = AnnotationObject::new(
        AnnotationKind::Spotlight,
        AnnotationShape::Box(Rect::new(120.0, 20.0, 60.0, 60.0)),
        AnnotationStyle { has_shadow: false, ..AnnotationStyle::new(AnnotationColor::INK, 0.0) },
    );
    let image = export::render(&base, &[spotlight]).expect("rendered");
    assert_eq!(pixel(&image, 150, 50), [255, 255, 255, 255]);
    assert!(pixel(&image, 195, 5)[0] < 200, "{:?}", pixel(&image, 195, 5));
}

// MARK: - The tool

#[test]
fn the_tool_opens_a_capture_in_annotate_and_a_studio_layer_goes_to_annotate() {
    let _serial = serial();
    let descriptor = crate::tools::descriptors().into_iter().find(|d| d.id == "annotate.image").expect("registered");
    assert_eq!((descriptor.title, descriptor.symbol), ("Annotate…", "pencil.tip.crop.circle"));
    // A capture: a new document, in Annotate on its layer.
    let mut s = Clicke::new();
    super::present(&mut s, half_black(400, 200, 2.0), true, &mut Tx::default());
    assert!(s.editor.is_open);
    assert_eq!(modes::current(&s), ModeId::ANNOTATE);
    let first = s.editor.session.as_ref().and_then(|x| x.doc.items.first()).map(|i| i.id);
    assert_eq!(s.annotate.session.as_ref().map(|x| x.run.item_id), first);
    // The Studio's layer, from its own pixels: Annotate on it, no new layer.
    modes::select(&mut s, ModeId::STYLE, modes::Start::default(), &mut Tx::default());
    let layer = s.editor.session.as_ref().and_then(|x| x.target_item()).map(|i| i.image.cropped(&i.crop)).expect("a layer");
    super::present(&mut s, layer, false, &mut Tx::default());
    assert_eq!(modes::current(&s), ModeId::ANNOTATE);
    assert_eq!(s.editor.session.as_ref().map(|x| x.doc.items.len()), Some(1));
    modes::discard_run(&mut s, &mut Tx::default());
}
