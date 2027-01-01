//! Werkzeuge mit simulierter Maus und Tastatur. Bei 100 % und Faktor 2 sind zwei
//! Bildpixel ein Fensterpunkt.

use std::slice;

use super::*;
use crate::edit::Handle;
use crate::ui::editor::tools::grips;
use crate::ui::language::{Language, with_language};

fn arrow(from: (f64, f64), to: (f64, f64)) -> Object {
    Object {
        shape: Shape::Arrow {
            from: at(from.0, from.1),
            to: at(to.0, to.1),
            line: 3.,
        },
        color: Color::Red,
    }
}

pub(super) fn text(x: f64, y: f64, text: &str) -> Object {
    Object {
        shape: Shape::Text {
            at: at(x, y),
            text: text.into(),
            size: 20.,
        },
        color: Color::Red,
    }
}

/// Ein offener Editor mit „a“, 400 × 300 Pixel groß.
pub(super) struct Bench {
    pub(super) library: Library,
    pub(super) editor: Entity<EditorWindow>,
    pub(super) window: VisualTestContext,
}

pub(super) fn bench(start_with: Vec<Object>, cx: &mut TestAppContext) -> Bench {
    let library = start(&[("a", 400, 300), ("b", 40, 30)], cx);
    if !start_with.is_empty() {
        save("a", objects(start_with), cx);
        cx.run_until_parked();
    }
    let (editor, window) = open("a", cx);
    assert_eq!(editor.read_with(cx, |editor, _| editor.view.zoom()), 1.);
    Bench {
        library,
        editor,
        window,
    }
}

pub(super) const LEFT: MouseButton = MouseButton::Left;

impl Bench {
    pub(super) fn place(&mut self, (x, y): (f64, f64)) -> Point<Pixels> {
        self.editor
            .read_with(&self.window, |editor, _| editor.view.to_window(at(x, y)))
    }

    pub(super) fn down(&mut self, place: (f64, f64)) {
        let place = self.place(place);
        self.window
            .simulate_mouse_down(place, LEFT, Modifiers::none());
    }

    pub(super) fn drag_to(&mut self, place: (f64, f64), modifiers: Modifiers) {
        let place = self.place(place);
        self.window.simulate_mouse_move(place, LEFT, modifiers);
    }

    pub(super) fn up(&mut self, place: (f64, f64), modifiers: Modifiers) {
        let place = self.place(place);
        self.window.simulate_mouse_up(place, LEFT, modifiers);
    }

    pub(super) fn drag_with(&mut self, from: (f64, f64), to: (f64, f64), modifiers: Modifiers) {
        self.down(from);
        self.drag_to(((from.0 + to.0) / 2., (from.1 + to.1) / 2.), modifiers);
        self.drag_to(to, modifiers);
        self.up(to, modifiers);
    }

    pub(super) fn drag(&mut self, from: (f64, f64), to: (f64, f64)) {
        self.drag_with(from, to, Modifiers::none());
    }

    pub(super) fn click(&mut self, place: (f64, f64)) {
        self.down(place);
        self.up(place, Modifiers::none());
    }

    pub(super) fn press(&mut self, control: &'static str) {
        let place = self.window.debug_bounds(control).expect(control).center();
        self.window.simulate_click(place, Modifiers::none());
    }

    pub(super) fn keys(&mut self, keys: &str) {
        self.window.simulate_keystrokes(keys);
    }

    /// Wie eine gehaltene Taste: der erste Druck und `repeats` Wiederholungen.
    pub(super) fn hold(&mut self, key: &'static str, repeats: usize) {
        for index in 0..=repeats {
            self.window.simulate_event(gpui::KeyDownEvent {
                keystroke: gpui::Keystroke::parse(key).unwrap(),
                is_held: index > 0,
                prefer_character_input: false,
            });
        }
    }

    /// Die Objekte im Model, also das Gespeicherte.
    pub(super) fn saved(&mut self) -> Vec<Object> {
        let edits = entry("a", &mut self.window).edits;
        edits.unwrap_or_default().objects
    }

    pub(super) fn rect(&mut self, index: usize) -> Rect {
        match self.saved()[index].shape {
            Shape::Rect { rect, .. } => rect,
            _ => panic!("kein Rechteck"),
        }
    }

    pub(super) fn state(&self) -> (Tool, Option<usize>) {
        self.editor
            .read_with(&self.window, |editor, _| (editor.tool, editor.selected))
    }

    pub(super) fn settings(&self) -> Settings {
        self.window.read(|cx| AppState::settings(cx).clone())
    }

    pub(super) fn marks(&mut self) -> usize {
        self.editor
            .read_with(&self.window, |editor, cx| editor.marks(cx).len())
    }

    pub(super) fn error(&self) -> Option<SharedString> {
        self.editor.read_with(&self.window, |editor, cx| {
            editor.model.read(cx).edits_error(&editor.id).cloned()
        })
    }
}

