//! Das echte Library-Fenster auf der GPUI-Testplattform.

use std::time::Duration;

use gpui::{
    Background, Bounds, ClipboardItem, KeyUpEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, point, size,
};
use gpui_component::ThemeMode;
use image::RgbaImage;
use tempfile::TempDir;

use super::bars::{LeftBar, left_bar};
use super::*;
use crate::library::LoadResult;
use crate::ui::grid::tests::start;
use crate::ui::language::{Language, with_language};
use crate::ui::theme;

mod deleting;
mod deselecting;
mod tiles;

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

fn grid(cx: &mut VisualTestContext) -> Entity<Grid> {
    cx.update(|window, cx| {
        let root = window.root::<gpui_component::Root>().flatten().unwrap();
        let view = root.read(cx).view().clone();
        let library = view.downcast::<LibraryWindow>().unwrap();
        library.read(cx).grid.clone()
    })
}

/// Genug Bilder, um darin zu scrollen: „01“ steht vorn, in jeder Zeile vier.
fn long_library(cx: &mut TestAppContext) -> (TempDir, VisualTestContext) {
    numbered_library(COUNT, cx)
}

fn numbered_library(count: usize, cx: &mut TestAppContext) -> (TempDir, VisualTestContext) {
    let names: Vec<String> = (1..=count).rev().map(|n| format!("{n:02}")).collect();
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

/// Die letzte Zeile ist nicht voll und beginnt im freien Platz für die Leisten.
#[gpui::test]
fn a_short_last_row_at_the_edge_takes_clicks(cx: &mut TestAppContext) {
    let (_dir, mut cx) = numbered_library(14, cx);
    let last = cell(14, &mut cx).expect("letztes Bild");
    assert_eq!(last.top(), px(68. + 3. * ROW));
    assert!(last.top() > px(680. - 68.) && last.top() < px(680.));
    assert_eq!(cell(13, &mut cx).unwrap().top(), last.top());
    cx.simulate_click(last.origin + point(px(90.), px(10.)), Modifiers::none());
    assert_eq!(selected(&mut cx), ["14"]);
    // Daneben ist kein Bild mehr.
    let beside = last.origin + point(px(90.) + last.size.width + px(69.), px(10.));
    cx.simulate_click(beside, Modifiers::none());
    assert!(selected(&mut cx).is_empty());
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

/// Die Zeile ist höher als der Platz zwischen oberer Zeile und Leisten. Dann zählt
/// ihr Anfang.
#[gpui::test]
fn a_row_taller_than_the_free_space_shows_its_top(cx: &mut TestAppContext) {
    let (_dir, mut cx) = long_library(cx);
    let grid = grid(&mut cx);
    cx.update(|window, cx| grid.update(cx, |grid, cx| grid.set_thumb_size(400., window, cx)));
    cx.simulate_resize(size(px(960.), px(440.)));
    // Je zwei Bilder in einer Zeile, am Anfang, mittendrin und am Ende.
    for (down, left) in [(0, 1), (5, 11), (20, COUNT - 1)] {
        for _ in 0..down {
            cx.simulate_keystrokes("down");
        }
        for key in ["right", "left", "right", "left"] {
            cx.simulate_keystrokes(key);
            let number: usize = selected(&mut cx)[0].parse().unwrap();
            assert!(number == left || number == left + 1, "{number}");
            let top = cell(number, &mut cx).expect("nicht gezeichnet").top();
            assert_eq!(top, px(68.), "{number}");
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

fn with_model<R>(
    cx: &mut VisualTestContext,
    run: impl FnOnce(&mut LibraryModel, &mut Context<LibraryModel>) -> R,
) -> R {
    let result = cx.update(|_, cx| AppState::model(cx).update(cx, run));
    cx.run_until_parked();
    result
}

fn bar(cx: &mut VisualTestContext) -> LeftBar {
    cx.update(|_, cx| left_bar(AppState::model(cx).read(cx)))
}

/// Was das Model beim Beenden und nach einem abgeblasenen Beenden meldet.
fn set_quitting(quitting: bool, cx: &mut VisualTestContext) {
    with_model(cx, |model, cx| {
        if quitting {
            model.jobs().close();
        } else {
            model.jobs().reopen();
        }
        cx.notify();
    });
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let center = cx.debug_bounds(selector).expect(selector).center();
    cx.simulate_click(center, Modifiers::none());
    cx.run_until_parked();
}

fn query(cx: &mut VisualTestContext) -> String {
    with_model(cx, |model, _| model.query().to_string())
}

#[gpui::test]
fn left_bar_follows_selection_and_search(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["ab", "ac", "b"], cx);
    // Welche der beiden linken Leisten zu sehen ist.
    let shown = |cx: &mut VisualTestContext| {
        ["selection-bar", "hits-bar"].map(|bar| cx.debug_bounds(bar).is_some())
    };
    let search = |query: &str, cx: &mut VisualTestContext| {
        with_model(cx, |model, cx| model.set_query(query.into(), cx))
    };
    assert_eq!(
        (bar(&mut cx), shown(&mut cx)),
        (LeftBar::Hidden, [false; 2])
    );
    search("a", &mut cx);
    let hits = (LeftBar::Hits(2), [false, true]);
    assert_eq!((bar(&mut cx), shown(&mut cx)), hits);
    search("x", &mut cx);
    assert_eq!(
        (bar(&mut cx), shown(&mut cx)),
        (LeftBar::Hidden, [false; 2])
    );

    search("a", &mut cx);
    cx.simulate_keystrokes("right");
    let one = (LeftBar::One { total: 2 }, [true, false]);
    assert_eq!((bar(&mut cx), shown(&mut cx)), one);
    search("", &mut cx);
    assert_eq!(bar(&mut cx), LeftBar::One { total: 3 });
    cx.simulate_keystrokes("shift-right cmd-a");
    let many = LeftBar::Many {
        selected: 3,
        total: 3,
    };
    assert_eq!((bar(&mut cx), shown(&mut cx)), (many, [true, false]));
    for icon in ["edit-icon", "name-field"] {
        assert!(cx.debug_bounds(icon).is_none(), "{icon}");
    }
    assert!(cx.debug_bounds("copy-icon").is_some());

    let quitting = (LeftBar::Quitting, [false, true]);
    set_quitting(true, &mut cx);
    assert_eq!((bar(&mut cx), shown(&mut cx)), quitting);
    search("x", &mut cx);
    assert!(selected(&mut cx).is_empty());
    assert_eq!((bar(&mut cx), shown(&mut cx)), quitting);
}

#[gpui::test]
fn bars_float_above_the_lower_edge(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a"], cx);
    let edges = |bar: &'static str, cx: &mut VisualTestContext| {
        let bounds = cx.debug_bounds(bar).expect(bar);
        let window = cx.update(|window, _| window.viewport_size());
        let below = f32::from(window.height - bounds.bottom());
        let right = f32::from(window.width - bounds.right());
        (
            f32::from(bounds.left()),
            right,
            below,
            f32::from(bounds.size.height),
        )
    };
    let (_, right, below, height) = edges("zoom-bar", &mut cx);
    assert_eq!((right, below, height), (16., 20., 36.));
    with_model(&mut cx, |model, cx| model.set_query("a".into(), cx));
    let (left, _, below, height) = edges("hits-bar", &mut cx);
    assert_eq!((left, below, height), (16., 20., 36.));
    cx.simulate_keystrokes("right");
    let (left, _, below, height) = edges("selection-bar", &mut cx);
    assert_eq!((left, below, height), (16., 16., 44.));
    let sizes = ["name-field", "edit-icon", "copy-icon"]
        .map(|part| cx.debug_bounds(part).expect(part).size);
    let icon = size(px(32.), px(32.));
    assert_eq!(sizes, [size(px(180.), px(28.)), icon, icon]);
}

/// Das vorderste Bild ist breiter als die anderen, daran erkennt man die Kopie.
fn library_with_a_wide_first_picture(cx: &mut TestAppContext) -> (TempDir, VisualTestContext) {
    let (dir, mut cx) = library(&["a", "b"], cx);
    let path = with_model(&mut cx, |model, _| {
        model.visible_entry(0).unwrap().original_path()
    });
    RgbaImage::new(20, 6).save(path).unwrap();
    (dir, cx)
}

#[gpui::test]
fn copy_icon_does_the_same_as_the_shortcut(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library_with_a_wide_first_picture(cx);
    cx.simulate_keystrokes("right right");
    assert_eq!(selected(&mut cx), ["a"]);
    cx.simulate_keystrokes("cmd-c");
    cx.run_until_parked();
    let second = cx.read_from_clipboard().expect("Kopie von a");
    cx.simulate_keystrokes("cmd-a cmd-c");
    cx.run_until_parked();
    let first = cx.read_from_clipboard().expect("Kopie von b");
    assert_ne!(first, second);

    // Aus dem Suchfeld heraus, danach gehen die Pfeiltasten weiter.
    for (keys, expected) in [("cmd-a", first), ("left right", second)] {
        cx.write_to_clipboard(ClipboardItem::new_string("alt".into()));
        cx.simulate_keystrokes(keys);
        cx.simulate_keystrokes("cmd-f");
        click("copy-icon", &mut cx);
        assert_eq!(cx.read_from_clipboard(), Some(expected), "{keys}");
    }
    cx.simulate_keystrokes("left");
    assert_eq!(selected(&mut cx), ["b"]);
}

#[gpui::test]
fn copy_icon_takes_over_an_open_name(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a"], cx);
    cx.simulate_keystrokes("right enter");
    cx.simulate_input("Karte");
    click("copy-icon", &mut cx);
    assert_eq!(selected(&mut cx), ["Karte"]);
    let item = cx.read_from_clipboard().expect("keine Kopie");
    assert!(matches!(
        item.entries(),
        [gpui::ClipboardEntry::Image(_), ..]
    ));
    // Weitertippen trifft das Raster, nicht den Namen.
    cx.simulate_input("x");
    cx.simulate_keystrokes("right");
    assert_eq!(selected(&mut cx), ["Karte"]);
}

/// Wie ⌘C: Ohne gespeicherten Stand gibt es keine Kopie, sondern den Grund.
#[gpui::test]
fn copy_icon_says_why_there_is_no_copy(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a"], cx);
    let original = with_model(&mut cx, |model, _| model.entries()[0].original_path());
    std::fs::remove_file(original).unwrap();
    cx.simulate_keystrokes("right");
    click("copy-icon", &mut cx);
    assert_eq!(cx.read_from_clipboard(), None);
    let errors = with_model(&mut cx, |model, _| model.errors().to_vec());
    assert_eq!(errors.len(), 1, "{errors:?}");
}

#[gpui::test]
fn edit_icon_opens_the_editor(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b"], cx);
    cx.simulate_keystrokes("right enter");
    cx.simulate_input("Karte");
    assert_eq!(cx.windows().len(), 1);
    for _ in 0..2 {
        click("edit-icon", &mut cx);
        assert_eq!(cx.windows().len(), 2);
        assert_eq!(selected(&mut cx), ["Karte"]);
    }
    // Im Namensfeld bewegte der Pfeil nur die Einfügemarke.
    cx.simulate_keystrokes("right");
    assert_eq!(selected(&mut cx), ["a"], "das Raster hat die Tastatur");
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("K");
    assert_eq!(query(&mut cx), "K");
}

/// Der Knopf mit der Maus darauf muss sich von der Leiste abheben, auch gedrückt.
#[gpui::test]
fn icons_light_up_under_the_mouse(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a"], cx);
    cx.simulate_keystrokes("right");
    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        cx.update(|window, cx| Theme::change(mode, Some(window), cx));
        cx.run_until_parked();
        for icon in ["edit-icon", "copy-icon"] {
            let center = cx.debug_bounds(icon).expect(icon).center();
            let outside = point(px(500.), px(300.));
            cx.simulate_mouse_move(outside, None, Modifiers::none());
            assert_eq!(fill(icon, &mut cx), None, "{icon}, {mode:?}");
            cx.simulate_mouse_move(center, None, Modifiers::none());
            let bar: Background = cx.update(|_, cx| theme::bar(cx).fill).into();
            let hovered = fill(icon, &mut cx).expect("keine Fläche");
            assert_ne!(hovered, bar, "{icon}, {mode:?}");
            cx.simulate_mouse_down(center, MouseButton::Left, Modifiers::none());
            let pressed = fill(icon, &mut cx).expect("keine Fläche");
            assert!(pressed != bar && pressed != hovered, "{icon}, {mode:?}");
            // Woanders losgelassen, löst der Knopf nicht aus.
            cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::none());
        }
    }
}

/// Über einer Kachel trennten Leiste und Kachel sonst nur Linie und Schatten.
#[gpui::test]
fn bar_stands_out_from_the_tiles(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a"], cx);
    cx.simulate_keystrokes("right");
    for mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::Dark] {
        cx.update(|window, cx| Theme::change(mode, Some(window), cx));
        cx.run_until_parked();
        let (bar, tile) = cx.update(|_, cx| (theme::bar(cx).fill, cx.theme().muted));
        for name in ["selection-bar", "zoom-bar"] {
            assert_eq!(fill(name, &mut cx), Some(bar.into()), "{name}, {mode:?}");
        }
        assert!(!mode.is_dark() || bar != tile);
    }
}

