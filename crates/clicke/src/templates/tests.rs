//! The gallery's flows without a window or a model: reading the capture, the real previews,
//! applying a template as undo steps, the marks handed to Annotate in Swift's JSON. Nothing here
//! touches the network or Ollama: no engine is looked up without the running app.

use std::sync::Mutex;

use clicke_core::style::{BackgroundImage, BackgroundType};
use clicke_core::templates::marks::{MarkKind, MarkShape, MarkStyle, TemplateMark, TextPreset, colors};
use clicke_core::templates::{Rect, Template, TemplatePlan};
use rune::Tx;

use super::annotations::{self, TemplateAnnotations};
use super::scenes::demo_capture;
use crate::app::Clicke;

/// A Studio with the demo capture, the gallery open (read and rendered in place).
fn gallery_open(folder: &std::path::Path) -> Clicke {
    let mut s = Clicke::new();
    s.templates.backgrounds_folder = Some(folder.to_path_buf());
    let mut tx = Tx::default();
    crate::editor::open_image(&mut s, demo_capture().expect("demo capture"), &mut tx);
    super::open(&mut s, &mut tx);
    s
}

fn temporary_folder(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("clicke-templates-tests-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

#[test]
fn the_gallery_reads_the_capture_and_renders_each_template_with_it() {
    let folder = temporary_folder("gallery");
    let s = gallery_open(&folder);
    let gallery = s.templates.gallery.as_ref().expect("the gallery is open");
    assert!(!gallery.is_loading);
    let analysis = gallery.analysis.as_ref().expect("the capture was read");
    let sheet = analysis.sheet.as_ref().expect("a sheet");
    // The email on the form is personal: offered hidden.
    assert!(gallery.sensitive_count() >= 1, "{:?}", sheet.sensitive);
    assert!(gallery.hides_sensitive);
    // A tile per recommended template, rendered small (720 pixels at most).
    let recommended = Template::recommended(&gallery.current().expect("an analysis"));
    assert_eq!(gallery.previews.iter().map(|t| t.template).collect::<Vec<_>>(), recommended);
    assert!(gallery.previews.len() >= 3);
    for tile in &gallery.previews {
        assert!(tile.size[0].max(tile.size[1]) <= 720 && tile.size[0].min(tile.size[1]) > 100, "{:?}", tile.size);
    }
    // No engine without the running app: nothing was asked.
    assert!(gallery.engines.is_empty() && gallery.plan.is_none() && !gallery.is_directing);
    // Opening it changed nothing: every capture keeps the default look until a template is chosen.
    let session = s.editor.session.as_ref().expect("a document");
    assert!(!session.has_unexported_changes());
    assert!(session.doc.config == crate::editor::default_look().canvas, "the default look");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn other_styles_turns_the_looks_and_the_checkbox_comes_back_from_the_cache() {
    let folder = temporary_folder("styles");
    let mut s = gallery_open(&folder);
    let mut tx = Tx::default();
    super::other_styles(&mut s, &mut tx);
    let gallery = s.templates.gallery.as_ref().expect("open");
    assert_eq!(gallery.step, 1);
    assert_eq!(gallery.current().map(|a| a.wallpaper_step), Some(1));
    assert_eq!(gallery.cache.len(), 2);
    super::toggle_hides_sensitive(&mut s, &mut tx);
    super::toggle_hides_sensitive(&mut s, &mut tx);
    let gallery = s.templates.gallery.as_ref().expect("open");
    assert!(gallery.hides_sensitive);
    // The step's previews with what's sensitive hidden came back from the cache.
    assert_eq!(gallery.cache.len(), 3);
    let _ = std::fs::remove_dir_all(&folder);
}

static RECEIVED: Mutex<Vec<TemplateAnnotations>> = Mutex::new(Vec::new());

#[test]
fn applying_a_template_is_two_undo_steps_and_hands_its_words_to_annotate() {
    let folder = temporary_folder("apply");
    let mut s = gallery_open(&folder);
    s.templates.annotations_hook = Some(|_s, annotations, _tx| RECEIVED.lock().expect("lock").push(annotations));
    let mut tx = Tx::default();
    // The director's words, as a model would have written them.
    let gallery = s.templates.gallery.as_mut().expect("open");
    gallery.plan = Some(TemplatePlan { headline: Some("Sign up in seconds".to_owned()), subtitle: Some("One account, and your trial starts.".to_owned()), ..TemplatePlan::default() });
    gallery.plan_version += 1;
    let before = s.editor.session.as_ref().expect("a document").doc.clone();
    super::choose(&mut s, Template::Hero, &mut tx);
    assert!(s.templates.gallery.is_none(), "the gallery closes once applied");
    let session = s.editor.session.as_ref().expect("a document");
    assert!(session.doc != before, "the document changed");
    assert_eq!(session.doc.config.background_type, BackgroundType::Image);
    // Hero's first look is a flat color it draws: kept as a file in the backgrounds' folder.
    let BackgroundImage::File(_) = &session.doc.config.background_image else { panic!("{:?}", session.doc.config.background_image) };
    let path = session.doc.config.background_image.path().expect("a file");
    assert!(path.starts_with(&folder.to_string_lossy().to_string()) && path.ends_with(".png"), "{path}");
    assert!(std::path::Path::new(&path).exists());
    assert_eq!(session.selected, session.doc.items.first().map(|i| i.id));
    // The headline went to Annotate, in Swift's JSON.
    let received = RECEIVED.lock().expect("lock").pop().expect("the marks");
    let objects = received.document["objects"].as_array().expect("objects");
    let words = |o: &serde_json::Value| o["text"].as_str().map(|t| t.replace('\n', " "));
    assert!(objects.iter().any(|o| o["kind"] == "text" && words(o).as_deref() == Some("Sign up in seconds")), "{objects:?}");
    assert!(received.content_scale > 0.0);
    // Undo: the template, then the hidden email, then nothing.
    let mut tx = Tx::default();
    assert!(crate::editor::undo(&mut s, &mut tx));
    assert!(crate::editor::undo(&mut s, &mut tx));
    assert!(s.editor.session.as_ref().expect("a document").doc == before, "undone");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_template_closes_when_its_layer_changes() {
    let folder = temporary_folder("changed");
    let mut s = gallery_open(&folder);
    let session = s.editor.session.as_mut().expect("a document");
    let id = session.doc.items[0].id;
    session.apply(|doc, _| doc.items.retain(|i| i.id != id));
    super::load(&mut s, &mut Tx::default());
    assert!(s.templates.gallery.is_none());
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn marks_become_annotate_objects_as_swift_codes_them() {
    let title = TemplateMark::text(Rect::new(40.0, 30.0, 300.0, 60.0), MarkStyle::text(TextPreset::Title, colors::WHITE, 48.0), "Hello");
    let counter = TemplateMark::counter(Rect::new(10.0, 10.0, 32.0, 32.0), MarkStyle::default_for(MarkKind::Counter), 2);
    let pen = TemplateMark::new(MarkKind::Pen, MarkShape::Stroke(vec![[1.0, 2.0], [3.0, 4.0]]), MarkStyle::default_for(MarkKind::Pen));
    let document = annotations::document(&[title, counter, pen], [800.0, 600.0], 7);
    assert_eq!(document["canvasSize"], serde_json::json!([800.0, 600.0]));
    let objects = document["objects"].as_array().expect("objects");
    let text = &objects[0];
    assert_eq!(text["kind"], "text");
    assert_eq!(text["shape"]["box"]["_0"], serde_json::json!([[40.0, 30.0], [300.0, 60.0]]));
    assert_eq!(text["style"]["typography"]["weight"], "heavy");
    assert_eq!(text["style"]["typography"]["effect"], "shadow");
    assert_eq!(text["style"]["textPreset"], "shadow");
    assert_eq!(text["style"]["hasShadow"], false);
    assert_eq!(text["style"]["color"]["red"], 1.0);
    let id = text["id"].as_str().expect("an id");
    assert_eq!(id.len(), 36);
    assert_eq!(id.chars().nth(14), Some('4'));
    assert_eq!(objects[1]["number"], 2);
    assert_eq!(objects[1]["style"]["hasShadow"], true);
    assert_eq!(objects[2]["shape"]["stroke"]["_0"], serde_json::json!([[1.0, 2.0], [3.0, 4.0]]));
    assert_ne!(objects[0]["id"], objects[1]["id"]);
    assert!(objects.iter().all(|o| o["seed"].as_u64().is_some_and(|s| s > 0)));
}

#[test]
fn the_marks_layer_draws_every_kind() {
    let marks = vec![
        TemplateMark::new(MarkKind::Spotlight, MarkShape::Box(Rect::new(100.0, 100.0, 200.0, 120.0)), MarkStyle::default_for(MarkKind::Spotlight)),
        TemplateMark::new(MarkKind::Rectangle, MarkShape::Box(Rect::new(98.0, 98.0, 204.0, 124.0)), MarkStyle::default_for(MarkKind::Rectangle)),
        TemplateMark::text(Rect::new(40.0, 300.0, 300.0, 60.0), MarkStyle::text(TextPreset::Handwritten, colors::WHITE, 28.0), "Look here"),
    ];
    let layer = super::draw::marks(&marks, [800.0, 500.0], 0.5);
    let _ = layer;
    assert!(super::draw::is_light(colors::WHITE) && !super::draw::is_light(colors::INK));
}