fn area_of(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

#[gpui::test]
fn drawn_rect_is_saved_selected_and_ends_the_tool(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("r");
    assert_eq!(bench.state(), (Tool::Rect, None));
    bench.drag((50.4, 40.), (150., 120.));
    assert_eq!(bench.saved(), [frame(50., 40., 100., 80.)]);
    assert_eq!(bench.state(), (Tool::Select, Some(0)));
    assert_eq!(bench.marks(), 9, "Rahmen und acht Griffe");
    let on_disk = bench.library.store.load().unwrap().entries;
    let on_disk = on_disk.into_iter().find(|e| e.meta.name == "a").unwrap();
    assert_eq!(
        on_disk.edits,
        Some(objects(vec![frame(50., 40., 100., 80.)]))
    );

    // Auch nach links oben und über den Bildrand.
    bench.keys("r");
    bench.drag((90., 60.), (-10., -6.));
    assert_eq!(bench.rect(1), area_of(-10., -6., 100., 66.));
    assert_eq!(bench.state(), (Tool::Select, Some(1)));
}

#[gpui::test]
fn shift_draws_squares_and_arrows_in_steps(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("r");
    bench.drag_with((200., 200.), (150., 180.), Modifiers::shift());
    assert_eq!(bench.rect(0), area_of(150., 150., 50., 50.));
    bench.keys("a");
    bench.drag_with((50., 50.), (150., 56.), Modifiers::shift());
    let Shape::Arrow { from, to, line } = bench.saved()[1].shape else {
        panic!("kein Pfeil");
    };
    assert_eq!((from, line), (at(50., 50.), 3.));
    assert_near(to, (50. + 100f64.hypot(6.), 50.));
    assert_eq!(bench.state(), (Tool::Select, Some(1)));
    assert_eq!(bench.marks(), 2);

    bench.keys("a");
    bench.drag((31., 41.), (60., 91.));
    assert_eq!(bench.saved()[2], arrow((31., 41.), (60., 91.)));
}

/// Die Maus steht dabei still.
#[gpui::test]
fn shift_counts_at_once_during_a_drag(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("r");
    bench.down((100., 100.));
    bench.drag_to((150., 120.), Modifiers::none());
    bench.window.simulate_modifiers_change(Modifiers::shift());
    let shown = |bench: &Bench| {
        let editor = &bench.editor;
        editor.read_with(&bench.window, |editor, _| editor.shown_objects())
    };
    assert_eq!(shown(&bench), [frame(100., 100., 50., 50.)]);
    bench.window.simulate_modifiers_change(Modifiers::none());
    assert_eq!(shown(&bench), [frame(100., 100., 50., 20.)]);
}

#[gpui::test]
fn click_without_dragging_creates_nothing(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    for (key, tool) in [("r", Tool::Rect), ("a", Tool::Arrow)] {
        bench.keys(key);
        bench.click((100., 100.));
        bench.drag((100., 100.), (105., 100.));
        // Weit weg und wieder zurück.
        bench.down((100., 100.));
        bench.drag_to((200., 200.), Modifiers::none());
        bench.up((100., 101.), Modifiers::none());
        assert_eq!(bench.saved(), []);
        assert_eq!(bench.state(), (tool, None));
    }
    bench.drag((100., 100.), (106., 100.));
    assert_eq!(bench.saved().len(), 1, "3 Punkte genügen");
}

#[gpui::test]
fn click_selects_the_topmost_object_at_its_line(cx: &mut TestAppContext) {
    let mut bench = bench(
        vec![
            frame(50., 50., 200., 200.),
            frame(50., 50., 100., 100.),
            text(160., 160., "Text"),
        ],
        cx,
    );
    bench.click((50., 100.));
    assert_eq!(bench.state().1, Some(1));
    bench.click((100., 80.));
    assert_eq!(bench.state().1, None, "innen ist frei");
    assert_eq!(bench.marks(), 0);
    // Halbe Linie 3, dazu 6 Punkte, also 12 Pixel.
    bench.click((250. + 14., 200.));
    assert_eq!(bench.state().1, Some(0));
    bench.click((250. + 17., 200.));
    assert_eq!(bench.state().1, None);
    bench.click((170., 175.));
    assert_eq!(bench.state().1, Some(2));
    assert_eq!(bench.marks(), 1, "Text hat nur einen Rahmen");
    bench.click((350., 20.));
    assert_eq!(bench.state().1, None);
    let untouched = bench
        .editor
        .update(&mut bench.window, |e, _| e.history.undo());
    assert!(!untouched, "Auswählen ist kein Schritt");
}

#[gpui::test]
fn dragging_moves_rects_by_whole_pixels_and_others_freely(cx: &mut TestAppContext) {
    let mut bench = bench(
        vec![
            frame(50.3, 50., 100., 60.),
            arrow((200., 50.), (300., 50.)),
            text(200., 200., "Text"),
        ],
        cx,
    );
    bench.drag((100., 50.), (110.4, 71.6));
    assert_eq!(bench.rect(0), area_of(60., 72., 100., 60.));
    assert_eq!(bench.state(), (Tool::Select, Some(0)));
    bench.drag((250., 50.), (250.5, 60.5));
    let moved = arrow((200.5, 60.5), (300.5, 60.5));
    assert_eq!(
        edit::shift(&moved, &bench.saved()[1]).map(|by| by.x.abs() < 0.01),
        Some(true)
    );
    bench.drag((210., 210.), (230., 190.));
    let Shape::Text { at, .. } = bench.saved()[2].shape else {
        panic!("kein Text");
    };
    assert_near(at, (220., 180.));
}

#[gpui::test]
fn small_movement_while_selecting_moves_nothing(cx: &mut TestAppContext) {
    let start = vec![frame(50.3, 50., 100., 60.)];
    let mut bench = bench(start.clone(), cx);
    bench.drag((80., 50.), (84., 52.));
    assert_eq!(bench.saved(), start);
    // Einmal weit genug, zählt danach auch ein kleiner Weg.
    bench.down((80., 50.));
    bench.drag_to((100., 50.), Modifiers::none());
    bench.up((82., 50.), Modifiers::none());
    assert_eq!(bench.rect(0), area_of(52., 50., 100., 60.));
}

#[gpui::test]
fn handles_resize_and_come_before_objects(cx: &mut TestAppContext) {
    let mut bench = bench(
        vec![
            frame(100., 100., 100., 80.),
            // Liegt genau unter dem Griff rechts unten, und darüber.
            frame(200., 180., 60., 60.),
        ],
        cx,
    );
    bench.click((100., 120.));
    assert_eq!(bench.state().1, Some(0));
    // Neben der Mitte angefasst springt der Griff nicht zur Maus.
    bench.drag((204., 186.), (224., 216.));
    assert_eq!(bench.rect(0), area_of(100., 100., 120., 110.));
    assert_eq!(bench.rect(1), area_of(200., 180., 60., 60.));

    bench.drag((160., 100.), (190., 90.));
    assert_eq!(bench.rect(0), area_of(100., 90., 120., 120.), "nur oben");
    bench.drag_with((220., 210.), (260., 211.), Modifiers::shift());
    assert_eq!(bench.rect(0), area_of(100., 90., 160., 160.));
    bench.drag((100., 90.), (300., 270.));
    assert_eq!(bench.rect(0), area_of(260., 250., 40., 20.), "über Kreuz");
    assert_eq!(bench.state().1, Some(0));
}

#[gpui::test]
fn arrow_handles_move_one_end(cx: &mut TestAppContext) {
    let mut bench = bench(vec![arrow((50., 50.), (150., 50.))], cx);
    bench.click((100., 50.));
    bench.drag((150., 50.), (160., 91.));
    assert_eq!(bench.saved(), [arrow((50., 50.), (160., 91.))]);
    bench.drag_with((50., 50.), (158., 20.), Modifiers::shift());
    let Shape::Arrow { from, to, .. } = bench.saved()[0].shape else {
        panic!("kein Pfeil");
    };
    assert_eq!(to, at(160., 91.));
    assert_near(from, (160., 91. - 2f64.hypot(71.)));
}

#[gpui::test]
fn nothing_is_saved_during_a_drag_and_the_drag_is_one_step(cx: &mut TestAppContext) {
    let start = vec![frame(50., 50., 100., 60.)];
    let mut bench = bench(start.clone(), cx);
    let asked = |bench: &Bench| {
        bench.editor.read_with(&bench.window, |editor, cx| {
            editor.model.read(cx).edits_asked(&editor.id)
        })
    };
    let before = asked(&bench);
    bench.down((100., 50.));
    for x in 1..30 {
        bench.drag_to((100. + f64::from(x), 50.), Modifiers::none());
    }
    assert_eq!(asked(&bench), before);
    assert_eq!(bench.saved(), start);
    bench.up((130., 50.), Modifiers::none());
    assert_eq!(asked(&bench), before + 1);
    assert_eq!(bench.rect(0).x, 80.);
    bench.keys("cmd-z");
    assert_eq!(bench.saved(), start);
}

#[gpui::test]
fn moving_keeps_the_image_and_resizing_redraws_only_one(cx: &mut TestAppContext) {
    let mut bench = bench(
        vec![frame(20., 20., 50., 50.), frame(150., 50., 100., 60.)],
        cx,
    );
    let images = |bench: &Bench| {
        bench
            .editor
            .read_with(&bench.window, |editor, _| layer_images(&editor.layers))
    };
    let before = images(&bench);
    bench.down((200., 50.));
    bench.drag_to((220., 70.), Modifiers::none());
    assert_eq!(images(&bench), before);
    bench.up((220., 70.), Modifiers::none());
    assert_eq!(images(&bench), before);
    bench.down((170., 70.));
    bench.drag_to((180., 90.), Modifiers::none());
    let resized = images(&bench);
    assert_eq!(resized[0], before[0]);
    assert_ne!(resized[1], before[1]);
    bench.keys("escape");

    // Bei 75 % liegt ein Bildpixel nicht auf ganzen Gerätepixeln.
    bench.keys("cmd--");
    let before = images(&bench);
    bench.down((20., 30.));
    for x in [30., 31., 45.] {
        bench.drag_to((x, 41.), Modifiers::none());
        assert_eq!(images(&bench), before);
    }
}

#[gpui::test]
fn saving_and_renaming_elsewhere_do_not_disturb_a_drag(cx: &mut TestAppContext) {
    let mut bench = bench(vec![frame(50., 50., 100., 60.)], cx);
    let b = entry("b", cx).id;
    let a = entry("a", cx).id;
    bench.down((100., 50.));
    bench.drag_to((120., 50.), Modifiers::none());
    save("b", crop(0, 0, 12, 12), cx);
    cx.run_until_parked();
    save("a", objects(vec![frame(50., 50., 100., 60.)]), cx);
    cx.run_until_parked();
    cx.update(|cx| {
        AppState::model(cx).update(cx, |model, cx| {
            model.rename(&b, "c", cx).unwrap();
            model.rename(&a, "a", cx).unwrap();
        })
    });
    cx.run_until_parked();
    let shown = bench
        .editor
        .read_with(cx, |editor, _| editor.shown_objects());
    assert_eq!(shown, [frame(70., 50., 100., 60.)]);
    bench.drag_to((130., 50.), Modifiers::none());
    bench.up((130., 50.), Modifiers::none());
    assert_eq!(bench.saved(), [frame(80., 50., 100., 60.)]);

    bench.keys("r");
    bench.down((10., 200.));
    bench.drag_to((60., 250.), Modifiers::none());
    save("a", objects(vec![frame(80., 50., 100., 60.)]), cx);
    cx.run_until_parked();
    bench.up((60., 250.), Modifiers::none());
    assert_eq!(bench.rect(1), area_of(10., 200., 50., 50.));
}

#[gpui::test]
fn releasing_outside_the_window_ends_the_drag(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("r");
    bench.down((100., 100.));
    let outside = point(px(-40.), px(-300.));
    let none = Modifiers::none();
    bench.window.simulate_mouse_move(outside, LEFT, none);
    bench.window.simulate_mouse_up(outside, LEFT, none);
    let drawn = bench.rect(0);
    assert_eq!((drawn.x + drawn.w, drawn.y + drawn.h), (100., 100.));
    bench.window.simulate_mouse_move(px_point(300.), None, none);
    assert_eq!(bench.rect(0), drawn);

    // Kommt das Loslassen nie an, endet das Ziehen mit der nächsten Bewegung.
    bench.keys("r");
    bench.down((200., 100.));
    bench.drag_to((250., 150.), none);
    bench.window.simulate_mouse_move(px_point(300.), None, none);
    assert_eq!(bench.rect(1), area_of(200., 100., 50., 50.));
    assert_eq!(bench.state(), (Tool::Select, Some(1)));
}

fn px_point(at: f32) -> Point<Pixels> {
    point(px(at), px(at))
}

/// Über der Leiste losgelassen zählt genauso und drückt dort keinen Knopf.
#[gpui::test]
fn releasing_over_the_toolbar_ends_the_drag(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("r");
    bench.down((100., 100.));
    let button = bench.window.debug_bounds("tool-arrow").unwrap().center();
    let none = Modifiers::none();
    bench.window.simulate_mouse_move(button, LEFT, none);
    bench.window.simulate_mouse_up(button, LEFT, none);
    assert_eq!(bench.saved().len(), 1);
    assert_eq!(bench.state(), (Tool::Select, Some(0)));
}

#[gpui::test]
fn scrolling_and_zooming_during_a_drag_keep_it_under_the_mouse(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("cmd-+ cmd-+ cmd-+ cmd-+ r");
    assert_eq!(
        bench.editor.read_with(cx, |editor, _| editor.view.zoom()),
        8.
    );
    bench.down((200., 150.));
    bench.drag_to((220., 160.), Modifiers::none());
    let place = bench.place((220., 160.));
    bench.window.simulate_event(ScrollEvent {
        position: place,
        delta: ScrollDelta::Pixels(point(px(-40.), px(0.))),
        ..Default::default()
    });
    // 40 Punkte sind 80 Gerätepixel und bei 800 % 10 Bildpixel.
    let shown = bench
        .editor
        .read_with(cx, |editor, _| editor.shown_objects());
    assert_eq!(shown, [frame(200., 150., 30., 10.)]);
    bench
        .window
        .simulate_mouse_up(place, LEFT, Modifiers::none());
    assert_eq!(bench.rect(0), area_of(200., 150., 30., 10.));
}

#[gpui::test]
fn keys_delete_and_move_the_selected_object(cx: &mut TestAppContext) {
    let mut bench = bench(
        vec![frame(50., 50., 100., 60.), arrow((200.5, 50.), (300., 50.))],
        cx,
    );
    bench.keys("right backspace");
    assert_eq!(bench.saved().len(), 2, "nichts ist markiert");
    bench.click((250., 50.));
    bench.keys("right down");
    assert_eq!(bench.saved()[1], arrow((201.5, 51.), (301., 51.)));
    bench.keys("shift-left shift-up");
    assert_eq!(bench.saved()[1], arrow((191.5, 41.), (291., 41.)));
    bench.keys("cmd-right alt-right ctrl-right");
    assert_eq!(bench.saved()[1], arrow((191.5, 41.), (291., 41.)));
    bench.keys("backspace");
    assert_eq!(bench.saved(), [frame(50., 50., 100., 60.)]);
    assert_eq!(bench.state().1, None);
    bench.click((100., 50.));
    bench.keys("delete");
    assert_eq!(bench.saved(), []);
}

#[gpui::test]
fn held_arrow_key_is_one_step(cx: &mut TestAppContext) {
    let mut bench = bench(vec![frame(50., 50., 100., 60.)], cx);
    bench.click((100., 50.));
    bench.hold("right", 5);
    assert_eq!(bench.rect(0).x, 56.);
    bench.hold("right", 3);
    bench.hold("down", 2);
    assert_eq!((bench.rect(0).x, bench.rect(0).y), (60., 53.));
    bench.keys("cmd-z");
    assert_eq!((bench.rect(0).x, bench.rect(0).y), (60., 50.));
    bench.keys("cmd-z");
    assert_eq!(bench.rect(0).x, 56.);
    bench.keys("cmd-z");
    assert_eq!(bench.rect(0).x, 50.);
    bench.keys("cmd-shift-z cmd-shift-z cmd-shift-z cmd-shift-z");
    assert_eq!((bench.rect(0).x, bench.rect(0).y), (60., 53.));
}

/// Eine Änderung mitten im Halten gehört nicht zum selben Schritt.
#[gpui::test]
fn held_arrow_key_does_not_swallow_another_step(cx: &mut TestAppContext) {
    let mut bench = bench(vec![frame(50., 50., 100., 60.)], cx);
    bench.click((100., 50.));
    bench.hold("right", 2);
    bench.press("color-blue");
    bench.window.simulate_event(gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse("right").unwrap(),
        is_held: true,
        prefer_character_input: false,
    });
    assert_eq!(bench.rect(0).x, 54.);
    bench.keys("cmd-z");
    assert_eq!(bench.rect(0).x, 53.);
    assert_eq!(bench.saved()[0].color, Color::Blue);
}