#[gpui::test]
fn selection_follows_the_mode(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a"], cx);
    cx.simulate_keystrokes("right");
    for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::Light] {
        cx.update(|window, cx| Theme::change(mode, Some(window), cx));
        cx.run_until_parked();
        let (selected, framed, filled) = cx.update(|window, cx| {
            let selected = theme::selected(cx);
            let quads = window.painted_quads();
            (
                selected,
                quads.iter().any(|quad| quad.border_color == selected),
                quads.iter().any(|quad| quad.background == selected.into()),
            )
        });
        assert!(framed && filled, "{mode:?}: {selected:?}");
    }
}

/// Womit die Fläche genau an dieser Stelle gefüllt ist.
fn fill(selector: &'static str, cx: &mut VisualTestContext) -> Option<Background> {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.update(|window, _| {
        let bounds = bounds.scale(window.scale_factor());
        let mut quads = window.painted_quads().into_iter().rev();
        let quad = quads.find(|quad| quad.bounds == bounds && !quad.background.is_transparent());
        quad.map(|quad| quad.background)
    })
}

/// Ab 760 Punkt steht der ganze Satz schon in der Leiste.
#[gpui::test]
fn narrow_bar_has_the_whole_sentence_as_tooltip(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b", "c"], cx);
    cx.simulate_keystrokes("cmd-a");
    let sentence: &'static str = strings::selection_status(3, 3).leak();
    for (width, expected) in [(760., false), (759., true)] {
        cx.simulate_resize(size(px(width), px(360.)));
        let bar = cx.debug_bounds("selection-bar").expect("selection-bar");
        let text = point(bar.left() + px(25.), bar.center().y);
        cx.simulate_mouse_move(text, None, Modifiers::none());
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        let shown = cx.debug_bounds(sentence).is_some();
        assert_eq!(shown, expected, "bei {width}");
    }
}

