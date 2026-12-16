//! Settings ▸ General ▸ Advanced ▸ the privacy options (`ProPrivacySettingsView.swift`): Smart
//! Redaction's detectors, the identity to hide, and the custom rules with their editor.
//!
//! Not ported: the locked section ("Finding faces, names, addresses and QR codes is included
//! with Clické Pro…"): the paid app has every feature once it's unlocked.

use clicke_core::privacy::{CustomRedactionRule, RuleMatcher};
use rune::{El, Tx, col, el, row, text};
use rune_kit::{Button, ControlSize, Switch, TextInput};

use super::{display_name, problem, summary};
use crate::app::Clicke;
use crate::i18n::tr_pro;
use crate::settings::form::{self, BODY, Paint, SUBTITLE};

/// The three sections, in the order of the Swift pane.
pub fn sections(s: &Clicke, p: &Paint) -> Vec<El> { vec![detectors_section(s, p), identity_section(s, p), rules_section(s, p)] }

fn detectors_section(s: &Clicke, p: &Paint) -> El {
    let settings = &s.privacy.settings;
    let rows = vec![
        form::toggle_row(p, "privacy-faces", &tr_pro("Faces"), None, settings.detects_faces, true, |s, _| {
            s.privacy.set_settings(|x| x.detects_faces = !x.detects_faces);
        }),
        form::toggle_row(p, "privacy-addresses", &tr_pro("Postal addresses and phone numbers"), None, settings.detects_addresses_and_phones, true, |s, _| {
            s.privacy.set_settings(|x| x.detects_addresses_and_phones = !x.detects_addresses_and_phones);
        }),
        form::toggle_row(p, "privacy-codes", &tr_pro("QR codes and barcodes"), None, settings.detects_codes, true, |s, _| {
            s.privacy.set_settings(|x| x.detects_codes = !x.detects_codes);
        }),
        form::toggle_row(
            p,
            "privacy-names",
            &tr_pro("People’s names"),
            Some(tr_pro("Less precise on app interfaces: check the results.")),
            settings.detects_person_names,
            true,
            |s, _| s.privacy.set_settings(|x| x.detects_person_names = !x.detects_person_names),
        ),
    ];
    let footer = form::footnote(p, "privacy-detectors-footer", tr_pro("Email addresses, phone numbers, card numbers, IBANs, keys and tokens are always found. Everything is checked on this Mac.")).w_full();
    form::section(p, "privacy-detectors", Some(tr_pro("Smart Redaction")), rows, Some(footer))
}

fn identity_section(s: &Clicke, p: &Paint) -> El {
    let privacy = &s.privacy;
    let hides = privacy.settings.hides_identity;
    let summary = Some(privacy.identity_summary().to_string()).filter(|x| !x.is_empty());
    let toggle = form::toggle_row(p, "privacy-identity", &tr_pro("Hide my identity"), summary, hides, true, |s, _| {
        s.privacy.set_settings(|x| x.hides_identity = !x.hides_identity);
    });
    let field = TextInput::new(&privacy.identity_field)
        .label(tr_pro("Also hide"))
        .placeholder(tr_pro("Email addresses, usernames…"))
        .width(Some(240.0))
        .disabled(!hides)
        .on_edit(|s: &mut Clicke| &mut s.privacy.identity_field)
        .on_change(|s: &mut Clicke, _tx: &mut Tx| s.privacy.identity_field_changed())
        .build(&p.k)
        .key("field");
    let mut also = form::row_el(p, "privacy-also-hide", &tr_pro("Also hide"), None, field);
    if !hides {
        also = also.opacity(0.45);
    }
    let footer = form::footnote(p, "privacy-identity-footer", tr_pro("Separate words with commas. In folder paths, only your account name is hidden.")).w_full();
    form::section(p, "privacy-identity-section", Some(tr_pro("Identity")), vec![toggle, also], Some(footer))
}

fn rules_section(s: &Clicke, p: &Paint) -> El {
    let privacy = &s.privacy;
    let mut rows = Vec::new();
    if privacy.rules.is_empty() && privacy.unreadable.is_empty() {
        rows.push(form::note_row(p, "privacy-no-rules", text(tr_pro("No custom rules.")).font(BODY).color(p.secondary)));
    }
    for rule in &privacy.rules {
        rows.push(rule_row(p, rule, privacy.selected_rule.as_deref() == Some(rule.id.as_str())));
    }
    for (index, rule) in privacy.unreadable.iter().enumerate() {
        rows.push(unreadable_row(p, index, rule.name.as_deref()));
    }
    if let Some(rule) = privacy.selected() {
        rows.extend(rule_editor(s, p, rule));
    }
    let add = Button::new(tr_pro("Add Rule")).icon(&crate::redact::glyphs::PLUS).control_size(ControlSize::Small).on_press(|s: &mut Clicke, _tx: &mut Tx| s.privacy.add_rule()).build(&p.k).key("privacy-add-rule");
    let remove = Button::new(tr_pro("Remove Rule"))
        .icon(&crate::redact::glyphs::MINUS)
        .control_size(ControlSize::Small)
        .disabled(privacy.selected_rule.is_none())
        .on_press(|s: &mut Clicke, _tx: &mut Tx| s.privacy.remove_selected_rule())
        .build(&p.k)
        .key("privacy-remove-rule");
    rows.push(row().key("privacy-rule-buttons").w_full().min_h(44.0).px(14.0).py(10.0).gap(8.0).center_y().child(add).child(remove));
    let footer = form::footnote(p, "privacy-rules-footer", tr_pro("Rules run on text recognized on this Mac. Words ignore case and accents.")).w_full();
    form::section(p, "privacy-rules", Some(tr_pro("Custom Rules")), rows, Some(footer))
}

