//! The Studio's flows without a window: modes, their keys, and edits as undo steps.

use clicke_core::document::LayerCrop;
use clicke_core::document::modes::ModeId;
use rune::{Key, KeyEvent, Mods, Tx};

use super::inspector::{self, Page};
use super::scenes::{demo, demo_image};
use super::{modes, set_session, studio};
use crate::app::Clicke;

fn studio_with_one_layer() -> Clicke {
    let mut s = Clicke::new();
    set_session(&mut s, Some(demo(vec![demo_image(640, 400, 1.0, 0)], |_| {})), 1_765_700_000_000);
    s.editor.is_open = true;
    let id = s.editor.session.as_ref().and_then(|x| x.doc.items.first()).map(|i| i.id);
    s.editor.session.as_mut().expect("a document").selected = id;
    s
}

fn press(s: &mut Clicke, key: Key, mods: Mods) -> bool { studio::on_key(s, &KeyEvent { key, mods }, &mut Tx::default()) }

fn command() -> Mods { Mods { cmd: true, ..Mods::default() } }

fn layer_crop(s: &Clicke) -> LayerCrop { s.editor.session.as_ref().and_then(|x| x.doc.items.first()).map(|i| i.crop).expect("a layer") }

#[test]
fn command_k_and_shift_command_t_toggle_their_modes() {
    let mut s = studio_with_one_layer();
    assert_eq!(modes::current(&s), ModeId::STYLE);
    assert!(press(&mut s, Key::Command('k'), command()));
    assert_eq!(modes::current(&s), ModeId::CROP);
    assert!(s.editor.session.as_ref().is_some_and(|x| x.crop.is_some()));
    assert!(press(&mut s, Key::Command('k'), command()));
    assert_eq!(modes::current(&s), ModeId::STYLE);
    assert!(press(&mut s, Key::Command('t'), Mods { shift: true, ..command() }));
    assert_eq!(modes::current(&s), ModeId::TEXT);
    assert!(press(&mut s, Key::Escape, Mods::default()));
    assert_eq!(modes::current(&s), ModeId::STYLE);
}

#[test]
fn a_crop_applies_with_return_as_one_undo_step() {
    let mut s = studio_with_one_layer();
    press(&mut s, Key::Command('k'), command());
    let crop = s.editor.session.as_mut().and_then(|x| x.crop.as_mut()).expect("cropping");
    let [w, h] = crop.image_pixel_size;
    crop.pixel_rect = [w * 0.25, h * 0.25, w * 0.5, h * 0.5];
    assert!(press(&mut s, Key::Enter, Mods::default()));
    assert_eq!(modes::current(&s), ModeId::STYLE);
    assert!(!layer_crop(&s).is_full());
    assert!(press(&mut s, Key::Command('z'), command()));
    assert!(layer_crop(&s).is_full());
}

#[test]
fn escape_cancels_a_crop() {
    let mut s = studio_with_one_layer();
    press(&mut s, Key::Command('k'), command());
    let crop = s.editor.session.as_mut().and_then(|x| x.crop.as_mut()).expect("cropping");
    crop.pixel_rect = [0.0, 0.0, 40.0, 40.0];
    assert!(press(&mut s, Key::Escape, Mods::default()));
    assert_eq!(modes::current(&s), ModeId::STYLE);
    assert!(layer_crop(&s).is_full());
}

#[test]
fn inspector_edits_undo() {
    let mut s = studio_with_one_layer();
    let padding = s.editor.session.as_ref().map(|x| x.doc.config.padding).expect("a document");
    inspector::edit(&mut s, &mut Tx::default(), |doc, _| doc.config.padding = padding + 40.0);
    assert_eq!(s.editor.session.as_ref().map(|x| x.doc.config.padding), Some(padding + 40.0));
    assert!(super::undo(&mut s, &mut Tx::default()));
    assert_eq!(s.editor.session.as_ref().map(|x| x.doc.config.padding), Some(padding));
}

#[test]
fn the_page_shown_is_remembered_per_session() {
    let mut s = studio_with_one_layer();
    s.editor.studio.inspector.page = Some(Page::Canvas);
    assert_eq!(s.editor.studio.inspector.page(), Page::Canvas);
}
