//! Annotate's inspector (`AnnotateInspector.swift`): what it draws on, the tools, the style of what's drawn next
//! or of the selection (color, size, the tool's options, shadow), the text's sections for text,
//! and the selection's commands (arrange, duplicate, delete).

use clicke_core::annotate::color::AnnotationColor;
use clicke_core::annotate::geometry::{Point, Rect};
use clicke_core::annotate::model::{AnnotationModel, default_bend};
use clicke_core::annotate::object::{AnnotationKind, AnnotationObject, AnnotationShape, Arrangement};
use clicke_core::annotate::paths;
use clicke_core::annotate::style::{AnnotationFill, AnnotationStyle, ArrowStyle, CensorMode, CounterStyle, SpotlightShape};
use clicke_core::annotate::tool::AnnotationTool;
use clicke_core::color::Rgba;
use rune::{Cx, El, ScrollSpec, Shape, Tx, col, el, icon, row, text};
use rune_kit::SegmentedControl;

use super::render::{self, Frame};
use clicke_core::document::modes::ModeId;

use super::{Scope, edit, glyphs, keys, text_inspector};
use crate::app::Clicke;
use crate::editor::modes;
use crate::editor::inspector::controls::{self as c, BODY, BODY_MEDIUM, CALLOUT, Ink, Segment};
use crate::i18n::{format_specifiers, tr_pro as tr, trf};

/// An icon choice's side (`GlassChoiceMetrics.iconSide`).
const ICON_SIDE: f32 = 32.0;
const TOOLS_PER_ROW: usize = 7;

/// The page, for `ModeSpec::inspector` (no popovers: the Studio calls [`page`] with its
/// overlay layer).
pub fn view(s: &Clicke, cx: &mut Cx<Clicke>) -> El {
    let ink = Ink::new(cx);
    page(s, cx, &ink, &mut Vec::new())
}

/// The inspector page; the color wells and the font picker put their popovers in `overlays`.
pub fn page(s: &Clicke, _cx: &mut Cx<Clicke>, ink: &Ink, overlays: &mut Vec<El>) -> El {
    let Some(session) = s.annotate.session.as_deref() else {
        return el().key("annotate").w_full().h_full().items_center().justify_center().child(rune_kit::Spinner::new().size(28.0).color(ink.secondary).build(&ink.k));
    };
    let model = &session.model;
    let mut sections = vec![scope(s, ink), tools(ink, model), style(s, ink, model, overlays)];
    if model.style_tool() == Some(AnnotationTool::Text) {
        sections.extend(text_inspector::sections(s, ink, model, overlays));
    }
    sections.push(selection(ink, model));
    let body = c::stack(ink, "sections", sections).pb(8.0);
    col().key("annotate")
        .w_full()
        .h_full()
        .child(col().key("scroll").w_full().grow(1.0).shrink().scroll(ScrollSpec::default()).scroll_edge_fade(12.0).child(body))
}

/// A row with its title (and value) above a wide control (`StackedRow`).
pub fn stacked(ink: &Ink, key: impl Into<String>, title: &str, value: Option<String>, content: Vec<El>) -> El {
    let mut head = row().key("head").w_full().min_h(20.0).items_center().justify_between().child(text(title.to_string()).font(BODY).color(ink.label).nowrap());
    if let Some(value) = value {
        head = head.child(c::detail(ink, value));
    }
    col().key(key.into()).w_full().py(4.0).gap(8.0).child(head).children(content)
}

/// A slider across the inspector's width.
pub fn wide_slider(ink: &Ink, key: &str, label: &str, value: f64, range: (f64, f64), set: impl Fn(&mut Clicke, f64, bool, &mut Tx) + 'static) -> El {
    rune_kit::Slider::new(format!("{key}-slider"), value as f32)
        .range(range.0 as f32..=range.1 as f32)
        .label(label.to_string())
        .hide_label()
        .keyboard_step(((range.1 - range.0) / 100.0) as f32)
        .fill()
        .on_change_tx(move |s: &mut Clicke, v: f32, done: bool, tx: &mut Tx| set(s, v as f64, done, tx))
        .build(&ink.k)
        .w_full()
}

