//! Redact's inspector, on one page (`RedactionInspectorView.swift`): Find Sensitive
//! Information and what it found (to hide or show by kind or one by one), the style of the
//! areas, the list of marked areas, and Done.
//!
//! Not ported: the locked hint of a paid detector ("Learn More…"): the paid app has every
//! feature once it's unlocked.

use clicke_core::document::choices::SliderUnit;
use clicke_core::document::modes::ModeId;
use clicke_core::redact::model::{FindingGroup, RedactionEditor, Title};
use clicke_core::redact::{RedactionFill, RedactionRegion, RedactionStyle};
use rune::{Cx, El, Tx, col, el, icon, row, text};
use rune_kit::{ControlSize, Spinner, Switch};

use super::{Session, edit, find_sensitive_information, glyphs, select_region, session_mut, status_message};
use crate::app::Clicke;
use crate::editor::inspector::controls::{self as c, BODY, CALLOUT, Ink, Segment};
use crate::editor::inspector::mode_page;
use crate::editor::modes::{self, Start};
use crate::i18n::{tr, trf};

pub fn view(s: &Clicke, cx: &mut Cx<Clicke>) -> El {
    let ink = Ink::new(cx);
    let Some(session) = &s.redact.session else { return el() };
    let editor = &session.editor;
    let enabled = editor.can_edit() && !editor.is_applying();
    let mut sections = vec![find_section(session, &ink, enabled), style_section(editor, &ink, enabled), areas_section(editor, &ink, enabled)];
    if !enabled {
        sections = sections.into_iter().map(|section| section.opacity(0.6).inert()).collect();
    }
    let mut footnote = row().key("redact-footnote").gap(12.0).items_center().shrink();
    if editor.is_applying() {
        footnote = footnote.child(Spinner::new().size(14.0).color(ink.secondary).build(&ink.k).label(tr("Applying")));
    }
    let message = if editor.regions().is_empty() { "Nothing is hidden yet." } else { "The marked areas are hidden when you leave Redact." };
    footnote = footnote.child(text(tr(message)).font(CALLOUT).color(ink.secondary).wrap().shrink());
    let done = c::prominent(&ink, "redact-done", "Done", !editor.is_applying(), Some("Hide the marked areas and go back to Style"), |s, tx| {
        modes::select(s, ModeId::STYLE, Start::default(), tx);
    });
    mode_page(&ink, "redact-inspector", sections, Some(footnote), done)
}

// MARK: - Find

/// Find Sensitive Information, its progress or result, and what it found by kind.
fn find_section(session: &Session, ink: &Ink, enabled: bool) -> El {
    let editor = &session.editor;
    let find = c::button(
        ink,
        "redact-find",
        "Find Sensitive Information",
        Some(&crate::editor::glyphs::TEXT_VIEWFINDER),
        enabled && !editor.is_detecting(),
        Some("Find and hide email addresses, phone numbers, card numbers, keys, and other sensitive information. Text is recognized on this Mac."),
        find_sensitive_information,
    )
    .w_full();
    let summary = match editor.status() {
        _ if editor.is_detecting() => row()
            .gap(8.0)
            .items_center()
            .role("status")
            .label(tr("Finding sensitive information"))
            .child(Spinner::new().size(14.0).color(ink.secondary).build(&ink.k))
            .child(text(tr("Reading the text…")).font(CALLOUT).color(ink.secondary).a11y_hidden()),
        Some(status) if status.is_detection_result() || status == clicke_core::redact::model::RedactionStatus::DetectionFailed => {
            let (glyph, color) = if status.is_error() {
                (&crate::settings::glyphs::TRIANGLE_FILL, ink.k.c.warning.icon)
            } else {
                (&crate::settings::glyphs::CHECK_CIRCLE_FILL, ink.k.c.success.icon)
            };
            row()
                .gap(8.0)
                .items_start()
                .child(el().pt(1.0).child(icon(glyph, 14.0).color(color)))
                .child(text(status_message(status)).font(CALLOUT).color(ink.label).wrap().shrink())
        }
        _ => row().child(
            text(tr("Email addresses, phone numbers, card numbers, keys, and links with secrets. The text is read on this Mac.")).font(CALLOUT).color(ink.secondary).wrap().shrink(),
        ),
    };
    let mut rows = vec![col().key("find").w_full().gap(10.0).pb(6.0).child(find).child(summary.key("summary").w_full())];
    for group in editor.finding_groups() {
        rows.extend(group_rows(session, &group, ink));
    }
    c::section(ink, "redact-find-section", Some(c::header(ink, "Sensitive Information", None)), rows, None)
}

