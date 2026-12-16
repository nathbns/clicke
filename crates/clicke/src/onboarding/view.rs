//! The welcome guide's window (`OnboardingView`, `OnboardingIntro`, `OnboardingMedia`,
//! `OnboardingScenes`), in OpenCode's language: on the left, a flat column with Clické's logo,
//! where the guide is, a title appearing letter by letter, a sentence and, under a hairline, the
//! buttons; on the right, on the deepest gray, the stage, where Clické is shown at work on the
//! page's macOS picture. Its shape changes from page to page (a screen, a window, a card) and it
//! glides between them.

use rune::{Color, Curve, Cx, El, Easing, LoopSpec, Spring, SurfaceFit, TextStyle, Transition, Tx, col, el, row, text};
use rune_kit::{ButtonVariant, ControlSize, Switch};

use super::pages::{self, Layout, Page, Scene};
use super::visuals::{self, black};
use super::{Intro, SIZE, landscape};
use crate::app::Clicke;
use crate::i18n::tr;
use crate::settings::form::Paint;
use crate::settings::glyphs;

/// The left column, flat, the full height of the window.
const PANEL_WIDTH: f32 = 400.0;
/// Room around the stage.
const STAGE_INSET: f32 = 24.0;
/// The stage's corners: a panel's.
const STAGE_RADIUS: f32 = 8.0;
/// The right side of the window, where the stage moves: x, y, width, height.
const STAGE_AREA: [f32; 4] =
    [PANEL_WIDTH + 1.0 + STAGE_INSET, STAGE_INSET, SIZE.0 - PANEL_WIDTH - 1.0 - 2.0 * STAGE_INSET, SIZE.1 - 2.0 * STAGE_INSET];
/// The films of the island cover 680 × 300 points of the top of the screen.
const FILMED_AREA: (f32, f32) = (680.0, 300.0);
const EASE_IN_OUT: Easing = Easing::cubic(0.42, 0.0, 0.58, 1.0);
/// The window's titlebar band, where the traffic lights sit.
const TITLEBAR: f32 = 52.0;

pub(super) fn view(s: &Clicke, cx: &mut Cx<Clicke>) -> El {
    // Dark, whatever the Mac's appearance (the window's color scheme).
    let p = Paint::for_appearance(true);
    let animated = !cx.is_reduced_motion() && !s.onboarding.reduce_motion;
    let all = pages::pages(s);
    let index = s.onboarding.index.min(all.len() - 1);
    let page = &all[index];
    let picture = landscape_index(s, index);
    let mut root = el().size(SIZE.0, SIZE.1).fill(Color::BLACK);
    if s.onboarding.intro == Intro::Over || !animated {
        let backdrop = el().key("backdrop").absolute(0.0, 0.0).size(SIZE.0, SIZE.1).fill(p.k.c.bg_deep).inert().transition(Transition::opacity());
        let panel = panel(&p, page, index, all.len(), animated)
            .key("panel")
            .transition(Transition::opacity())
            .transition_motion(Curve::tween(0.6, EASE_IN_OUT), Curve::tween(0.3, EASE_IN_OUT));
        let stage = stage(s, &p, page, picture, animated).transition(Transition::opacity());
        root = root.child(backdrop).child(panel).child(stage);
    } else {
        root = root.child(intro(s, &all[0].title, animated));
    }
    root
}

/// Which landscape a page shows (a different one on each page when there are enough).
fn landscape_index(s: &Clicke, index: usize) -> Option<usize> {
    let count = s.onboarding.landscapes.len();
    (count > 0).then(|| index % count)
}

fn landscape_view(s: &Clicke, picture: Option<usize>, size: (f32, f32)) -> El {
    landscape::view(picture.and_then(|i| s.onboarding.landscapes.get(i)), size)
}

// MARK: Panel

