//! Reading order and paragraph assembly on synthetic geometry (no OCR).

use super::*;

fn line(text: &str, x: f64, y: f64, w: f64) -> TextLine { TextLine::new(text, 1.0, Rect::new(x, y, w, 20.0)) }

fn line_h(text: &str, x: f64, y: f64, w: f64, h: f64) -> TextLine { TextLine::new(text, 1.0, Rect::new(x, y, w, h)) }

/// Default width: 10 px a character, as the Swift tests' `testLine`.
fn short(text: &str, x: f64, y: f64) -> TextLine { line(text, x, y, 10.0 * text.chars().count() as f64) }

fn smart(lines: &[TextLine]) -> String { TextParagraphs::new(TextParagraphAssembler::paragraphs(lines)).text(LineBreakStyle::Smart) }

fn texts(lines: &[TextLine]) -> Vec<String> { TextParagraphAssembler::paragraphs(lines).iter().map(|p| p.text(LineBreakStyle::Smart)).collect() }

#[test]
fn two_columns_are_read_one_after_the_other() {
    let lines = [
        line("Première colonne de texte qui", 0.0, 0.0, 300.0),
        line("Seconde colonne, lue après", 400.0, 0.0, 280.0),
        line("continue sur plusieurs lignes", 0.0, 28.0, 300.0),
        line("la première dans l’ordre", 400.0, 28.0, 280.0),
        line("avant de s’arrêter ici.", 0.0, 56.0, 200.0),
        line("de lecture naturel.", 400.0, 56.0, 190.0),
    ];
    assert_eq!(
        smart(&lines),
        "Première colonne de texte qui continue sur plusieurs lignes avant de s’arrêter ici.\n\nSeconde colonne, lue après la première dans l’ordre de lecture naturel."
    );
}

#[test]
fn title_above_columns_comes_first() {
    let lines = [
        line_h("Un titre centré au-dessus des deux colonnes", 150.0, 0.0, 400.0, 30.0),
        line("Gauche ligne un assez longue pour être", 0.0, 70.0, 300.0),
        line("Droite ligne un assez longue pour être", 400.0, 70.0, 300.0),
        line("Gauche ligne deux.", 0.0, 98.0, 150.0),
        line("Droite ligne deux.", 400.0, 98.0, 150.0),
    ];
    assert_eq!(texts(&lines), [
        "Un titre centré au-dessus des deux colonnes",
        "Gauche ligne un assez longue pour être Gauche ligne deux.",
        "Droite ligne un assez longue pour être Droite ligne deux.",
    ]);
}

#[test]
fn table_cells_are_read_row_by_row() {
    let rows = [["Produit", "Quantité", "Prix"], ["Clavier", "3", "49,90 €"], ["Souris", "5", "19,00 €"]];
    let mut lines = Vec::new();
    for (r, row) in rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            lines.push(short(cell, c as f64 * 200.0, r as f64 * 30.0));
        }
    }
    // Any input order.
    lines.reverse();
    lines.swap(1, 5);
    assert_eq!(smart(&lines), "Produit\tQuantité\tPrix\nClavier\t3\t49,90 €\nSouris\t5\t19,00 €");
}

#[test]
fn sidebar_is_read_before_the_content() {
    let lines = [
        short("Général", 0.0, 0.0),
        short("Apparence", 0.0, 40.0),
        short("Raccourcis", 0.0, 80.0),
        line("Choisissez l’apparence de Clické et la façon dont il", 220.0, 10.0, 480.0),
        line("s’affiche dans la barre des menus.", 220.0, 34.0, 320.0),
    ];
    assert_eq!(texts(&lines), ["Général\nApparence\nRaccourcis", "Choisissez l’apparence de Clické et la façon dont il s’affiche dans la barre des menus."]);
}

#[test]
fn wrapped_lines_are_joined_and_hyphenation_undone() {
    let lines = [
        line("Les ventes ont progressé de douze pour cent, grâce à une de-", 0.0, 0.0, 600.0),
        line("mande forte en Europe et à l’arrivée de nouveaux clients", 0.0, 26.0, 590.0),
        line("cette année.", 0.0, 52.0, 120.0),
    ];
    let paragraphs = TextParagraphs::new(TextParagraphAssembler::paragraphs(&lines));
    assert_eq!(
        paragraphs.text(LineBreakStyle::Smart),
        "Les ventes ont progressé de douze pour cent, grâce à une demande forte en Europe et à l’arrivée de nouveaux clients cette année."
    );
    assert_eq!(paragraphs.text(LineBreakStyle::AsShown), lines.iter().map(|l| l.text()).collect::<Vec<_>>().join("\n"));
}