/// How far a finding's row is indented: past the disclosure and the kind's glyph, under the
/// kind's name.
const DETAIL_INDENT: f32 = 16.0 + 8.0 + 15.0 + 8.0;

/// The findings of one kind: a switch that hides or shows them all, and each one when there
/// are several (behind a disclosure). Pointing at one outlines it on the image.
fn group_rows(session: &Session, group: &FindingGroup, ink: &Ink) -> Vec<El> {
    let editor = &session.editor;
    let kind = group.kind;
    let ids: Vec<u64> = group.findings.iter().map(|f| f.id).collect();
    let total = ids.len();
    let hidden = ids.iter().filter(|id| editor.is_hidden(**id)).count();
    let summary = match hidden {
        _ if total == 1 => tr(if hidden == 1 { "Hidden" } else { "Not hidden" }),
        h if h == total => trf("All %lld hidden", &[&total]),
        0 => tr("None hidden"),
        h => trf("%lld of %lld hidden", &[&h, &total]),
    };
    let all_hidden = hidden == total;
    let toggle_ids = ids.clone();
    let switch = Switch::new(all_hidden)
        .label(tr(kind.group_name()))
        .hide_label()
        .control_size(ControlSize::Small)
        .on_toggle_tx(move |s: &mut Clicke, tx: &mut Tx| {
            let ids = toggle_ids.clone();
            edit(s, tx, |e| e.set_hidden(!all_hidden, &ids));
        })
        .build(&ink.k);
    let expanded = session.expanded.contains(&kind);
    let mut leading = row().gap(8.0).items_center().shrink();
    if total <= 1 {
        // The disclosure's room, so the kinds' glyphs line up.
        leading = leading.child(el().key("disclosure-room").size(16.0, 16.0));
    } else {
        leading = leading.child(
            el().key("disclosure")
                .size(16.0, 16.0)
                .items_center()
                .justify_center()
                .role("button")
                .label(tr(kind.group_name()))
                .expanded(expanded)
                .on_press(move |s: &mut Clicke, _tx: &mut Tx| {
                    if let Some(session) = session_mut(s) {
                        if let Some(i) = session.expanded.iter().position(|k| *k == kind) {
                            session.expanded.remove(i);
                        } else {
                            session.expanded.push(kind);
                        }
                    }
                })
                .child(icon(&crate::settings::glyphs::CHEVRON_DOWN, 11.0).color(ink.secondary).rotate(if expanded { 0.0 } else { -std::f32::consts::FRAC_PI_2 })),
        );
    }
    leading = leading.child(icon(glyphs::sf(kind.symbol_name()), 15.0).color(ink.secondary)).child(
        col().gap(2.0)
            .shrink()
            .child(text(tr(kind.group_name())).font(BODY).color(ink.label).wrap())
            .child(text(summary).font(CALLOUT).color(ink.secondary).wrap()),
    );
    let mut group_row = row().key(format!("group-{}", kind.raw_value())).w_full().min_h(36.0).gap(10.0).items_center().justify_between().help(tr("Hide or show these items")).child(leading).child(switch);
    if total == 1 {
        group_row = group_row.on_hover_change(move |s: &mut Clicke, inside: bool, _tx: &mut Tx| highlight(s, ids[0], inside));
    }
    let mut rows = vec![group_row];
    if total > 1 && expanded {
        for finding in &group.findings {
            let id = finding.id;
            let on = editor.is_hidden(id);
            let title = title_text(editor.finding_title(finding));
            let switch = Switch::new(on)
                .label(title.clone())
                .hide_label()
                .control_size(ControlSize::Small)
                .on_toggle_tx(move |s: &mut Clicke, tx: &mut Tx| edit(s, tx, |e| e.set_hidden(!on, &[id])))
                .build(&ink.k);
            rows.push(
                row()
                    .key(format!("finding-{id}"))
                    .w_full()
                    .min_h(28.0)
                    .pl(DETAIL_INDENT)
                    .gap(10.0)
                    .items_center()
                    .justify_between()
                    .help(tr("Hide this item"))
                    .on_hover_change(move |s: &mut Clicke, inside: bool, _tx: &mut Tx| highlight(s, id, inside))
                    .child(text(title).font(BODY).color(ink.label).truncate().shrink())
                    .child(switch),
            );
        }
    }
    rows
}