/// An icon-only choice (`GlassIconChoice`): the contrast fill when chosen, muted until pointed
/// at otherwise.
fn icon_choice(ink: &Ink, key: String, glyph: &'static rune::Icon, title: String, help: String, selected: bool, press: impl Fn(&mut Clicke, &mut Tx) + 'static) -> El {
    let b = el()
        .key(key)
        .size(ICON_SIDE, ICON_SIDE)
        .radius(c::RADIUS)
        .items_center()
        .justify_center()
        .role("radio")
        .checked(selected)
        .label(title)
        .help(help);
    if selected {
        b.fill(ink.ink).child(icon(glyph, 16.0).color(ink.on_ink))
    } else {
        ink.k.interactive(b.hover_group_pointer()).on_press(press).child(icon(glyph, 16.0).color(ink.secondary).group_color(ink.label))
    }
}

// MARK: - Tools

// MARK: - Scope

/// What the annotations go on, first in the inspector (`AnnotateScopeSection`): the whole image
/// (they stay editable) or the selected screenshot.
fn scope(s: &Clicke, ink: &Ink) -> El {
    let current = s.annotate.scope;
    let all = [Scope::Canvas, Scope::Layer];
    let segments = all
        .iter()
        .map(|&scope| {
            let (title, help) = match scope {
                Scope::Canvas => ("Whole Image", "Annotate the whole image: background, frame and every screenshot"),
                Scope::Layer => ("Screenshot", "Annotate the selected screenshot only"),
            };
            Segment { help: Some(tr(help)), ..Segment::title(tr(title)) }
        })
        .collect();
    let selected = all.iter().position(|&x| x == current);
    let picker = c::segmented(ink, "scopes", &tr("Draw On"), segments, selected, true, c::CHIP_HEIGHT, true, move |s, i, tx| change_scope(s, all[i], tx));
    let footer = match current {
        Scope::Canvas => "Annotations go over the background, the frame and every screenshot, and stay editable.",
        Scope::Layer => "Annotations become part of the selected screenshot.",
    };
    c::section(ink, "annotate-scope", Some(c::header(ink, "Draw On", None)), vec![picker], Some(tr(footer)))
}

/// Applies the annotations, then starts over on `scope` (`changeModeScope`), which is kept.
pub fn change_scope(s: &mut Clicke, scope: Scope, tx: &mut Tx) {
    if s.annotate.scope == scope {
        return;
    }
    s.annotate.scope = scope;
    let item_id = s.editor.studio.modes.run.as_ref().map(|run| run.item_id);
    modes::select(s, ModeId::ANNOTATE, modes::Start { item_id, restarts: true }, tx);
}

// MARK: - Tools

fn tools(ink: &Ink, model: &AnnotationModel) -> El {
    let current = model.tool();
    let all: Vec<AnnotationTool> = std::iter::once(AnnotationTool::Select).chain(AnnotationTool::GRID_ROWS.into_iter().flatten()).collect();
    let rows = all.chunks(TOOLS_PER_ROW).enumerate().map(|(r, chunk)| {
        let mut cells: Vec<El> = chunk
            .iter()
            .map(|&tool| {
                let help = trf(tool.help(), &[&tool.key().to_ascii_uppercase()]);
                let choice = icon_choice(ink, format!("tool-{}", tool.raw()), glyphs::sf(tool.symbol()), tr(tool.title()), help, tool == current, move |s, tx| {
                    edit(s, tx, |m| m.select_tool(tool));
                    tx.focus(super::canvas::CANVAS_KEY, false);
                });
                el().grow(1.0).flex_basis(0.0).items_center().child(choice)
            })
            .collect();
        while cells.len() < TOOLS_PER_ROW {
            cells.push(el().grow(1.0).flex_basis(0.0));
        }
        row().key(format!("tools-row-{r}")).w_full().children(cells)
    });
    let grid = col().key("tools-grid").w_full().gap(6.0).role("radiogroup").label(tr("Tools")).children(rows);
    c::section(
        ink,
        "annotate-tools",
        Some(c::header(ink, "Tools", Some(tr(current.title())))),
        vec![grid],
        Some(tr("Press a tool’s letter to pick it, and [ or ] to change the size. Click any annotation to select it.")),
    )
}