#[gpui::test]
fn clicks_on_the_bars_do_not_reach_pictures(cx: &mut TestAppContext) {
    let (_dir, mut cx) = long_library(cx);
    cx.simulate_keystrokes("right");
    let selection = cx.debug_bounds("selection-bar").expect("selection-bar");
    let zoom = cx.debug_bounds("zoom-bar").expect("zoom-bar");
    for (x, number) in [(selection.left() + px(5.), 13), (zoom.right() - px(5.), 16)] {
        let position = point(x, zoom.center().y);
        assert!(cell(number, &mut cx).unwrap().contains(&position));
        cx.simulate_click(position, Modifiers::none());
        assert_eq!(selected(&mut cx), ["01"], "über {number}");
    }
}

/// Die Klicks einer schnellen Folge an derselben Stelle, der erste ist Nummer `first`.
fn clicks(
    position: Point<Pixels>,
    numbers: std::ops::RangeInclusive<usize>,
    modifiers: Modifiers,
    cx: &mut VisualTestContext,
) {
    for click_count in numbers {
        press(position, click_count, modifiers, cx);
        release(position, click_count, modifiers, cx);
    }
}

fn press(
    position: Point<Pixels>,
    click_count: usize,
    modifiers: Modifiers,
    cx: &mut VisualTestContext,
) {
    cx.simulate_event(MouseDownEvent {
        position,
        modifiers,
        button: MouseButton::Left,
        click_count,
        first_mouse: false,
    });
}