/// Points a region or a finding out on the image while the pointer is over its row.
fn highlight(s: &mut Clicke, id: u64, inside: bool) {
    let Some(session) = session_mut(s) else { return };
    let editor = &mut session.editor;
    if inside {
        editor.highlighted = Some(id);
    } else if editor.highlighted == Some(id) {
        editor.highlighted = None;
    }
}

// MARK: - Style

/// Pixelate, Blur or Solid, with the strength or the color: for the selected area, or for the
/// next ones when none is selected.
fn style_section(editor: &RedactionEditor, ink: &Ink, enabled: bool) -> El {
    let settings = editor.settings();
    let styles = RedactionStyle::ALL.into_iter().map(|style| Segment::title(tr(style.title()))).collect();
    let selected = RedactionStyle::ALL.iter().position(|s| *s == settings.style);
    let mut rows = vec![c::segmented(ink, "redact-style", "Style", styles, selected, true, 28.0, enabled, |s, i, tx| {
        edit(s, tx, |e| e.set_style(RedactionStyle::ALL[i]));
    })
    .mt(4.0)];
    if settings.style.uses_strength() {
        rows.push(
            c::slider(ink, "redact-strength", "Strength", settings.strength, (0.0, 1.0), None, SliderUnit::Fraction, None, enabled, |s, value, done, tx| {
                edit(s, tx, |e| {
                    e.begin_change();
                    e.set_strength(value);
                    if done {
                        e.end_change();
                    }
                });
            })
            .help(tr("How strongly the area is obscured")),
        );
    } else {
        let fills = RedactionFill::ALL.into_iter().map(|fill| Segment::title(tr(fill.title()))).collect();
        let selected = RedactionFill::ALL.iter().position(|f| *f == settings.fill);
        let picker = c::segmented(ink, "redact-fill", "Color", fills, selected, false, 26.0, enabled, |s, i, tx| {
            edit(s, tx, |e| e.set_fill(RedactionFill::ALL[i]));
        });
        rows.push(c::labeled(ink, "redact-color", "Color", picker).help(tr("Fill color")));
    }
    rows.push(
        row()
            .key("redact-style-note")
            .w_full()
            .gap(8.0)
            .items_start()
            .py(4.0)
            .child(el().pt(1.0).child(icon(&glyphs::INFO_CIRCLE, 14.0).color(ink.secondary)))
            .child(text(tr("Blurred or pixelated text can sometimes be recovered. For passwords and keys, use Solid.")).font(CALLOUT).color(ink.secondary).wrap().shrink()),
    );
    let detail = tr(if editor.selected_id().is_none() { "New areas" } else { "Selected area" });
    c::section(ink, "redact-style-section", Some(c::header(ink, "Style", Some(detail))), rows, None)
}

// MARK: - Areas

