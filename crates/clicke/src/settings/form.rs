//! Settings' forms in OpenCode's language: quiet section titles (sentence case, muted, 12/530)
//! over flat boxes (the panel color, a 1 px border, radius 8), a label (and a secondary line)
//! on the left of each row, its control on the right, hairlines between rows, a footer below.
//! Values and keys are set in IBM Plex Mono. Settings, the history's and the privacy options,
//! the island's pane and the templates' gallery build on these.

use rune::{Color, Cx, El, Icon, PopupMenu, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Button, ControlSize, Keybind, KeybindMetrics, Kit, Switch};
use rune_theme_opencode::icons as oc;

use crate::app::Clicke;
use crate::ui;

/// A row's label (Inter 13, the kit's `ty.ui`).
pub const BODY: TextStyle = TextStyle::new(13.0, 440.0).lh(18.0).tracking(-0.04);
/// A strong label.
pub const BODY_BOLD: TextStyle = TextStyle::new(13.0, 530.0).lh(18.0).tracking(-0.04);
/// The secondary line under a row's label.
pub const SUBTITLE: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
/// Footers and help.
pub const CALLOUT: TextStyle = TextStyle::new(12.0, 400.0).lh(17.0);
/// A section's title: small and quiet (in the muted color).
pub const SECTION: TextStyle = TextStyle::new(12.0, 530.0).lh(16.0);
/// Values, sizes, paths and keys.
pub const MONO: TextStyle = TextStyle::new(12.0, 400.0).mono().lh(16.0);

/// Room inside a section's rows, left and right.
const ROW_X: f32 = 14.0;

/// The colors of a form in this window's appearance.
#[derive(Clone)]
pub struct Paint {
    pub dark: bool,
    /// The kit, its keycaps in mono.
    pub k: Kit,
    pub label: Color,
    pub secondary: Color,
    /// The faintest text: placeholders, counters.
    pub faint: Color,
    pub separator: Color,
    /// The window's page.
    pub window: Color,
    /// A section's box (the panel color).
    pub section: Color,
    pub section_border: Color,
    /// The selected row of a list.
    pub selected: Color,
    pub hover: Color,
    pub icon: Color,
    pub icon_muted: Color,
}

impl Paint {
    pub fn new(cx: &Cx<Clicke>) -> Paint { Paint::for_appearance(cx.system_dark()) }

    pub fn for_appearance(dark: bool) -> Paint {
        let mut k = rune_theme_opencode::kit(dark).clone();
        k.metrics.keybind = Some(KeybindMetrics {
            height: 20.0,
            padding_x: 5.0,
            radius: k.radius.sm,
            border_width: 1.0,
            border_color: k.c.border_base,
            label: TextStyle::new(11.5, 500.0).mono().lh(14.0),
            fill: Some(k.c.layer_01),
            text_color: Some(k.c.text_base),
        });
        let c = &k.c;
        Paint {
            dark,
            label: ui::tone::label(dark),
            secondary: ui::tone::secondary_label(dark),
            faint: ui::tone::tertiary_label(dark),
            separator: c.border_muted,
            window: ui::tone::window_bg(dark),
            section: ui::tone::content_bg(dark),
            section_border: ui::tone::border(dark),
            selected: if dark { ui::tone::layer_hover(dark) } else { c.layer_03 },
            hover: c.hover,
            icon: c.icon_base,
            icon_muted: c.icon_muted,
            k,
        }
    }
}

/// A form: its sections one under the other.
pub fn form(sections: impl IntoIterator<Item = El>) -> El {
    col().key("form").w_full().px(24.0).pt(4.0).pb(28.0).gap(22.0).children(sections)
}

/// A section's title, quiet: sentence case as written, muted, 12/530.
pub fn section_title(p: &Paint, key: &str, title: String) -> El {
    text(title).key(key.to_string()).font(SECTION).color(p.secondary).ml(2.0).role("heading")
}

/// A section: an optional title, its rows in a flat bordered box, an optional footer.
pub fn section(p: &Paint, key: &str, header: Option<String>, rows: Vec<El>, footer: Option<El>) -> El {
    let mut boxed = col().key("rows").w_full().radius(8.0).fill(p.section).border(1.0, p.section_border).clip_rounded(8.0);
    let count = rows.len();
    for (i, r) in rows.into_iter().enumerate() {
        boxed = boxed.child(r);
        if i + 1 < count {
            boxed = boxed.child(el().key(format!("sep{i}")).w_full().h(1.0).px(ROW_X).child(el().w_full().h(1.0).fill(p.separator)).a11y_hidden());
        }
    }
    let mut out = col().key(key.to_string()).w_full().gap(8.0);
    if let Some(h) = header {
        out = out.child(section_title(p, "header", h));
    }
    if count > 0 {
        out = out.child(boxed);
    }
    if let Some(f) = footer {
        out = out.child(el().key("footer").w_full().px(2.0).child(f));
    }
    out
}

/// A row: the label (and a secondary line under it) on the left, `control` on the right.
pub fn row_el(p: &Paint, key: &str, title: &str, subtitle: Option<String>, control: El) -> El {
    let subtitle = subtitle.map(|sub| text(sub).key("subtitle").font(SUBTITLE).color(p.secondary).wrap());
    row_with(p, key, title, subtitle, control)
}

/// A row whose secondary line is set in mono ("~/Desktop").
pub fn row_mono(p: &Paint, key: &str, title: &str, value: String, control: El) -> El {
    row_with(p, key, title, Some(text(value).key("subtitle").font(MONO).color(p.secondary).truncate()), control)
}

