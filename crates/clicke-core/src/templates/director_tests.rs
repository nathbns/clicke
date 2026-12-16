use serde_json::json;

use super::*;
use crate::templates::analysis::ScreenshotAnalysis;
use crate::templates::palette::{LookColor, ScreenshotPalette};
use crate::templates::sheet::CaptureElement;
use crate::templates::template::{Backdrop, Frame};

fn no_names(_: &str) -> bool { false }

/// What `NLTagger` says of the test's texts.
fn names(text: &str) -> bool { text.contains("Jane Appleseed") }

fn element(role: Role, text: Option<&str>, rect: [f64; 4]) -> CaptureElement { CaptureElement::new(role, text, Rect::from_array(rect)) }

fn account() -> CaptureSheet {
    CaptureSheet::new(
        Kind::Settings,
        vec![
            element(Role::Title, Some("Account"), [0.3, 0.1, 0.15, 0.05]),
            element(Role::FieldValue, Some("jane@acme.com"), [0.4, 0.4, 0.3, 0.03]),
            element(Role::PrimaryButton, Some("Upgrade Plan"), [0.8, 0.2, 0.12, 0.04]),
            element(Role::Visual, None, [0.3, 0.6, 0.6, 0.3]),
        ],
        vec![Rect::new(0.4, 0.4, 0.3, 0.03)],
    )
}

/// The director chooses among the capture's elements, never a personal one.
#[test]
fn the_director_points_only_at_whats_shareable() {
    let points = pointable(&account());
    assert_eq!(points.iter().map(|p| p.index).collect::<Vec<_>>(), [0, 2, 3]);
    assert_eq!(points[0].label, "0: title “Account” (top center)");
    assert_eq!(points[2].label, "3: visual, a picture (bottom center)");
}

/// What it answers is checked: unknown templates and elements, personal data, long texts and
/// full stops are left out.
#[test]
fn the_plan_is_checked_against_the_capture() {
    let form = json!({
        "templates": ["sketch", "Bento", "poster", "sketch"],
        "headline": "Upgrade in one click.",
        "steps": [{"element": 2, "text": "Click Upgrade Plan."}, {"element": 1, "text": "Check jane@acme.com"}, {"element": 9, "text": "Nowhere"}],
        "notes": [{"element": "3: visual, a picture", "text": "Your usage, at a glance"}, {"element": 0, "text": "Call +1 415 555 0132"}, {"element": 2, "text": "a note far too long to be written by hand"}],
        "featured": [2, 2, 1, 3],
        "mood": "Vivid",
    });
    let sheet = account();
    let plan = TemplatePlan::checked(&form, &sheet, "test", &names);
    assert_eq!(plan.templates, [Template::Sketch, Template::Bento]);
    assert_eq!(plan.headline.as_deref(), Some("Upgrade in one click"));
    assert_eq!(plan.steps, [PlanMark { element: 2, text: "Click Upgrade Plan".into() }]);
    assert_eq!(plan.notes, [PlanMark { element: 3, text: "Your usage, at a glance".into() }]);
    assert_eq!(plan.featured, [2, 3]);
    assert_eq!(plan.mood, Some(Mood::Vivid));
    assert_eq!(plan.author, "test");
    assert_eq!(TemplatePlan::checked(&json!({"headline": "Jane Appleseed's profile"}), &sheet, "test", &names).headline, None);
    let landing = CaptureSheet::new(
        Kind::WebPage,
        vec![
            element(Role::Navigation, Some("Product"), [0.5, 0.05, 0.05, 0.02]),
            element(Role::Navigation, Some("Pricing"), [0.56, 0.05, 0.05, 0.02]),
            element(Role::Navigation, Some("Docs"), [0.62, 0.05, 0.05, 0.02]),
            element(Role::Button, Some("Sign in"), [0.7, 0.05, 0.05, 0.02]),
            element(Role::Title, Some("Ship faster with Acme"), [0.3, 0.4, 0.4, 0.06]),
        ],
        Vec::new(),
    );
    assert_eq!(TemplatePlan::checked(&json!({"headline": "Product Pricing Docs Sign in"}), &landing, "test", &no_names).headline, None);
    assert_eq!(TemplatePlan::checked(&json!({"headline": "Ship your app in minutes"}), &landing, "test", &no_names).headline.as_deref(), Some("Ship your app in minutes"));
    assert!(TemplatePlan::checked(&json!({"steps": [{"element": 0, "text": "Click the title"}]}), &sheet, "test", &no_names).steps.is_empty());
}

