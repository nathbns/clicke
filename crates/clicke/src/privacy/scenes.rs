//! Headless scenes of the privacy options. Settings ▸ General scrolls before they show, so
//! they're shown in a window of their own, as tall as they are and as wide as Settings:
//! `clicke --scene settings-privacy --window privacy-preview --snap OUT.png`.

use clicke_core::privacy::{CustomRedactionRule, RuleMatcher, UnreadableRedactionRule};
use rune::{Cx, El, SharedWindowSpec, col};

use super::Privacy;
use crate::app::Clicke;
use crate::settings::form::{self, Paint};

const KEY: &str = "privacy-preview";

pub const SCENES: &[(&str, fn(&mut Clicke))] = &[
    // As a new user finds them.
    ("settings-privacy", |s| open(s, false)),
    // Rules: one selected with a pattern that can't be used, one that can't be read.
    ("settings-privacy-rules", |s| open(s, true)),
];

fn open(s: &mut Clicke, rules: bool) {
    let mut privacy = Privacy::in_memory(clicke_core::privacy::MemoryPrivacyStore::new());
    // Made up, so a snapshot shows no one's identity.
    let _ = privacy.identity_summary.set(super::and_list(&["Paul Durand".into(), "paul".into(), "Paul’s MacBook Pro".into()]));
    if rules {
        privacy.set_settings(|x| x.identity_terms = vec!["paul.durand@example.com".into(), "@pdurand".into()]);
        privacy.identity_field = rune::TextEdit::new("paul.durand@example.com, @pdurand".to_string());
        privacy.rules = vec![
            CustomRedactionRule::new("Clients", RuleMatcher::Words(vec!["Acme".into(), "Globex".into(), "Initech".into()])),
            CustomRedactionRule::new("Tickets", RuleMatcher::Regex(r"(a+)+JIRA-\d+".into())),
        ];
        privacy.unreadable = vec![UnreadableRedactionRule { name: Some("Old rule".into()), json: b"{}".to_vec() }];
        let id = privacy.rules[1].id.clone();
        privacy.select_rule(Some(id));
    }
    s.privacy = privacy;
    rune::scene_window(SharedWindowSpec::new(KEY, "Privacy".to_string(), (crate::settings::PANE_WIDTH, if rules { 1000.0 } else { 720.0 }), view));
}

fn view(s: &Clicke, cx: &mut Cx<Clicke>) -> El {
    let p = Paint::new(cx);
    col().key("privacy-preview").w(crate::settings::PANE_WIDTH).h_full().fill(p.window).child(form::form(super::settings_sections(s, &p)))
}