/// A row with any secondary line.
pub fn row_with(p: &Paint, key: &str, title: &str, subtitle: Option<El>, control: El) -> El {
    let labels = col().key("labels").gap(2.0).shrink().child(text(title.to_string()).key("title").font(BODY).color(p.label).wrap()).children(subtitle);
    row()
        .key(key.to_string())
        .w_full()
        .min_h(48.0)
        .px(ROW_X)
        .py(10.0)
        .gap(16.0)
        .center_y()
        .justify_between()
        .child(labels)
        .child(el().key("control").shrink_by(0.0).child(control))
}

/// A row whose whole width says something (a message, a footer-like line).
pub fn note_row(p: &Paint, key: &str, content: El) -> El {
    let _ = p;
    row().key(key.to_string()).w_full().min_h(44.0).px(ROW_X).py(10.0).center_y().child(content.grow(1.0).shrink())
}

/// A switch row ("Copy to clipboard").
pub fn toggle_row(p: &Paint, key: &str, title: &str, subtitle: Option<String>, on: bool, enabled: bool, flip: fn(&mut Clicke, &mut Tx)) -> El {
    let mut switch = Switch::new(on).label(title.to_string()).hide_label().control_size(ControlSize::Small);
    if enabled {
        switch = switch.on_toggle_tx(flip);
    } else {
        switch = switch.state(rune_kit::State::Disabled);
    }
    let r = row_el(p, key, title, subtitle, switch.build(&p.k).key("switch"));
    if enabled { r } else { r.opacity(0.45) }
}

/// A push button ("Choose…").
pub fn button(p: &Paint, key: &str, title: &str, enabled: bool, press: impl Fn(&mut Clicke, &mut Tx) + 'static) -> El {
    Button::new(title.to_string()).control_size(ControlSize::Regular).disabled(!enabled).on_press(press).build(&p.k).key(key.to_string())
}

/// A small push button (footers, "Use Anyway").
pub fn small_button(p: &Paint, key: &str, title: &str, press: impl Fn(&mut Clicke, &mut Tx) + 'static) -> El {
    Button::new(title.to_string()).control_size(ControlSize::Small).on_press(press).build(&p.k).key(key.to_string())
}

/// A pop-up button (`Picker`): the kit's neutral button with the chosen title and a chevron; a
/// press opens a native menu with the choice checked, under the pointer like `NSPopUpButton`.
pub fn popup(p: &Paint, key: &str, options: Vec<(String, String)>, selected: &str, enabled: bool, pick: fn(&mut Clicke, &str, &mut Tx)) -> El {
    let title = options.iter().find(|(id, _)| id == selected).map(|(_, t)| t.clone()).unwrap_or_default();
    let selected_id = selected.to_string();
    let anchor = key.to_string();
    Button::new(title)
        .control_size(ControlSize::Regular)
        .trailing_with(|ink| icon(&oc::CHEVRON_DOWN, 14.0).color(ink).ml(-2.0).mr(-4.0))
        .disabled(!enabled)
        .on_press(move |_s: &mut Clicke, tx: &mut Tx| {
            let menu = PopupMenu::picker(options.iter().map(|(id, t)| (id.clone(), t.clone())), &selected_id);
            tx.popup_menu(menu, anchor.as_str(), move |s: &mut Clicke, id: Option<&str>, tx: &mut Tx| {
                if let Some(id) = id {
                    pick(s, id, tx);
                }
            });
        })
        .build(&p.k)
        .has_popup(rune::HasPopup::Menu)
        .key(key.to_string())
}

/// A secondary line of text (footers, help).
pub fn footnote(p: &Paint, key: &str, message: String) -> El {
    text(message).key(key.to_string()).font(CALLOUT).color(p.secondary).wrap()
}

/// A value set in mono, muted ("1.2 GB", "~/Desktop").
pub fn mono_value(p: &Paint, key: &str, value: String) -> El {
    text(value).key(key.to_string()).font(MONO).color(p.secondary)
}

/// Keys as mono keycaps: "⇧", "⌘", "4".
pub fn keycaps<S: AsRef<str>>(p: &Paint, keys: &[S]) -> El {
    Keybind::new(keys).keep_case().build(&p.k)
}

/// The warning sign, in the kit's warning color.
pub fn warning_glyph(p: &Paint, size: f32) -> El {
    status_glyph(&oc::WARNING, size, p.k.c.warning.icon)
}

/// The "can't be used" sign, in the kit's danger color.
pub fn invalid_glyph(p: &Paint, size: f32) -> El {
    status_glyph(&oc::CIRCLE_BAN_SIGN, size, p.k.c.danger.icon)
}

/// The kit's elevation layers on an element that floats over others.
pub fn elevate(e: El, layers: &[rune::Shadow]) -> El {
    layers.iter().fold(e, |e, s| e.box_shadow(*s))
}

fn status_glyph(glyph: &'static Icon, size: f32, color: Color) -> El {
    el().size(size, size).center().child(icon(glyph, size).color(color)).a11y_hidden()
}

/// A warning before a line of text (footers).
pub fn warning_line(p: &Paint, key: &str, message: String) -> El {
    row()
        .key(key.to_string())
        .gap(6.0)
        .items_start()
        .child(el().pt(1.5).child(warning_glyph(p, 14.0)))
        .child(text(message).font(CALLOUT).color(p.secondary).wrap().shrink())
}