// MARK: - Style

fn style(s: &Clicke, ink: &Ink, model: &AnnotationModel, overlays: &mut Vec<El>) -> El {
    let header = Some(c::header(ink, "Style", None));
    let Some(tool) = model.style_tool() else {
        let empty = row()
            .key("style-empty")
            .w_full()
            .py(4.0)
            .gap(8.0)
            .items_start()
            .child(icon(&glyphs::PALETTE, 15.0).color(ink.faint))
            .child(text(tr("Pick a tool to draw, or select annotations to change their style.")).font(CALLOUT).color(ink.secondary).wrap().grow(1.0).shrink());
        return c::section(ink, "annotate-style", header, vec![empty], None);
    };
    let style = model.style();
    let mut rows = vec![target(ink, model, tool)];
    if tool.uses_color() {
        rows.push(color_row(s, ink, model, overlays));
    }
    if !tool.size_presets().is_empty() {
        rows.push(size_row(ink, model, tool));
    }
    rows.extend(options(ink, model, tool));
    if tool.uses_shadow() {
        rows.push(c::switch(ink, "style-shadow", &tr("Shadow"), style.has_shadow, true, Some(&tr("A soft shadow lifts it off the image")), |s, tx| {
            edit(s, tx, |m| {
                let on = !m.style().has_shadow;
                m.set_shadow(on)
            });
        }));
    }
    c::section(ink, "annotate-style", header, rows, None)
}

/// What the style applies to: the selection, or what's drawn next.
fn target(ink: &Ink, model: &AnnotationModel, tool: AnnotationTool) -> El {
    let count = model.selection().len();
    let glyph = if count > 1 { &glyphs::SELECT_ALL } else { glyphs::sf(tool.symbol()) };
    let (title, detail) = match count {
        0 => (tr(tool.title()), tr("For what you draw next")),
        1 => (tr(tool.title()), tr("Selected: changes apply to it")),
        n => (tr("Selection"), annotations_selected(n)),
    };
    row().key("style-target")
        .w_full()
        .pb(6.0)
        .gap(10.0)
        .items_center()
        .child(el().size(32.0, 32.0).radius(c::RADIUS).fill(ink.tile).border(1.0, ink.border).items_center().justify_center().child(icon(glyph, 16.0).color(ink.label)))
        .child(col().gap(2.0).child(text(title).font(BODY_MEDIUM).color(ink.label).nowrap()).child(text(detail).font(CALLOUT).color(ink.secondary).nowrap()))
}

/// "2 annotations selected" (Swift's inflected string: its words take an s past one).
fn annotations_selected(n: usize) -> String {
    const OPEN: &str = "^[";
    const CLOSE: &str = "](inflect: true)";
    let template = tr("^[%lld annotation](inflect: true) selected");
    let (Some(start), Some(end)) = (template.find(OPEN), template.find(CLOSE)) else { return format_specifiers(&template, &[&n]) };
    let inner = &template[start + OPEN.len()..end];
    let inner = if n == 1 {
        inner.to_string()
    } else {
        inner.split(' ').map(|w| if w.contains('%') || w.ends_with('s') { w.to_string() } else { format!("{w}s") }).collect::<Vec<_>>().join(" ")
    };
    let whole = format!("{}{}{}", &template[..start], inner, &template[end + CLOSE.len()..]);
    format_specifiers(&whole, &[&n])
}

// MARK: Color