fn release(
    position: Point<Pixels>,
    click_count: usize,
    modifiers: Modifiers,
    cx: &mut VisualTestContext,
) {
    cx.simulate_event(MouseUpEvent {
        position,
        modifiers,
        button: MouseButton::Left,
        click_count,
    });
}

/// Stellen, an denen nach dem ersten Klick etwas aus der Auswahlleiste liegt. Keine
/// davon verdeckt die Kapsel mit den Treffern.
fn places_under_the_bar(cx: &mut VisualTestContext) -> [(&'static str, Point<Pixels>); 4] {
    cx.simulate_keystrokes("right");
    let bar = cx.debug_bounds("selection-bar").expect("selection-bar");
    let field = cx.debug_bounds("name-field").expect("name-field");
    let y = bar.center().y;
    let places = [
        ("name-field", point(field.right() - px(20.), y)),
        ("edit-icon", cx.debug_bounds("edit-icon").unwrap().center()),
        ("copy-icon", cx.debug_bounds("copy-icon").unwrap().center()),
        ("selection-bar", point(bar.right() - px(4.), y)),
    ];
    deselect(cx);
    places
}

fn deselect(cx: &mut VisualTestContext) {
    with_model(cx, |model, cx| {
        let ids: Vec<String> = model.selected().iter().map(|e| e.id.clone()).collect();
        ids.iter().for_each(|id| model.select(id, true, cx));
    });
    assert!(selected(cx).is_empty());
}

/// Das Bild an dieser Stelle.
fn picture_at(position: Point<Pixels>, cx: &mut VisualTestContext) -> String {
    let number = (1..=MANY).find(|&n| cell(n, cx).is_some_and(|b| b.contains(&position)));
    format!("{:02}", number.expect("kein Bild"))
}

/// Genug Bilder, um auch mit der Suche nach „1“ alle Zeilen zu füllen.
const MANY: usize = 120;

fn editors(cx: &mut VisualTestContext) -> Vec<VisualTestContext> {
    cx.run_until_parked();
    let library = cx.update(|window, _| window.window_handle());
    let windows = cx.windows().into_iter().filter(|w| *w != library);
    windows
        .map(|window| VisualTestContext::from_window(window, &cx.cx))
        .collect()
}

/// Die Namen der Bilder mit offenem Editor.
fn edited(cx: &mut VisualTestContext) -> Vec<String> {
    let titles = editors(cx).into_iter().map(|mut e| e.window_title());
    titles.map(Option::unwrap_or_default).collect()
}

fn close_editors(cx: &mut VisualTestContext) {
    for mut editor in editors(cx) {
        editor.update(|window, _| window.remove_window());
    }
    assert_eq!(edited(cx), [""; 0]);
}

fn text_on_clipboard() -> ClipboardItem {
    ClipboardItem::new_string("alt".into())
}

/// Der erste Klick holt die Auswahlleiste unter die Maus, der zweite gehört trotzdem
/// dem Bild.
#[gpui::test]
fn a_double_click_opens_the_picture_under_the_new_bar(cx: &mut TestAppContext) {
    let (_dir, mut cx) = numbered_library(MANY, cx);
    for query in ["", "1"] {
        with_model(&mut cx, |model, cx| model.set_query(query.into(), cx));
        for (part, position) in places_under_the_bar(&mut cx) {
            cx.write_to_clipboard(text_on_clipboard());
            let picture = picture_at(position, &mut cx);
            clicks(position, 1..=1, Modifiers::none(), &mut cx);
            assert!(cx.debug_bounds(part).unwrap().contains(&position));
            press(position, 2, Modifiers::none(), &mut cx);
            assert_eq!(edited(&mut cx), [""; 0], "{part}: erst beim Loslassen");
            release(position, 2, Modifiers::none(), &mut cx);
            assert_eq!(edited(&mut cx), [picture.as_str()], "{part}, „{query}“");
            // Ein dritter Klick ändert nichts mehr.
            clicks(position, 3..=3, Modifiers::none(), &mut cx);
            assert_eq!(edited(&mut cx), [picture.as_str()], "{part}, „{query}“");
            assert_eq!(selected(&mut cx), [picture.as_str()]);
            assert_eq!(cx.read_from_clipboard(), Some(text_on_clipboard()));
            // Im Namensfeld bewegte der Pfeil nur die Einfügemarke.
            cx.simulate_keystrokes("right");
            assert_ne!(selected(&mut cx), [picture], "{part}: Tastatur im Raster");
            close_editors(&mut cx);
            deselect(&mut cx);
        }
    }
}

/// Wie im Raster selbst: Mit ⌘ oder ⇧ nimmt der zweite Klick das Bild wieder heraus.
#[gpui::test]
fn a_double_click_with_modifiers_does_not_trigger_the_bar(cx: &mut TestAppContext) {
    let (_dir, mut cx) = numbered_library(MANY, cx);
    for modifiers in [Modifiers::command(), Modifiers::shift()] {
        for (part, position) in places_under_the_bar(&mut cx) {
            cx.write_to_clipboard(text_on_clipboard());
            clicks(position, 1..=2, modifiers, &mut cx);
            assert_eq!(edited(&mut cx), [""; 0], "{part}");
            assert_eq!(selected(&mut cx), [""; 0], "{part}");
            assert_eq!(cx.read_from_clipboard(), Some(text_on_clipboard()));
        }
    }
}

/// Auch im Raster ist Drücken und Ziehen kein Doppelklick.
#[gpui::test]
fn a_drag_with_the_second_press_opens_nothing(cx: &mut TestAppContext) {
    let (_dir, mut cx) = numbered_library(MANY, cx);
    let none = Modifiers::none();
    for (part, position) in places_under_the_bar(&mut cx) {
        cx.write_to_clipboard(text_on_clipboard());
        clicks(position, 1..=1, none, &mut cx);
        press(position, 2, none, &mut cx);
        let beside = position - point(px(3.), px(0.));
        cx.simulate_mouse_move(beside, MouseButton::Left, none);
        cx.simulate_mouse_move(position, MouseButton::Left, none);
        release(position, 2, none, &mut cx);
        assert_eq!(edited(&mut cx), [""; 0], "{part}");
        assert_eq!(cx.read_from_clipboard(), Some(text_on_clipboard()));
        deselect(&mut cx);
    }
}

#[gpui::test]
fn separate_clicks_after_selecting_work_on_the_bar(cx: &mut TestAppContext) {
    let (_dir, mut cx) = numbered_library(MANY, cx);
    let [_, (_, edit), (_, copy), _] = places_under_the_bar(&mut cx);
    cx.write_to_clipboard(text_on_clipboard());
    clicks(copy, 1..=1, Modifiers::none(), &mut cx);
    assert_eq!(cx.read_from_clipboard(), Some(text_on_clipboard()));
    clicks(copy, 1..=1, Modifiers::none(), &mut cx);
    cx.run_until_parked();
    let copied = cx.read_from_clipboard().expect("Kopie");
    assert_ne!(copied, text_on_clipboard());
    // Auch ein Doppelklick, der auf dem Symbol beginnt, gehört dem Symbol.
    let picture = selected(&mut cx);
    cx.write_to_clipboard(text_on_clipboard());
    clicks(copy, 1..=2, Modifiers::none(), &mut cx);
    cx.run_until_parked();
    assert_eq!(cx.read_from_clipboard(), Some(copied));
    assert_eq!(edited(&mut cx), [""; 0]);
    clicks(edit, 1..=2, Modifiers::none(), &mut cx);
    assert_eq!(edited(&mut cx), picture);
}

#[gpui::test]
fn a_double_click_in_the_name_field_selects_the_word(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["alt neu"], cx);
    click("cell-alt neu", &mut cx);
    let field = cx.debug_bounds("name-field").expect("name-field");
    let word = point(field.left() + px(20.), field.center().y);
    clicks(word, 1..=2, Modifiers::none(), &mut cx);
    assert_eq!(edited(&mut cx), [""; 0]);
    cx.simulate_input("ganz");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(selected(&mut cx), ["ganz neu"]);
}

