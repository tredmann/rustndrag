//! Symbole der schwebenden Leisten, als Linien-SVG ohne Bilddateien.

use gpui_component::Icon;

/// Ein 16×16-Symbol aus Pfaddaten: Linie, runde Enden und Ecken, Farbe des Textes.
fn line_icon(path: &str) -> Icon {
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"#
    );
    Icon::default().data(svg.as_bytes())
}

/// Lupe.
pub fn search() -> Icon {
    line_icon("M11 7 A4 4 0 1 1 3 7 A4 4 0 1 1 11 7 Z M10 10 L13.5 13.5")
}

/// Stift.
pub fn edit() -> Icon {
    line_icon("M3 13 L3.6 10.4 L11 3 L13 5 L5.6 12.4 Z M9.5 4.5 L11.5 6.5")
}

/// Zwei Blätter.
pub fn copy() -> Icon {
    line_icon(
        "M6 5 H13 A1 1 0 0 1 14 6 V13 A1 1 0 0 1 13 14 H6 A1 1 0 0 1 5 13 V6 A1 1 0 0 1 6 5 Z M3 11 A1 1 0 0 1 2 10 V3 A1 1 0 0 1 3 2 H10 A1 1 0 0 1 11 3",
    )
}

/// Häkchen, nach dem Kopieren.
pub fn check() -> Icon {
    line_icon("M3 8.5 L6.5 12 L13 4.5")
}