#[test]
fn personal_data_and_long_texts_are_left_out() {
    assert_eq!(brief(Some("  Press ^#H.  "), 8, &no_names).as_deref(), Some("Press ⌃⌘H"));
    assert_eq!(brief(Some("Wait for it..."), 8, &no_names).as_deref(), Some("Wait for it..."));
    assert_eq!(brief(Some("one two three four five"), 4, &no_names), None);
    assert!(looks_personal("sk_live_abcdef123", &no_names));
    assert!(looks_personal("Write to jane@acme.com", &no_names));
    assert!(looks_personal("Call 06 12 34 56 78", &no_names));
    assert!(!looks_personal("Ship it today", &no_names));
}

/// The director's order comes first, the templates that fit the capture after it.
#[test]
fn the_directors_order_comes_first() {
    let palette = ScreenshotPalette { accents: vec![LookColor::new(0.6, 0.5, 0.8)], is_dark: false };
    let mut analysis = ScreenshotAnalysis::new(palette, Rect::UNIT, (Rect::ZERO, Rect::ZERO), Some(account()));
    analysis.plan = Some(TemplatePlan { templates: vec![Template::Sketch, Template::Hero], featured: vec![2], ..TemplatePlan::default() });
    let templates = Template::recommended(&analysis);
    assert_eq!(templates[..2], [Template::Sketch, Template::Hero]);
    assert_eq!(templates.len(), 6);
    let mut unique = templates.clone();
    unique.dedup();
    assert_eq!(unique.len(), 6);
}

/// A terminal's commands are things to do: the director's steps on them make a guide.
#[test]
fn a_terminals_commands_make_steps() {
    let mut terminal = CaptureSheet::new(
        Kind::Code,
        vec![
            element(Role::Text, Some("~ % git clone https://github.com/acme/app.git"), [0.05, 0.1, 0.5, 0.03]),
            element(Role::Text, Some("Cloning into 'app'..."), [0.05, 0.14, 0.3, 0.03]),
            element(Role::Text, Some("~ % npm run dev"), [0.05, 0.3, 0.2, 0.03]),
        ],
        Vec::new(),
    );
    terminal.is_dark = true;
    let form = json!({"steps": [{"element": 0, "text": "Clone the repo"}, {"element": 2, "text": "Start the server"}]});
    let plan = TemplatePlan::checked(&form, &terminal, "test", &no_names);
    assert_eq!(plan.steps.len(), 2);
    let palette = ScreenshotPalette { accents: vec![LookColor::new(0.3, 0.5, 0.8)], is_dark: true };
    let mut analysis = ScreenshotAnalysis::new(palette, Rect::new(0.0, 0.0, 0.6, 0.7), (Rect::ZERO, Rect::ZERO), Some(terminal));
    analysis.plan = Some(plan);
    let templates = Template::recommended(&analysis);
    assert!(templates.contains(&Template::Guide));
    // Most of the capture isn't a detail to enlarge, nor an empty half a card.
    assert!(!templates.contains(&Template::Zoom));
    assert!(!templates.contains(&Template::Duo));
}

/// The tiles aren't all the same glass frame on the same wallpaper, and "Other Styles" changes
/// each one.
#[test]
fn the_tiles_are_dressed_differently() {
    let firsts: Vec<_> = Template::ALL.iter().map(|t| t.look(0)).collect();
    assert!(firsts.iter().filter(|l| l.frame == Frame::Glass).count() <= 4);
    assert!(firsts.iter().filter(|l| l.uses_wallpaper()).count() <= 5);
    let mut backdrops: Vec<Backdrop> = firsts.iter().map(|l| l.backdrop).collect();
    backdrops.sort_by_key(|b| *b as u8);
    backdrops.dedup();
    assert!(backdrops.len() >= 3);
    for template in Template::ALL {
        assert_ne!(template.look(1), template.look(0), "{template:?}");
    }
    assert_eq!(Template::Studio.look(-1), *Template::Studio.looks().last().unwrap());
}