/// A rule in the list: on/off, name, what it matches, and a warning if its pattern can't be
/// used. A click selects it for editing.
fn rule_row(p: &Paint, rule: &CustomRedactionRule, selected: bool) -> El {
    let name = display_name(Some(&rule.name));
    let id = rule.id.clone();
    let toggle_id = id.clone();
    let switch = Switch::new(rule.is_enabled)
        .label(name.clone())
        .hide_label()
        .control_size(ControlSize::Small)
        .on_toggle_tx(move |s: &mut Clicke, _tx: &mut Tx| s.privacy.update_rule(&toggle_id, |r| r.is_enabled = !r.is_enabled))
        .build(&p.k);
    let mut r = row()
        .key(format!("rule-{id}"))
        .w_full()
        .min_h(48.0)
        .px(14.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .role("button")
        .checked(selected)
        .label(name.clone())
        .on_press(move |s: &mut Clicke, _tx: &mut Tx| s.privacy.select_rule(Some(id.clone())))
        .child(switch)
        .child(
            col().gap(2.0)
                .grow(1.0)
                .shrink()
                .child(text(name).font(BODY).color(p.label).truncate())
                .child(text(summary(rule)).font(SUBTITLE).color(p.secondary).truncate()),
        );
    if let Some(problem) = problem(rule) {
        r = r.child(el().help(problem.clone()).label(problem).child(form::warning_glyph(p, 14.0)));
    }
    if selected { r.fill(p.selected) } else { r.hover(p.hover) }
}

/// A stored rule that can't be read, with a button to remove it.
fn unreadable_row(p: &Paint, index: usize, name: Option<&str>) -> El {
    let remove = form::small_button(p, "remove", &tr_pro("Remove"), move |s, _tx| s.privacy.remove_unreadable(index));
    let labels = row()
        .gap(8.0)
        .items_start()
        .shrink()
        .child(el().pt(1.5).child(form::warning_glyph(p, 14.0)))
        .child(
            col().gap(2.0)
                .shrink()
                .child(text(display_name(name)).font(BODY).color(p.label).wrap())
                .child(text(tr_pro("This rule can’t be read. Remove it, then add it again.")).font(SUBTITLE).color(p.secondary).wrap()),
        );
    row().key(format!("unreadable-{index}")).w_full().min_h(48.0).px(14.0).py(10.0).gap(16.0).center_y().justify_between().child(labels).child(remove)
}

/// The selected rule: its name, what it matches (words or a regular expression) and the words
/// or the pattern.
fn rule_editor(s: &Clicke, p: &Paint, rule: &CustomRedactionRule) -> Vec<El> {
    let privacy = &s.privacy;
    let name = TextInput::new(&privacy.rule_name)
        .label(tr_pro("Name"))
        .width(Some(240.0))
        .on_edit(|s: &mut Clicke| &mut s.privacy.rule_name)
        .on_change(|s: &mut Clicke, _tx: &mut Tx| s.privacy.rule_fields_changed())
        .build(&p.k)
        .key("field");
    let is_regex = matches!(rule.matcher, RuleMatcher::Regex(_));
    let options = vec![("words".to_string(), tr_pro("Words")), ("regex".to_string(), tr_pro("Regular expression"))];
    let picker = form::popup(p, "privacy-rule-kind-popup", options, if is_regex { "regex" } else { "words" }, true, |s, id, _tx| {
        s.privacy.set_selected_matches_regex(id == "regex");
    });
    let mut rows = vec![form::row_el(p, "privacy-rule-name", &tr_pro("Name"), None, name), form::row_el(p, "privacy-rule-kind", &tr_pro("Match"), None, picker)];
    if is_regex {
        let pattern = TextInput::new(&privacy.rule_pattern)
            .label(tr_pro("Pattern"))
            .placeholder(r"\bJIRA-\d{3,6}\b")
            .text_style(form::MONO)
            .width(Some(240.0))
            .invalid(problem(rule).is_some())
            .on_edit(|s: &mut Clicke| &mut s.privacy.rule_pattern)
            .on_change(|s: &mut Clicke, _tx: &mut Tx| s.privacy.rule_fields_changed())
            .build(&p.k)
            .key("field");
        rows.push(form::row_el(p, "privacy-rule-pattern", &tr_pro("Pattern"), None, pattern));
        if let Some(problem) = problem(rule) {
            rows.push(form::note_row(p, "privacy-rule-problem", form::warning_line(p, "line", problem)));
        }
    } else {
        let words = TextInput::new(&privacy.rule_words)
            .label(tr_pro("Words"))
            .placeholder(tr_pro("Acme, Globex, Initech"))
            .width(Some(240.0))
            .on_edit(|s: &mut Clicke| &mut s.privacy.rule_words)
            .on_change(|s: &mut Clicke, _tx: &mut Tx| s.privacy.rule_fields_changed())
            .build(&p.k)
            .key("field");
        rows.push(form::row_el(p, "privacy-rule-words", &tr_pro("Words"), None, words));
    }
    rows
}
