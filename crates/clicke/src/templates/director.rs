//! The gallery's art director (`TemplateGalleryView.direct`): who can come up with ideas on
//! this Mac, the one chosen (`TemplatesDirector`), and asking it off the UI thread, its
//! progress and its errors shown in the gallery.

use std::sync::Arc;

use clicke_ai::apple::AppleIntelligence;
use clicke_ai::claude::{self, Claude};
use clicke_ai::ollama::{self, Ollama, OllamaModel};
use clicke_ai::{Engine, Failure, Model, SystemTransport};
use clicke_core::templates::Template;
use clicke_core::templates::director::language_name;
use rune::Tx;

use super::{load, run, target, visible_pixels};
use crate::app::Clicke;
use crate::i18n::tr_pro;

/// The engine the user chose in the "Ideas" picker (Swift's `@AppStorage` key).
pub const ENGINE_KEY: &str = "TemplatesDirector";

/// Who comes up with ideas here: Apple Intelligence when this Mac has it, Ollama when it runs
/// (its best model), Claude when the user gave a key. Looked up once, when the gallery opens
/// (blocking: Ollama answers at once when it runs, 2 s at most when it doesn't).
pub fn available_engines() -> (Vec<Engine>, Option<OllamaModel>) {
    let model = ollama::models(&SystemTransport).into_iter().next();
    let mut engines = Vec::new();
    if clicke_ai::apple::availability().is_ok() {
        engines.push(Engine::Apple);
    }
    if model.is_some() {
        engines.push(Engine::Ollama);
    }
    if claude::stored_key(&clicke_mac::prefs::domain()).is_some() {
        engines.push(Engine::Claude);
    }
    (engines, model)
}

/// The engine asked: the one chosen, else the first there is.
pub fn chosen(engines: &[Engine]) -> Option<Engine> {
    let saved = clicke_mac::prefs::string(ENGINE_KEY).unwrap_or_else(|| Engine::Apple.raw().to_owned());
    engines.iter().copied().find(|e| e.raw() == saved).or_else(|| engines.first().copied())
}

/// An engine's name in the picker.
pub fn name(engine: Engine, model: Option<&OllamaModel>) -> String {
    match engine {
        Engine::Apple => "Apple Intelligence".to_owned(),
        Engine::Ollama => model.map_or_else(|| "Ollama".to_owned(), |m| format!("Ollama ({})", m.name)),
        Engine::Claude => "Claude".to_owned(),
    }
}

/// The language the texts are written in: the app's.
fn language() -> &'static str { language_name(if crate::i18n::uses_french() { "fr" } else { "en" }) }

/// Asks the director for ideas (others than `avoiding`), then shows them.
pub fn direct(s: &mut Clicke, avoiding: Vec<Template>, tx: &mut Tx) {
    let Some(image) = target(s).map(visible_pixels) else { return };
    let Some(gallery) = &mut s.templates.gallery else { return };
    let Some(engine) = chosen(&gallery.engines) else { return };
    let Some(sheet) = gallery.analysis.as_ref().and_then(|a| a.sheet.clone()) else { return };
    gallery.is_directing = true;
    gallery.director_error = None;
    let previous = if avoiding.is_empty() { None } else { gallery.plan.clone() };
    let ollama_model = gallery.ollama_model.clone();
    let source = gallery.source;
    let work = move || {
        let transport: Arc<dyn clicke_ai::Transport> = Arc::new(SystemTransport);
        let model: Box<dyn Model> = match engine {
            Engine::Apple => Box::new(AppleIntelligence),
            Engine::Ollama => match ollama_model {
                Some(model) => Box::new(Ollama { model, transport }),
                None => return Err(Failure::OllamaNotRunning),
            },
            Engine::Claude => match claude::stored_key(&clicke_mac::prefs::domain()) {
                Some(key) => Box::new(Claude { key, model: claude::MODEL.to_owned(), transport }),
                None => return Err(Failure::ClaudeNoKey),
            },
        };
        let names = |text: &str| !clicke_mac::natural_language::personal_names(text).is_empty();
        clicke_ai::director::direct(model.as_ref(), &sheet, Some(&image), &avoiding, previous.as_ref(), language(), &names)
    };
    run(s, "clicke-templates-director", work, move |s, result, tx| {
        let Some(gallery) = &mut s.templates.gallery else { return };
        if gallery.source != source {
            return;
        }
        gallery.is_directing = false;
        match result {
            Ok(plan) => {
                gallery.plan = Some(plan);
                gallery.plan_version += 1;
            }
            Err(failure) => gallery.director_error = Some(tr_pro(failure.message())),
        }
        if gallery.applying.is_none() {
            load(s, tx);
        }
    }, tx);
}