#[gpui::test]
fn escape_ends_drag_then_tool_then_selection(cx: &mut TestAppContext) {
    let start = vec![frame(50., 50., 100., 60.)];
    let mut bench = bench(start.clone(), cx);
    bench.click((100., 50.));
    bench.keys("r");
    bench.down((200., 200.));
    bench.drag_to((250., 250.), Modifiers::none());
    bench.keys("escape");
    bench.drag_to((260., 260.), Modifiers::none());
    bench.up((260., 260.), Modifiers::none());
    assert_eq!(bench.saved(), start);
    assert_eq!(bench.state(), (Tool::Rect, None));
    bench.keys("escape");
    assert_eq!(bench.state(), (Tool::Select, None));
    bench.click((80., 50.));
    assert_eq!(bench.state(), (Tool::Select, Some(0)));
    bench.keys("escape");
    assert_eq!(bench.state(), (Tool::Select, None));
    bench.keys("escape");
    assert_eq!(cx.windows().len(), 1);

    bench.down((100., 50.));
    bench.drag_to((150., 90.), Modifiers::none());
    bench.keys("escape");
    bench.up((150., 90.), Modifiers::none());
    assert_eq!(bench.saved(), start);
    assert_eq!(bench.state(), (Tool::Select, Some(0)));
}

