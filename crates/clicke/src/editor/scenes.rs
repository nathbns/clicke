//! Headless scenes of the Studio (`--scene <name>`): demo documents covering every frame and
//! background type, drawn from generated images (never a real screen).

use std::sync::Arc;

use clicke_core::color::Rgba;
use clicke_core::document::{Document, LayerCrop, LayerImage, Session};
use clicke_core::image::Bitmap;
use clicke_core::style::{BackgroundImage, BackgroundType, GlassStyle, GradientFill, GradientStyle, Mockup, WindowAppearance};

use clicke_core::document::crop::CropAspect;
use clicke_core::document::modes::ModeId;
use rune::Tx;

use super::inspector::Page;
use crate::onboarding::tour::Step;
use super::{assets, default_look, modes, set_session};
use crate::app::Clicke;

/// Headless scenes of the primary window (the type `AppSpec::scenes` takes).
#[allow(clippy::type_complexity)]
pub const SCENES: &[(&str, fn(&mut Clicke))] = &[
    ("editor", |s| open(s, "editor")),
    ("editor-empty", |s| open(s, "editor-empty")),
    ("glass-frosted", |s| open(s, "glass-frosted")),
    ("glass-clear", |s| open(s, "glass-clear")),
    ("glass-transparent", |s| open(s, "glass-transparent")),
    ("border", |s| open(s, "border")),
    ("window-light", |s| open(s, "window-light")),
    ("window-dark", |s| open(s, "window-dark")),
    ("effects", |s| open(s, "effects")),
    ("layers", |s| open(s, "layers")),
    ("preset", |s| open(s, "preset")),
    // The Studio: each inspector page, each mode, the tour.
    ("studio-frame", |s| studio(s, "glass-frosted", Page::Frame)),
    ("studio-layers", |s| studio(s, "layers", Page::Frame)),
    ("studio-no-selection", |s| studio(s, "editor", Page::Frame)),
    ("studio-canvas", |s| studio(s, "preset", Page::Canvas)),
    ("studio-color", |s| studio(s, "border", Page::Background)),
    ("studio-gradient", |s| studio(s, "window-dark", Page::Background)),
    ("studio-generated", |s| studio(s, "effects", Page::Background)),
    ("studio-transparent", |s| studio(s, "glass-transparent", Page::Background)),
    ("studio-crop", studio_crop),
    ("studio-text", studio_text),
    ("studio-tour", |s| studio_tour(s, Step::Modes)),
    ("studio-tour-inspector", |s| studio_tour(s, Step::Inspector)),
    ("studio-tour-export", |s| studio_tour(s, Step::Export)),
    // The website's films: the Studio on the images listed in $CLICKE_SCENE_IMAGES.
    ("site", site),
];

/// Makes a scene's document (`None`: no document open).
pub type MakeDocument = fn() -> Option<Session>;

/// The scenes' documents.
pub const DOCUMENTS: &[(&str, MakeDocument)] = &[
    ("editor", || Some(demo(vec![demo_image(720, 450, 2.0, 0)], |_| {}))),
    ("editor-empty", || None),
    ("glass-frosted", glass_frosted),
    ("glass-clear", glass_clear),
    ("glass-transparent", glass_transparent),
    ("border", border),
    ("window-light", window_light),
    ("window-dark", window_dark),
    ("effects", effects),
    ("layers", layers),
    ("preset", preset),
];

fn open(s: &mut Clicke, name: &str) {
    let session = DOCUMENTS.iter().find(|(n, _)| *n == name).and_then(|(_, make)| make());
    s.editor.is_open = session.is_some();
    set_session(s, session, 1_765_700_000_000);
}

/// A document with the Studio's inspector on `page`, the front layer selected (except for the
/// "editor" document).
fn studio(s: &mut Clicke, name: &str, page: Page) {
    open(s, name);
    s.editor.studio.inspector.page = Some(page);
    if name != "editor"
        && let Some(session) = &mut s.editor.session
        && session.selected.is_none()
    {
        session.selected = session.doc.top_item().map(|i| i.id);
    }
}

/// Crop mode, the frame dragged in from the corners, at 16:9.
fn studio_crop(s: &mut Clicke) {
    studio(s, "border", Page::Background);
    let mut tx = Tx::default();
    let id = s.editor.session.as_ref().and_then(|x| x.selected);
    modes::select(s, ModeId::CROP, modes::Start { item_id: id, restarts: false }, &mut tx);
    if let Some(crop) = s.editor.session.as_mut().and_then(|x| x.crop.as_mut()) {
        crop.set_aspect(CropAspect::SixteenNine);
        let [w, h] = crop.image_pixel_size;
        crop.pixel_rect = clicke_core::document::crop::fit(16.0 / 9.0, [w * 0.08, h * 0.12, w * 0.7, h * 0.7]);
    }
}

