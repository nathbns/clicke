//! The inspector's building blocks (`InspectorComponents.swift`, `GlassChoice.swift`), in
//! OpenCode's language: flat sections one under the other with a quiet title and a hairline
//! between them, labeled rows, sliders with their value in IBM Plex Mono, rune-kit's segmented
//! controls, buttons and switches, and chips, tiles and color wells drawn with the kit's tokens.
//!
//! Choices read as OpenCode selects things: a chosen chip is raised (`layer_02`, a strong
//! hairline, the base text), a chosen picture or color has a ring in the base text color; the
//! rest stay muted until pointed at.

use clicke_core::color::Rgba;
use clicke_core::document::choices::SliderUnit;
use rune::{Color, Cx, El, Icon, PopupItem, PopupMenu, PointerPress, TextStyle, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ColorPicker, ControlSize, Hsv, Kit, Placement, Popover, SegmentedControl, Slider, State, Switch};

use crate::app::Clicke;
use crate::editor::canvas::color;
use crate::i18n::tr_app as tr;
use crate::ui;

/// Inter, as OpenCode sets its interface (`ty.ui`, `ty.ui_medium`).
pub const BODY: TextStyle = TextStyle::new(13.0, 440.0);
pub const BODY_MEDIUM: TextStyle = TextStyle::new(13.0, 530.0);
pub const CALLOUT: TextStyle = TextStyle::new(12.0, 440.0);
pub const CAPTION: TextStyle = TextStyle::new(11.0, 440.0);
/// A section's title: small and quiet.
pub const TITLE: TextStyle = TextStyle::new(12.0, 530.0);
/// Values, sizes, shortcuts: IBM Plex Mono.
pub const MONO: TextStyle = TextStyle::new(12.0, 400.0).mono();

/// Space between tiles and chips.
pub const SPACING: f32 = 6.0;
/// Height of a chip.
pub const CHIP_HEIGHT: f32 = 26.0;
/// The inspector's side padding.
pub const PADDING: f32 = 16.0;
/// The width of what a section holds: the panel's, less its hairline and padding.
pub const CONTENT_WIDTH: f32 = crate::editor::studio::INSPECTOR_WIDTH - 1.0 - 2.0 * PADDING;
/// Width of a slider's label, so the sliders of a section line up.
const SLIDER_LABEL_WIDTH: f32 = 100.0;
/// Corner radius of controls and tiles.
pub const RADIUS: f32 = 6.0;

/// The inspector's colors and kit in this window's appearance.
#[derive(Clone)]
pub struct Ink {
    pub dark: bool,
    /// The contrast fill (a chosen tool) and the color drawn on it.
    pub ink: Color,
    pub on_ink: Color,
    pub label: Color,
    pub secondary: Color,
    pub faint: Color,
    pub separator: Color,
    /// A panel and its hairline border.
    pub section: Color,
    pub border: Color,
    /// The hairline of what's chosen.
    pub border_strong: Color,
    /// An unselected tile or chip, and its hover (also a chosen chip's fill).
    pub tile: Color,
    pub tile_hover: Color,
    /// The kit's hover wash over anything.
    pub hover: Color,
    /// The interactive accent: links, focus, the selection on the canvas.
    pub accent: Color,
    pub k: Kit,
    pub french: bool,
}

impl Ink {
    pub fn new(cx: &Cx<Clicke>) -> Ink {
        let dark = cx.system_dark();
        let k = ui::kit(cx);
        Ink {
            dark,
            ink: k.c.text_base,
            on_ink: k.c.bg_base,
            label: ui::tone::label(dark),
            secondary: ui::tone::secondary_label(dark),
            faint: ui::tone::tertiary_label(dark),
            separator: ui::tone::separator(dark),
            section: ui::tone::content_bg(dark),
            border: ui::tone::border(dark),
            border_strong: ui::tone::border_strong(dark),
            tile: ui::tone::layer(dark),
            tile_hover: ui::tone::layer_hover(dark),
            hover: k.c.hover,
            accent: ui::tone::accent(dark),
            k,
            french: crate::i18n::uses_french(),
        }
    }

    /// A slider value as the inspector shows it.
    pub fn format(&self, unit: SliderUnit, value: f64) -> String { unit.format(value, self.french) }
}

// MARK: - Sections and rows

/// A section's header: its title, and what's chosen on the trailing side.
pub fn header(ink: &Ink, title: &str, detail: Option<String>) -> El {
    let mut r = row().key("header").w_full().min_h(18.0).gap(12.0).items_center().justify_between().child(text(tr(title)).font(TITLE).color(ink.secondary).nowrap().role("heading"));
    if let Some(detail) = detail {
        r = r.child(text(detail).font(CALLOUT).color(ink.faint).truncate().shrink());
    }
    r
}

