//! The Background page (`BackgroundInspector.swift`): the kind of background (None, Color,
//! Gradient, Image, Desktop) and its settings, then its effects.

use clicke_core::document::choices::{self, BackgroundChoice, SliderUnit};
use clicke_core::style::{BackgroundEffects, BackgroundType, GradientStyle, color_swatches, gradient_presets};
use clicke_mac::wallpaper::Availability;
use rune::{Cx, El, FileDialogOptions, FileDialogResult, SurfaceFit, Tx, el, icon, row, text};

use super::controls::{self as c, CALLOUT, Ink, Segment};
use super::wallpapers::{self, Thumb};
use super::{edit, edit_live, toggle_color};
use crate::app::Clicke;
use crate::editor::canvas;
use crate::editor::glyphs;
use crate::i18n::tr_app as tr;

pub fn sections(s: &Clicke, cx: &mut Cx<Clicke>, ink: &Ink, overlays: &mut Vec<El>) -> Vec<El> {
    let Some(session) = &s.editor.session else { return Vec::new() };
    let config = &session.doc.config;
    let mut out = Vec::new();
    // Templates: Swift shows them only from the toolbar, in a sheet (`crate::templates`);
    // nothing is added here.
    if let Some(templates) = templates_section(s, cx, ink) {
        out.push(templates);
    }
    let choice = BackgroundChoice::of(config);
    let index = BackgroundChoice::ALL.iter().position(|c| *c == choice);
    let kinds = c::segmented(
        ink,
        "background-kind",
        "Background",
        BackgroundChoice::ALL.iter().map(|c| Segment::title(tr(c.title()))).collect(),
        index,
        true,
        c::CHIP_HEIGHT + 2.0,
        true,
        |s, i, tx| choose(s, BackgroundChoice::ALL[i], tx),
    );
    let mut rows = vec![el().key("background-kind-row").w_full().pb(8.0).child(kinds)];
    match choice {
        BackgroundChoice::Transparent => {
            rows.push(c::note(ink, "transparent-note", tr("No background: the image stays transparent around the screenshots. JPEG files use white instead.")));
        }
        BackgroundChoice::Color => rows.extend(color_rows(s, ink, overlays)),
        BackgroundChoice::Gradient => rows.extend(gradient_rows(s, ink, overlays)),
        BackgroundChoice::Image => {
            rows.extend(wallpapers::view(s, ink, &config.background_image));
            rows.push(
                c::button(ink, "choose-image", "Choose Image…", Some(&glyphs::PHOTO_BADGE_PLUS), true, Some("Use an image file as the background"), choose_image)
                    .w_full(),
            );
        }
        BackgroundChoice::Desktop => {
            rows.push(desktop_preview(s, ink));
            rows.push(c::note(ink, "desktop-note", tr("Uses your current wallpaper. Wallpapers may be protected by copyright: check before publishing.")));
        }
    }
    if s.editor.studio.inspector.desktop_failed && choice != BackgroundChoice::Desktop {
        rows.push(
            row().key("desktop-failed")
                .w_full()
                .gap(6.0)
                .py(4.0)
                .items_center()
                .child(icon(&glyphs::WARNING, 13.0).color(ink.secondary))
                .child(text(tr("Your current wallpaper can’t be used. Choose an image instead.")).font(CALLOUT).color(ink.secondary).wrap().shrink()),
        );
    }
    let detail = match choice {
        BackgroundChoice::Image => wallpapers::name_of(s, &config.background_image),
        BackgroundChoice::Gradient => choices::gradient_name(&config.gradient).map(tr),
        _ => None,
    };
    out.push(c::section(ink, "background", Some(c::header(ink, "Background", detail)), rows, None));
    if config.background_type != BackgroundType::Transparent {
        out.push(effects(ink, &config.effects));
    }
    out
}

/// A Templates section of the Background page: Swift has none (the gallery opens from the
/// toolbar's Templates button), so there's nothing to show.
fn templates_section(_s: &Clicke, _cx: &mut Cx<Clicke>, _ink: &Ink) -> Option<El> { None }

/// Makes `choice` the background. Desktop needs a usable wallpaper: otherwise the background
/// stays and the page says why.
fn choose(s: &mut Clicke, choice: BackgroundChoice, tx: &mut Tx) {
    let desktop = (choice == BackgroundChoice::Desktop).then(|| s.editor.refresh_desktop_picture().is_some());
    let remembered = s.editor.studio.inspector.remembered_image.clone();
    let mut usable = true;
    edit(s, tx, |doc, _| {
        usable = choice.select(doc, remembered.as_ref(), || desktop.unwrap_or(false));
    });
    s.editor.studio.inspector.desktop_failed = !usable;
    if !usable {
        crate::settings::beep();
    }
}