/// Every marked area (found or drawn), to select or remove, and Clear All.
fn areas_section(editor: &RedactionEditor, ink: &Ink, enabled: bool) -> El {
    let regions = editor.regions();
    let mut rows = Vec::new();
    if regions.is_empty() {
        rows.push(c::note(ink, "redact-areas-empty", tr("Drag over the image to hide an area. Marked areas are listed here.")));
    } else {
        for region in regions {
            rows.push(area_row(editor, region, ink));
        }
        let clear = c::button(ink, "redact-clear-all", "Clear All", None, enabled, Some("Remove all marked areas"), |s, tx| edit(s, tx, RedactionEditor::clear_all));
        rows.push(row().key("redact-clear-row").w_full().justify_end().py(4.0).child(clear.label(tr("Clear All"))));
    }
    let detail = (!regions.is_empty()).then(|| regions.len().to_string());
    c::section(ink, "redact-areas-section", Some(c::header(ink, "Marked Areas", detail)), rows, None)
}

/// One marked area: what it hides and how, selected on click, outlined on the image while
/// pointed at, with Remove.
fn area_row(editor: &RedactionEditor, region: &RedactionRegion, ink: &Ink) -> El {
    let id = region.id;
    let selected = editor.selected_id() == Some(id);
    let pointed = editor.highlighted == Some(id);
    let glyph = editor.finding(id).map_or(&glyphs::RECTANGLE_DASHED, |f| glyphs::sf(f.kind.symbol_name()));
    let title = title_text(editor.region_title(id));
    let remove = rune_kit::Button::new(crate::i18n::tr("Remove"))
        .variant(if selected || pointed { rune_kit::ButtonVariant::Ghost } else { rune_kit::ButtonVariant::GhostMuted })
        .control_size(ControlSize::Regular)
        .icon(&rune_theme_opencode::icons::TRASH)
        .help(tr("Remove this area (the image keeps showing what it covers)"))
        .on_press(move |s: &mut Clicke, tx: &mut Tx| edit(s, tx, |e| e.delete(id)))
        .build(&ink.k)
        .key("remove");
    let mut r = row()
        .key(format!("area-{id}"))
        .w_full()
        .min_h(40.0)
        .px(6.0)
        .mx(-6.0)
        .py(2.0)
        .gap(10.0)
        .radius(c::RADIUS)
        .items_center()
        .role("button")
        .checked(selected)
        .label(title.clone())
        .on_press(move |s: &mut Clicke, tx: &mut Tx| select_region(s, id, tx))
        .on_hover_change(move |s: &mut Clicke, inside: bool, _tx: &mut Tx| highlight(s, id, inside))
        .child(el().w(24.0).items_center().child(icon(glyph, 17.0).color(if selected { ink.label } else { ink.secondary })))
        .child(
            col().gap(2.0)
                .grow(1.0)
                .shrink()
                .child(text(title).font(BODY).color(ink.label).truncate())
                .child(text(style_description(region)).font(CALLOUT).color(ink.secondary).truncate()),
        )
        .child(remove);
    if selected {
        r = r.fill(ink.tile_hover).border(1.0, ink.border_strong);
    } else if pointed {
        r = r.fill(ink.hover);
    }
    r
}

/// "Pixelated", "Black fill"…
fn style_description(region: &RedactionRegion) -> String {
    tr(match region.style {
        RedactionStyle::Pixelate => "Pixelated",
        RedactionStyle::Blur => "Blurred",
        RedactionStyle::Solid => match region.fill {
            RedactionFill::Black => "Black fill",
            RedactionFill::White => "White fill",
            RedactionFill::Gray => "Gray fill",
        },
    })
}

/// How lists name an area: "Email address", "Email address 2", "Area 1"…
pub(super) fn title_text(title: Title) -> String {
    match title {
        Title::Item { kind, number: None } => tr(kind.item_name()),
        Title::Item { kind, number: Some(n) } => trf("%@ %lld", &[&tr(kind.item_name()), &n]),
        Title::Area(n) => trf("Area %lld", &[&n]),
    }
}
