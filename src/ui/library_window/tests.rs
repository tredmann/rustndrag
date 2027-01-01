//! Das echte Library-Fenster auf der GPUI-Testplattform.

use gpui::{Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point};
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