// MARK: - Color

fn color_rows(s: &Clicke, ink: &Ink, overlays: &mut Vec<El>) -> Vec<El> {
    let Some(session) = &s.editor.session else { return Vec::new() };
    let current = session.doc.config.background_color;
    let swatches: Vec<El> = color_swatches()
        .into_iter()
        .enumerate()
        .map(|(i, color)| c::swatch(ink, format!("swatch-{i}"), color, 28.0, color == current, move |s, tx| edit(s, tx, |doc, _| doc.select_background_color(color))))
        .collect();
    let open = s.editor.studio.inspector.color_open.as_deref() == Some("background-color");
    let well = c::color_well(
        ink,
        overlays,
        "background-color",
        tr("Custom Color"),
        current,
        open,
        |s, open, tx| toggle_color(s, "background-color", open, tx),
        |s, color, done, tx| edit_live(s, "background-color", done, tx, |doc, _| doc.select_background_color(color)),
    );
    vec![
        row().key("color-swatches").w_full().flex_wrap().gap(c::SPACING).py(4.0).children(swatches).label(tr("Colors")),
        c::labeled(ink, "custom-color", "Custom Color", well),
    ]
}

// MARK: - Gradient

fn gradient_rows(s: &Clicke, ink: &Ink, overlays: &mut Vec<El>) -> Vec<El> {
    let Some(session) = &s.editor.session else { return Vec::new() };
    let gradient = session.doc.config.gradient.clone();
    // Five across the section (each tile has 3 points of room for its ring).
    let tile = [((c::CONTENT_WIDTH - 4.0 * c::SPACING) / 5.0 - 6.0).floor(), 31.0];
    let presets: Vec<El> = gradient_presets()
        .into_iter()
        .enumerate()
        .map(|(i, preset)| {
            let fill = preset.fill.clone();
            let picture = canvas::gradient(el().w_full().h_full(), &preset.fill, [tile[0] as f64, tile[1] as f64]);
            c::picture(ink, format!("gradient-{i}"), tr(preset.name), tile, 6.0, preset.fill == gradient, picture, move |s, tx| {
                let fill = fill.clone();
                edit(s, tx, move |doc, _| doc.select_gradient(fill))
            })
        })
        .collect();
    let styles = [GradientStyle::Linear, GradientStyle::Radial, GradientStyle::Angular];
    let style = c::segmented(
        ink,
        "gradient-style",
        "Style",
        vec![Segment::title(tr("Linear")), Segment::title(tr("Radial")), Segment::title(tr("Angular"))],
        styles.iter().position(|g| *g == gradient.style),
        false,
        c::CHIP_HEIGHT,
        true,
        move |s, i, tx| edit(s, tx, |doc, _| doc.config.gradient.style = styles[i]),
    );
    let wells: Vec<El> = gradient
        .colors
        .iter()
        .enumerate()
        .map(|(i, color)| {
            let key = format!("gradient-color-{i}");
            let open = s.editor.studio.inspector.color_open.as_deref() == Some(key.as_str());
            let (k1, k2) = (key.clone(), key.clone());
            c::color_well(
                ink,
                overlays,
                &key,
                format!("{} {}", tr("Color"), i + 1),
                *color,
                open,
                move |s, open, tx| toggle_color(s, &k1, open, tx),
                move |s, color, done, tx| {
                    edit_live(s, &k2, done, tx, |doc, _| {
                        if let Some(slot) = doc.config.gradient.colors.get_mut(i) {
                            *slot = color;
                        }
                    })
                },
            )
        })
        .collect();
    let mut rows = vec![
        row().key("gradient-presets").w_full().flex_wrap().gap(c::SPACING).py(4.0).children(presets).label(tr("Gradients")),
        c::labeled(ink, "gradient-style-row", "Style", style),
        c::labeled(ink, "gradient-colors", "Colors", row().gap(6.0).children(wells)),
    ];
    if gradient.style == GradientStyle::Linear {
        rows.push(c::slider(ink, "gradient-angle", "Angle", gradient.angle, (0.0, 360.0), Some(5.0), SliderUnit::Degrees, Some(135.0), true, |s, v, done, tx| {
            edit_live(s, "gradient-angle", done, tx, |doc, _| doc.config.gradient.angle = v)
        }));
    }
    let three = gradient.colors.len() == 3;
    rows.push(c::switch(ink, "middle-color", "Middle Color", three, true, Some("Blend through a third color in the middle"), move |s, tx| {
        edit(s, tx, |doc, _| choices::set_middle_color(!three, &mut doc.config.gradient))
    }));
    rows.push(
        c::button(ink, "random-gradient", "Random Gradient", Some(&glyphs::DICE), true, None, |s, tx| {
            let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1;
            edit(s, tx, move |doc, _| {
                doc.randomize_gradient(move || {
                    // xorshift: plenty for picking colors.
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    (seed >> 11) as f64 / (1u64 << 53) as f64
                })
            });
        })
        .w_full(),
    );
    rows
}