#[test]
fn the_prompt_describes_the_capture() {
    let sheet = account();
    assert_eq!(
        describe(&sheet),
        "Screenshot: settings, light.\nElements (number: role “words” (place)):\n0: title “Account” (top center)\n2: primaryButton “Upgrade Plan” (top right)\n3: visual, a picture (bottom center)"
    );
    let previous = TemplatePlan { headline: Some("Upgrade now".into()), mood: Some(Mood::Dark), ..TemplatePlan::default() };
    assert_eq!(
        other_ideas(&[Template::Hero, Template::Focus, Template::Zoom, Template::Duo], Some(&previous)),
        "\n\nOther ideas than last time: don't start with hero, focus, zoom; write another headline than “Upgrade now”, in another tone, and other notes; choose another mood than dark."
    );
    assert_eq!(other_ideas(&[], None), "\n\nOther ideas than last time: write other words.");
    let text = instructions("French", true, true);
    assert!(text.starts_with("You are the art director of Clické, a screenshot app. A person wants to share a screenshot (a post on X, a tutorial, a launch). You see it, and the elements read on it. Decide how to present it, and write the few words it needs.\n\nTemplates:\n- guide: numbered steps"));
    assert!(text.contains("- studio: centered, plain and quiet\n\n- templates: the 6 that suit this screenshot best, the best first. Vary them.\n- headline: 2 to 6 words"));
    assert!(text.ends_with("Write every text in French. Never write personal data (emails, phone numbers, card numbers, keys, names of people)."));
    let words_only = instructions("English", false, false);
    assert!(words_only.contains("You get the elements read on it. Write the few words that present it.\n\n- headline:"));
    assert!(!words_only.contains("Templates:"));
    assert_eq!(language_name("fr-FR"), "French");
    assert_eq!(language_name("en"), "English");
}

#[test]
fn the_schemas_offer_only_the_choices() {
    let schema = plan_schema(&[0, 2, 3]);
    assert_eq!(schema["properties"]["featured"]["items"]["enum"], json!([0, 2, 3]));
    assert_eq!(schema["properties"]["templates"]["items"]["enum"][0], "guide");
    assert_eq!(schema["required"].as_array().unwrap().len(), 7);
    let apple = apple_schema(&["0: title “Account” (top center)".to_owned()], "English");
    assert_eq!(apple["root"]["properties"].as_array().unwrap().len(), 6);
    assert_eq!(apple["dependencies"][1]["anyOf"][0], "0: title “Account” (top center)");
    // Without elements: only the words and the mood.
    assert_eq!(apple_schema(&[], "English")["root"]["properties"].as_array().unwrap().len(), 3);
}

/// Answers as the services send them (recorded shapes, no network).
#[test]
fn answers_are_read_from_each_service() {
    let claude = json!({
        "id": "msg_01", "type": "message", "role": "assistant", "model": "claude-haiku-5-5",
        "content": [{"type": "tool_use", "id": "toolu_01", "name": "present", "input": {"templates": ["hero"], "headline": "Upgrade in one click", "mood": "dark"}}],
        "stop_reason": "tool_use", "usage": {"input_tokens": 1200, "output_tokens": 80},
    });
    let form = claude_form(&claude).unwrap();
    let plan = TemplatePlan::checked(&form, &account(), "Claude", &no_names);
    assert_eq!(plan.templates, [Template::Hero]);
    assert_eq!(plan.mood, Some(Mood::Dark));
    assert!(claude_form(&json!({"content": [{"type": "text", "text": "No."}]})).is_none());
    // Ollama's message and Apple's content are the form as JSON text.
    let ollama = r#" {"templates":["studio"],"headline":"Quiet and clear","subtitle":"","steps":[],"notes":[],"featured":["2"],"mood":"calm"} "#;
    let plan = TemplatePlan::checked(&form_of(ollama).unwrap(), &account(), "Ollama (gemma4)", &no_names);
    assert_eq!(plan.featured, [2]);
    assert_eq!(plan.subtitle, None);
    assert!(form_of("Sorry, I can't").is_none());
    assert!(form_of("[1, 2]").is_none());
}