fn panel(p: &Paint, page: &Page, index: usize, count: usize, animated: bool) -> El {
    let header = row()
        .key("header")
        .items_center()
        .gap(10.0)
        .child(glyphs::logo(24.0))
        .child(text("Clické").font(TextStyle::new(14.0, 600.0).lh(18.0)).color(p.label))
        .child(el().grow(1.0))
        .child(visuals::progress(count, index));

    // The page's words, in one place: the next page's fade in where the last ones fade out.
    let mut words = col()
        .key(format!("text-{}", page.id))
        .transition(Transition::opacity())
        .transition_motion(Curve::tween(0.35, EASE_IN_OUT), Curve::tween(0.25, EASE_IN_OUT))
        .child(visuals::reveal_text(&format!("title-{}", page.id), &page.title, TextStyle::new(30.0, 650.0).lh(36.0), p.label, animated))
        .child(text(page.message.clone()).font(TextStyle::new(14.0, 400.0).lh(21.0)).color(p.secondary).wrap().pt(12.0));
    if !page.points.is_empty() {
        words = words.child(visuals::points(&page.points, p.icon_muted, p.label).pt(24.0));
    }

    let k = &p.k;
    let mut buttons = row().key("buttons").w_full().h(68.0).px(24.0).gap(8.0).items_center();
    if index > 0 {
        buttons = buttons.child(visuals::button(k, "back", ButtonVariant::Ghost, tr("Back"), |s, tx| super::go(s, -1, tx)));
    }
    buttons = buttons.child(el().grow(1.0));
    if let Some(action) = page.secondary {
        buttons = buttons.child(visuals::button(k, "secondary", ButtonVariant::Neutral, action.title(), move |s, tx| super::perform(s, action, tx)));
    }
    let primary = page.primary;
    buttons = buttons.child(visuals::button(k, "primary", ButtonVariant::Contrast, primary.title(), move |s, tx| super::perform(s, primary, tx)));

    col()
        .absolute(0.0, 0.0)
        .size(PANEL_WIDTH + 1.0, SIZE.1)
        .fill(p.window)
        .child(
            col()
                .w(PANEL_WIDTH)
                .grow(1.0)
                .px(32.0)
                .pt(TITLEBAR + 8.0)
                .child(header)
                .child(words.pt(44.0))
                .child(el().grow(1.0).min_h(20.0)),
        )
        .child(el().key("buttons-edge").w(PANEL_WIDTH).h(1.0).fill(p.section_border).a11y_hidden())
        .child(buttons.w(PANEL_WIDTH))
        .child(el().key("edge").absolute(PANEL_WIDTH, 0.0).size(1.0, SIZE.1).fill(p.section_border).a11y_hidden())
        .window_drag()
}

// MARK: Stage

/// Where the stage is for a layout, in the window: x, y, width, height.
pub fn frame_of(layout: Layout) -> [f32; 4] {
    let [ax, ay, aw, ah] = STAGE_AREA;
    let (mid_x, mid_y) = (ax + aw / 2.0, ay + ah / 2.0);
    let (w, h) = match layout {
        Layout::Screen => return STAGE_AREA,
        // The film's shape, as large as fits.
        Layout::Window(aspect) => {
            let (w, h) = (aw - 24.0, ((aw - 24.0) / aspect).round());
            if h > ah - 24.0 { (((ah - 24.0) * aspect).round(), ah - 24.0) } else { (w, h) }
        }
        Layout::Card => (340.0, 280.0),
    };
    [mid_x - w / 2.0, mid_y - h / 2.0, w, h]
}

/// The page's media, in a frame whose shape and place follow the page's layout: a panel's
/// corners, a hairline over it, the kit's floating shadow. Nothing in it takes clicks.
fn stage(s: &Clicke, p: &Paint, page: &Page, picture: Option<usize>, animated: bool) -> El {
    let [x, y, w, h] = frame_of(page.layout);
    let radius = if page.layout == Layout::Card { 12.0 } else { STAGE_RADIUS };
    let glide: rune::Anim = if animated { Spring::from_response(0.7, 0.92).into() } else { Curve::tween(0.3, EASE_IN_OUT).into() };
    let scene_transition = if animated { Transition::opacity().combined(Transition::scale(0.98)) } else { Transition::opacity() };
    let scene = scene(s, p, page, picture, (w, h), animated).key(format!("scene-{}", page.id)).transition(scene_transition);
    let rim = el().key("rim").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(radius).border(1.0, p.section_border).inert();
    let frame = el()
        .key("stage")
        .absolute(x, y)
        .size(w, h)
        .radius(radius)
        .fill(p.section)
        .clip_rounded(radius)
        .frame_motion(glide)
        .inert()
        .a11y_hidden()
        .child(scene)
        .child(rim);
    crate::settings::form::elevate(frame, &p.k.elevation.floating)
}