/// Select Text on an image of text, read by Vision.
fn studio_text(s: &mut Clicke) {
    let Some(image) = clicke_mac::text_image::render(
        (900, 520),
        &[
            ("Release notes", 48.0, 40.0, 40.0),
            ("Select text in the image to copy it.", 48.0, 120.0, 28.0),
            ("Details at https://clicke.app/help", 48.0, 180.0, 28.0),
            ("Questions: hello@clicke.app", 48.0, 240.0, 28.0),
            ("Version 3.0 — December 2026", 48.0, 330.0, 24.0),
        ],
    ) else {
        return open(s, "editor");
    };
    let session = demo(vec![image], |doc| doc.select_gradient(clicke_core::style::gradient_presets()[2].fill.clone()));
    set_session(s, Some(session), 1_765_700_000_000);
    s.editor.is_open = true;
    let mut tx = Tx::default();
    modes::select(s, ModeId::TEXT, modes::Start::default(), &mut tx);
}

/// The Studio on the images listed in `CLICKE_SCENE_IMAGES` (paths split by `:`), opened as
/// captures are (default look); the demo image without them. The website's films start here.
fn site(s: &mut Clicke) {
    let paths = std::env::var("CLICKE_SCENE_IMAGES").unwrap_or_default();
    let mut images: Vec<Bitmap> = paths
        .split(':')
        .filter(|p| !p.is_empty())
        .filter_map(|p| clicke_mac::import::load_file(std::path::Path::new(p)).ok())
        .collect();
    if images.is_empty() {
        images.push(demo_image(720, 450, 2.0, 0));
    }
    set_session(s, Some(demo(images, |_| {})), 1_765_700_000_000);
    s.editor.is_open = true;
}

/// The editor's tour at `step`, after the welcome guide's first capture.
fn studio_tour(s: &mut Clicke, step: Step) {
    s.onboarding.waiting_for_first_capture = true;
    let mut tx = Tx::default();
    crate::onboarding::take_first_capture(s, demo_image(720, 450, 2.0, 0), &mut tx);
    s.onboarding.tour.step = Some(step);
}

/// A document made of demo images, opened as a capture is (default look), then `edit`ed.
pub fn demo(images: Vec<Bitmap>, edit: impl FnOnce(&mut Document)) -> Session {
    let images: Vec<Arc<LayerImage>> = images.into_iter().map(|b| Arc::new(LayerImage::new(b))).collect();
    assets::make_previews(images.clone(), None);
    let mut session = Session::new(&default_look(), images);
    edit(&mut session.doc);
    session.selected = None;
    session.mark_exported();
    session
}

fn glass_frosted() -> Option<Session> {
    Some(demo(vec![demo_image(720, 450, 2.0, 1)], |doc| {
        doc.select_wallpaper(BackgroundImage::Generated("aurora".into()));
        for item in &mut doc.items {
            item.style.mockup = Mockup::Glass;
            item.style.glass = GlassStyle::Frosted;
            item.style.frame_width = 18.0;
        }
    }))
}

fn glass_clear() -> Option<Session> {
    Some(demo(vec![demo_image(720, 450, 2.0, 2)], |doc| {
        doc.select_gradient(GradientFill { style: GradientStyle::Linear, colors: ["ff7e5f", "feb47b", "6a82fb"].map(Rgba::hex).to_vec(), angle: 135.0 });
        for item in &mut doc.items {
            item.style.mockup = Mockup::Glass;
            item.style.glass = GlassStyle::Clear;
            item.style.frame_width = 22.0;
            item.rotation = -4.0;
        }
    }))
}

fn glass_transparent() -> Option<Session> {
    Some(demo(vec![demo_image(720, 450, 2.0, 3)], |doc| {
        doc.config.background_type = BackgroundType::Transparent;
        for item in &mut doc.items {
            item.style.mockup = Mockup::Glass;
            item.style.frame_width = 16.0;
        }
    }))
}

fn border() -> Option<Session> {
    Some(demo(vec![demo_image(640, 400, 2.0, 4)], |doc| {
        doc.select_background_color(Rgba::hex("1f4e5f"));
        for item in &mut doc.items {
            item.style.mockup = Mockup::Border;
            item.style.frame_width = 14.0;
            item.style.border_color = Rgba::hex("f5f0e6");
            item.rotation = 6.0;
        }
    }))
}

fn window_light() -> Option<Session> {
    Some(demo(vec![demo_image(720, 450, 2.0, 5)], |doc| {
        doc.select_gradient(GradientFill { style: GradientStyle::Radial, colors: ["fdfbfb", "a1c4fd"].map(Rgba::hex).to_vec(), angle: 0.0 });
        for item in &mut doc.items {
            item.style.mockup = Mockup::Window;
            item.style.window_appearance = WindowAppearance::Light;
            item.style.corner_radius = 12.0;
            item.rotation_y = 18.0;
            item.rotation_x = 8.0;
        }
    }))
}

fn window_dark() -> Option<Session> {
    Some(demo(vec![demo_image(720, 450, 2.0, 6)], |doc| {
        doc.select_gradient(GradientFill { style: GradientStyle::Angular, colors: ["f953c6", "b91d73", "4a00e0"].map(Rgba::hex).to_vec(), angle: 0.0 });
        for item in &mut doc.items {
            item.style.mockup = Mockup::Window;
            item.style.window_appearance = WindowAppearance::Dark;
            item.style.corner_radius = 12.0;
        }
    }))
}

