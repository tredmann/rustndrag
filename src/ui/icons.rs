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
