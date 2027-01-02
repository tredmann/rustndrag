//! Wie sich die Markierung aufheben lässt.

use super::*;

/// Stellen neben allen Bildern: in der Lücke zwischen zwei Spalten und zwischen zwei
/// Zeilen, am linken Rand und unter der letzten Zeile.
fn free_places(cx: &mut VisualTestContext) -> [(&'static str, Point<Pixels>); 4] {
    let (first, second) = (cell(1, cx).unwrap(), cell(2, cx).unwrap());
    let below = cell(5, cx).unwrap();
    [
        (
            "Spalten",
            point((first.right() + second.left()) / 2., first.center().y),
        ),
        ("Zeilen", point(first.center().x, below.top() - px(8.))),
        ("Rand", point(first.left() - px(8.), first.center().y)),
        ("darunter", point(px(480.), below.bottom() + px(40.))),
    ]
}

#[gpui::test]
fn a_click_beside_the_pictures_deselects(cx: &mut TestAppContext) {
    let (_dir, mut cx) = numbered_library(6, cx);
    for (place, position) in free_places(&mut cx) {
        cx.simulate_keystrokes("cmd-a");
        assert_eq!(selected(&mut cx).len(), 6);
        cx.simulate_click(position, Modifiers::none());
        cx.run_until_parked();
        assert!(selected(&mut cx).is_empty(), "{place}");
        assert!(!shows("selection-bar", &mut cx), "{place}");
    }
}

#[gpui::test]
fn with_modifiers_a_click_beside_the_pictures_keeps_the_selection(cx: &mut TestAppContext) {
    let (_dir, mut cx) = numbered_library(6, cx);
    cx.simulate_keystrokes("cmd-a");
    for (place, position) in free_places(&mut cx) {
        for modifiers in [Modifiers::command(), Modifiers::shift()] {
            cx.simulate_click(position, modifiers);
            assert_eq!(selected(&mut cx).len(), 6, "{place}");
        }
    }
}

#[gpui::test]
fn a_double_click_beside_the_pictures_opens_nothing(cx: &mut TestAppContext) {
    let (_dir, mut cx) = numbered_library(6, cx);
    cx.simulate_keystrokes("right");
    let (_, gap) = free_places(&mut cx)[0];
    clicks(gap, 1..=2, Modifiers::none(), &mut cx);
    cx.run_until_parked();
    assert!(selected(&mut cx).is_empty());
    assert!(editors(&mut cx).is_empty());
}

/// Das Bild ist 8 × 6 groß und füllt seine Kachel nicht.
#[gpui::test]
fn the_whole_tile_still_belongs_to_the_picture(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b"], cx);
    let tile = cx.debug_bounds("cell-a").unwrap();
    let picture = cx.debug_bounds("picture-a").unwrap();
    let beside = point(tile.left() + px(3.), picture.center().y);
    assert!(!picture.contains(&beside));
    let label = point(tile.center().x, tile.bottom() - px(3.));
    for position in [beside, label] {
        cx.simulate_keystrokes("cmd-a");
        cx.simulate_click(position, Modifiers::none());
        assert_eq!(selected(&mut cx), ["a"]);
    }
}

#[gpui::test]
fn bars_title_row_and_scrollbar_keep_the_selection(cx: &mut TestAppContext) {
    let (_dir, mut cx) = long_library(cx);
    cx.simulate_keystrokes("right");
    let bar = cx.debug_bounds("selection-bar").unwrap();
    let zoom = cx.debug_bounds("zoom-bar").unwrap();
    let search = cx.debug_bounds("search").unwrap();
    // Der Rollbalken zeigt sich erst beim Scrollen.
    scroll(point(px(500.), px(300.)), 5., &mut cx);
    cx.run_until_parked();
    for position in [
        point(bar.left() + px(5.), bar.center().y),
        point(zoom.left() + px(5.), zoom.center().y),
        search.center(),
        point(px(960. - 6.), px(400.)),
    ] {
        cx.simulate_click(position, Modifiers::none());
        assert_eq!(selected(&mut cx), ["01"], "{position:?}");
    }
}

#[gpui::test]
fn escape_deselects_and_the_arrows_go_on_from_there(cx: &mut TestAppContext) {
    let (_dir, mut cx) = numbered_library(6, cx);
    cx.simulate_keystrokes("right right right");
    assert_eq!(selected(&mut cx), ["03"]);
    cx.simulate_keystrokes("escape");
    assert!(selected(&mut cx).is_empty());
    cx.simulate_keystrokes("escape right");
    assert_eq!(selected(&mut cx), ["04"]);
}

#[gpui::test]
fn escape_in_a_field_keeps_the_selection(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a"], cx);
    cx.simulate_keystrokes("right enter");
    cx.simulate_input("Karte");
    cx.simulate_keystrokes("escape");
    assert_eq!(selected(&mut cx), ["a"]);
    cx.simulate_keystrokes("cmd-f escape");
    assert_eq!(selected(&mut cx), ["a"]);
}

#[gpui::test]
fn a_click_beside_the_pictures_saves_an_open_name(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a"], cx);
    cx.simulate_keystrokes("right enter");
    cx.simulate_input("Karte");
    cx.simulate_click(point(px(480.), px(500.)), Modifiers::none());
    cx.run_until_parked();
    assert!(selected(&mut cx).is_empty());
    let name = with_model(&mut cx, |model, _| model.entries()[0].meta.name.clone());
    assert_eq!(name, "Karte");
}
