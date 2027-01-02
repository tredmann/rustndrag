//! Was im Library-Fenster nach dem Löschen zu sehen ist.

use super::*;

fn id_of(name: &str, cx: &mut VisualTestContext) -> String {
    with_model(cx, |model, _| {
        let mut entries = model.entries().iter();
        entries.find(|e| e.meta.name == name).unwrap().id.clone()
    })
}

fn select(names: &[&str], cx: &mut VisualTestContext) {
    for (index, name) in names.iter().enumerate() {
        let id = id_of(name, cx);
        with_model(cx, |model, cx| model.select(&id, index > 0, cx));
    }
}

fn delete(names: &[&str], cx: &mut VisualTestContext) {
    select(names, cx);
    cx.simulate_keystrokes("backspace");
    cx.run_until_parked();
}

fn origin(number: usize, cx: &mut VisualTestContext) -> Point<Pixels> {
    cell(number, cx)
        .unwrap_or_else(|| panic!("{number} fehlt"))
        .origin
}

#[track_caller]
fn assert_near(actual: Point<Pixels>, expected: Point<Pixels>) {
    let distance = (actual - expected).magnitude();
    assert!(distance < 1., "{actual:?} statt {expected:?}");
}

fn glides(cx: &mut VisualTestContext) -> bool {
    grid(cx).read_with(cx, |grid, _| grid.is_gliding())
}

// ---- Nachrücken

#[gpui::test]
fn remaining_tiles_glide_to_their_new_places(cx: &mut TestAppContext) {
    let (_dir, mut cx) = numbered_library(12, cx);
    let places: Vec<_> = (1..=12).map(|number| origin(number, &mut cx)).collect();
    delete(&["02"], &mut cx);
    for _ in 0..2 {
        for number in (1..=12).filter(|number| *number != 2) {
            assert_near(origin(number, &mut cx), places[number - 1]);
        }
        wait(30, &mut cx);
    }
    wait(60, &mut cx);
    // „03“ rückt nach links, „05“ quer ans Ende der Zeile darüber.
    let on_the_way = origin(3, &mut cx);
    assert!(on_the_way.x < places[2].x && on_the_way.x > places[1].x);
    let on_the_way = origin(5, &mut cx);
    assert!(on_the_way.x > places[4].x && on_the_way.y < places[4].y);
    assert_near(origin(1, &mut cx), places[0]);
    wait(160, &mut cx);
    for number in 3..=12 {
        assert_near(origin(number, &mut cx), places[number - 2]);
    }
    assert!(!glides(&mut cx));
}

#[gpui::test]
fn deleting_again_goes_on_from_where_the_tiles_are(cx: &mut TestAppContext) {
    let (_dir, mut cx) = numbered_library(12, cx);
    let places: Vec<_> = (1..=12).map(|number| origin(number, &mut cx)).collect();
    delete(&["02"], &mut cx);
    wait(90, &mut cx);
    // „03“ ist jetzt ausgewählt.
    assert_eq!(selected(&mut cx), ["03"]);
    let before: Vec<_> = (4..=12).map(|number| origin(number, &mut cx)).collect();
    cx.simulate_keystrokes("backspace");
    cx.run_until_parked();
    for (number, before) in (4..=12).zip(before) {
        assert_near(origin(number, &mut cx), before);
    }
    wait(280, &mut cx);
    for number in 4..=12 {
        assert_near(origin(number, &mut cx), places[number - 3]);
    }
}

#[gpui::test]
fn gliding_starts_where_the_tiles_were_seen(cx: &mut TestAppContext) {
    let (_dir, mut cx) = numbered_library(41, cx);
    scroll(point(px(400.), px(300.)), 5000., &mut cx);
    cx.run_until_parked();
    let before = origin(40, &mut cx);
    delete(&["41"], &mut cx);
    // Die letzte Zeile fällt weg, das Raster rückt nach unten.
    assert_near(origin(40, &mut cx), before);
    wait(280, &mut cx);
    let after = origin(40, &mut cx);
    assert!(after.y > before.y + px(100.), "{before:?} {after:?}");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(origin(40, &mut cx), after);
}

#[gpui::test]
fn other_changes_end_the_gliding(cx: &mut TestAppContext) {
    type Change = fn(&mut VisualTestContext);
    let changes: [Change; 4] = [
        |cx| with_model(cx, |model, cx| model.set_query("1".into(), cx)),
        |cx| {
            let grid = grid(cx);
            cx.update(|window, cx| {
                grid.update(cx, |grid, cx| grid.set_thumb_size(240., window, cx));
            })
        },
        |cx| cx.simulate_resize(size(px(700.), px(680.))),
        |cx| {
            with_model(cx, |model, cx| {
                let mut entry = model.entries()[0].clone();
                entry.id = "neu".into();
                entry.meta.captured_at += chrono::TimeDelta::days(1);
                model.added(entry, cx);
            })
        },
    ];
    for change in changes {
        let (_dir, mut cx) = numbered_library(12, cx);
        delete(&["02"], &mut cx);
        wait(90, &mut cx);
        assert!(glides(&mut cx));
        change(&mut cx);
        cx.run_until_parked();
        assert!(!glides(&mut cx));
        let places: Vec<_> = (1..=12).map(|number| cell(number, &mut cx)).collect();
        assert!(places.iter().flatten().count() >= 2);
        wait(300, &mut cx);
        let later: Vec<_> = (1..=12).map(|number| cell(number, &mut cx)).collect();
        assert_eq!(places, later);
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
    }
}

#[gpui::test]
fn a_gliding_tile_takes_the_click(cx: &mut TestAppContext) {
    let (_dir, mut cx) = numbered_library(12, cx);
    delete(&["02"], &mut cx);
    wait(75, &mut cx);
    let seen = cell(4, &mut cx).unwrap();
    cx.simulate_click(seen.center(), Modifiers::none());
    assert_eq!(selected(&mut cx), ["04"]);
}

#[gpui::test]
fn nothing_glides_with_reduced_motion(cx: &mut TestAppContext) {
    let (_dir, mut cx) = numbered_library(12, cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    let place = origin(2, &mut cx);
    delete(&["02"], &mut cx);
    assert_near(origin(3, &mut cx), place);
    assert!(!glides(&mut cx));
}