/// The palette, the colors picked lately and any color.
fn color_row(s: &Clicke, ink: &Ink, model: &AnnotationModel, overlays: &mut Vec<El>) -> El {
    let current = model.style().color;
    let value = current.palette_name().map(tr).unwrap_or_else(|| tr("Custom"));
    let palette = row().key("palette").w_full().children(AnnotationColor::PALETTE.iter().enumerate().map(|(i, &color)| {
        el().grow(1.0).flex_basis(0.0).items_center().child(swatch(ink, format!("color-{i}"), color, 34.0, current == color, move |s, tx| {
            edit(s, tx, |m| m.set_color(color, false));
        }))
    }));
    let mut other = row().key("other").w_full().gap(6.0).items_center().child(text(tr("Other Color")).font(BODY).color(ink.label).nowrap()).child(el().grow(1.0));
    for (i, &color) in model.settings().custom_colors.iter().take(3).enumerate() {
        other = other.child(swatch(ink, format!("custom-{i}"), color, 34.0, current == color, move |s, tx| {
            edit(s, tx, |m| m.set_color(color, false));
        }));
    }
    other = other.child(well(s, ink, overlays, "annotate-color", tr("Pick any color"), current, |m, color| m.set_color(color, true)));
    stacked(ink, "style-color", &tr("Color"), Some(value), vec![palette, other])
}

/// A color dot, a ring when chosen (`AnnotationColorSwatch`).
pub fn swatch(ink: &Ink, key: String, color: AnnotationColor, side: f32, selected: bool, press: impl Fn(&mut Clicke, &mut Tx) + 'static) -> El {
    let dot = side - 10.0;
    let rim = if ink.dark {
        if color.luminance() < 0.05 { 0.55 } else { 0.15 }
    } else if color.is_light() {
        0.3
    } else {
        0.1
    };
    let mut b = el()
        .key(key)
        .size(side, side)
        .items_center()
        .justify_center()
        .role("radio")
        .checked(selected)
        .label(tr(color.accessibility_name()))
        .help(tr(color.accessibility_name()))
        .child(el().size(dot, dot).radius(dot / 2.0).fill(render::color(color)).border(0.75, ink.label.alpha(rim)));
    if selected {
        b = b.child(el().absolute(2.0, 2.0).size(side - 4.0, side - 4.0).radius((side - 4.0) / 2.0).border(1.5, ink.ink).inert());
    } else {
        b = b.on_press(press);
    }
    b
}

/// A color well opening a picker; `set` gets each color (one undo step while picking).
pub fn well(s: &Clicke, ink: &Ink, overlays: &mut Vec<El>, key: &'static str, help: String, value: AnnotationColor, set: fn(&mut AnnotationModel, AnnotationColor)) -> El {
    let open = s.annotate.open_well == Some(key);
    c::color_well(
        ink,
        overlays,
        key,
        help,
        Rgba::new(value.red, value.green, value.blue, value.alpha),
        open,
        move |s: &mut Clicke, open: bool, _: &mut Tx| s.annotate.open_well = open.then_some(key),
        move |s: &mut Clicke, rgba: Rgba, _done: bool, tx: &mut Tx| {
            let color = AnnotationColor::new(rgba.red, rgba.green, rgba.blue, rgba.alpha);
            edit(s, tx, |m| set(m, color));
        },
    )
}

// MARK: Size

fn size_row(ink: &Ink, model: &AnnotationModel, tool: AnnotationTool) -> El {
    let size = model.style().size / model.style_unit;
    let segments = ["Small", "Medium", "Large"].into_iter().map(|t| Segment::title(tr(t))).collect();
    let picker = c::segmented(ink, "size-presets", &tr(tool.size_title()), segments, model.size_preset_index(), true, c::CHIP_HEIGHT, true, |s, i, tx| {
        edit(s, tx, |m| m.set_size_preset(i));
    });
    stacked(ink, "style-size", &tr(tool.size_title()), Some(points(size)), vec![picker]).help(tr("[ and ] make it smaller or larger"))
}

