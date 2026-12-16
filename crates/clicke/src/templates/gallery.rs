//! The gallery (`TemplateGalleryView`, `TemplateTile`): a sheet over the Studio with the
//! capture composed with each template it suits, three across; a click applies one. Under them:
//! "Hide sensitive details", "Other Styles", "Other Ideas", who's coming up with ideas, Cancel.
//! And the toolbar's Templates button that opens it.

use clicke_ai::Engine;
use clicke_core::templates::Template;
use rune::{Color, Cx, El, Icon, SurfaceFit, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, Checkbox, ControlSize, Spinner};

use super::{Gallery, director};
use crate::app::Clicke;
use crate::editor::glyphs;
use crate::editor::inspector::controls::{BODY, CALLOUT, Ink, divider};
use crate::editor::studio::crossfade;
use crate::i18n::{format_specifiers, tr_pro};
use crate::settings::form;
use crate::ui;

/// The sheet's size (`frame(width: 1060, height: 680)`), smaller in a smaller window.
const SIZE: [f32; 2] = [1060.0, 680.0];
const PADDING: f32 = 20.0;
const COLUMNS: usize = 3;
const COLUMN_SPACING: f32 = 18.0;
const ROW_SPACING: f32 = 22.0;
/// A tile's picture: as wide as its column, 170 to 190 points high.
const PICTURE_HEIGHT: [f32; 2] = [170.0, 190.0];

static RECTANGLE_3_GROUP: Icon = Icon {
    name: "templates-rectangle-3-group",
    view: 16.0,
    body: r#"<path d="M2.5 2.5H7V13.5H2.5V2.5ZM9.5 2.5H13.5V6.75H9.5V2.5ZM9.5 9.25H13.5V13.5H9.5V9.25Z" stroke-linejoin="round" stroke="currentColor" fill="none"/>"#,
};
static PAINTPALETTE: Icon = Icon {
    name: "templates-paintpalette",
    view: 16.0,
    body: r#"<path d="M8 1.8C4.4 1.8 1.6 4.5 1.6 7.9c0 3.4 2.8 6.3 6.1 6.3.9 0 1.4-.6 1.4-1.3 0-.4-.2-.7-.4-1-.2-.3-.4-.6-.4-1 0-.7.6-1.3 1.3-1.3h1.6c2 0 3.2-1.4 3.2-3.3C14.4 4 11.6 1.8 8 1.8z" stroke="currentColor" fill="none" stroke-linejoin="round"/><circle cx="4.7" cy="7.7" r="1" fill="currentColor"/><circle cx="6.6" cy="4.8" r="1" fill="currentColor"/><circle cx="10.1" cy="4.9" r="1" fill="currentColor"/>"#,
};

// MARK: - Toolbar

/// The toolbar's Templates button (glyph and title), before the export group.
pub fn toolbar_button(ink: &Ink, enabled: bool) -> El {
    let mut b = Button::new(tr_pro("Templates"))
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Large)
        .icon(&RECTANGLE_3_GROUP)
        .help(tr_pro("Ready-made compositions of your image"))
        .disabled(!enabled);
    if enabled {
        b = b.on_press(super::open);
    }
    b.build(&ink.k).key("studio-templates")
}

// MARK: - The sheet