#[gpui::test]
fn undo_goes_back_to_the_opened_state_and_saves_each_step(cx: &mut TestAppContext) {
    let first = frame(50., 50., 100., 60.);
    let mut bench = bench(vec![first.clone()], cx);
    bench.keys("cmd-z");
    assert_eq!(
        bench.saved(),
        slice::from_ref(&first),
        "älter geht es nicht"
    );
    bench.keys("a");
    bench.drag((200., 200.), (250., 250.));
    bench.click((100., 50.));
    bench.keys("backspace");
    let second = arrow((200., 200.), (250., 250.));
    assert_eq!(bench.saved(), slice::from_ref(&second));
    bench.keys("cmd-z");
    assert_eq!(bench.saved(), [first.clone(), second.clone()]);
    bench.click((225., 225.));
    bench.keys("cmd-z");
    assert_eq!(bench.saved(), slice::from_ref(&first));
    assert_eq!(bench.state().1, None, "das Markierte gibt es nicht mehr");
    bench.keys("backspace cmd-shift-z cmd-shift-z");
    assert_eq!(bench.saved(), [second]);

    // Alles weg heißt auch: keine Dateien.
    bench.click((225., 225.));
    bench.keys("backspace");
    assert_eq!(entry("a", cx).edits, None);
    assert!(!entry("a", cx).dir.join(EDITS_FILE).exists());
    // Ein neuer Schritt beendet das Wiederholen.
    bench.keys("cmd-z r");
    bench.drag((10., 10.), (40., 40.));
    let now = bench.saved();
    bench.keys("cmd-shift-z");
    assert_eq!(bench.saved(), now);
}

#[gpui::test]
fn changes_are_ignored_during_a_drag(cx: &mut TestAppContext) {
    let start = vec![frame(50., 50., 100., 60.), frame(200., 50., 50., 50.)];
    let mut bench = bench(start.clone(), cx);
    bench.click((225., 50.));
    bench.keys("right");
    bench.down((100., 50.));
    bench.drag_to((110., 50.), Modifiers::none());
    bench.keys("cmd-z backspace right r");
    bench.up((110., 50.), Modifiers::none());
    assert_eq!(
        bench.saved(),
        [frame(60., 50., 100., 60.), frame(201., 50., 50., 50.)]
    );
    assert_eq!(bench.state(), (Tool::Select, Some(0)));

    bench.down((80., 50.));
    bench.drag_to((90., 50.), Modifiers::none());
    bench.keys("r escape");
    assert_eq!(bench.state(), (Tool::Select, Some(0)));
}