/// "4 pt", "2.5 pt".
pub fn points(size: f64) -> String {
    let rounded = (size * 2.0).round() / 2.0;
    let number = if rounded == rounded.round() { format!("{}", rounded as i64) } else { format!("{rounded:.1}") };
    let number = if crate::i18n::uses_french() { number.replace('.', ",") } else { number };
    trf("%@ pt", &[&number])
}

// MARK: Options

/// The tool's own options: arrow style, fill, numbering, effect, shape and dimming,
/// magnification.
fn options(ink: &Ink, model: &AnnotationModel, tool: AnnotationTool) -> Vec<El> {
    let style = model.style();
    match tool {
        AnnotationTool::Arrow => {
            let all = [ArrowStyle::Standard, ArrowStyle::Curved, ArrowStyle::Double, ArrowStyle::Dot];
            let current = all.iter().position(|a| *a == style.arrow_style);
            let pictures = all.iter().enumerate().map(|(i, a)| (tr(a.title()), arrow_preview(*a, ink, current == Some(i)))).collect();
            let picker = picture_segments(ink, "arrow-styles", pictures, current, move |s, i, tx| {
                edit(s, tx, |m| m.set_arrow_style(all[i]));
            });
            vec![stacked(ink, "style-arrow", &tr("Arrow Style"), Some(tr(style.arrow_style.title())), vec![picker])]
        }
        AnnotationTool::Rectangle | AnnotationTool::FilledRectangle | AnnotationTool::Ellipse => {
            let all = [AnnotationFill::None, AnnotationFill::Semi, AnnotationFill::Solid];
            let ellipse = tool == AnnotationTool::Ellipse;
            let current = all.iter().position(|f| *f == style.fill);
            let pictures = all.iter().enumerate().map(|(i, f)| (tr(f.title()), fill_preview(*f, ellipse, ink, current == Some(i)))).collect();
            let picker = picture_segments(ink, "fills", pictures, current, move |s, i, tx| {
                edit(s, tx, |m| m.set_fill(all[i]));
            });
            vec![stacked(ink, "style-fill", &tr("Fill"), Some(tr(style.fill.title())), vec![picker])]
        }
        AnnotationTool::Counter => {
            let all = [CounterStyle::Decimal, CounterStyle::Roman, CounterStyle::Uppercase, CounterStyle::Lowercase];
            let segments = all.iter().map(|c| Segment { title: Some((1..=3).map(|n| c.label(n)).collect::<Vec<_>>().join(" ")), glyph: None, help: Some(tr(c.title())) }).collect();
            let current = all.iter().position(|c| *c == style.counter_style);
            let picker = c::segmented(ink, "numbering", &tr("Numbering"), segments, current, true, c::CHIP_HEIGHT, true, move |s, i, tx| {
                edit(s, tx, |m| m.set_counter_style(all[i]));
            });
            vec![stacked(ink, "style-numbering", &tr("Numbering"), None, vec![picker])]
        }
        AnnotationTool::Censor => {
            let all = [CensorMode::Pixelate, CensorMode::Blur];
            let segments = all.iter().map(|m| Segment::title(tr(m.title()))).collect();
            let current = all.iter().position(|m| *m == style.censor_mode);
            let picker = c::segmented(ink, "censor-modes", &tr("Effect"), segments, current, true, c::CHIP_HEIGHT, true, move |s, i, tx| {
                edit(s, tx, |m| m.set_censor_mode(all[i]));
            });
            let note = text(tr("What’s underneath is scrambled, not just covered: it can’t be recovered.")).key("note").font(CALLOUT).color(ink.secondary).wrap().w_full();
            vec![stacked(ink, "style-censor", &tr("Effect"), None, vec![picker, note])]
        }
        AnnotationTool::Spotlight => {
            let all = [SpotlightShape::Rectangle, SpotlightShape::Ellipse];
            let segments = all.iter().map(|m| Segment::title(tr(m.title()))).collect();
            let current = all.iter().position(|m| *m == style.spotlight_shape);
            let picker = c::segmented(ink, "spotlight-shapes", &tr("Shape"), segments, current, true, c::CHIP_HEIGHT, true, move |s, i, tx| {
                edit(s, tx, |m| m.set_spotlight_shape(all[i]));
            });
            let slider = wide_slider(ink, "dimming", &tr("Dimming"), style.dimming, (0.2, 0.85), |s, v, _, tx| {
                edit(s, tx, |m| m.set_dimming(v, true));
            })
            .help(tr("How dark the rest of the image gets"));
            vec![
                stacked(ink, "style-spotlight", &tr("Shape"), None, vec![picker]),
                stacked(ink, "style-dimming", &tr("Dimming"), Some(super::canvas::percent(style.dimming)), vec![slider]),
            ]
        }
        AnnotationTool::Magnifier => {
            let all = [2.0, 3.0, 4.0];
            let segments = all.iter().map(|f| Segment { title: Some(format!("{}×", *f as i64)), glyph: None, help: Some(trf("Magnify %lld×", &[&(*f as i64)])) }).collect();
            let current = all.iter().position(|f| (*f - style.magnification).abs() < 0.01);
            let picker = c::segmented(ink, "magnifications", &tr("Magnification"), segments, current, true, c::CHIP_HEIGHT, true, move |s, i, tx| {
                edit(s, tx, |m| m.set_magnification(all[i]));
            });
            vec![stacked(ink, "style-magnification", &tr("Magnification"), None, vec![picker])]
        }
        AnnotationTool::Select | AnnotationTool::Line | AnnotationTool::Highlighter | AnnotationTool::Pen | AnnotationTool::Text => Vec::new(),
    }
}

