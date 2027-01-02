//! Wie eine Kachel aussieht: ohne Markierung nur das Bild mit einer dünnen Linie.

use gpui::{Hsla, ScaledPixels};

use super::*;

/// Flächen und Linien mit ihrer Stärke genau an dieser Stelle. GPUI setzt sie aus
/// mehreren Teilen zusammen, gleiche zählen einmal.
fn drawn(
    bounds: Bounds<Pixels>,
    cx: &mut VisualTestContext,
) -> (Vec<Background>, Vec<(Hsla, Pixels)>) {
    cx.update(|window, _| {
        let scale = window.scale_factor();
        let bounds = bounds.scale(scale);
        let near = |a: ScaledPixels, b: ScaledPixels| (a.as_f32() - b.as_f32()).abs() <= 1.;
        let (mut fills, mut lines) = (Vec::new(), Vec::new());
        for quad in window.painted_quads() {
            let here = near(quad.bounds.left(), bounds.left())
                && near(quad.bounds.top(), bounds.top())
                && near(quad.bounds.right(), bounds.right())
                && near(quad.bounds.bottom(), bounds.bottom());
            if !here {
                continue;
            }
            if !quad.background.is_transparent() && !fills.contains(&quad.background) {
                fills.push(quad.background);
            }
            let line = (
                quad.border_color,
                px(quad.border_widths.top.as_f32() / scale),
            );
            if !line.0.is_transparent() && line.1 > px(0.) && !lines.contains(&line) {
                lines.push(line);
            }
        }
        (fills, lines)
    })
}

/// Ob eine Fläche in dieser Farbe die Stelle bedeckt.
fn covers(position: Point<Pixels>, color: Hsla, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| {
        let position = position.scale(window.scale_factor());
        window.painted_quads().iter().any(|quad| {
            quad.background == color.into()
                && quad.bounds.contains(&position)
                && quad.content_mask.bounds.contains(&position)
        })
    })
}

/// Der Rahmen einer Kachel, ohne Name und Dateigröße.
fn frame(name: &str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    let cell = cx.debug_bounds(format!("cell-{name}").leak()).unwrap();
    Bounds::new(cell.origin, size(px(180.), px(126.)))
}

fn outline(name: &str, cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(format!("outline-{name}").leak())
}

#[gpui::test]
fn only_selected_tiles_have_a_frame(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b"], cx);
    cx.simulate_keystrokes("right");
    assert_eq!(selected(&mut cx), ["b"]);
    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        cx.update(|window, cx| Theme::change(mode, Some(window), cx));
        cx.run_until_parked();
        let (tile, blue, line) =
            cx.update(|_, cx| (cx.theme().muted, theme::selected(cx), cx.theme().input));

        let bounds = frame("b", &mut cx);
        assert_eq!(
            drawn(bounds, &mut cx),
            (vec![tile.into()], vec![(blue, px(2.))])
        );
        assert_eq!(outline("b", &mut cx), None);

        let bounds = frame("a", &mut cx);
        assert_eq!(drawn(bounds, &mut cx), (vec![], vec![]), "{mode:?}");
        let bounds = outline("a", &mut cx).expect("outline-a");
        // Mit spitzen Ecken zeichnet GPUI eine Linie als Streifen in ihrer Farbe.
        let strips = (vec![line.into()], vec![]);
        assert_eq!(drawn(bounds, &mut cx), strips, "{mode:?}");
        assert!(!covers(bounds.center(), line, &mut cx), "{mode:?}");
        let picture = cx.debug_bounds("picture-a").unwrap();
        assert_eq!(bounds.origin, picture.origin - point(px(1.), px(1.)));
        assert_eq!(bounds.size, picture.size + size(px(2.), px(2.)));
    }
}

#[gpui::test]
fn selecting_moves_nothing(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a"], cx);
    let places = |cx: &mut VisualTestContext| {
        ["cell-a", "picture-a"].map(|name| cx.debug_bounds(name).expect(name))
    };
    let before = places(&mut cx);
    cx.simulate_keystrokes("right");
    assert_eq!(selected(&mut cx), ["a"]);
    assert_eq!(places(&mut cx), before);
}

/// Sonst stünde der Hinweis lose im Raum.
#[gpui::test]
fn a_tile_without_a_picture_keeps_its_frame(cx: &mut TestAppContext) {
    let _dir = start(&["a"], cx);
    let original = cx.update(|cx| AppState::model(cx).read(cx).entries()[0].original_path());
    std::fs::write(original, "kein Bild").unwrap();
    cx.update(AppState::show_library);
    cx.run_until_parked();
    let mut cx = VisualTestContext::from_window(cx.windows()[0], cx);
    let (tile, grey, blue) =
        cx.update(|_, cx| (cx.theme().muted, cx.theme().border, theme::selected(cx)));
    let bounds = frame("a", &mut cx);
    assert_eq!(
        drawn(bounds, &mut cx),
        (vec![tile.into()], vec![(grey, px(2.))])
    );
    assert_eq!(outline("a", &mut cx), None);
    cx.simulate_keystrokes("right");
    assert_eq!(
        drawn(bounds, &mut cx),
        (vec![tile.into()], vec![(blue, px(2.))])
    );
}