#[gpui::test]
fn property_changes_the_selected_object_and_the_remembered_value(cx: &mut TestAppContext) {
    let start = vec![frame(50., 50., 100., 60.), arrow((200., 50.), (300., 50.))];
    let mut bench = bench(start.clone(), cx);
    bench.press("color-blue");
    bench.press("line-5");
    assert_eq!(bench.saved(), start, "nichts ist markiert");
    let settings = bench.settings();
    assert_eq!((settings.edit_color, settings.edit_line), (Color::Blue, 5.));

    bench.click((250., 50.));
    bench.press("color-green");
    bench.press("line-8");
    let Object { shape, color } = bench.saved()[1].clone();
    assert!(matches!(shape, Shape::Arrow { line: 8., .. }));
    assert_eq!(color, Color::Green);
    assert_eq!(bench.saved()[0], start[0]);
    bench.keys("cmd-z cmd-z");
    assert_eq!(bench.saved(), start);
    assert_eq!(bench.state().1, Some(1));
    let settings = bench.settings();
    assert_eq!(
        (settings.edit_color, settings.edit_line),
        (Color::Green, 8.)
    );

    // Neues bekommt die gemerkten Werte, auch in einem anderen Fenster.
    let (_, mut other) = open("b", cx);
    other.simulate_keystrokes("r");
    let middle = other.debug_bounds("canvas").unwrap().center();
    let none = Modifiers::none();
    other.simulate_mouse_down(middle, LEFT, none);
    other.simulate_mouse_up(middle + px_point(30.), LEFT, none);
    let drawn = entry("b", cx).edits.unwrap().objects.remove(0);
    assert_eq!(drawn.color, Color::Green);
    assert!(matches!(drawn.shape, Shape::Rect { line: 8., .. }));
    let (on_disk, _) = Settings::load(&bench.library._dir.path().join(".settings.json"));
    assert_eq!((on_disk.edit_color, on_disk.edit_line), (Color::Green, 8.));
}

#[gpui::test]
fn selected_text_changes_its_size_color_and_place(cx: &mut TestAppContext) {
    let mut bench = bench(vec![text(100., 100., "Text")], cx);
    bench.click((110., 115.));
    assert!(bench.window.debug_bounds("line-3").is_none());
    bench.press("size-40");
    bench.press("color-white");
    bench.keys("right");
    let changed = Object {
        shape: Shape::Text {
            at: at(101., 100.),
            text: "Text".into(),
            size: 40.,
        },
        color: Color::White,
    };
    assert_eq!(bench.saved(), [changed]);
    assert_eq!(bench.settings().edit_text_size, 40.);
    assert_eq!(bench.settings().edit_line, 3.);

    bench.keys("escape");
}

#[gpui::test]
fn keys_and_buttons_choose_every_tool(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.press("tool-crop");
    assert_eq!(bench.state().0, Tool::Crop);
    bench.keys("a");
    assert_eq!(bench.state().0, Tool::Arrow);
    bench.keys("c");
    assert_eq!(bench.state().0, Tool::Crop);
    bench.keys("t");
    assert_eq!(bench.state().0, Tool::Text);
    bench.press("tool-rect");
    assert_eq!(bench.state().0, Tool::Rect);
    bench.keys("v");
    assert_eq!(bench.state().0, Tool::Select);
}

#[gpui::test]
fn tool_keys_are_the_same_in_every_language(cx: &mut TestAppContext) {
    assert_eq!(Tool::ALL.map(Tool::key), ["v", "c", "r", "a", "t"]);
    let mut bench = bench(vec![], cx);
    for tool in Tool::ALL.into_iter().rev() {
        // Beim Text gilt die Taste, solange noch nichts getippt wird.
        bench.keys(tool.key());
        assert_eq!(bench.state().0, tool);
    }
    // Die früheren Tasten.
    bench.keys("z p");
    assert_eq!(bench.state().0, Tool::Select);
}

/// Faktor 1, damit eine Linie auch eine ungerade Zahl von Pixeln breit ist.
#[gpui::test]
fn lines_cover_whole_pixels_after_every_change(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.editor.update(cx, |editor, _| editor.factor = 1.);
    bench.keys("r");
    bench.drag((50.5, 40.), (150.5, 120.));
    assert_eq!(bench.rect(0), area_of(50.5, 39.5, 100., 80.));
    bench.press("line-2");
    assert_eq!(bench.rect(0), area_of(51., 40., 100., 80.));
    bench.press("line-3");
    assert_eq!(bench.rect(0), area_of(50.5, 39.5, 100., 80.));
    bench.drag((80., 39.5), (91., 44.5));
    assert_eq!(bench.rect(0), area_of(61.5, 44.5, 100., 80.));
    bench.drag((161.5, 124.5), (170., 130.));
    assert_eq!(bench.rect(0), area_of(61.5, 44.5, 108., 85.));
    bench.keys("shift-right");
    assert_eq!(bench.rect(0).x, 71.5);
}

#[gpui::test]
fn change_while_quitting_is_refused_and_says_why(cx: &mut TestAppContext) {
    let mut bench = bench(vec![frame(50., 50., 100., 60.)], cx);
    bench.click((100., 50.));
    let jobs = cx.read(|cx| AppState::model(cx).read(cx).jobs().clone());
    jobs.close();
    bench.keys("right");
    assert_eq!(bench.error(), Some(strings::edits_while_quitting()));
    assert!(bench.window.debug_bounds("edits-error").is_some());
    assert_eq!(bench.rect(0).x, 50., "nicht gespeichert");
    jobs.reopen();
    bench.keys("cmd-z");
    assert_eq!(bench.error(), None, "auch Rückgängig speichert");
    assert!(bench.window.debug_bounds("edits-error").is_none());
}

#[gpui::test]
fn closing_during_a_drag_keeps_it(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("r");
    bench.down((100., 100.));
    bench.drag_to((150., 150.), Modifiers::none());
    bench.keys("cmd-w");
    assert_eq!(cx.windows().len(), 0);
    assert_eq!(bench.saved(), [frame(100., 100., 50., 50.)]);
}