/// A segmented picker of pictures (the arrows, the fills), each named in its help tag: the kit's
/// segmented control, the pictures in its segments' ink.
fn picture_segments(ink: &Ink, key: &str, segments: Vec<(String, El)>, selected: Option<usize>, pick: impl Fn(&mut Clicke, usize, &mut Tx) + Clone + 'static) -> El {
    let labels = vec![String::new(); segments.len()];
    let mut control = SegmentedControl::new(&labels, selected).width(Some(c::CONTENT_WIDTH));
    for (i, (title, picture)) in segments.into_iter().enumerate() {
        control = control.trailing(i, picture).help(i, title);
    }
    control
        .on_pick(move |s: &mut Clicke, i: usize, tx: &mut Tx| {
            if Some(i) != selected {
                pick(s, i, tx);
            }
        })
        .build(&ink.k)
        .key(key.to_string())
}

/// The ink of a picture in a segment: the base text when chosen, muted otherwise.
fn segment_ink(ink: &Ink, selected: bool) -> rune::Color { if selected { ink.label } else { ink.secondary } }

/// An arrow of this style, drawn by the renderer (30 × 16), in the segment's ink, as its words
/// would be.
fn arrow_preview(arrow_style: ArrowStyle, ink: &Ink, selected: bool) -> El {
    let (start, end) = (Point::new(4.0, 13.0), Point::new(26.0, 3.0));
    let bend = if arrow_style == ArrowStyle::Curved { default_bend(start, end) * 0.8 } else { 0.0 };
    let fg = segment_ink(ink, selected);
    let e = |c: f32| rune::color::srgb_encode(c) as f64;
    let color = AnnotationColor::new(e(fg.r), e(fg.g), e(fg.b), 1.0);
    let style = AnnotationStyle { arrow_style, has_shadow: false, ..AnnotationStyle::new(color, 1.8) };
    let object = AnnotationObject::new(AnnotationKind::Arrow, AnnotationShape::Segment { start, end, bend }, style);
    el().size(30.0, 16.0).inert().child(render::annotation(&object, Frame::new(1.0)))
}

