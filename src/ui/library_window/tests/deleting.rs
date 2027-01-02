//! Was im Library-Fenster nach dem Löschen zu sehen ist.

use super::*;
use crate::library::StoreError;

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

/// So viele Kacheln sind wenigstens zur Hälfte zu sehen.
fn in_view(cx: &mut VisualTestContext) -> usize {
    (1..=60)
        .filter_map(|number| cell(number, cx))
        .filter(|tile| (px(52.)..px(680.)).contains(&tile.center().y))
        .count()
}

/// Springt das Raster weit, wären alle Kacheln erst einmal draußen.
#[gpui::test]
fn the_window_is_never_empty_after_a_far_jump(cx: &mut TestAppContext) {
    for selected in [&["01"][..], &["02", "30", "55"]] {
        let (_dir, mut cx) = numbered_library(60, cx);
        select(selected, &mut cx);
        scroll(point(px(400.), px(300.)), 9000., &mut cx);
        cx.run_until_parked();
        assert!(cell(1, &mut cx).is_none());
        cx.simulate_keystrokes("backspace");
        cx.run_until_parked();
        assert!(in_view(&mut cx) >= 12, "{}", in_view(&mut cx));
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
    }
    // Alles Sichtbare gelöscht: Was nachkommt, war vorher weit unten.
    let (_dir, mut cx) = numbered_library(60, cx);
    let names: Vec<String> = (1..=40).map(|number| format!("{number:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    delete(&names, &mut cx);
    assert!(in_view(&mut cx) >= 12, "{}", in_view(&mut cx));
}

#[gpui::test]
fn a_whole_row_still_closes_up(cx: &mut TestAppContext) {
    let (_dir, mut cx) = numbered_library(40, cx);
    let before = origin(9, &mut cx);
    delete(&["01", "02", "03", "04", "05", "06", "07", "08"], &mut cx);
    assert_near(origin(9, &mut cx), before);
    wait(280, &mut cx);
    assert!(origin(9, &mut cx).y < before.y - px(300.));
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

// ---- Zerfallen

/// So viele Stücke des Bilds `number` sind zu sehen, und was sie zusammen bedecken.
fn shards(number: usize, cx: &mut VisualTestContext) -> (usize, Option<Bounds<Pixels>>) {
    let all: Vec<_> = (0..480)
        .filter_map(|shard| cx.debug_bounds(format!("shard-{number}-{shard}").leak()))
        .collect();
    let covered = all.iter().copied().reduce(|all, shard| all.union(&shard));
    (all.len(), covered)
}

fn tile(number: usize, cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(format!("gone-{number}").leak())
}

#[gpui::test]
fn a_deleted_picture_falls_apart_at_its_place(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b", "c"], cx);
    let picture = cx.debug_bounds("picture-b").expect("picture-b");
    let place = cx.debug_bounds("cell-b").expect("cell-b");
    delete(&["b"], &mut cx);
    let (count, covered) = shards(0, &mut cx);
    let covered = covered.expect("keine Stücke");
    assert!(count > 50, "{count}");
    assert_near(covered.origin, picture.origin);
    assert_near(covered.bottom_right(), picture.bottom_right());
    let gone = tile(0, &mut cx).expect("gone-0");
    assert_near(gone.origin, place.origin);
    assert!((gone.size.height - place.size.height).abs() < px(1.));
    wait(120, &mut cx);
    assert!(tile(0, &mut cx).is_none());
    assert_eq!(shards(0, &mut cx).0, count);
    wait(330, &mut cx);
    assert_eq!(shards(0, &mut cx).0, 0);
}

#[gpui::test]
fn it_starts_only_when_the_trash_has_taken_the_picture(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b"], cx);
    select(&["b"], &mut cx);
    // Der Auftrag ist erteilt, der Hintergrund hat ihn aber noch nicht erledigt.
    cx.update(|window, cx| {
        let model = AppState::model(cx);
        model
            .update(cx, |model, cx| model.delete_selected(cx))
            .unwrap();
        window.draw(cx).clear(cx);
    });
    assert!(shows("cell-b", &mut cx));
    assert_eq!(shards(0, &mut cx).0, 0);
    cx.run_until_parked();
    assert!(!shows("cell-b", &mut cx));
    assert!(shards(0, &mut cx).0 > 0);
}

#[gpui::test]
fn a_picture_that_stays_does_not_fall_apart(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b", "c"], cx);
    with_model(&mut cx, |model, _| {
        model.set_delete(|entry| match entry.meta.name.as_str() {
            "b" => Err(StoreError::EmptyName),
            _ => Ok(()),
        })
    });
    delete(&["b", "c"], &mut cx);
    assert!(shards(0, &mut cx).0 > 0);
    assert_eq!(shards(1, &mut cx).0, 0);
    assert!(shows("cell-b", &mut cx) && !shows("cell-c", &mut cx));
    let errors = with_model(&mut cx, |model, _| model.errors().len());
    assert_eq!(errors, 1);
}

#[gpui::test]
fn the_last_picture_falls_apart_too(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b"], cx);
    with_model(&mut cx, |model, cx| model.set_query("a".into(), cx));
    for name in ["a", "b"] {
        delete(&[name], &mut cx);
        assert!(!shows(format!("cell-{name}").leak(), &mut cx));
        assert!(shards(0, &mut cx).0 > 0, "{name}");
        wait(500, &mut cx);
        with_model(&mut cx, |model, cx| model.set_query(String::new(), cx));
        wait(0, &mut cx);
    }
}

#[gpui::test]
fn only_visible_pictures_fall_apart(cx: &mut TestAppContext) {
    let (_dir, mut cx) = long_library(cx);
    let visible = (1..=COUNT)
        .filter(|number| {
            let tile = cell(*number, &mut cx);
            tile.is_some_and(|tile| tile.top() < px(680.))
        })
        .count();
    cx.simulate_keystrokes("cmd-a backspace");
    cx.run_until_parked();
    let gone = (0..COUNT).filter(|n| tile(*n, &mut cx).is_some()).count();
    assert!(gone > 8 && gone <= visible, "{gone} von {visible}");
    let all: usize = (0..COUNT).map(|number| shards(number, &mut cx).0).sum();
    assert!(all > gone && all <= 480, "{all}");
}

#[gpui::test]
fn without_a_thumbnail_only_the_tile_fades(cx: &mut TestAppContext) {
    let dir = start(&["a"], cx);
    let original = cx.update(|cx| AppState::model(cx).read(cx).entries()[0].original_path());
    std::fs::write(original, "kein Bild").unwrap();
    cx.update(AppState::show_library);
    cx.run_until_parked();
    let mut cx = VisualTestContext::from_window(cx.windows()[0], cx);
    delete(&["a"], &mut cx);
    assert!(tile(0, &mut cx).is_some());
    assert_eq!(shards(0, &mut cx).0, 0);
    wait(120, &mut cx);
    assert!(tile(0, &mut cx).is_none());
    drop(dir);
}

#[gpui::test]
fn reduced_motion_only_fades(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b"], cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    let picture = cx.debug_bounds("picture-b").expect("picture-b");
    delete(&["b"], &mut cx);
    assert_eq!(shards(0, &mut cx).0, 0);
    let fading = cx.debug_bounds("gone-picture-0").expect("gone-picture-0");
    assert_near(fading.origin, picture.origin);
    wait(120, &mut cx);
    assert!(tile(0, &mut cx).is_none());
    assert!(!shows("gone-picture-0", &mut cx));
}

#[gpui::test]
fn deleting_twice_lets_both_fall_apart(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b", "c"], cx);
    delete(&["c"], &mut cx);
    wait(100, &mut cx);
    delete(&["b"], &mut cx);
    assert!(shards(0, &mut cx).0 > 0 && shards(1, &mut cx).0 > 0);
    wait(360, &mut cx);
    assert!(shards(0, &mut cx).0 == 0 && shards(1, &mut cx).0 > 0);
    wait(100, &mut cx);
    assert_eq!(shards(1, &mut cx).0, 0);
}

#[gpui::test]
fn the_check_of_a_copy_stays_while_deleting(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b", "c"], cx);
    select(&["c"], &mut cx);
    cx.simulate_keystrokes("cmd-c");
    cx.run_until_parked();
    wait(600, &mut cx);
    assert!(shows("copy-check", &mut cx));
    cx.simulate_keystrokes("backspace");
    cx.run_until_parked();
    assert!(shards(0, &mut cx).0 > 0);
    assert!(shows("copy-check", &mut cx));
}

#[gpui::test]
fn debris_does_not_take_clicks(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b", "c", "d"], cx);
    delete(&["c"], &mut cx);
    wait(290, &mut cx);
    let under = cx.debug_bounds("picture-b").unwrap().center();
    assert!(shards(0, &mut cx).1.unwrap().contains(&under));
    with_model(&mut cx, |model, cx| model.select_all(cx));
    cx.simulate_click(under, Modifiers::none());
    assert_eq!(selected(&mut cx), ["b"]);
}