#[gpui::test]
fn the_bars_still_scroll_the_grid(cx: &mut TestAppContext) {
    let (_dir, mut cx) = long_library(cx);
    cx.simulate_keystrokes("right");
    for part in ["selection-bar", "name-field", "copy-icon", "zoom-bar"] {
        let before = cell(5, &mut cx).unwrap().top();
        let center = cx.debug_bounds(part).expect(part).center();
        scroll(center, 10., &mut cx);
        let after = cell(5, &mut cx).unwrap().top();
        assert_eq!(after, before - px(10.), "{part}");
    }
}

#[gpui::test]
fn bars_never_overlap(cx: &mut TestAppContext) {
    bars_fit(cx);
}

#[gpui::test]
fn english_bars_never_overlap(cx: &mut TestAppContext) {
    with_language(Language::English, || bars_fit(cx));
}

fn bars_fit(cx: &mut TestAppContext) {
    let long = "Langer Name ".repeat(17)[..200].to_string();
    let (_dir, mut cx) = library(&[&long], cx);
    // Die übrigen 999 gibt es nur hier, nicht auf der Platte.
    let ids = with_model(&mut cx, |model, cx| {
        let first = model.entries()[0].clone();
        let copies = (1..1000).map(|number| {
            let mut entry = first.clone();
            entry.id = format!("{number}");
            entry
        });
        let loaded = LoadResult {
            entries: copies.collect(),
            broken: vec![],
        };
        model.loaded(loaded, cx);
        [first.id, "1".into(), "2".into()]
    });
    for width in [620., 759., 760., 960.] {
        cx.simulate_resize(size(px(width), px(360.)));
        for count in [1, 3] {
            with_model(&mut cx, |model, cx| {
                for (index, id) in ids[..count].iter().enumerate() {
                    model.select(id, index > 0, cx);
                }
            });
            let selection = cx.debug_bounds("selection-bar").expect("selection-bar");
            let zoom = cx.debug_bounds("zoom-bar").expect("zoom-bar");
            // Echt kleiner: Bei Gleichheit wäre der Text schon gekürzt.
            assert!(
                selection.right() + px(8.) < zoom.left(),
                "{count} bei {width}: {selection:?}, {zoom:?}"
            );
            let copy = cx.debug_bounds("copy-icon").expect("copy-icon");
            assert!(copy.right() < selection.right(), "{count} bei {width}");
            if count == 1 {
                let expected = if width < 760. { 130. } else { 180. };
                let field = cx.debug_bounds("name-field").expect("name-field");
                assert_eq!(field.size.width, px(expected), "bei {width}");
            }
        }
    }
}

