use super::*;

#[test]
fn icons_read_as_characters_are_dropped() {
    assert_eq!(without_icon_noise("9 Account"), "Account");
    assert_eq!(without_icon_noise("• Notifications"), "Notifications");
    assert_eq!(without_icon_noise("3 items"), "3 items");
    assert_eq!(without_icon_noise("Settings"), "Settings");
}

#[test]
fn folding_drops_case_accents_and_signs() {
    assert_eq!(fold("Mot de passe :"), "mot de passe");
    assert_eq!(fold("Réglages — Général"), "reglages general");
    assert_eq!(fold("E-mail"), "e mail");
    assert!(is_code("let x = 1;"));
    assert!(is_code("func make() {"));
    assert!(!is_code("Welcome back"));
}

#[test]
fn ties_keep_the_first_like_swift() {
    assert_eq!(first_max([(0, 3.0), (1, 3.0), (2, 1.0)], |v| v.1).map(|v| v.0), Some(0));
    assert_eq!(first_min([(0, 1.0), (1, 1.0)], |v| v.1).map(|v| v.0), Some(0));
}

/// A light page: a big title, an instruction, a blue button, a sidebar of five items.
fn page() -> (Bitmap, Vec<(String, Rect)>) {
    let (w, h) = (1000u32, 600u32);
    let button = [600.0, 400.0, 180.0, 48.0];
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f64, y as f64);
            let on_button = fx >= button[0] && fx < button[0] + button[2] && fy >= button[1] && fy < button[1] + button[3];
            rgba.extend_from_slice(if on_button { &[10, 132, 255, 255] } else { &[250, 250, 250, 255] });
        }
    }
    let px = Rect::new;
    let mut lines = vec![
        ("Welcome to Acme".to_owned(), px(300.0, 60.0, 400.0, 44.0)),
        ("Click Save changes to keep your settings".to_owned(), px(300.0, 200.0, 420.0, 18.0)),
        ("Save changes".to_owned(), px(630.0, 415.0, 120.0, 18.0)),
    ];
    for (i, name) in ["General", "Appearance", "Privacy", "Accounts", "Advanced"].iter().enumerate() {
        lines.push((name.to_string(), px(20.0, 120.0 + i as f64 * 40.0, 90.0, 18.0)));
    }
    for (i, text) in ["Theme", "Language", "Updates"].iter().enumerate() {
        lines.push((text.to_string(), px(300.0, 260.0 + i as f64 * 40.0, 80.0, 18.0)));
    }
    (Bitmap::new(w, h, 1.0, rgba).unwrap(), lines)
}

#[test]
fn a_page_is_read_into_roles_and_a_kind() {
    let (image, lines) = page();
    let sheet = read(&image, &lines, &[], &[], false);
    let role = |text: &str| sheet.elements.iter().find(|e| e.text.as_deref() == Some(text)).map(|e| e.role);
    assert_eq!(role("Welcome to Acme"), Some(Role::Title));
    assert_eq!(role("Save changes"), Some(Role::PrimaryButton));
    assert_eq!(role("Click Save changes to keep your settings"), Some(Role::Instruction));
    assert_eq!(role("General"), Some(Role::Navigation));
    // The navigation first, then top to bottom.
    assert_eq!(sheet.elements[0].role, Role::Navigation);
    assert!(!sheet.is_dark);
    assert_eq!(sheet.kind, Kind::Settings, "{:?}", sheet.scores);
}

#[test]
fn a_secret_fields_value_is_sensitive_and_solid() {
    let image = Bitmap::new(400, 300, 1.0, vec![255u8; 400 * 300 * 4]).unwrap();
    let lines = vec![
        ("Card number".to_owned(), Rect::new(20.0, 40.0, 100.0, 14.0)),
        ("4242 4242 4242 4242".to_owned(), Rect::new(20.0, 60.0, 160.0, 14.0)),
        ("08/29".to_owned(), Rect::new(200.0, 60.0, 40.0, 14.0)),
    ];
    let sheet = read(&image, &lines, &[], &[], false);
    assert_eq!(sheet.elements.iter().find(|e| e.text.as_deref() == Some("4242 4242 4242 4242")).map(|e| e.role), Some(Role::FieldValue));
    assert_eq!(sheet.sensitive.len(), 2, "the value, and the expiry beside it");
    assert_eq!(sheet.solid, [true, true]);
}

#[test]
fn the_sampler_reads_a_plain_fill() {
    let sampler = PixelSampler::from_pixels(4, 4, [200u8, 10, 10, 255].repeat(16));
    let stats = sampler.ring(Rect::UNIT, None);
    assert!(stats.share > 0.99 && stats.saturation() > 0.9);
}