/// A fill (22 × 16): none, tinted or solid.
fn fill_preview(fill: AnnotationFill, ellipse: bool, ink: &Ink, selected: bool) -> El {
    let fg = segment_ink(ink, selected);
    let rect = if ellipse { Rect::new(4.0, 1.5, 13.0, 13.0) } else { Rect::new(2.0, 2.5, 18.0, 11.0) };
    let ops = if ellipse { paths::ellipse(rect) } else { paths::rounded_rect(rect, 2.5) };
    let path = Frame::new(1.0).path(&ops);
    let mut shape = Shape::new();
    match fill {
        AnnotationFill::None => {}
        AnnotationFill::Semi => shape = shape.fill_path(&path, fg.alpha(0.35)),
        AnnotationFill::Solid => shape = shape.fill_path(&path, fg),
    }
    el().size(22.0, 16.0).shape(shape.stroke_path(&path, 1.5, rune::LineCap::Round, fg))
}

// MARK: - Selection

fn selection(ink: &Ink, model: &AnnotationModel) -> El {
    let header = Some(c::header(ink, "Selection", None));
    if model.selection().is_empty() {
        let hint = text(tr("Click an annotation to select it, whatever the tool. Shift-click or drag across several to select more.")).key("hint").font(CALLOUT).color(ink.secondary).wrap().w_full();
        let all = c::button(ink, "select-all", &tr("Select All"), Some(glyphs::sf("checkmark.circle")), !model.objects().is_empty(), Some(&tr("Select every annotation (⌘A)")), |s, tx| {
            edit(s, tx, AnnotationModel::select_all);
        })
        .w_full();
        return c::section(ink, "annotate-selection", header, vec![col().key("empty").w_full().gap(10.0).child(hint).child(all)], None);
    }
    let arrange = |a: Arrangement| {
        let shortcut = keys::arrangement_shortcut(a).replace("cmd+alt+", "⌥⌘").replace("cmd+", "⌘");
        c::button(ink, &format!("arrange-{}", a as usize), &tr(a.title()), Some(glyphs::sf(a.symbol())), model.can_arrange(a), Some(&format!("{} ({shortcut})", tr(a.title()))), move |s, tx| {
            edit(s, tx, |m| m.arrange(a));
        })
        .grow(1.0)
        .flex_basis(0.0)
    };
    let grid = col()
        .key("arrange")
        .w_full()
        .gap(8.0)
        .child(row().key("front").w_full().gap(8.0).child(arrange(Arrangement::Front)).child(arrange(Arrangement::Forward)))
        .child(row().key("back").w_full().gap(8.0).child(arrange(Arrangement::Back)).child(arrange(Arrangement::Backward)));
    let duplicate = c::button(ink, "duplicate", &tr("Duplicate"), Some(&glyphs::DUPLICATE), true, Some(&tr("Duplicate the selection (⌘D)")), |s, tx| {
        edit(s, tx, AnnotationModel::duplicate_selection);
    })
    .grow(1.0)
    .flex_basis(0.0);
    let delete = delete_button(ink);
    let actions = row().key("actions").w_full().gap(8.0).child(duplicate).child(delete);
    c::section(ink, "annotate-selection", header, vec![col().key("commands").w_full().py(4.0).gap(8.0).child(grid).child(actions)], None)
}

/// Delete, in red (the kit's danger button).
fn delete_button(ink: &Ink) -> El {
    rune_kit::Button::new(tr("Delete"))
        .variant(rune_kit::ButtonVariant::Danger)
        .control_size(rune_kit::ControlSize::Large)
        .icon(glyphs::sf("trash"))
        .help(tr("Delete the selection (⌫)"))
        .on_press(|s: &mut Clicke, tx: &mut Tx| {
            edit(s, tx, AnnotationModel::delete_selection);
        })
        .build(&ink.k)
        .key("delete")
        .grow(1.0)
        .flex_basis(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_show_in_half_points() {
        assert_eq!(points(4.0), "4 pt");
        assert_eq!(points(2.26), "2.5 pt");
    }

    #[test]
    fn selections_are_counted_in_words() {
        assert_eq!(annotations_selected(2), "2 annotations selected");
        assert_eq!(annotations_selected(1), "1 annotation selected");
    }
}