/// A section: an optional header, its rows, an optional footer note. Flat: [`stack`] puts a
/// hairline between sections.
pub fn section(ink: &Ink, key: impl Into<String>, header: Option<El>, rows: Vec<El>, footer: Option<String>) -> El {
    let mut out = col().key(key.into()).w_full().px(PADDING).pt(14.0).pb(16.0).gap(10.0);
    if let Some(h) = header {
        out = out.child(h);
    }
    if !rows.is_empty() {
        out = out.child(col().key("rows").w_full().gap(2.0).children(rows));
    }
    if let Some(footer) = footer {
        out = out.child(text(footer).key("footer").font(CALLOUT).color(ink.secondary).wrap().w_full());
    }
    out
}

/// A one-point line across a panel.
pub fn divider(ink: &Ink) -> El { el().w_full().h(1.0).fill(ink.separator).a11y_hidden() }

/// Sections one under the other, a hairline between them.
pub fn stack(ink: &Ink, key: impl Into<String>, sections: Vec<El>) -> El {
    let mut out = col().key(key.into()).w_full();
    for (i, section) in sections.into_iter().enumerate() {
        if i > 0 {
            out = out.child(divider(ink).key(format!("divider-{i}")));
        }
        out = out.child(section);
    }
    out
}

/// A row: its label on the leading side, `control` on the trailing side.
pub fn labeled(ink: &Ink, key: impl Into<String>, title: &str, control: El) -> El {
    row().key(key.into())
        .w_full()
        .min_h(30.0)
        .gap(12.0)
        .items_center()
        .justify_between()
        .child(text(tr(title)).font(BODY).color(ink.label).nowrap())
        .child(control)
}

/// A secondary line of text.
pub fn note(ink: &Ink, key: impl Into<String>, message: String) -> El { text(message).key(key.into()).font(CALLOUT).color(ink.secondary).wrap().w_full().py(4.0) }

/// A value as the inspector shows numbers: "18 pt", "1640 × 1160 px", "80%".
pub fn value(ink: &Ink, value: String) -> El { text(value).font(MONO).color(ink.secondary).nowrap() }

/// A value that's a number ("5 pt", "+3%") in mono, or a name ("Red", "Arrow") in the body face.
pub fn detail(ink: &Ink, detail: String) -> El {
    if detail.chars().any(|c| c.is_ascii_digit()) { value(ink, detail) } else { text(detail).font(CALLOUT).color(ink.secondary).nowrap() }
}

// MARK: - Sliders and switches

/// A labeled slider with its value on the trailing side (`InspectorSlider`). `set` gets the
/// value and whether the edit is done (pointer up, a key step); right-click offers "Reset"
/// when `default` is given.
#[allow(clippy::too_many_arguments)]
pub fn slider(
    ink: &Ink,
    key: &str,
    title: &str,
    value: f64,
    range: (f64, f64),
    step: Option<f64>,
    unit: SliderUnit,
    default: Option<f64>,
    enabled: bool,
    set: impl Fn(&mut Clicke, f64, bool, &mut Tx) + Clone + 'static,
) -> El {
    let mut s = Slider::new(format!("{key}-slider"), value as f32)
        .range(range.0 as f32..=range.1 as f32)
        .label(tr(title))
        .hide_label()
        .value_text(ink.format(unit, value))
        .fill()
        .disabled(!enabled);
    if let Some(step) = step {
        s = s.step(step as f32).keyboard_step(step as f32);
    } else {
        s = s.keyboard_step(((range.1 - range.0) / 100.0).max(0.01) as f32);
    }
    let on_change = set.clone();
    s = s.on_change_tx(move |state: &mut Clicke, v: f32, done: bool, tx: &mut Tx| on_change(state, v as f64, done, tx));
    let value_text = text(ink.format(unit, value)).font(MONO).color(ink.secondary).min_w(48.0).align(rune::Align::End).nowrap().a11y_hidden();
    let mut r = row()
        .key(key.to_string())
        .w_full()
        .min_h(30.0)
        .gap(12.0)
        .items_center()
        .child(text(tr(title)).font(BODY).color(ink.label).nowrap().min_w(SLIDER_LABEL_WIDTH))
        .child(s.build(&ink.k).grow(1.0).shrink())
        .child(value_text);
    if let Some(default) = default
        && enabled
    {
        r = r.on_secondary_press(move |state: &mut Clicke, at: PointerPress, tx: &mut Tx| {
            let reset = set.clone();
            let menu = PopupMenu::new().item(PopupItem::new("reset", tr("Reset")).enabled(value != default));
            tx.popup_menu(menu, at, move |state: &mut Clicke, pick: Option<&str>, tx: &mut Tx| {
                if pick == Some("reset") {
                    reset(state, default, false, tx);
                    reset(state, default, true, tx);
                }
            });
            let _ = state;
        });
    }
    if enabled { r } else { r.opacity(0.45) }
}