fn scene(s: &Clicke, p: &Paint, page: &Page, picture: Option<usize>, size: (f32, f32), animated: bool) -> El {
    match page.scene {
        Scene::Screen { video, pill } => {
            let bottom = pill.then(|| visuals::keystroke_pill(&keycap_labels(s)));
            screen(s, picture, size, video, bottom, animated)
        }
        Scene::Permission => permission(s, p, picture, size, animated),
        Scene::Video { name, .. } => film(s, p, name, size),
        Scene::LiveKeys => live_keys(s, p, picture, size, animated),
    }
}

/// The page's picture as a screen, with Clické's island filmed at the top of it (where it
/// lives, under the menu bar) and, if any, something at the bottom (the shortcut's keys).
fn screen(s: &Clicke, picture: Option<usize>, size: (f32, f32), video: Option<&str>, bottom: Option<El>, animated: bool) -> El {
    let mut picture_el = landscape_view(s, picture, size);
    if animated {
        // A slow drift, like a camera breathing.
        picture_el = picture_el.looping(LoopSpec::scale(28.0, 0.0, 1.0, 1.06));
    }
    let mut out = el().size(size.0, size.1).clip_rounded(0.0).child(picture_el);
    if let Some(player) = video.and_then(|name| super::player(s, name)) {
        out = out.child(el().absolute(0.0, 0.0).size(size.0, size.0 * FILMED_AREA.1 / FILMED_AREA.0).video(player, SurfaceFit::Fit));
    }
    if let Some(bottom) = bottom {
        out = out.child(row().pin(Some(0.0), None, Some(0.0), Some(34.0)).center().child(bottom));
    }
    out
}

/// A film of the editor, letterboxed; the panel color until it loads.
fn film(s: &Clicke, p: &Paint, name: &str, size: (f32, f32)) -> El {
    let base = el().size(size.0, size.1).fill(p.section);
    match super::player(s, name) {
        Some(player) => base.video(player, SurfaceFit::Fit),
        None => base,
    }
}

/// Screen Recording as it looks in System Settings: Clické's row and its switch, in a flat
/// panel on the page's picture. The switch turns on when it's allowed.
fn permission(s: &Clicke, p: &Paint, picture: Option<usize>, size: (f32, f32), animated: bool) -> El {
    let granted = s.onboarding.granted;
    let switch = Switch::new(granted).label("Clické").hide_label().control_size(ControlSize::Regular).build(&p.k).key("permission-switch");
    let app_row = row()
        .w_full()
        .h(56.0)
        .px(14.0)
        .gap(12.0)
        .items_center()
        .child(glyphs::logo(30.0))
        .child(text("Clické").font(TextStyle::new(14.0, 530.0)).color(p.label))
        .child(el().grow(1.0))
        .child(switch);
    let footer = if granted {
        row()
            .gap(6.0)
            .items_center()
            .child(rune::icon(&rune_theme_opencode::icons::CIRCLE_CHECK, 14.0).color(p.k.c.success.icon))
            .child(text(tr("Allowed")).font(TextStyle::new(12.0, 400.0).lh(16.0)).color(p.secondary))
            .key("permission-allowed")
    } else {
        text(tr("Privacy & Security, in System Settings")).font(TextStyle::new(12.0, 400.0).lh(16.0)).color(p.secondary).key("permission-where")
    };
    let hairline = || el().w_full().h(1.0).fill(p.separator);
    let card = col()
        .w(330.0)
        .child(text(tr("Screen & System Audio Recording")).font(TextStyle::new(13.0, 600.0).lh(18.0)).color(p.label).wrap().w_full().px(14.0).pt(12.0).pb(11.0))
        .child(hairline())
        .child(app_row)
        .child(hairline())
        .child(footer.px(14.0).py(10.0));
    let panel = visuals::panel(card, 8.0).clip_rounded(8.0);
    screen(s, picture, size, None, None, animated).child(el().absolute(0.0, 0.0).size(size.0, size.1).center().child(panel))
}