/// Eine andere App hat das Original verkleinert, der Zuschnitt ist begrenzt. Ein
/// Schritt danach behält ihn so.
#[gpui::test]
fn state_adopted_from_disk_is_no_step(cx: &mut TestAppContext) {
    let mut bench = bench(vec![frame(50., 50., 100., 60.)], cx);
    let adopted = Edits {
        crop: Some(pixel_rect(0, 0, 300, 200)),
        ..objects(vec![frame(50., 50., 100., 60.)])
    };
    save("a", adopted.clone(), cx);
    cx.run_until_parked();
    bench.click((100., 50.));
    bench.keys("right cmd-z cmd-z");
    assert_eq!(entry("a", cx).edits, Some(adopted));
}

// ---- Die Fläche verschiebt sich unter der Maus

impl Bench {
    pub(super) fn canvas(&mut self) -> Bounds<Pixels> {
        self.window.debug_bounds("canvas").unwrap()
    }

    pub(super) fn shown(&mut self) -> Vec<Object> {
        self.editor
            .read_with(&self.window, |editor, _| editor.shown_objects())
    }

    /// Ob es einen Schritt zum Zurücknehmen gibt.
    pub(super) fn has_steps(&mut self) -> bool {
        self.editor
            .update(&mut self.window, |editor, _| editor.history.undo())
    }

    pub(super) fn grip(&mut self, wanted: Handle) -> Option<Point<Pixels>> {
        self.editor.read_with(&self.window, |editor, _| {
            let object = editor.marked_object()?;
            let grips = grips(&object.shape, editor.factor, &editor.view);
            let grip = grips.into_iter().find(|grip| grip.handle == wanted);
            grip.map(|grip| grip.shown)
        })
    }
}

#[gpui::test]
fn error_appearing_under_a_still_mouse_moves_nothing(cx: &mut TestAppContext) {
    let start = vec![frame(50., 50., 100., 60.)];
    let mut bench = bench(start.clone(), cx);
    let (canvas, place) = (bench.canvas(), bench.place((80., 50.)));
    let none = Modifiers::none();
    bench.window.simulate_mouse_down(place, LEFT, none);
    fail_to_save("a", cx);
    assert!(bench.window.debug_bounds("edits-error").is_some());
    assert_eq!(bench.canvas(), canvas);
    bench.window.simulate_mouse_up(place, LEFT, none);
    assert_eq!(bench.shown(), start);
    assert_eq!(bench.state().1, Some(0));
    assert!(!bench.has_steps());
}

#[gpui::test]
fn error_disappearing_under_a_still_mouse_draws_nothing(cx: &mut TestAppContext) {
    let start = vec![frame(50., 50., 100., 60.)];
    let mut bench = bench(start.clone(), cx);
    fail_to_save("a", cx);
    bench.keys("r");
    let (canvas, place) = (bench.canvas(), bench.place((200., 200.)));
    let none = Modifiers::none();
    bench.window.simulate_mouse_down(place, LEFT, none);
    save("a", objects(start.clone()), cx);
    cx.run_until_parked();
    assert!(bench.window.debug_bounds("edits-error").is_none());
    assert_eq!(bench.canvas(), canvas);
    bench.window.simulate_mouse_up(place, LEFT, none);
    assert_eq!(bench.saved(), start);
    assert_eq!(bench.state(), (Tool::Rect, None));
}

/// Was der Hinweis verdeckt, soll kein Klick treffen.
#[gpui::test]
fn click_on_the_error_does_not_reach_the_image(cx: &mut TestAppContext) {
    let mut bench = bench(vec![frame(50., 50., 100., 60.)], cx);
    bench.click((80., 50.));
    fail_to_save("a", cx);
    let strip = bench.window.debug_bounds("edits-error").unwrap().center();
    bench.window.simulate_click(strip, Modifiers::none());
    assert_eq!(bench.state().1, Some(0), "sonst wäre nichts mehr markiert");
}

/// 640 Punkte sind die kleinste erlaubte Breite.
#[gpui::test]
fn toolbar_keeps_its_height_at_every_width(cx: &mut TestAppContext) {
    let start = vec![text(200., 150., "Text"), frame(50., 50., 100., 60.)];
    let mut bench = bench(start.clone(), cx);
    for width in [640., 700., 1100.] {
        bench.window.simulate_resize(size(px(width), px(420.)));
        bench.click((350., 20.));
        let right = px(width - 12.);
        let canvas = bench.canvas();
        assert!(bench.window.debug_bounds("line-12").unwrap().right() <= right);
        bench.click((210., 165.));
        assert_eq!(bench.state().1, Some(0));
        assert_eq!(bench.canvas(), canvas, "{width}");
        assert!(bench.window.debug_bounds("size-64").unwrap().right() <= right);
        bench.click((80., 50.));
        assert_eq!(bench.canvas(), canvas, "{width}");
    }
    assert!(!bench.has_steps());
    assert_eq!(bench.saved(), start);
}

#[gpui::test]
fn resizing_the_window_during_a_drag_is_harmless(cx: &mut TestAppContext) {
    let start = vec![frame(50., 50., 100., 60.)];
    let mut bench = bench(start.clone(), cx);
    let place = bench.place((80., 50.));
    let none = Modifiers::none();
    bench.window.simulate_mouse_down(place, LEFT, none);
    bench.window.simulate_resize(size(px(700.), px(500.)));
    bench.window.simulate_mouse_up(place, LEFT, none);
    assert!(!bench.has_steps());
    assert_eq!(bench.saved(), start);

    let place = bench.place((80., 50.));
    bench.window.simulate_mouse_down(place, LEFT, none);
    let place = place + point(px(10.), px(5.));
    bench.window.simulate_mouse_move(place, LEFT, none);
    bench.window.simulate_resize(size(px(1000.), px(700.)));
    bench.window.simulate_mouse_move(place, LEFT, none);
    assert_eq!(bench.shown(), [frame(70., 60., 100., 60.)]);
    let place = place + point(px(5.), px(0.));
    bench.window.simulate_mouse_up(place, LEFT, none);
    assert_eq!(bench.saved(), [frame(80., 60., 100., 60.)]);
}

/// Scrollen mit gedrückter Taste ist Absicht und zählt als Ziehen.
#[gpui::test]
fn scrolling_alone_counts_as_dragging(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("cmd-+ cmd-+ cmd-+ cmd-+ r");
    bench.down((200., 150.));
    let place = bench.place((200., 150.));
    bench.window.simulate_event(ScrollEvent {
        position: place,
        delta: ScrollDelta::Pixels(point(px(-40.), px(-20.))),
        ..Default::default()
    });
    bench
        .window
        .simulate_mouse_up(place, LEFT, Modifiers::none());
    assert_eq!(bench.rect(0), area_of(200., 150., 10., 5.));
}