// MARK: - Image

/// Choose Image…: an image file becomes the background (and the first of Imported).
fn choose_image(_s: &mut Clicke, tx: &mut Tx) {
    let mut options = FileDialogOptions::new();
    options.title = tr("Choose Image…");
    options.confirm_label = Some(tr("Choose"));
    options = options.filter(tr("Image"), &crate::editor::open::IMAGE_EXTENSIONS);
    tx.open_file(options, |s: &mut Clicke, answer: FileDialogResult, tx: &mut Tx| {
        if let Ok(Some(path)) = answer {
            s.editor.studio.inspector.desktop_failed = false;
            wallpapers::import(s, path, tx);
        }
    });
}

// MARK: - Desktop

/// The current wallpaper, small (its picture when it can be read without asking).
fn desktop_preview(s: &Clicke, ink: &Ink) -> El {
    let thumbnail = match s.editor.studio.inspector.desktop_availability() {
        Availability::Available(path) => s.editor.studio.inspector.wallpapers.thumbnail(s, Thumb::File(path)),
        Availability::Protected(_) | Availability::Unavailable => None,
    };
    let content = match thumbnail {
        Some(pixels) => el().w_full().h_full().pixels_fit(&pixels, SurfaceFit::Fill),
        None => el().w_full().h_full().items_center().justify_center().child(icon(&glyphs::DOCK_RECTANGLE, 22.0).color(ink.secondary)),
    };
    row().key("desktop-preview").w_full().py(4.0).justify_center().child(
        el().size(200.0, 125.0)
            .radius(8.0)
            .clip_rounded(8.0)
            .fill(ink.tile)
            .role("image")
            .label(tr("Desktop Wallpaper"))
            .child(content)
            .child(el().absolute(0.0, 0.0).w_full().h_full().radius(8.0).border(1.0, ink.border).inert()),
    )
}

// MARK: - Effects

fn effects(ink: &Ink, effects: &BackgroundEffects) -> El {
    let rows = vec![
        c::slider(ink, "effect-blur", "Blur", effects.blur, (0.0, 80.0), Some(1.0), SliderUnit::Points, Some(0.0), true, |s, v, done, tx| {
            edit_live(s, "effect-blur", done, tx, |doc, _| doc.config.effects.blur = v)
        }),
        c::slider(ink, "effect-grain", "Grain", effects.grain, (0.0, 100.0), Some(1.0), SliderUnit::Percent, Some(0.0), true, |s, v, done, tx| {
            edit_live(s, "effect-grain", done, tx, |doc, _| doc.config.effects.grain = v)
        }),
        c::slider(ink, "effect-saturation", "Saturation", effects.saturation, (0.0, 200.0), Some(1.0), SliderUnit::Percent, Some(100.0), true, |s, v, done, tx| {
            edit_live(s, "effect-saturation", done, tx, |doc, _| doc.config.effects.saturation = v)
        }),
        c::slider(ink, "effect-brightness", "Brightness", effects.brightness, (50.0, 150.0), Some(1.0), SliderUnit::Percent, Some(100.0), true, |s, v, done, tx| {
            edit_live(s, "effect-brightness", done, tx, |doc, _| doc.config.effects.brightness = v)
        }),
        c::button(ink, "reset-effects", "Reset Effects", Some(&glyphs::COUNTERCLOCKWISE), !effects.is_default(), None, |s, tx| {
            edit(s, tx, |doc, _| doc.config.effects = BackgroundEffects::default())
        })
        .w_full(),
    ];
    c::section(ink, "effects", Some(c::header(ink, "Background Effects", None)), rows, None)
}
