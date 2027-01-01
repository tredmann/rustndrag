//! Das echte Library-Fenster auf der GPUI-Testplattform.

use gpui::{
    Bounds, Modifiers, MouseButton, Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, point,
};
use tempfile::TempDir;

use super::*;
use crate::ui::grid::tests::start;

/// Das offene Library-Fenster mit den Einträgen `names`.
pub(super) fn library(names: &[&str], cx: &mut TestAppContext) -> (TempDir, VisualTestContext) {
    let dir = start(names, cx);
    cx.update(AppState::show_library);
    cx.run_until_parked();
    let window = cx.windows()[0];
    (dir, VisualTestContext::from_window(window, cx))
}

/// Drückt, zieht ein Stück nach rechts und lässt los. Auf der Testplattform ist
/// `start_window_move` `unimplemented!()`, ein Verschieben zeigt sich als Panik.
fn drag_from(from: Point<Pixels>, cx: &mut VisualTestContext) {
    let (left, none) = (MouseButton::Left, Modifiers::none());
    let to = from + point(px(20.), px(0.));
    cx.simulate_mouse_down(from, left, none);
    cx.simulate_mouse_move(to, left, none);
    cx.simulate_mouse_up(to, left, none);
}

#[gpui::test]
#[should_panic(expected = "not implemented")]
fn free_space_in_the_title_row_moves_the_window(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a"], cx);
    let screen = cx.debug_bounds("screen").expect("screen");
    let search = cx.debug_bounds("search").expect("search");
    let free = point((screen.right() + search.left()) / 2., px(26.));
    drag_from(free, &mut cx);
}

#[gpui::test]
fn controls_in_the_title_row_do_not_move_the_window(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["abc"], cx);
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("abc");
    let query = cx.update(|_, cx| AppState::model(cx).read(cx).query().to_string());
    assert_eq!(query, "abc");
    for control in ["search", "screen"] {
        let center = cx.debug_bounds(control).expect(control).center();
        drag_from(center, &mut cx);
    }
}

#[gpui::test]
fn title_row_leaves_room_for_the_traffic_lights(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a"], cx);
    let row = cx.debug_bounds("title-row").expect("title-row");
    assert_eq!((row.top(), row.size.height), (px(0.), px(52.)));
    assert_eq!(cx.debug_bounds("region").unwrap().left(), px(97.));

    // Im Vollbild gibt es dort keine Ampelknöpfe.
    cx.update(|window, _| {
        window.toggle_fullscreen();
        // Die Testplattform meldet die neue Größe nicht.
        window.refresh();
    });
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("region").unwrap().left(), px(12.));
}

/// Genug Bilder, um darin zu scrollen: „01“ steht vorn, in jeder Zeile vier.
fn long_library(cx: &mut TestAppContext) -> (TempDir, VisualTestContext) {
    let names: Vec<String> = (1..=COUNT).rev().map(|n| format!("{n:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (dir, mut cx) = library(&names, cx);
    let size = cx.update(|window, _| window.viewport_size());
    assert_eq!(size, gpui::size(px(960.), px(680.)));
    (dir, cx)
}

const COUNT: usize = 40;
/// Höhe einer Zeile des Rasters bei der anfänglichen Bildgröße.
const ROW: f32 = 188.;

/// Wo das Bild `number` liegt, wenn seine Zeile gerade gezeichnet wird.
fn cell(number: usize, cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(format!("cell-{number:02}").leak())
}

/// Das erste Bild, das nicht ganz über `edge` liegt, und seine Oberkante.
fn topmost(edge: Pixels, cx: &mut VisualTestContext) -> (usize, Pixels) {
    (1..=COUNT)
        .find_map(|number| {
            let bounds = cell(number, cx)?;
            (bounds.bottom() > edge).then_some((number, bounds.top()))
        })
        .expect("kein Bild zu sehen")
}

fn scroll(position: Point<Pixels>, by: f32, cx: &mut VisualTestContext) {
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-by))),
        ..Default::default()
    });
}

fn selected(cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| {
        let model = AppState::model(cx).read(cx);
        let selected = model.selected();
        selected.iter().map(|e| e.meta.name.clone()).collect()
    })
}

fn report(message: &'static str, cx: &mut VisualTestContext) {
    cx.update(|_, cx| AppState::model(cx).update(cx, |model, cx| model.report(message, cx)));
    cx.run_until_parked();
}

fn clear_errors(cx: &mut VisualTestContext) {
    cx.update(|_, cx| AppState::model(cx).update(cx, |model, cx| model.clear_errors(cx)));
    cx.run_until_parked();
}

#[gpui::test]
fn first_row_starts_below_the_title_row(cx: &mut TestAppContext) {
    let (_dir, mut cx) = long_library(cx);
    assert_eq!(cell(1, &mut cx).unwrap().top(), px(68.));
}

/// Auch unten reicht das Raster bis an den Rand: Eine Zeile taucht nicht erst auf,
/// wenn sie über dem freien Platz für die Leisten beginnt.
#[gpui::test]
fn pictures_are_drawn_down_to_the_edge_of_the_window(cx: &mut TestAppContext) {
    let (_dir, mut cx) = long_library(cx);
    let fourth_row = cell(13, &mut cx).expect("vierte Zeile").top();
    assert_eq!(fourth_row, px(68. + 3. * ROW));
    assert!(fourth_row > px(680. - 68.) && fourth_row < px(680.));
}