/// The gallery over the Studio, while it's open.
pub fn view(s: &Clicke, cx: &mut Cx<Clicke>, ink: &Ink) -> Option<El> {
    let gallery = s.templates.gallery.as_ref()?;
    // Another document or other pixels: what it shows no longer applies.
    if super::target_changed(s) {
        return None;
    }
    let (window_w, window_h) = cx.window_size();
    let size = [SIZE[0].min(window_w - 40.0).max(400.0), SIZE[1].min(window_h - 40.0).max(300.0)];
    let kit = ui::kit(cx);
    let paint = form::Paint::new(cx);
    let header = col()
        .key("templates-header")
        .w_full()
        .px(PADDING)
        .pt(18.0)
        .pb(14.0)
        .gap(4.0)
        .child(text(tr_pro("Templates")).font(TextStyle::new(15.0, 600.0)).color(ink.label).role("heading"))
        .child(text(tr_pro("Pick a composition for your image. Everything stays editable afterwards.")).font(CALLOUT).color(ink.secondary));
    let content = if gallery.is_loading {
        el().key("templates-loading").w_full().grow(1.0).items_center().justify_center().child(Spinner::new().size(24.0).color(ink.secondary).build(&kit))
    } else {
        grid(gallery, ink, &kit, ink.accent, size[0] - 2.0 * PADDING)
    };
    let panel = col()
        .key("templates-sheet")
        .size(size[0], size[1])
        .fill(ink.section)
        .radius(10.0)
        .clip_rounded(10.0)
        .border(1.0, ink.border)
        .role("dialog")
        .label(tr_pro("Templates"))
        .modal_tx(false, |s: &mut Clicke, _tx: &mut Tx| super::close(s))
        .child(header)
        .child(divider(ink).key("templates-header-edge"))
        .child(col().key("templates-body").w_full().grow(1.0).shrink().px(PADDING).py(20.0).child(content))
        .child(divider(ink).key("templates-controls-edge"))
        .child(controls(gallery, ink, &kit, &paint));
    let panel = kit.elevate(panel, &kit.elevation.overlay);
    Some(
        el().key("templates-gallery")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(kit.c.scrim)
            .items_center()
            .justify_center()
            .transition_motion(crossfade(), crossfade())
            .child(panel),
    )
}

/// The tiles, three across.
fn grid(gallery: &Gallery, ink: &Ink, kit: &rune_kit::Kit, accent: Color, width: f32) -> El {
    let column = ((width - COLUMN_SPACING * (COLUMNS as f32 - 1.0)) / COLUMNS as f32).floor();
    let mut rows = col().key("templates-grid").w_full().grow(1.0).shrink().gap(ROW_SPACING).clip_rounded(0.0);
    for (r, chunk) in gallery.previews.chunks(COLUMNS).enumerate() {
        // The row's pictures share their height, so the names line up.
        let height = chunk.iter().map(|t| picture_height(t, column)).fold(PICTURE_HEIGHT[0], f32::max);
        let mut line = row().key(format!("row-{r}")).gap(COLUMN_SPACING).items_start();
        for tile in chunk {
            line = line.child(tile_view(tile, gallery.applying == Some(tile.template), gallery.applying.is_none(), ink, kit, accent, [column, height]));
        }
        rows = rows.child(line);
    }
    rows
}

/// A tile (`TemplateTile`): the composition, its name; the accent edge on hover.
/// A tile's picture height: its image's at the column's width, 170 to 190 points.
fn picture_height(tile: &super::Tile, width: f32) -> f32 {
    let [w, h] = [tile.size[0].max(1) as f32, tile.size[1].max(1) as f32];
    (width * h / w).clamp(PICTURE_HEIGHT[0], PICTURE_HEIGHT[1])
}

fn tile_view(tile: &super::Tile, is_applying: bool, enabled: bool, ink: &Ink, kit: &rune_kit::Kit, accent: Color, [width, height]: [f32; 2]) -> El {
    let template = tile.template;
    let mut picture = el()
        .key("picture")
        .size(width, height)
        .radius(8.0)
        .clip_rounded(8.0)
        .fill(ink.tile)
        .child(el().key("image").absolute(0.0, 0.0).size(width, height).pixels_fit(&tile.pixels, SurfaceFit::Fit))
        .child(el().key("edge").absolute(0.0, 0.0).size(width, height).radius(8.0).border(1.0, ink.border).group_opacity(1.0, 0.0))
        .child(el().key("hover-edge").absolute(0.0, 0.0).size(width, height).radius(8.0).border(1.5, accent).group_opacity(0.0, 1.0));
    if is_applying {
        picture = picture.child(el().key("applying").absolute(0.0, 0.0).size(width, height).items_center().justify_center().child(Spinner::new().size(20.0).color(Color::WHITE).build(kit)));
    }
    let title = template_title(template);
    let mut t = col()
        .key(format!("tile-{}", template.raw()))
        .w(width)
        .gap(8.0)
        .items_center()
        .role("button")
        .label(title.clone())
        .help(tr_pro("Use this template"))
        .hover_group_pointer()
        .group_motion(rune::Curve::tween(0.15, rune::Easing::EASE_OUT), rune::Curve::tween(0.15, rune::Easing::EASE_OUT))
        .child(picture)
        .child(text(title).key("title").font(BODY).color(ink.secondary).group_color(ink.label).nowrap());
    if enabled {
        t = t.cursor(rune::Cursor::Pointer).on_press(move |s: &mut Clicke, tx: &mut Tx| super::choose(s, template, tx));
    }
    t
}

