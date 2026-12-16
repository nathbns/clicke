//! Headless scenes of the gallery (`--scene templates…`): a demo capture (drawn here, never a
//! real screen) opened in the Studio, the gallery over it with the real renders of each
//! template. No model is asked: the director's ideas are written here.

use clicke_ai::Engine;
use clicke_core::image::Bitmap;
use clicke_core::templates::director::Mood;
use clicke_core::templates::{Template, TemplatePlan};
use rune::Tx;

use crate::app::Clicke;

/// The gallery's scenes (the type `AppSpec::scenes` takes).
#[allow(clippy::type_complexity)]
pub const SCENES: &[(&str, fn(&mut Clicke))] = &[
    ("templates", |s| gallery(s, false)),
    ("templates-ideas", |s| gallery(s, true)),
    ("templates-loading", loading),
    ("templates-toolbar", toolbar),
];

/// The demo capture: a sign-up form (a title, its fields, an email, a blue button).
pub fn demo_capture() -> Option<Bitmap> {
    let french = crate::i18n::uses_french();
    let words: [&str; 7] = if french {
        ["Créez votre compte", "Commencez l’essai gratuit. Aucune carte bancaire requise.", "Adresse e-mail", "jane.appleseed@example.com", "Mot de passe", "••••••••••", "Créer le compte"]
    } else {
        ["Create your account", "Start your free trial. No credit card required.", "Email address", "jane.appleseed@example.com", "Password", "••••••••••", "Create Account"]
    };
    let image = clicke_mac::text_image::render(
        (1280, 800),
        &[
            (words[0], 120.0, 110.0, 56.0),
            (words[1], 120.0, 200.0, 26.0),
            (words[2], 120.0, 300.0, 22.0),
            (words[3], 140.0, 352.0, 24.0),
            (words[4], 120.0, 440.0, 22.0),
            (words[5], 140.0, 492.0, 24.0),
            (words[6], 160.0, 607.0, 24.0),
        ],
    )?;
    let original = image.rgba.to_vec();
    let mut rgba = original.clone();
    let width = image.width as usize;
    // The fields' boxes, then the button: the text keeps its place, the background its color.
    let mut paint = |rect: [usize; 4], background: [u8; 3], ink: [u8; 3]| {
        for y in rect[1]..rect[1] + rect[3] {
            for x in rect[0]..rect[0] + rect[2] {
                let o = (y * width + x) * 4;
                let t = original[o] as f64 / 255.0;
                for c in 0..3 {
                    rgba[o + c] = (background[c] as f64 * t + ink[c] as f64 * (1.0 - t)).round() as u8;
                }
            }
        }
    };
    paint([0, 0, 1280, 800], [246, 247, 250], [20, 22, 28]);
    paint([120, 340, 620, 60], [255, 255, 255], [20, 22, 28]);
    paint([120, 480, 620, 60], [255, 255, 255], [20, 22, 28]);
    paint([120, 590, 300, 64], [10, 110, 245], [255, 255, 255]);
    paint([860, 120, 300, 560], [226, 236, 252], [20, 22, 28]);
    Bitmap::new(image.width, image.height, 2.0, rgba)
}

/// The Studio with the demo capture, the gallery open over it.
fn gallery(s: &mut Clicke, ideas: bool) {
    let Some(capture) = demo_capture() else { return };
    let mut tx = Tx::default();
    crate::editor::open_image(s, capture, &mut tx);
    super::open(s, &mut tx);
    if !ideas {
        return;
    }
    // The director's ideas, as a model would write them, and two engines to choose from.
    let french = crate::i18n::uses_french();
    let Some(gallery) = &mut s.templates.gallery else { return };
    gallery.engines = vec![Engine::Apple, Engine::Claude];
    gallery.plan = Some(TemplatePlan {
        templates: vec![Template::Hero, Template::Focus, Template::Studio],
        headline: Some(if french { "Inscrivez-vous en un clic" } else { "Sign up in seconds" }.to_owned()),
        subtitle: Some(if french { "Un compte, et l’essai commence." } else { "One account, and your trial starts." }.to_owned()),
        mood: Some(Mood::Vivid),
        author: "Apple Intelligence".to_owned(),
        ..TemplatePlan::default()
    });
    gallery.plan_version += 1;
    super::load(s, &mut tx);
}

/// The gallery while it reads the capture.
fn loading(s: &mut Clicke) {
    gallery(s, false);
    if let Some(gallery) = &mut s.templates.gallery {
        gallery.previews.clear();
        gallery.is_loading = true;
    }
}

/// The Studio's toolbar with the Templates button (the gallery closed).
fn toolbar(s: &mut Clicke) {
    let Some(capture) = demo_capture() else { return };
    crate::editor::open_image(s, capture, &mut Tx::default());
}
