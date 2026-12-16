//! Headless scenes of Redact, on a made-up account page full of fake personal details:
//! `clicke --scene studio-redact --snap OUT.png`. Searches run in place (headless runs have no
//! background work), with the detectors of this Mac.

use clicke_core::document::modes::ModeId;
use clicke_core::image::Bitmap;
use clicke_core::redact::{RedactionFill, RedactionStyle};
use clicke_core::redact::model::HitTarget;
use rune::Tx;

use super::{Zoom, edit, find_sensitive_information, select_region, session_mut, zoom};
use crate::app::Clicke;
use crate::editor::modes::{self, Start};

pub const SCENES: &[(&str, fn(&mut Clicke))] = &[
    // Just started: how to begin.
    ("studio-redact", |s| {
        start(s);
    }),
    // What Find Sensitive Information found, one email shown again, an area drawn by hand.
    ("studio-redact-found", found),
    // Reading the text.
    ("studio-redact-finding", |s| {
        start(s);
        if let Some(session) = session_mut(s) {
            session.editor.begin_detection();
        }
    }),
    // Each style, drawn by hand: pixelated, blurred, white and gray fills (the last selected).
    ("studio-redact-styles", styles),
    // Zoomed in on a selected solid area.
    ("studio-redact-zoomed", |s| {
        found(s);
        let mut tx = Tx::default();
        let Some(id) = s.redact.session.as_ref().and_then(|x| x.editor.regions().iter().find(|r| r.style == RedactionStyle::Solid).map(|r| r.id)) else { return };
        select_region(s, id, &mut tx);
        zoom(s, &mut tx, Zoom::To(2.0));
        select_region(s, id, &mut tx);
    }),
];

/// A settings page of a made-up account: a name, an email address, a phone number, a test card
/// number, an IBAN, a key and a server address, none of them real. 2 px per point.
pub fn demo_image() -> Option<Bitmap> {
    let lines: [(&str, f64, f64, f64); 12] = [
        ("Account", 96.0, 70.0, 72.0),
        ("Profile", 96.0, 210.0, 40.0),
        ("Name: Paul Durand", 96.0, 290.0, 34.0),
        ("Email: paul.durand@example.com", 96.0, 350.0, 34.0),
        ("Backup: p.durand.backup@example.org", 96.0, 410.0, 34.0),
        ("Phone: +33 6 12 34 56 78", 96.0, 470.0, 34.0),
        ("Billing", 96.0, 590.0, 40.0),
        ("Card: 4111 1111 1111 1111", 96.0, 670.0, 34.0),
        ("IBAN: FR76 3000 6000 0112 3456 7890 189", 96.0, 730.0, 34.0),
        ("Developer", 96.0, 850.0, 40.0),
        ("API key: sk_live_51HxQ2bL9vKtR7mWzP4cD8", 96.0, 930.0, 34.0),
        ("Server: 192.168.1.24", 96.0, 990.0, 34.0),
    ];
    let image = clicke_mac::text_image::render((1800, 1120), &lines)?;
    Bitmap::new(image.width, image.height, 2.0, image.rgba)
}

/// The Studio on the demo image, in Redact.
fn start(s: &mut Clicke) {
    let Some(image) = demo_image() else { return };
    let mut tx = Tx::default();
    crate::editor::open_image(s, image, &mut tx);
    s.editor.is_open = true;
    if let Some(session) = &mut s.editor.session {
        session.selected = session.doc.top_item().map(|i| i.id);
        session.mark_exported();
    }
    modes::select(s, ModeId::REDACT, Start::default(), &mut tx);
}

fn found(s: &mut Clicke) {
    start(s);
    let mut tx = Tx::default();
    find_sensitive_information(s, &mut tx);
    let Some(session) = session_mut(s) else { return };
    // The second email address shown again: outlined in orange.
    let emails: Vec<u64> = session.editor.finding_groups().into_iter().filter(|g| g.findings.len() > 1).flat_map(|g| g.findings.into_iter().map(|f| f.id)).collect();
    if let Some(kind) = session.editor.finding_groups().into_iter().find(|g| g.findings.len() > 1).map(|g| g.kind) {
        session.expanded.push(kind);
    }
    if let Some(&second) = emails.get(1) {
        edit(s, &mut tx, |e| e.set_hidden(false, &[second]));
    }
    // An area drawn by hand over the heading, selected.
    edit(s, &mut tx, |e| {
        e.begin_interaction(HitTarget::Image, [180.0, 100.0], 8.0);
        e.update_interaction([640.0, 190.0]);
        e.end_interaction();
    });
}

fn styles(s: &mut Clicke) {
    start(s);
    let mut tx = Tx::default();
    let areas: [(RedactionStyle, Option<RedactionFill>, [f64; 4]); 4] = [
        (RedactionStyle::Pixelate, None, [180.0, 340.0, 900.0, 400.0]),
        (RedactionStyle::Blur, None, [180.0, 400.0, 900.0, 460.0]),
        (RedactionStyle::Solid, Some(RedactionFill::White), [150.0, 660.0, 700.0, 720.0]),
        (RedactionStyle::Solid, Some(RedactionFill::Gray), [150.0, 920.0, 900.0, 980.0]),
    ];
    for (style, fill, [x0, y0, x1, y1]) in areas {
        edit(s, &mut tx, |e| {
            e.select(None);
            e.set_style(style);
            if let Some(fill) = fill {
                e.set_fill(fill);
            }
            e.begin_interaction(HitTarget::Image, [x0, y0], 8.0);
            e.update_interaction([x1, y1]);
            e.end_interaction();
        });
    }
}