/// The capture shortcut as keys that light up as the user presses them, on a flat panel.
fn live_keys(s: &Clicke, p: &Paint, picture: Option<usize>, size: (f32, f32), animated: bool) -> El {
    let content = match s.settings.area_hotkey {
        Some(hotkey) => {
            let mut keys: Vec<El> = Vec::new();
            for (flag, symbol) in MODIFIERS {
                if hotkey.has(flag) {
                    keys.push(visuals::keycap(symbol, s.onboarding.held_mods & flag != 0, 72.0));
                }
            }
            let label = crate::settings::key_label(hotkey.key_code);
            keys.push(visuals::keycap(&label, s.onboarding.held_key == Some(hotkey.key_code), 72.0));
            row().gap(12.0).children(keys)
        }
        None => row().child(rune::icon(&glyphs::CAMERA_VIEWFINDER, 72.0).color(p.icon)),
    };
    let plate = visuals::panel(content.padding(24.0), 14.0);
    screen(s, picture, size, None, None, animated).child(el().absolute(0.0, 0.0).size(size.0, size.1).center().child(plate))
}

const MODIFIERS: [(u64, &str); 4] = [
    (clicke_core::hotkey::flags::CONTROL, "⌃"),
    (clicke_core::hotkey::flags::OPTION, "⌥"),
    (clicke_core::hotkey::flags::SHIFT, "⇧"),
    (clicke_core::hotkey::flags::COMMAND, "⌘"),
];

/// The capture shortcut's keys ("⇧", "⌘", "4"), or ⇧⌘4 when there's none.
fn keycap_labels(s: &Clicke) -> Vec<String> {
    match s.settings.area_hotkey {
        Some(h) => h.modifier_symbols().into_iter().map(String::from).chain([crate::settings::key_label(h.key_code)]).collect(),
        None => ["⇧", "⌘", "4"].map(String::from).to_vec(),
    }
}

// MARK: Intro

/// On black, the light of the first page's picture rises like a sunrise, Clické's icon comes up
/// into it, and the welcome line appears letter by letter. A click, Return or Space skips it.
fn intro(s: &Clicke, title: &str, animated: bool) -> El {
    let phase = s.onboarding.intro;
    let rise = Spring::from_response(1.3, 0.9);
    let mut layer = el()
        .key("intro")
        .absolute(0.0, 0.0)
        .size(SIZE.0, SIZE.1)
        .fill(Color::BLACK)
        .clip_rounded(0.0)
        .transition(Transition::opacity())
        .transition_motion(Curve::tween(0.3, EASE_IN_OUT), Curve::tween(0.6, EASE_IN_OUT))
        .on_press(|s: &mut Clicke, _tx: &mut Tx| super::end_intro(s))
        .role("button")
        .label(title.to_string());
    if phase >= Intro::Risen {
        // The glow: the picture, blurred and dimmed, rising from below like daylight; a dark
        // vignette over it keeps its edges out of sight while it rises.
        let glow = landscape_view(s, landscape_index(s, 0), SIZE)
            .blur(50.0)
            .saturate(1.3)
            .brightness(1.1)
            .opacity(0.9)
            .absolute(0.0, 0.0)
            .key("intro-glow")
            .transition(Transition::offset(0.0, 80.0).combined(Transition::opacity()).combined(Transition::scale(0.85)))
            .transition_motion(rise, Curve::tween(0.3, EASE_IN_OUT))
            .inert();
        let vignette = el()
            .absolute(0.0, 0.0)
            .size(SIZE.0, SIZE.1)
            .radial_gradient([0.5, 0.62], 560.0, [(0.0, Color::TRANSPARENT), (0.45, black(0.3)), (0.8, black(0.88)), (1.0, Color::BLACK)])
            .key("intro-vignette")
            .inert();
        layer = layer.child(glow).child(vignette);
    }
    let mut stack = col().absolute(0.0, 0.0).size(SIZE.0, SIZE.1).center().gap(28.0).offset(0.0, -10.0).inert();
    if phase >= Intro::Risen {
        let logo = el()
            .size(120.0, 120.0)
            .child(el().absolute(12.0, 12.0).size(96.0, 96.0).radius(22.0).fill(black(0.4)).shadow(12.0, 48.0, black(0.5)))
            .child(glyphs::logo(120.0).absolute(0.0, 0.0))
            .key("intro-logo")
            .transition(Transition::offset(0.0, 26.0).combined(Transition::opacity()).combined(Transition::scale(0.86)))
            .transition_motion(rise, Curve::tween(0.3, EASE_IN_OUT));
        stack = stack.child(logo);
    } else {
        stack = stack.child(el().size(120.0, 120.0));
    }
    let mut line = row().h(44.0).center();
    if phase >= Intro::Title {
        line = line.child(visuals::reveal_text("intro-title", title, TextStyle::new(34.0, 700.0), Color::WHITE, animated));
    }
    layer.child(stack.child(line))
}