/// A template's name, as the Pro table translates it ("Hero": "À la une").
pub fn template_title(template: Template) -> String { tr_pro(template.title()) }

/// The bar under the tiles.
fn controls(gallery: &Gallery, ink: &Ink, kit: &rune_kit::Kit, paint: &form::Paint) -> El {
    let busy = gallery.is_busy();
    let mut bar = row().key("templates-controls").w_full().px(PADDING).py(12.0).gap(12.0).items_center().fill(ui::tone::window_bg(ink.dark));
    let count = gallery.sensitive_count();
    if count > 0 {
        let label = format_specifiers(&tr_pro("Hide sensitive details (%lld)"), &[&count]);
        let mut checkbox = Checkbox::new(gallery.hides_sensitive).label(label);
        if !busy {
            checkbox = checkbox.on_toggle_tx(super::toggle_hides_sensitive);
        }
        let checkbox = checkbox.build(kit).key("templates-hide-sensitive");
        bar = bar.child(if busy { checkbox.opacity(0.45) } else { checkbox });
    }
    bar = bar.child(button(kit, "templates-other-styles", &tr_pro("Other Styles"), &PAINTPALETTE, !busy, super::other_styles));
    if !gallery.engines.is_empty() {
        bar = bar.child(button(kit, "templates-other-ideas", &tr_pro("Other Ideas"), &glyphs::SPARKLES, !busy && !gallery.is_directing, super::other_ideas));
    }
    bar = bar.child(el().key("spacer").grow(1.0));
    if let Some(status) = director_status(gallery, ink, kit, paint) {
        bar = bar.child(status);
    }
    bar.child(
        Button::new(tr_pro("Cancel"))
            .control_size(ControlSize::Large)
            .on_press(|s: &mut Clicke, _tx: &mut Tx| super::close(s))
            .build(kit)
            .key("templates-cancel"),
    )
}

fn button(kit: &rune_kit::Kit, key: &str, title: &str, glyph: &'static Icon, enabled: bool, press: fn(&mut Clicke, &mut Tx)) -> El {
    Button::new(title.to_string())
        .control_size(ControlSize::Large)
        .icon(glyph)
        .disabled(!enabled)
        .on_press(press)
        .build(kit)
        .key(key.to_string())
}

/// Who comes up with ideas: a spinner while it thinks (else sparkles, or a warning after an
/// error), the "Ideas" picker when there's a choice, else its name.
fn director_status(gallery: &Gallery, ink: &Ink, kit: &rune_kit::Kit, paint: &form::Paint) -> Option<El> {
    let chosen = director::chosen(&gallery.engines)?;
    let mark = if gallery.is_directing {
        Spinner::new().size(14.0).color(ink.secondary).build(kit)
    } else {
        // The ideas' mark in Clické's own warm color; a warning in the kit's.
        match gallery.director_error {
            None => icon(&glyphs::SPARKLES, 14.0).color(ui::tone::brand(ink.dark)),
            Some(_) => icon(&glyphs::WARNING, 14.0).color(kit.c.warning.icon),
        }
    };
    let mut status = row().key("templates-director").gap(6.0).items_center().child(mark.key("mark"));
    if gallery.engines.len() > 1 {
        let options: Vec<(String, String)> = gallery.engines.iter().map(|e| (e.raw().to_owned(), director::name(*e, gallery.ollama_model.as_ref()))).collect();
        let enabled = !gallery.is_directing && gallery.applying.is_none();
        status = status.child(text(tr_pro("Ideas")).font(BODY).color(ink.label)).child(form::popup(paint, "templates-engine", options, chosen.raw(), enabled, |s, id, tx| {
            if let Some(engine) = Engine::from_raw(id) {
                super::choose_engine(s, engine, tx);
            }
        }));
    } else {
        status = status.child(text(director::name(chosen, gallery.ollama_model.as_ref())).font(BODY).color(ink.secondary));
    }
    let help = gallery.director_error.clone().unwrap_or_else(|| tr_pro("Ideas for this image: the templates that suit it and their words."));
    Some(status.help(help))
}