/// A switch row (`Toggle(…).toggleStyle(.switch)`).
pub fn switch(ink: &Ink, key: &str, title: &str, on: bool, enabled: bool, help: Option<&str>, toggle: impl Fn(&mut Clicke, &mut Tx) + 'static) -> El {
    let mut sw = Switch::new(on).label(tr(title)).hide_label();
    if enabled {
        sw = sw.on_toggle_tx(toggle);
    } else {
        sw = sw.state(State::Disabled);
    }
    let mut r = labeled(ink, key.to_string(), title, sw.build(&ink.k).key("switch"));
    if let Some(help) = help {
        r = r.help(tr(help));
    }
    if enabled { r } else { r.opacity(0.45) }
}

// MARK: - Segmented pickers

/// A segment of a [`segmented`] picker: a title and/or a glyph, with its help tag.
pub struct Segment {
    pub title: Option<String>,
    pub glyph: Option<&'static Icon>,
    pub help: Option<String>,
}

impl Segment {
    pub fn title(title: String) -> Segment { Segment { title: Some(title), glyph: None, help: None } }
    pub fn glyph(glyph: &'static Icon, help: String) -> Segment { Segment { title: None, glyph: Some(glyph), help: Some(help) } }
}

/// The kit's segmented control: the chosen segment raised in its groove. `fill` spreads it over
/// a section's width (segments as wide as their words need when equal ones would cut one),
/// else each segment is as wide as the widest needs. (The kit sets the height: the `height`
/// argument stays for the callers that give one.)
#[allow(clippy::too_many_arguments)]
pub fn segmented(ink: &Ink, key: &str, label: &str, segments: Vec<Segment>, selected: Option<usize>, fill: bool, height: f32, enabled: bool, pick: impl Fn(&mut Clicke, usize, &mut Tx) + Clone + 'static) -> El {
    let _ = height;
    let labels: Vec<String> = segments.iter().map(|s| s.title.clone().unwrap_or_default()).collect();
    let mut control = SegmentedControl::new(&labels, selected).label(tr(label));
    for (i, segment) in segments.iter().enumerate() {
        if let Some(glyph) = segment.glyph {
            control = control.icon(i, glyph);
        }
        if let Some(help) = &segment.help {
            control = control.help(i, help.clone());
        }
        if !enabled {
            control = control.segment_state(i, State::Disabled);
        }
    }
    control = if fill { control.width(Some(CONTENT_WIDTH)) } else { control.fit() };
    if enabled {
        control = control.on_pick(move |s: &mut Clicke, i: usize, tx: &mut Tx| {
            if Some(i) != selected {
                pick(s, i, tx);
            }
        });
    }
    let mut k = ink.k.clone();
    k.segments_fit_labels = true;
    // Words that don't fit get a little less padding before any is cut.
    for padding_x in [8.0, 6.0] {
        if control.labels_fit(&k) {
            break;
        }
        k.metrics.segmented = Some(rune_kit::SegmentedMetrics { height: 28.0, padding_x, radius: k.radius.md, inset: 0.0, gap: 0.0 });
    }
    control.build(&k).key(key.to_string())
}

// MARK: - Buttons

/// A secondary button (the kit's neutral button): a glyph and a title.
pub fn button(ink: &Ink, key: &str, title: &str, glyph: Option<&'static Icon>, enabled: bool, help: Option<&str>, press: impl Fn(&mut Clicke, &mut Tx) + 'static) -> El {
    let mut b = Button::new(tr(title)).control_size(ControlSize::Large).disabled(!enabled);
    if let Some(glyph) = glyph {
        b = b.icon(glyph);
    }
    if let Some(help) = help {
        b = b.help(tr(help));
    }
    if enabled {
        b = b.on_press(press);
    }
    b.build(&ink.k).key(key.to_string())
}

/// The one primary button of a footer (the kit's submit button).
pub fn prominent(ink: &Ink, key: &str, title: &str, enabled: bool, help: Option<&str>, press: impl Fn(&mut Clicke, &mut Tx) + 'static) -> El {
    let mut b = Button::new(tr(title)).variant(ButtonVariant::Submit).control_size(ControlSize::Large).disabled(!enabled);
    if let Some(help) = help {
        b = b.help(tr(help));
    }
    if enabled {
        b = b.on_press(press);
    }
    b.build(&ink.k).key(key.to_string())
}

/// A square glyph button (the kit's ghost icon button).
pub fn icon_button(ink: &Ink, key: &str, glyph: &'static Icon, title: &str, help: &str, enabled: bool, press: impl Fn(&mut Clicke, &mut Tx) + 'static) -> El {
    let mut b = rune_kit::IconButton::new(glyph)
        .variant(rune_kit::IconButtonVariant::Ghost)
        .control_size(ControlSize::Large)
        .label(tr(title))
        .help(tr(help))
        .disabled(!enabled);
    if enabled {
        b = b.on_press(press);
    }
    b.build(&ink.k).key(key.to_string())
}

// MARK: - Choices

/// The color of a chip's words and glyph.
pub fn chip_fg(ink: &Ink, selected: bool) -> Color { if selected { ink.label } else { ink.secondary } }

/// A compact choice (`GlassChoiceChip`): a small glyph and a title, raised when chosen.
pub fn chip(ink: &Ink, key: impl Into<String>, title: String, glyph: Option<El>, selected: bool, help: Option<String>, press: impl Fn(&mut Clicke, &mut Tx) + 'static) -> El {
    let mut b = row()
        .key(key.into())
        .h(CHIP_HEIGHT)
        .px(9.0)
        .gap(6.0)
        .radius(RADIUS)
        .items_center()
        .role("radio")
        .checked(selected)
        .label(title.clone());
    b = if selected { b.fill(ink.tile_hover).border(1.0, ink.border_strong) } else { b.border(1.0, ink.border) };
    if let Some(glyph) = glyph {
        b = b.child(glyph);
    }
    b = b.child(text(title).font(if selected { BODY_MEDIUM } else { BODY }).color(chip_fg(ink, selected)).nowrap());
    if let Some(help) = help {
        b = b.help(help);
    }
    if selected { b } else { ink.k.interactive(b).on_press(press) }
}

/// Choices flowing in rows (`GlassChoiceFlow`).
pub fn flow(key: &str, children: Vec<El>) -> El { row().key(key.to_string()).w_full().flex_wrap().gap(SPACING).children(children) }

/// A picture choice (`PictureChoice`): `content` clipped to a rounded tile, a ring when chosen.
#[allow(clippy::too_many_arguments)]
pub fn picture(ink: &Ink, key: impl Into<String>, title: String, size: [f32; 2], radius: f32, selected: bool, content: El, press: impl Fn(&mut Clicke, &mut Tx) + 'static) -> El {
    let radius = radius.min(8.0);
    let tile = el()
        .size(size[0], size[1])
        .radius(radius)
        .clip_rounded(radius)
        .fill(ink.tile)
        .child(content)
        .child(el().absolute(0.0, 0.0).size(size[0], size[1]).radius(radius).border(1.0, ink.border).inert());
    let mut b = el()
        .key(key.into())
        .size(size[0] + 6.0, size[1] + 6.0)
        .padding(3.0)
        .radius(radius + 3.0)
        .role("radio")
        .checked(selected)
        .label(title.clone())
        .help(title)
        .child(tile);
    if selected {
        b = b.border(1.5, ink.ink);
    } else {
        b = ink.k.interactive(b).on_press(press);
    }
    b
}

/// A color dot (`ColorSwatchButton`): a ring when chosen.
pub fn swatch(ink: &Ink, key: impl Into<String>, fill: Rgba, size: f32, selected: bool, press: impl Fn(&mut Clicke, &mut Tx) + 'static) -> El {
    let dot = el().size(size - 6.0, size - 6.0).radius((size - 6.0) / 2.0).fill(color(fill)).border(1.0, ink.border);
    let mut b = el().key(key.into()).size(size, size).padding(3.0).radius(size / 2.0).role("radio").checked(selected).label(format!("#{}", fill.to_hex())).child(dot);
    if selected {
        b = b.border(1.5, ink.ink);
    } else {
        b = b.on_press(press);
    }
    b
}

// MARK: - Color wells

/// A color well (`ColorPicker(…).labelsHidden()`): a swatch that opens a color picker in a
/// popover. `set` gets each color and whether the edit is done (released, or the popover
/// closed); `open` is whether this well's popover is the one open.
#[allow(clippy::too_many_arguments)]
pub fn color_well(
    ink: &Ink,
    overlays: &mut Vec<El>,
    key: &str,
    label: String,
    value: Rgba,
    open: bool,
    toggle: impl Fn(&mut Clicke, bool, &mut Tx) + Clone + 'static,
    set: impl Fn(&mut Clicke, Rgba, bool, &mut Tx) + Clone + 'static,
) -> El {
    let well = el()
        .key(format!("{key}-well"))
        .size(44.0, 24.0)
        .padding(3.0)
        .radius(RADIUS)
        .fill(ink.k.c.bg_button_neutral)
        .border(1.0, if open { ink.border_strong } else { ink.border })
        .role("button")
        .label(label.clone())
        .help(label.clone())
        .child(el().w_full().h_full().radius(3.0).fill(color(value)).border(1.0, ink.border));
    let opener = toggle.clone();
    let well = ink.k.interactive(well).on_press(move |s: &mut Clicke, tx: &mut Tx| opener(s, !open, tx));
    if !open {
        return well;
    }
    let hsv = Hsv::from_srgb([value.red as f32, value.green as f32, value.blue as f32]);
    let to_rgba = |hsv: Hsv| {
        let [r, g, b] = hsv.to_srgb();
        Rgba { red: r as f64, green: g as f64, blue: b as f64, alpha: 1.0 }
    };
    let (live, commit) = (set.clone(), set.clone());
    let picker = ColorPicker::new(hsv)
        .label(label.clone())
        .on_change(move |s: &mut Clicke, hsv: Hsv, tx: &mut Tx| live(s, to_rgba(hsv), false, tx))
        .on_commit(move |s: &mut Clicke, hsv: Hsv, tx: &mut Tx| commit(s, to_rgba(hsv), true, tx))
        .build(&ink.k);
    let closer = toggle.clone();
    Popover::new(format!("{key}-popover"))
        .anchor_key(format!("{key}-well"))
        .label(label)
        .open(true)
        .placement(Placement::Bottom)
        .child(picker)
        .on_close_tx(move |s: &mut Clicke, tx: &mut Tx| closer(s, false, tx))
        .build_overlay(&ink.k, overlays);
    well
}

/// A small aspect-ratio glyph (`CanvasAspectGlyph`): a rounded rect of `ratio` fitted in
/// `size`, dashed when `dashed` (Auto).
pub fn aspect_glyph(ratio: f64, size: [f32; 2], stroke: Color, dashed: bool) -> El {
    let [w, h] = size;
    let (gw, gh) = if ratio >= (w / h) as f64 { (w, (w as f64 / ratio) as f32) } else { ((h as f64 * ratio) as f32, h) };
    let shape = el().size(gw.max(3.0), gh.max(3.0)).radius(2.0).border(1.3, if dashed { stroke.alpha(0.6) } else { stroke });
    el().size(w, h).items_center().justify_center().child(shape)
}

// MARK: - Over the canvas

/// A bar floating over the canvas (a zoom control, a status): the panel's color, a hairline and
/// the kit's floating elevation.
pub fn floating(ink: &Ink, content: El) -> El {
    let bar = content.radius(8.0).fill(ink.section).border(1.0, ink.border);
    ink.k.elevate(bar, &ink.k.elevation.floating)
}

/// One of a floating bar's glyph buttons (zoom out, zoom in): the kit's ghost icon button.
pub fn bar_button(ink: &Ink, key: &str, glyph: &'static Icon, title: String, help: String, enabled: bool, press: impl Fn(&mut Clicke, &mut Tx) + 'static) -> El {
    let mut b = rune_kit::IconButton::new(glyph).variant(rune_kit::IconButtonVariant::Ghost).control_size(rune_kit::ControlSize::Large).label(title).help(help).disabled(!enabled);
    if enabled {
        b = b.on_press(press);
    }
    b.build(&ink.k).key(key.to_string())
}

/// A floating bar's zoom level: the percentage in mono, a button opening the zoom menu.
pub fn zoom_level(ink: &Ink, key: &str, level: String, label: String, help: String, press: impl Fn(&mut Clicke, &mut Tx) + 'static) -> El {
    ink.k
        .interactive(
            row()
                .key(key.to_string())
                .h(28.0)
                .min_w(52.0)
                .px(6.0)
                .radius(RADIUS)
                .items_center()
                .justify_center()
                .role("button")
                .has_popup(rune::HasPopup::Menu),
        )
        .label(label)
        .help(help)
        .on_press(press)
        .child(text(level).font(MONO).color(ink.label).nowrap())
}

/// Zoom out, the level and zoom in, as one bar floating over the canvas.
pub fn zoom_bar(ink: &Ink, key: &str, out: El, level: El, zoom_in: El) -> El {
    floating(ink, row().key(key.to_string()).h(36.0).px(4.0).gap(2.0).items_center().child(out).child(level).child(zoom_in))
}