#[gpui::test]
fn quitting_while_typing_a_name_keeps_the_shortcuts(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b"], cx);
    cx.simulate_keystrokes("right enter");
    set_quitting(true, &mut cx);
    // Enter darf das verschwundene Feld nicht wieder zum Ziel machen.
    cx.simulate_keystrokes("enter");
    set_quitting(false, &mut cx);
    cx.simulate_keystrokes("right");
    assert_eq!(selected(&mut cx), ["a"], "das Raster hat die Tastatur");

    cx.simulate_keystrokes("enter");
    set_quitting(true, &mut cx);
    cx.simulate_keystrokes("cmd-f");
    set_quitting(false, &mut cx);
    cx.simulate_input("a");
    assert_eq!(query(&mut cx), "a");
}

/// Mit Tab geht es vom Raster durch die Leisten, und verschwindet dabei eine, hat
/// wieder das Raster die Tastatur.
#[gpui::test]
fn tab_goes_from_the_grid_through_the_bars(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a"], cx);
    // Nur ein aktives Fenster meldet, dass ein Feld den Fokus verliert.
    cx.update(|window, _| window.activate_window());
    cx.simulate_keystrokes("right tab cmd-a");
    cx.simulate_input("Karte");
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert_eq!(selected(&mut cx), ["Karte"]);
    cx.simulate_keystrokes("enter");
    // Ein Knopf gilt erst beim Loslassen der Taste.
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 2, "Bearbeiten");

    cx.simulate_keystrokes("tab tab tab");
    with_model(&mut cx, |model, cx| {
        let id = model.entries()[0].id.clone();
        // Nimmt den Eintrag aus der Auswahl.
        model.select(&id, true, cx);
    });
    assert_eq!(bar(&mut cx), LeftBar::Hidden);
    cx.simulate_keystrokes("right");
    assert_eq!(selected(&mut cx), ["Karte"]);
}

/// Lässt die Uhr der Animationen weiterlaufen und zeichnet neu.
fn wait(ms: u64, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn shows(selector: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds(selector).is_some()
}

#[gpui::test]
fn a_copied_picture_flies_into_the_icon(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library_with_a_wide_first_picture(cx);
    cx.simulate_keystrokes("right");
    for by_icon in [false, true] {
        // Die erste Kopie bemerkt das ausgetauschte Original, das Bild ist dann ein anderes.
        let picture = cx.debug_bounds("picture-b").expect("picture-b");
        let tile = cx.debug_bounds("cell-b").expect("cell-b");
        assert!(tile.contains(&picture.center()));
        if by_icon {
            click("copy-icon", &mut cx);
        } else {
            cx.simulate_keystrokes("cmd-c");
        }
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("flight-0"), Some(picture), "{by_icon}");
        let icon = cx.debug_bounds("copy-icon").expect("copy-icon");
        wait(480, &mut cx);
        let flying = cx.debug_bounds("flight-0").expect("flight-0");
        assert!(icon.contains(&flying.center()), "{by_icon}");
        assert!(!shows("copy-check", &mut cx));
        wait(40, &mut cx);
        assert!(!shows("flight-0", &mut cx));
        assert!(shows("copy-check", &mut cx));
        assert!(!shows("tile-check", &mut cx));
        assert_eq!(cx.debug_bounds("copy-icon"), Some(icon));
        wait(1240, &mut cx);
        assert!(!shows("copy-check", &mut cx));
    }
}

