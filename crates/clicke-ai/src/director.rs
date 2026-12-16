//! The art director's request to a model (`TemplateDirector.appleIntelligence`, `.ollama`,
//! `.claude`): what each engine is told and shown, and its answer checked into a plan.
//!
//! - Apple Intelligence gets only the words: the small model always picks the templates in the
//!   order it's given them, so they come from what the capture is (and turn with Other Ideas).
//! - Ollama sees the capture when its model can (896 pixels), and orders the templates.
//! - Claude sees the capture (1280 pixels) and orders the templates.

use clicke_core::image::Bitmap;
use clicke_core::templates::director::{NameCheck, TemplatePlan, apple_schema, instructions, plan_schema, pointable, prompt};
use clicke_core::templates::{CaptureSheet, Template};

use crate::{Ask, Engine, Failure, Model, jpeg};

/// What `model` is asked about `sheet` (`image`: the capture, for a model that sees it), in
/// `language` (English names it: "French"). `avoiding`: Other Ideas, the templates shown first
/// last time, and the `previous` plan.
pub fn ask(engine: Engine, sees_images: bool, sheet: &CaptureSheet, image: Option<&Bitmap>, avoiding: &[Template], previous: Option<&TemplatePlan>, language: &str) -> Ask {
    let temperature = if avoiding.is_empty() { 0.4 } else { 0.9 };
    let ids: Vec<usize> = pointable(sheet).into_iter().map(|p| p.index).collect();
    match engine {
        Engine::Apple => {
            let labels: Vec<String> = pointable(sheet).into_iter().map(|p| p.label).collect();
            Ask {
                instructions: instructions(language, false, false),
                prompt: prompt(sheet, avoiding, previous, false),
                schema: apple_schema(&labels, language),
                image: None,
                temperature: Some(temperature),
            }
        }
        Engine::Ollama => Ask {
            instructions: instructions(language, sees_images, true),
            prompt: prompt(sheet, avoiding, previous, true),
            schema: plan_schema(&ids),
            image: if sees_images { image.and_then(|i| jpeg(i, 896)) } else { None },
            temperature: Some(temperature),
        },
        Engine::Claude => Ask {
            instructions: instructions(language, true, true),
            prompt: prompt(sheet, avoiding, previous, true),
            schema: plan_schema(&ids),
            image: image.and_then(|i| jpeg(i, 1280)),
            temperature: None,
        },
    }
}

/// Asks `model` to direct `sheet`'s templates, and checks its answer (`names`: whether a text
/// names a person). Blocks for as long as the model thinks.
pub fn direct(model: &dyn Model, sheet: &CaptureSheet, image: Option<&Bitmap>, avoiding: &[Template], previous: Option<&TemplatePlan>, language: &str, names: NameCheck) -> Result<TemplatePlan, Failure> {
    let engine = model.engine();
    let ask = ask(engine, model.sees_images(), sheet, image, avoiding, previous, language);
    let form = model.fill(&ask)?;
    let mut plan = TemplatePlan::checked(&form, sheet, &model.author(), names);
    // Claude orders the templates itself: what it was told to avoid isn't kept (as in Swift).
    if engine != Engine::Claude {
        plan.avoided = avoiding.to_vec();
    }
    Ok(plan)
}