fn effects() -> Option<Session> {
    Some(demo(vec![demo_image(720, 450, 2.0, 7)], |doc| {
        doc.select_wallpaper(BackgroundImage::Generated("sunset".into()));
        doc.config.effects.blur = 18.0;
        doc.config.effects.grain = 70.0;
        doc.config.effects.saturation = 150.0;
        doc.config.effects.brightness = 110.0;
    }))
}

fn layers() -> Option<Session> {
    let mut session = demo(vec![demo_image(720, 450, 2.0, 0), demo_image(480, 600, 2.0, 5), demo_image(500, 320, 1.0, 2)], |doc| {
        let ids: Vec<u64> = doc.items.iter().map(|i| i.id).collect();
        if let Some(item) = doc.item_mut(ids[1]) {
            item.offset = [260.0, 40.0];
            item.scale = 70.0;
            item.rotation = 8.0;
            item.crop = LayerCrop::from_unit_rect([0.1, 0.1, 0.8, 0.6]);
        }
        if let Some(item) = doc.item_mut(ids[2]) {
            item.offset = [-260.0, 120.0];
            item.style.mockup = Mockup::Window;
        }
    });
    session.selected = session.doc.items.get(1).map(|i| i.id);
    Some(session)
}

fn preset() -> Option<Session> {
    Some(demo(vec![demo_image(720, 450, 2.0, 1)], |doc| {
        doc.config.canvas_preset_id = Some("Twitter.Post".into());
        doc.select_wallpaper(BackgroundImage::Generated("ocean".into()));
    }))
}

/// A made-up app window (`points` large at `scale`): a toolbar, a sidebar and colored cards,
/// tinted by `variant`.
pub fn demo_image(width: u32, height: u32, scale: f64, variant: usize) -> Bitmap {
    let accents = ["4f7cff", "ff6b5a", "2fbf71", "f5a623", "9b59ff", "00b3c7", "ff4f9a", "6c7a89"];
    let accent = Rgba::hex(accents[variant % accents.len()]).to_u8();
    let (w, h) = ((width as f64 * scale) as u32, (height as f64 * scale) as u32);
    let s = scale;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let inside = |x: f64, y: f64, r: [f64; 4], radius: f64| -> bool {
        let (cx, cy) = (x.clamp(r[0] + radius, r[0] + r[2] - radius), y.clamp(r[1] + radius, r[1] + r[3] - radius));
        x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3] && (x - cx).hypot(y - cy) <= radius
    };
    let cards: Vec<[f64; 4]> = (0..6)
        .map(|i| {
            let (col, row) = ((i % 3) as f64, (i / 3) as f64);
            let cw = (width as f64 - 200.0 - 4.0 * 16.0) / 3.0;
            [200.0 + 16.0 + col * (cw + 16.0), 72.0 + row * 150.0, cw, 134.0]
        })
        .collect();
    for py in 0..h {
        for px in 0..w {
            let (x, y) = (px as f64 / s, py as f64 / s);
            let mut c = [246u8, 246, 248, 255];
            if y < 52.0 {
                c = [236, 236, 240, 255];
                if inside(x, y, [200.0 + 16.0, 14.0, 220.0, 24.0], 12.0) {
                    c = [255, 255, 255, 255];
                }
            } else if x < 200.0 {
                c = [232, 233, 238, 255];
                for i in 0..6 {
                    let row = [14.0, 70.0 + i as f64 * 34.0, 160.0 - (i % 3) as f64 * 24.0, 14.0];
                    if inside(x, y, row, 7.0) {
                        c = if i == 1 { [accent[0], accent[1], accent[2], 255] } else { [200, 202, 210, 255] };
                    }
                }
            }
            for (i, card) in cards.iter().enumerate() {
                if inside(x, y, *card, 12.0) {
                    c = [255, 255, 255, 255];
                    let header = [card[0], card[1], card[2], 64.0];
                    if y < card[1] + 64.0 && inside(x, y, header, 12.0) {
                        let t = (i as f64 * 0.13 + (x - card[0]) / card[2] * 0.3).min(1.0);
                        c = [
                            (accent[0] as f64 * (1.0 - t) + 255.0 * t) as u8,
                            (accent[1] as f64 * (1.0 - t) + 255.0 * t) as u8,
                            (accent[2] as f64 * (1.0 - t) + 255.0 * t) as u8,
                            255,
                        ];
                    }
                    for line in 0..2 {
                        let bar = [card[0] + 14.0, card[1] + 80.0 + line as f64 * 20.0, card[2] * (0.7 - line as f64 * 0.25), 10.0];
                        if inside(x, y, bar, 5.0) {
                            c = [214, 216, 224, 255];
                        }
                    }
                }
            }
            let at = ((py * w + px) * 4) as usize;
            rgba[at..at + 4].copy_from_slice(&c);
        }
    }
    Bitmap::new(w, h, scale, rgba).expect("demo image size")
}