// ---- Auswahl und kleine Objekte

#[gpui::test]
fn drawing_tool_clears_the_selection(cx: &mut TestAppContext) {
    let start = vec![frame(50., 50., 100., 60.)];
    let mut bench = bench(start.clone(), cx);
    for tool in ["tool-rect", "tool-arrow", "tool-text", "tool-crop"] {
        bench.click((80., 50.));
        bench.press("tool-select");
        bench.keys("v");
        assert_eq!(bench.state(), (Tool::Select, Some(0)));
        bench.press(tool);
        assert_eq!(bench.state().1, None);
        bench.keys("escape");
    }
    bench.click((80., 50.));
    bench.keys("r");
    bench.press("color-blue");
    bench.drag((200., 200.), (250., 250.));
    let saved = bench.saved();
    assert_eq!(saved[0], start[0]);
    assert_eq!(saved[1].color, Color::Blue);
}

/// Wie viele Fensterpunkte der Linie kein Griff verdeckt, und wie lang sie ist.
fn free_line(shape: &Shape, view: &View) -> (f64, f64) {
    let corners = match shape {
        Shape::Rect { rect: r, .. } => vec![
            at(r.x, r.y),
            at(r.x + r.w, r.y),
            at(r.x + r.w, r.y + r.h),
            at(r.x, r.y + r.h),
            at(r.x, r.y),
        ],
        Shape::Arrow { from, to, .. } => vec![*from, *to],
        Shape::Text { .. } => panic!("hat keine Griffe"),
    };
    let grips = grips(shape, 2., view);
    let (mut free, mut length) = (0., 0.);
    for side in corners.windows(2) {
        let way = view.to_window(side[1]) - view.to_window(side[0]);
        let part_length = way.magnitude() / 100.;
        for step in 0..100 {
            let part = (f64::from(step) + 0.5) / 100.;
            let place = view.to_window(at(
                side[0].x + (side[1].x - side[0].x) * part,
                side[0].y + (side[1].y - side[0].y) * part,
            ));
            let covered = grips.iter().any(|grip| {
                let away = grip.shown - place;
                away.x.abs() <= px(6.) && away.y.abs() <= px(6.)
            });
            length += part_length;
            if !covered {
                free += part_length;
            }
        }
    }
    (free, length)
}

#[test]
fn handles_leave_the_line_reachable_at_every_size() {
    let mut view = view(pixel_rect(0, 0, 400, 300), 2.);
    for zoom in [0.25, 1., 8.] {
        while view.zoom() > zoom {
            view.zoom_out();
        }
        while view.zoom() < zoom {
            view.zoom_in();
        }
        let sizes = [0., 1., 3., 8., 15., 31., 33., 47., 60., 79., 90., 150.];
        // Kleines ist ganz frei, sonst bleiben wenigstens 12 Punkte.
        let enough = |shape: Shape| {
            let (free, length) = free_line(&shape, &view);
            assert!(
                free >= length.min(12.) - 0.01,
                "{shape:?} bei {zoom}: {free}"
            );
        };
        for w in sizes {
            for h in sizes {
                for line in [1., 12.] {
                    let rect = area_of(100., 100., w, h);
                    enough(Shape::Rect { rect, line });
                    let (from, to) = (at(200., 100.), at(200. - w, 100. + h));
                    enough(Shape::Arrow { from, to, line });
                }
            }
        }
    }
}

#[gpui::test]
fn small_objects_can_be_moved_and_resized(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    for zoom in ["cmd-- cmd--", "cmd-0", "cmd-+ cmd-+ cmd-+"] {
        bench.keys(zoom);
        for (w, h) in [(2., 2.), (8., 8.), (20., 12.), (40., 4.), (4., 60.)] {
            let start = frame(150., 120., w, h);
            save("a", objects(vec![start.clone()]), cx);
            cx.run_until_parked();
            bench.keys("escape escape");
            let line = if w < h {
                (150., 120. + h / 4.)
            } else {
                (150. + w / 4., 120.)
            };
            bench.click(line);
            bench.drag(line, (line.0 + 20., line.1 + 14.));
            assert_eq!(bench.saved(), [frame(170., 134., w, h)], "{zoom}");

            let corner = bench.grip(Handle::BottomRight).unwrap();
            let none = Modifiers::none();
            let way = bench.place((30., 26.)) - bench.place((0., 0.));
            bench.window.simulate_mouse_down(corner, LEFT, none);
            bench.window.simulate_mouse_up(corner + way, LEFT, none);
            let resized = frame(170., 134., w + 30., h + 26.);
            assert_eq!(bench.saved(), [resized], "{zoom}");
        }
        for to in [(152., 120.), (150., 130.), (140., 111.)] {
            save("a", objects(vec![arrow((150., 120.), to)]), cx);
            cx.run_until_parked();
            bench.keys("escape escape");
            let middle = ((150. + to.0) / 2., (120. + to.1) / 2.);
            bench.click(middle);
            bench.drag(middle, (middle.0 + 20., middle.1 + 14.));
            let moved = arrow((170., 134.), (to.0 + 20., to.1 + 14.));
            let by = edit::shift(&moved, &bench.saved()[0]).expect("verformt");
            assert!(by.x.hypot(by.y) < 0.01, "{zoom}: {by:?}");

            let tip = bench.grip(Handle::To).unwrap();
            let none = Modifiers::none();
            let way = bench.place((30., 26.)) - bench.place((0., 0.));
            bench.window.simulate_mouse_down(tip, LEFT, none);
            bench.window.simulate_mouse_up(tip + way, LEFT, none);
            let Shape::Arrow { from, to: end, .. } = bench.saved()[0].shape else {
                panic!("kein Pfeil");
            };
            assert_near(from, (170., 134.));
            assert_near(end, (to.0 + 50., to.1 + 40.));
        }
    }
}

#[gpui::test]
fn arrow_never_loses_its_length(cx: &mut TestAppContext) {
    let start = arrow((50., 50.), (150., 50.));
    let mut bench = bench(vec![start.clone()], cx);
    bench.click((100., 50.));
    bench.down((150., 50.));
    bench.up((50., 50.), Modifiers::none());
    assert_eq!(bench.saved(), slice::from_ref(&start), "keine Änderung");
    assert!(!bench.has_steps());

    bench.down((50., 50.));
    bench.drag_to((110., 50.), Modifiers::none());
    bench.up((150., 50.), Modifiers::none());
    assert_eq!(bench.saved(), [arrow((110., 50.), (150., 50.))]);
}