#[gpui::test]
fn the_last_row_scrolls_above_the_bars(cx: &mut TestAppContext) {
    let (_dir, mut cx) = long_library(cx);
    scroll(point(px(500.), px(300.)), 10_000., &mut cx);
    let last = cell(COUNT, &mut cx).expect("letztes Bild");
    assert!(last.bottom() <= px(680. - 68.), "{last:?}");
    assert!(last.bottom() > px(680. - 68. - 20.), "{last:?}");
}

#[gpui::test]
fn jumping_keeps_the_picture_between_the_bars(cx: &mut TestAppContext) {
    let (_dir, mut cx) = long_library(cx);
    for notice in [false, true] {
        let mut top = px(52.);
        if notice {
            report("x", &mut cx);
            top = cx.debug_bounds("notice").expect("notice").bottom();
        }
        for (keys, end) in [
            (["down", "right"], format!("{COUNT}")),
            (["up", "left"], "01".to_string()),
        ] {
            for key in keys {
                for _ in 0..12 {
                    cx.simulate_keystrokes(key);
                    let name = selected(&mut cx).remove(0);
                    let bounds = cell(name.parse().unwrap(), &mut cx).expect("nicht gezeichnet");
                    assert!(
                        bounds.top() >= top && bounds.bottom() <= px(680. - 68.),
                        "{name}: {bounds:?}, Hinweis: {notice}"
                    );
                }
            }
            assert_eq!(selected(&mut cx), [end]);
        }
    }
}

#[gpui::test]
fn clicks_on_the_title_row_do_not_reach_pictures(cx: &mut TestAppContext) {
    let (_dir, mut cx) = long_library(cx);
    scroll(point(px(500.), px(300.)), 100., &mut cx);
    let picture = cell(3, &mut cx).unwrap();
    for (y, expected) in [(26., vec![]), (60., vec!["03".to_string()])] {
        let position = point(picture.center().x, px(y));
        assert!(picture.contains(&position));
        let search = cx.debug_bounds("search").unwrap();
        let screen = cx.debug_bounds("screen").unwrap();
        assert!(!search.contains(&position) && !screen.contains(&position));
        cx.simulate_click(position, Modifiers::none());
        // Der Verlauf darunter nimmt dagegen keine Klicks an.
        assert_eq!(selected(&mut cx), expected, "bei {y}");
    }
}

#[gpui::test]
fn the_title_row_still_scrolls_the_grid(cx: &mut TestAppContext) {
    let (_dir, mut cx) = long_library(cx);
    scroll(point(px(500.), px(26.)), 50., &mut cx);
    assert_eq!(cell(1, &mut cx).unwrap().top(), px(18.));
    // Auch über den Bedienelementen.
    for control in ["screen", "search"] {
        let before = cell(5, &mut cx).unwrap().top();
        let center = cx.debug_bounds(control).expect(control).center();
        scroll(center, 10., &mut cx);
        let after = cell(5, &mut cx).unwrap().top();
        assert_eq!(after, before - px(10.), "{control}");
    }
}

#[gpui::test]
fn a_notice_pushes_the_grid_down(cx: &mut TestAppContext) {
    let (_dir, mut cx) = long_library(cx);
    // Genau eine Zeile, dann mitten in der nächsten.
    for (by, hidden) in [(ROW, 0.), (70., 70.)] {
        scroll(point(px(500.), px(300.)), by, &mut cx);
        let before = topmost(px(52.), &mut cx);
        assert_eq!(before, (5, px(68. - hidden)));
        assert!(cx.debug_bounds("fade").is_some());

        report("x", &mut cx);
        let notice = cx.debug_bounds("notice").expect("notice");
        assert_eq!(notice.top(), px(52.));
        let after = topmost(notice.bottom(), &mut cx);
        assert_eq!(after, (5, notice.bottom() + px(16. - hidden)));
        assert!(cx.debug_bounds("fade").is_none());

        clear_errors(&mut cx);
        assert_eq!(topmost(px(52.), &mut cx), before);
        assert!(cx.debug_bounds("notice").is_none());
        assert!(cx.debug_bounds("fade").is_some());
    }
}

#[gpui::test]
fn no_hits_keeps_the_shortcuts(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["abc"], cx);
    let query =
        |cx: &mut VisualTestContext| cx.update(|_, cx| AppState::model(cx).read(cx).query().into());
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("xyz");
    assert!(cx.debug_bounds("cell-abc").is_none());
    // Ein Klick in die leere Fläche gibt dem Raster die Tastatur.
    cx.simulate_click(point(px(300.), px(300.)), Modifiers::none());
    cx.simulate_input("1");
    let unchanged: String = query(&mut cx);
    assert_eq!(unchanged, "xyz");
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("abc");
    let replaced: String = query(&mut cx);
    assert_eq!(replaced, "abc");
    assert!(cx.debug_bounds("cell-abc").is_some());
}

/// Die obere Zeile liegt über dem Raster, kommt mit Tab aber weiter vor ihm.
#[gpui::test]
fn tab_goes_from_the_search_to_the_grid(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a"], cx);
    cx.simulate_keystrokes("cmd-f tab right");
    assert_eq!(selected(&mut cx), ["a"]);
}