#[gpui::test]
fn with_several_selected_the_copied_one_flies(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library_with_a_wide_first_picture(cx);
    let first = cx.debug_bounds("picture-b").expect("picture-b");
    cx.simulate_keystrokes("cmd-a cmd-c");
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("flight-0"), Some(first));
    assert!(!shows("flight-1", &mut cx));
}

#[gpui::test]
fn a_failed_copy_shows_no_flight(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a"], cx);
    let original = with_model(&mut cx, |model, _| model.entries()[0].original_path());
    std::fs::remove_file(original).unwrap();
    cx.simulate_keystrokes("right cmd-c");
    cx.run_until_parked();
    assert!(!shows("flight-0", &mut cx));
    assert!(!shows("copy-check", &mut cx));
}

#[gpui::test]
fn a_picture_out_of_sight_only_gets_the_check(cx: &mut TestAppContext) {
    let (_dir, mut cx) = long_library(cx);
    cx.simulate_keystrokes("right");
    scroll(point(px(400.), px(300.)), 1500., &mut cx);
    cx.run_until_parked();
    assert!(cell(1, &mut cx).is_none());
    cx.simulate_keystrokes("cmd-c");
    cx.run_until_parked();
    assert!(!shows("flight-0", &mut cx));
    assert!(shows("copy-check", &mut cx));
}

#[gpui::test]
fn losing_the_selection_ends_the_flight(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a"], cx);
    cx.simulate_keystrokes("right cmd-c");
    cx.run_until_parked();
    wait(200, &mut cx);
    deselect(&mut cx);
    cx.run_until_parked();
    assert!(!shows("copy-icon", &mut cx));
    assert!(shows("flight-0", &mut cx));
    wait(120, &mut cx);
    assert!(!shows("flight-0", &mut cx));
}

#[gpui::test]
fn reduced_motion_marks_the_picture(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b"], cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.simulate_keystrokes("right cmd-c");
    cx.run_until_parked();
    assert!(!shows("flight-0", &mut cx));
    assert!(shows("copy-check", &mut cx));
    let check = cx.debug_bounds("tile-check").expect("tile-check");
    let copied = selected(&mut cx).remove(0);
    let picture = cx.debug_bounds(format!("cell-{copied}").leak()).unwrap();
    assert!(picture.contains(&check.center()));
    wait(1240, &mut cx);
    assert!(!shows("tile-check", &mut cx));
}

#[gpui::test]
fn flights_do_not_take_clicks(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b"], cx);
    cx.simulate_keystrokes("right right cmd-c");
    cx.run_until_parked();
    let under = selected(&mut cx);
    let at = cx.debug_bounds("flight-0").expect("flight-0").center();
    deselect(&mut cx);
    assert!(shows("flight-0", &mut cx));
    cx.simulate_click(at, Modifiers::none());
    assert_eq!(selected(&mut cx), under);
}

// ---- Herausziehen

const AT_REST: Duration = Duration::from_millis(260);

/// Zieht „name“ um (20, 5), die Uhr steht dabei still. Zurück kommt der Zeiger.
fn start_drag(name: &str, cx: &mut VisualTestContext) -> Point<Pixels> {
    let from = cx.debug_bounds(format!("cell-{name}").leak()).unwrap();
    let from = point(from.center().x, from.top() + px(60.));
    let to = from + point(px(20.), px(5.));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    to
}