#[test]
fn short_lines_keep_their_line_breaks() {
    let lines = [line("Copier", 0.0, 0.0, 60.0), line("Coller", 0.0, 26.0, 58.0), line("Tout sélectionner", 0.0, 52.0, 150.0)];
    assert_eq!(smart(&lines), "Copier\nColler\nTout sélectionner");
}

#[test]
fn list_items_start_new_lines_and_keep_continuations() {
    let lines = [
        line("Objectifs :", 0.0, 0.0, 100.0),
        line("• Atteindre la rentabilité avant la fin de", 0.0, 26.0, 400.0),
        line("l’année prochaine", 18.0, 52.0, 160.0),
        line("• Marge stable", 0.0, 78.0, 130.0),
        line("2. Deuxième point", 0.0, 104.0, 160.0),
    ];
    let paragraphs = TextParagraphAssembler::paragraphs(&lines);
    let kinds: Vec<ParagraphKind> = paragraphs.iter().map(|p| p.kind).collect();
    assert_eq!(kinds, [ParagraphKind::Paragraph, ParagraphKind::ListItem, ParagraphKind::ListItem, ParagraphKind::ListItem]);
    assert_eq!(
        TextParagraphs::new(paragraphs).text(LineBreakStyle::Smart),
        "Objectifs :\n• Atteindre la rentabilité avant la fin de l’année prochaine\n• Marge stable\n2. Deuxième point"
    );
}

#[test]
fn paragraph_gaps_become_blank_lines() {
    let lines = [
        line("Premier paragraphe sur une seule ligne assez longue.", 0.0, 0.0, 500.0),
        line("Deuxième paragraphe, après un espace plus grand.", 0.0, 70.0, 480.0),
        line("Suite du deuxième paragraphe sur la ligne suivante.", 0.0, 96.0, 490.0),
    ];
    assert_eq!(
        smart(&lines),
        "Premier paragraphe sur une seule ligne assez longue.\n\nDeuxième paragraphe, après un espace plus grand. Suite du deuxième paragraphe sur la ligne suivante."
    );
}

#[test]
fn low_confidence_lines_are_dropped_unless_nothing_remains() {
    let noise = TextLine::new("~~~", 0.1, Rect::new(0.0, 30.0, 30.0, 20.0));
    let lines = [short("Bonjour", 0.0, 0.0), noise.clone()];
    assert_eq!(smart(&lines), "Bonjour");
    assert_eq!(smart(&[noise]), "~~~");
}

#[test]
fn single_line_joins_everything() {
    let lines = [short("Copier", 0.0, 0.0), short("Coller", 0.0, 26.0)];
    assert_eq!(TextParagraphs::new(TextParagraphAssembler::paragraphs(&lines)).text(LineBreakStyle::SingleLine), "Copier Coller");
}

#[test]
fn list_markers() {
    assert_eq!(TextParagraphAssembler::list_marker_length("• Item"), Some(2));
    assert_eq!(TextParagraphAssembler::list_marker_length("12. Item"), Some(4));
    assert_eq!(TextParagraphAssembler::list_marker_length("a) Item"), Some(3));
    assert_eq!(TextParagraphAssembler::list_marker_length("☐ Item"), Some(2));
    assert_eq!(TextParagraphAssembler::list_marker_length("-5 °C dehors"), None);
    assert_eq!(TextParagraphAssembler::list_marker_length("2026 était une année"), None);
}

#[test]
fn word_counts() {
    assert_eq!(TextStatistics::word_count("Les ventes ont progressé de 12 %"), (6, false));
    assert_eq!(TextStatistics::word_count("l’arrivée d'un e-mail, 1,5 fois"), (5, false));
    assert_eq!(TextStatistics::word_count("un,deux"), (2, false));
    assert!(TextStatistics::word_count("これは日本語のテキストです").1);
    assert_eq!(TextStatistics::word_count(""), (0, false));
}