// ---- Schließen und Tastatur

#[gpui::test]
fn drag_begun_while_waiting_to_close_is_kept(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("r");
    let (from, to) = (bench.place((100., 100.)), bench.place((150., 150.)));
    save("a", objects(vec![frame(10., 10., 50., 50.)]), cx);
    // Ohne zu warten, sonst wäre das Speichern schon fertig.
    let window = bench.window.window_handle();
    let editor = bench.editor.clone();
    window
        .update(cx, |_, window, cx| {
            editor.update(cx, |editor, cx| {
                assert!(!editor.may_close(window, cx));
                let modifiers = Modifiers::none();
                editor.mouse_down(
                    &MouseDownEvent {
                        position: from,
                        modifiers,
                        button: LEFT,
                        click_count: 1,
                        first_mouse: false,
                    },
                    cx,
                );
                editor.mouse_moved(
                    &gpui::MouseMoveEvent {
                        position: to,
                        modifiers,
                        pressed_button: Some(LEFT),
                    },
                    cx,
                );
                assert!(editor.drag.is_some());
            })
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
    let expected = [frame(10., 10., 50., 50.), frame(100., 100., 50., 50.)];
    assert_eq!(bench.saved(), expected);
    let on_disk = bench.library.store.load().unwrap().entries;
    let on_disk = on_disk.into_iter().find(|e| e.meta.name == "a").unwrap();
    assert_eq!(on_disk.edits.unwrap().objects, expected);
}

#[gpui::test]
fn keys_still_work_when_the_focused_button_is_gone(cx: &mut TestAppContext) {
    let start = vec![text(100., 100., "Text")];
    let mut bench = bench(start.clone(), cx);
    bench.click((110., 115.));
    // Rückwärts kommt zuerst der letzte Knopf, die größte Schrift.
    bench.keys("shift-tab enter");
    bench.window.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    assert_eq!(bench.settings().edit_text_size, 64.);
    bench.keys("backspace");
    assert_eq!(bench.saved(), []);
    bench.keys("cmd-z cmd-z");
    assert_eq!(bench.saved(), start);
}

// ---- Der Name in der oberen Zeile

fn resize(width: f32, window: &mut VisualTestContext) {
    window.simulate_resize(size(px(width), px(420.)));
    window.run_until_parked();
}

#[gpui::test]
fn title_row_shows_the_name_from_900_points(cx: &mut TestAppContext) {
    let _library = start(&[("a", 40, 30)], cx);
    let (_editor, mut window) = open("a", cx);
    resize(899., &mut window);
    assert!(window.debug_bounds("editor-name").is_none());
    resize(900., &mut window);
    let name = window.debug_bounds("editor-name").expect("editor-name");
    assert!((name.center().x - px(450.)).abs() <= px(1.), "{name:?}");
    assert!((name.center().y - px(26.)).abs() <= px(1.), "{name:?}");
}

#[gpui::test]
fn long_names_stay_between_the_buttons(cx: &mut TestAppContext) {
    long_name_fits(cx);
}

#[gpui::test]
fn long_names_stay_between_the_english_buttons(cx: &mut TestAppContext) {
    with_language(Language::English, || long_name_fits(cx));
}

fn long_name_fits(cx: &mut TestAppContext) {
    let long = "Langer Name ".repeat(17)[..200].to_string();
    let _library = start(&[(&long, 40, 30)], cx);
    let (_editor, mut window) = open(&long, cx);
    for width in [900., 1100.] {
        resize(width, &mut window);
        let [tool, name, original] = ["tool-text", "editor-name", "original"]
            .map(|part| window.debug_bounds(part).expect(part));
        assert!(
            name.left() >= tool.right() && name.right() <= original.left(),
            "bei {width}: {tool:?}, {name:?}, {original:?}"
        );
        assert!((name.center().x - px(width / 2.)).abs() <= px(1.));
        // Der Platz ist ausgenutzt, und es bleibt bei einer Zeile.
        assert_eq!(name.size.width, px(width - 780.));
        assert!(name.size.height < px(30.), "{name:?}");
    }
}

#[gpui::test]
fn title_row_follows_a_rename(cx: &mut TestAppContext) {
    let _library = start(&[("a", 40, 30)], cx);
    let (editor, mut window) = open("a", cx);
    let before = window.debug_bounds("editor-name").expect("editor-name");
    let id = entry("a", cx).id;
    cx.update(|cx| {
        AppState::model(cx).update(cx, |model, cx| model.rename(&id, "Karte", cx).unwrap())
    });
    cx.run_until_parked();
    assert_eq!(window.window_title().as_deref(), Some("Karte"));
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.name.clone()),
        "Karte"
    );
    let after = window.debug_bounds("editor-name").expect("editor-name");
    assert!(after.size.width > before.size.width, "neu gezeichnet");
}

/// Auf der Testplattform ist `start_window_move` `unimplemented!()`.
#[gpui::test]
#[should_panic(expected = "not implemented")]
fn the_name_moves_the_window(cx: &mut TestAppContext) {
    let _library = start(&[("a", 40, 30)], cx);
    let (_editor, mut window) = open("a", cx);
    let name = window.debug_bounds("editor-name").expect("editor-name");
    window.simulate_mouse_down(name.center(), LEFT, Modifiers::none());
    let to = name.center() + point(px(20.), px(0.));
    window.simulate_mouse_move(to, LEFT, Modifiers::none());
}

#[gpui::test]
fn title_row_fits_the_smallest_window(cx: &mut TestAppContext) {
    smallest_window_fits(cx);
}

#[gpui::test]
fn english_title_row_fits_the_smallest_window(cx: &mut TestAppContext) {
    with_language(Language::English, || smallest_window_fits(cx));
}

fn smallest_window_fits(cx: &mut TestAppContext) {
    let _library = start(&[("a", 40, 30)], cx);
    let (_editor, mut window) = open("a", cx);
    resize(640., &mut window);
    let [tool, original, copy] =
        ["tool-text", "original", "copy"].map(|part| window.debug_bounds(part).expect(part));
    assert!(tool.right() <= original.left(), "{tool:?}, {original:?}");
    assert!(copy.right() <= px(628.), "{copy:?}");
}