fn move_to(position: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(position, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn let_go(position: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn is_pale(name: &str, cx: &mut VisualTestContext) -> bool {
    shows(format!("pale-{name}").leak(), cx)
}

#[gpui::test]
fn a_dragged_picture_lifts_off_its_place(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b"], cx);
    let place = cx.debug_bounds("picture-a").expect("picture-a");
    let pointer = start_drag("a", &mut cx);
    assert_eq!(cx.debug_bounds("drag-picture-0"), Some(place));
    wait(260, &mut cx);
    let rest = cx.debug_bounds("drag-picture-0").expect("drag-picture-0");
    assert_eq!(rest.origin, pointer + point(px(12.), px(12.)));
    assert_eq!(rest.size.width.max(rest.size.height), px(110.));
    let label = cx.debug_bounds("drag-label").expect("drag-label");
    assert_eq!(label.origin, point(rest.left(), rest.bottom() + px(6.)));

    // Danach folgt es dem Zeiger ohne Verzögerung.
    move_to(pointer + point(px(50.), px(30.)), &mut cx);
    let moved = cx.debug_bounds("drag-picture-0").expect("drag-picture-0");
    assert_eq!(moved, rest + point(px(50.), px(30.)));
}

#[gpui::test]
fn several_pictures_form_a_stack_of_three(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b", "c", "d", "e"], cx);
    cx.simulate_keystrokes("cmd-a");
    let place = cx.debug_bounds("picture-c").expect("picture-c");
    start_drag("c", &mut cx);
    assert_eq!(cx.debug_bounds("drag-picture-0"), Some(place));
    wait(260, &mut cx);
    let all: Vec<_> = ["drag-picture-0", "drag-picture-1", "drag-picture-2"]
        .map(|picture| cx.debug_bounds(picture).expect(picture))
        .into();
    assert_eq!(all[2].origin, all[0].origin + point(px(14.), px(14.)));
    assert!(!shows("drag-picture-3", &mut cx));
    let label = cx.debug_bounds("drag-label").expect("drag-label");
    assert_eq!(label.top(), all[2].bottom() + px(6.));
}

#[gpui::test]
fn without_a_thumbnail_only_the_label_shows(cx: &mut TestAppContext) {
    let dir = start(&["a"], cx);
    let original = cx.update(|cx| AppState::model(cx).read(cx).entries()[0].original_path());
    std::fs::write(original, "kein Bild").unwrap();
    cx.update(AppState::show_library);
    cx.run_until_parked();
    let mut cx = VisualTestContext::from_window(cx.windows()[0], cx);
    start_drag("a", &mut cx);
    assert!(shows("drag-label", &mut cx));
    assert!(!shows("drag-picture-0", &mut cx));
    drop(dir);
}

#[gpui::test]
fn dragged_tiles_are_pale_until_the_end(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b"], cx);
    let pointer = start_drag("a", &mut cx);
    cx.run_until_parked();
    assert!(is_pale("a", &mut cx));
    assert!(!is_pale("b", &mut cx));
    let_go(pointer, &mut cx);
    assert!(!is_pale("a", &mut cx));

    start_drag("a", &mut cx);
    cx.run_until_parked();
    move_to(point(px(-5.), px(50.)), &mut cx);
    assert!(is_pale("a", &mut cx));
    let_go(point(px(-5.), px(50.)), &mut cx);
    assert!(!is_pale("a", &mut cx));
}

#[gpui::test]
fn a_drag_coming_back_does_not_lift_off_again(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b"], cx);
    start_drag("a", &mut cx);
    cx.run_until_parked();
    wait(300, &mut cx);
    move_to(point(px(-5.), px(50.)), &mut cx);
    let position = point(px(200.), px(300.));
    move_to(position, &mut cx);
    let picture = cx.debug_bounds("drag-picture-0").expect("drag-picture-0");
    assert_eq!(picture.origin, position + point(px(12.), px(12.)));
}

#[gpui::test]
fn released_inside_the_pictures_fly_home(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b"], cx);
    let place = cx.debug_bounds("picture-a").expect("picture-a");
    start_drag("a", &mut cx);
    wait(AT_REST.as_millis() as u64, &mut cx);
    let position = point(px(500.), px(400.));
    move_to(position, &mut cx);
    let last = cx.debug_bounds("drag-picture-0").expect("drag-picture-0");
    let_go(position, &mut cx);
    assert!(!shows("drag-picture-0", &mut cx));
    assert_eq!(cx.debug_bounds("flight-0"), Some(last));
    wait(219, &mut cx);
    let arrived = cx.debug_bounds("flight-0").expect("flight-0");
    assert!((arrived.center() - place.center()).magnitude() < 1.);
    wait(1, &mut cx);
    assert!(!shows("flight-0", &mut cx));
    assert!(!shows("copy-check", &mut cx));
}

#[gpui::test]
fn no_flight_home_to_a_place_out_of_sight(cx: &mut TestAppContext) {
    let (_dir, mut cx) = long_library(cx);
    let pointer = start_drag("01", &mut cx);
    cx.run_until_parked();
    scroll(pointer, 1500., &mut cx);
    cx.run_until_parked();
    assert!(cell(1, &mut cx).is_none());
    let_go(pointer, &mut cx);
    assert!(!shows("flight-0", &mut cx));

    let (number, _) = topmost(px(68.), &mut cx);
    start_drag(&format!("{number:02}"), &mut cx);
    cx.run_until_parked();
    cx.update(|window, cx| cx.stop_active_drag(window));
    let_go(pointer, &mut cx);
    assert!(!shows("flight-0", &mut cx));
}

#[gpui::test]
fn reduced_motion_shows_the_small_picture_at_once(cx: &mut TestAppContext) {
    let (_dir, mut cx) = library(&["a", "b"], cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    let pointer = start_drag("a", &mut cx);
    let picture = cx.debug_bounds("drag-picture-0").expect("drag-picture-0");
    assert_eq!(picture.origin, pointer + point(px(12.), px(12.)));
    let_go(pointer, &mut cx);
    assert!(!shows("flight-0", &mut cx));
}

#[gpui::test]
fn the_label_at_the_pointer_is_as_wide_as_its_text(cx: &mut TestAppContext) {
    let long = "ein ziemlich langer Name";
    let longest = "ein wirklich viel zu langer Name, der nie ganz auf das Schild passt";
    let (_dir, mut cx) = library(&["a", long, longest], cx);
    let [short, long, longest] = ["a", long, longest].map(|name| {
        let pointer = start_drag(name, &mut cx);
        let width = cx
            .debug_bounds("drag-label")
            .expect("drag-label")
            .size
            .width;
        let_go(pointer, &mut cx);
        wait(300, &mut cx);
        width
    });
    assert!(short < px(40.), "{short:?}");
    assert!(long > px(150.) && long < px(240.), "{long:?}");
    assert!(longest > px(200.) && longest <= px(240.), "{longest:?}");
}
