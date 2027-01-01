//! Zuschneiden und „Original“. Bei 100 % und Faktor 2 sind zwei Bildpixel ein
//! Fensterpunkt, der Rahmen ist anfangs das ganze Bild mit 400 × 300 Pixeln.

use super::tools::{Bench, LEFT, bench, text};
use super::*;
use crate::edit::{Handle, MIN_CROP};
use crate::ui::editor::tools::grips;
use crate::ui::language::{Language, with_language};

const NONE: Modifiers = Modifiers {
    control: false,
    alt: false,
    shift: false,
    platform: false,
    function: false,
};

impl Bench {
    /// Der offene Rahmen, wie er zu sehen ist.
    fn frame(&self) -> Option<PixelRect> {
        self.editor
            .read_with(&self.window, |editor, _| editor.shown_frame())
    }

    fn edits(&mut self) -> Edits {
        entry("a", &mut self.window).edits.unwrap_or_default()
    }

    /// Was vom Original zu sehen ist, bei 100 % in Bildpixeln.
    fn visible(&self) -> Area {
        self.editor
            .read_with(&self.window, |editor, _| editor.view.visible(0))
    }

    fn zoom(&self) -> f64 {
        self.editor
            .read_with(&self.window, |editor, _| editor.view.zoom())
    }

    fn frame_grip(&self, wanted: Handle) -> Point<Pixels> {
        let rect = Rect::from(self.frame().unwrap());
        self.editor.read_with(&self.window, |editor, _| {
            let grips = grips(&Shape::Rect { rect, line: 0. }, 2., &editor.view);
            let grip = grips.into_iter().find(|grip| grip.handle == wanted);
            grip.expect("kein Griff").shown
        })
    }

    fn release(&mut self, key: &'static str) {
        self.window.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse(key).unwrap(),
        });
    }

    fn finish_input(&mut self) {
        self.editor
            .update(&mut self.window, |editor, cx| editor.finish_input(cx));
        self.window.run_until_parked();
    }
}

fn area(x0: i64, y0: i64, x1: i64, y1: i64) -> Area {
    Area { x0, y0, x1, y1 }
}

const WHOLE: PixelRect = PixelRect {
    x: 0,
    y: 0,
    w: 400,
    h: 300,
};

/// Ein offener Editor mit diesem gespeicherten Stand.
fn cropped(edits: Edits, cx: &mut TestAppContext) -> Bench {
    let bench = bench(vec![], cx);
    save("a", edits, cx);
    cx.run_until_parked();
    bench
}

/// „a“ ist größer als das Fenster, eingepasst also unter 100 %.
fn large(cx: &mut TestAppContext) -> Bench {
    let library = start(&[("a", 4000, 3000)], cx);
    let (editor, window) = open("a", cx);
    Bench {
        library,
        editor,
        window,
    }
}

// ---- Rahmen

#[gpui::test]
fn crop_tool_shows_the_whole_original_and_the_frame(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("c");
    assert_eq!(bench.state(), (Tool::Crop, None));
    assert_eq!(bench.frame(), Some(WHOLE));
    assert_eq!(bench.marks(), 9, "Rahmen und Griffe, nichts ist dunkel");
    bench.keys("escape");

    save("a", crop(100, 50, 200, 100), cx);
    cx.run_until_parked();
    assert_eq!(bench.visible(), area(100, 50, 300, 150));
    assert_eq!(bench.marks(), 0);
    bench.press("tool-crop");
    assert_eq!(bench.frame(), Some(pixel_rect(100, 50, 200, 100)));
    assert_eq!(bench.visible(), area(0, 0, 400, 300));
    assert_eq!(bench.marks(), 13, "dazu vier dunkle Streifen");
}

/// Die dunklen Streifen lassen genau den Rahmen frei und überlappen nicht.
#[test]
fn everything_but_the_frame_is_darkened_once() {
    let mut view = view(pixel_rect(0, 0, 400, 300), 2.);
    for _ in 0..3 {
        let area = |bounds: &Bounds<Pixels>| {
            f64::from(bounds.size.width) * f64::from(bounds.size.height) * 4.
        };
        let whole = {
            let shown = view.visible(0);
            ((shown.x1 - shown.x0) * (shown.y1 - shown.y0)) as f64
        };
        for frame in [
            pixel_rect(101, 53, 203, 99),
            pixel_rect(0, 53, 400, 99),
            pixel_rect(0, 0, 400, 300),
            pixel_rect(390, 290, 10, 10),
        ] {
            let inner = view.pixels_in_window(frame);
            let strips: Vec<_> = view.around(frame).collect();
            for (index, strip) in strips.iter().enumerate() {
                assert!(strip.size.width > px(0.) && strip.size.height > px(0.));
                let others = strips[index + 1..].iter().chain([&inner]);
                for other in others {
                    let both = strip.intersect(other).size;
                    assert!(both.width <= px(0.) || both.height <= px(0.));
                }
            }
            let covered: f64 = strips.iter().chain([&inner]).map(area).sum();
            assert!((covered - whole).abs() < 1., "{covered} statt {whole}");
        }
        view.zoom_out();
    }
}

/// Der ganze Rahmen lässt sich nicht verschieben, deshalb zieht man darin gleich
/// einen neuen auf.
#[gpui::test]
fn dragging_in_the_whole_image_draws_a_frame(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    let asked = bench.asked();
    bench.keys("c");
    bench.drag((99.6, 50.4), (199.6, 130.4));
    assert_eq!(bench.frame(), Some(pixel_rect(100, 50, 100, 80)));
    assert_eq!(bench.state(), (Tool::Crop, None));
    assert_eq!(bench.asked(), asked, "gespeichert wird erst mit Enter");
}

#[gpui::test]
fn dragging_outside_the_frame_replaces_it(cx: &mut TestAppContext) {
    let mut bench = cropped(crop(100, 100, 100, 100), cx);
    bench.keys("c");
    bench.drag((300., 250.), (260., 220.));
    assert_eq!(bench.frame(), Some(pixel_rect(260, 220, 40, 30)));
    // Über den Rand hinaus und von außerhalb herein.
    bench.drag((200., 150.), (-20., -20.));
    assert_eq!(bench.frame(), Some(pixel_rect(0, 0, 200, 150)));
    bench.drag((420., 310.), (340., 250.));
    assert_eq!(bench.frame(), Some(pixel_rect(340, 250, 60, 50)));
    bench.drag((100., 100.), (103., 107.));
    let least = pixel_rect(100, 100, MIN_CROP, MIN_CROP);
    assert_eq!(bench.frame(), Some(least));
    bench.drag_with((200., 100.), (260., 130.), Modifiers::shift());
    assert_eq!(bench.frame(), Some(pixel_rect(200, 100, 60, 60)));
}

#[gpui::test]
fn click_or_drag_beside_the_image_keeps_the_frame(cx: &mut TestAppContext) {
    let start = pixel_rect(100, 100, 100, 100);
    let mut bench = cropped(crop(100, 100, 100, 100), cx);
    bench.keys("c");
    bench.click((300., 250.));
    bench.double_click((300., 250.));
    bench.drag((300., 250.), (304., 252.));
    assert_eq!(bench.frame(), Some(start));
    // Weit weg und wieder zurück.
    bench.down((300., 250.));
    bench.drag_to((350., 280.), NONE);
    assert_ne!(bench.frame(), Some(start));
    bench.up((301., 250.), NONE);
    assert_eq!(bench.frame(), Some(start));
    // Ganz neben dem Bild.
    bench.drag((410., 20.), (425., 200.));
    bench.drag((20., -10.), (200., -25.));
    assert_eq!(bench.frame(), Some(start));
}

#[gpui::test]
fn frame_is_moved_inside_the_image(cx: &mut TestAppContext) {
    let mut bench = cropped(crop(100, 100, 100, 100), cx);
    bench.keys("c");
    bench.drag((130., 130.), (132., 131.));
    assert_eq!(bench.frame(), Some(pixel_rect(100, 100, 100, 100)));
    bench.drag((130., 130.), (150.4, 119.6));
    assert_eq!(bench.frame(), Some(pixel_rect(120, 90, 100, 100)));
    bench.drag((150., 120.), (390., 290.));
    assert_eq!(bench.frame(), Some(pixel_rect(300, 200, 100, 100)));
    bench.drag((330., 230.), (-30., 230.));
    assert_eq!(bench.frame(), Some(pixel_rect(0, 200, 100, 100)));
}

#[gpui::test]
fn handles_resize_the_frame(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("c");
    // Am Bildrand, und neben der Mitte angefasst springt nichts.
    bench.drag((404., 306.), (304., 256.));
    assert_eq!(bench.frame(), Some(pixel_rect(0, 0, 300, 250)));
    bench.drag((-4., 125.), (46., 200.));
    assert_eq!(bench.frame(), Some(pixel_rect(50, 0, 250, 250)));
    bench.drag((175., 0.), (175., 100.));
    assert_eq!(bench.frame(), Some(pixel_rect(50, 100, 250, 150)));
    bench.drag_with((300., 250.), (150., 110.), Modifiers::shift());
    assert_eq!(bench.frame(), Some(pixel_rect(50, 100, 100, 100)));
    bench.drag((50., 100.), (145., 300.));
    assert_eq!(
        bench.frame(),
        Some(pixel_rect(140, 200, 10, 100)),
        "über Kreuz und nicht kleiner"
    );
}

#[gpui::test]
fn shift_counts_at_once(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("c");
    bench.down((100., 100.));
    bench.drag_to((160., 130.), NONE);
    bench.window.simulate_modifiers_change(Modifiers::shift());
    assert_eq!(bench.frame(), Some(pixel_rect(100, 100, 60, 60)));
    bench.window.simulate_modifiers_change(NONE);
    assert_eq!(bench.frame(), Some(pixel_rect(100, 100, 60, 30)));
}

#[gpui::test]
fn small_frame_can_be_moved_and_resized(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    for zoom in ["cmd-- cmd--", "cmd-0", "cmd-+ cmd-+ cmd-+"] {
        for (w, h) in [(10, 10), (30, 10), (10, 100)] {
            save("a", crop(150, 120, w, h), cx);
            cx.run_until_parked();
            bench.keys("c");
            bench.keys(zoom);
            let inside = (150. + f64::from(w) / 4., 120. + f64::from(h) / 4.);
            bench.drag(inside, (inside.0 + 20., inside.1 + 14.));
            let moved = pixel_rect(170, 134, w, h);
            assert_eq!(bench.frame(), Some(moved), "{w} × {h}, {zoom}");

            let corner = bench.frame_grip(Handle::BottomRight);
            let way = bench.place((30., 26.)) - bench.place((0., 0.));
            bench.window.simulate_mouse_down(corner, LEFT, NONE);
            bench.window.simulate_mouse_up(corner + way, LEFT, NONE);
            let resized = pixel_rect(170, 134, w + 30, h + 26);
            assert_eq!(bench.frame(), Some(resized), "{w} × {h}, {zoom}");
            bench.keys("escape");
        }
    }
}

/// Zwischen den Griffen zählt der Spielraum, der Rahmen ist hier 1,25 Punkte breit.
#[gpui::test]
fn tiny_frame_can_be_grabbed_beside_it(cx: &mut TestAppContext) {
    let mut bench = cropped(crop(150, 120, 10, 10), cx);
    bench.keys("c cmd-- cmd-- cmd--");
    assert_eq!(bench.zoom(), 0.25);
    bench.drag((155., 155.), (175., 205.));
    assert_eq!(bench.frame(), Some(pixel_rect(170, 170, 10, 10)));
}

/// Auch ein kleineres Original lässt sich aufziehen.
#[gpui::test]
fn frame_of_a_tiny_original_is_all_of_it(cx: &mut TestAppContext) {
    let library = start(&[("a", 6, 4)], cx);
    let (editor, window) = open("a", cx);
    let mut bench = Bench {
        library,
        editor,
        window,
    };
    bench.keys("c");
    bench.drag((-20., -20.), (30., 30.));
    assert_eq!(bench.frame(), Some(pixel_rect(0, 0, 6, 4)));
    bench.keys("enter");
    assert!(!bench.has_steps());
}

#[gpui::test]
fn scrolling_during_a_drag_keeps_the_frame_under_the_mouse(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("c cmd-+ cmd-+ cmd-+ cmd-+");
    bench.down((200., 150.));
    bench.drag_to((220., 170.), NONE);
    let place = bench.place((220., 170.));
    bench.window.simulate_event(ScrollEvent {
        position: place,
        delta: ScrollDelta::Pixels(point(px(-40.), px(0.))),
        ..Default::default()
    });
    assert_eq!(bench.frame(), Some(pixel_rect(200, 150, 30, 20)));
    bench.window.simulate_mouse_up(place, LEFT, NONE);
    assert_eq!(bench.frame(), Some(pixel_rect(200, 150, 30, 20)));
}

// ---- Übernehmen und verwerfen

#[gpui::test]
fn enter_takes_the_frame_as_one_step(cx: &mut TestAppContext) {
    let start = vec![frame(120., 60., 30., 30.)];
    let mut bench = bench(start.clone(), cx);
    bench.keys("c");
    bench.drag((100., 50.), (200., 100.));
    bench.drag((150., 75.), (160., 80.));
    let asked = bench.asked();
    bench.keys("enter");
    assert_eq!(bench.asked(), asked + 1);
    assert_eq!(bench.state(), (Tool::Select, None));
    assert_eq!(bench.frame(), None);
    let expected = Edits {
        crop: Some(pixel_rect(110, 55, 100, 50)),
        ..objects(start.clone())
    };
    assert_eq!(bench.edits(), expected);
    assert_eq!(bench.visible(), area(110, 55, 210, 105));
    let on_disk = bench.library.store.load().unwrap().entries;
    let on_disk = on_disk.into_iter().find(|e| e.meta.name == "a").unwrap();
    assert_eq!(on_disk.edits, Some(expected));

    bench.keys("cmd-z");
    assert_eq!(bench.edits(), objects(start));
    assert_eq!(bench.visible(), area(0, 0, 400, 300));
    assert!(!bench.has_steps());
}

/// Mit Tabulator und Leertaste gewählt, hat der Knopf noch den Fokus. Enter gilt
/// trotzdem dem Rahmen und drückt ihn nicht noch einmal.
#[gpui::test]
fn enter_works_while_the_tool_button_has_the_focus(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("tab tab space");
    bench.release("space");
    assert_eq!(bench.state().0, Tool::Crop);
    bench.hold("enter", 3);
    bench.release("enter");
    assert_eq!(bench.state().0, Tool::Select);

    bench.press("tool-crop");
    bench.drag((100., 50.), (200., 150.));
    bench.hold("enter", 3);
    bench.release("enter");
    assert_eq!(bench.state().0, Tool::Select);
    assert_eq!(bench.edits(), crop(100, 50, 100, 100));
}

#[gpui::test]
fn crop_can_be_widened_again_and_objects_keep_their_place(cx: &mut TestAppContext) {
    let start = vec![frame(20., 20., 30., 30.), text(150., 100., "Text")];
    let mut bench = bench(start.clone(), cx);
    bench.keys("c");
    bench.drag((100., 50.), (200., 150.));
    bench.keys("enter c");
    assert_eq!(bench.frame(), Some(pixel_rect(100, 50, 100, 100)));
    bench.drag((100., 50.), (10., 10.));
    bench.keys("enter");
    let widened = Edits {
        crop: Some(pixel_rect(10, 10, 190, 140)),
        ..objects(start.clone())
    };
    assert_eq!(bench.edits(), widened);

    // Das ganze Bild ist kein Zuschnitt.
    bench.keys("c");
    bench.drag((10., 10.), (-10., -10.));
    bench.drag((200., 150.), (420., 320.));
    bench.keys("enter");
    assert_eq!(bench.edits(), objects(start));
    bench.keys("cmd-z");
    assert_eq!(bench.edits(), widened);
}

#[gpui::test]
fn unchanged_frame_is_no_step(cx: &mut TestAppContext) {
    // Auch ein Zuschnitt, der von außen so groß wie das Bild geworden ist.
    for edits in [
        Edits::default(),
        crop(100, 50, 200, 100),
        crop(0, 0, 400, 300),
    ] {
        let mut bench = cropped(edits.clone(), cx);
        let asked = bench.asked();
        bench.keys("c enter");
        assert_eq!(bench.state().0, Tool::Select);
        bench.keys("c");
        bench.drag((150., 100.), (151., 101.));
        bench.keys("enter");
        assert_eq!(bench.edits(), edits);
        assert_eq!(bench.asked(), asked);
        assert!(!bench.has_steps());
        bench.keys("cmd-w");
    }
}

/// Er zeigt noch den alten Zuschnitt, gilt aber nicht als Wunsch danach.
#[gpui::test]
fn untouched_frame_leaves_an_external_change_alone(cx: &mut TestAppContext) {
    for start in [Edits::default(), crop(100, 50, 200, 100)] {
        for keys in ["enter", "cmd-c"] {
            let mut bench = cropped(start.clone(), cx);
            bench.keys("c");
            save("a", crop(10, 20, 60, 50), cx);
            cx.run_until_parked();
            let asked = bench.asked();
            bench.keys(keys);
            assert_eq!(bench.edits(), crop(10, 20, 60, 50));
            assert_eq!((bench.asked(), bench.frame()), (asked, None));
            assert!(!bench.has_steps());

            // Verschoben gilt er.
            save("a", start.clone(), cx);
            cx.run_until_parked();
            bench.keys("c");
            save("a", crop(10, 20, 60, 50), cx);
            cx.run_until_parked();
            bench.drag((150., 300.), (200., 200.));
            let moved = bench.frame();
            bench.keys(keys);
            assert_eq!(bench.edits().crop, moved);
            bench.keys("cmd-w");
        }
    }
}

#[gpui::test]
fn escape_ends_the_drag_then_the_frame(cx: &mut TestAppContext) {
    let start = crop(100, 50, 200, 100);
    let mut bench = cropped(start.clone(), cx);
    bench.keys("c");
    bench.drag((310., 200.), (350., 250.));
    bench.down((10., 200.));
    bench.drag_to((60., 250.), NONE);
    bench.keys("enter cmd-z backspace c v");
    assert_eq!(bench.frame(), Some(pixel_rect(10, 200, 50, 50)));
    bench.keys("escape");
    bench.drag_to((90., 260.), NONE);
    bench.up((90., 260.), NONE);
    assert_eq!(bench.frame(), Some(pixel_rect(310, 200, 40, 50)));
    assert_eq!(bench.state().0, Tool::Crop);
    bench.keys("escape");
    assert_eq!((bench.frame(), bench.state().0), (None, Tool::Select));
    assert_eq!(bench.visible(), area(100, 50, 300, 150));
    assert_eq!(bench.edits(), start);
    assert!(!bench.has_steps());
}

#[gpui::test]
fn other_tools_drop_the_frame_and_the_same_one_keeps_it(cx: &mut TestAppContext) {
    let start = crop(100, 50, 200, 100);
    let mut bench = cropped(start.clone(), cx);
    for (key, tool) in [
        ("v", Tool::Select),
        ("r", Tool::Rect),
        ("a", Tool::Arrow),
        ("t", Tool::Text),
    ] {
        bench.keys("c");
        bench.drag((310., 200.), (350., 250.));
        bench.keys("c");
        bench.press("tool-crop");
        assert_eq!(bench.frame(), Some(pixel_rect(310, 200, 40, 50)));
        bench.keys(key);
        assert_eq!((bench.frame(), bench.state().0), (None, tool));
        assert_eq!(bench.visible(), area(100, 50, 300, 150));
        // Enter gilt danach keinem Rahmen mehr.
        bench.keys("enter");
        assert_eq!(bench.edits(), start);
    }
    assert!(!bench.has_steps());
}

#[gpui::test]
fn leaving_the_tool_fits_the_view(cx: &mut TestAppContext) {
    let mut bench = large(cx);
    let fitted = bench.zoom();
    assert!(fitted < 0.5);
    bench.keys("cmd-+ cmd-+ c");
    assert_eq!(bench.zoom(), fitted, "das ganze Original");
    for (keys, expected) in [("escape", fitted), ("v", fitted), ("cmd-z", fitted)] {
        bench.keys("c cmd-+ cmd-+");
        bench.keys(keys);
        assert_eq!(bench.zoom(), expected, "{keys}");
    }
    bench.keys("c");
    bench.drag((1000., 1000.), (1500., 1400.));
    bench.keys("cmd-+ enter");
    assert_eq!(bench.edits(), crop(1000, 1000, 500, 400));
    assert_eq!(bench.zoom(), 1.);

    // Eingepasst bleibt es so, sonst bleibt der Zoom, und das Bild ist zu sehen.
    bench.keys("cmd-z");
    assert_eq!(bench.zoom(), fitted);
    bench.keys("cmd-shift-z");
    assert_eq!(bench.zoom(), 1.);
    bench.keys("cmd-z cmd-+ cmd-+ cmd-+ cmd-+");
    let zoom = bench.zoom();
    let middle = bench.canvas().center();
    bench.window.simulate_event(ScrollEvent {
        position: middle,
        delta: ScrollDelta::Pixels(point(px(-9999.), px(-9999.))),
        ..Default::default()
    });
    bench.keys("cmd-shift-z");
    assert_eq!(bench.zoom(), zoom);
    let (corner, canvas) = (bench.place((1500., 1400.)), bench.canvas());
    assert!(canvas.contains(&corner), "{corner:?} in {canvas:?}");
}

/// Wie beim Tippen: Die Taste gilt dem, was offen ist.
#[gpui::test]
fn undo_and_redo_only_drop_the_frame(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("r");
    bench.drag((50., 50.), (150., 110.));
    bench.keys("r");
    bench.drag((200., 50.), (250., 110.));
    bench.keys("cmd-z c");
    let one = objects(vec![frame(50., 50., 100., 60.)]);
    for key in ["cmd-z", "cmd-shift-z"] {
        bench.keys("c");
        bench.drag((100., 50.), (200., 150.));
        bench.keys(key);
        assert_eq!((bench.frame(), bench.state().0), (None, Tool::Select));
        assert_eq!(bench.edits(), one, "{key}");
    }
    bench.keys("cmd-shift-z");
    assert_eq!(bench.edits().objects.len(), 2);
    bench.keys("cmd-z cmd-z");
    assert_eq!(bench.edits(), Edits::default());
}

#[gpui::test]
fn objects_are_shown_but_out_of_reach(cx: &mut TestAppContext) {
    let start = vec![text(150., 100., "Text"), frame(50., 50., 100., 60.)];
    let mut bench = bench(start.clone(), cx);
    bench.click((80., 50.));
    assert_eq!(bench.state().1, Some(1));
    bench.keys("c");
    assert_eq!(bench.state().1, None);
    bench.click((80., 50.));
    bench.double_click((160., 115.));
    assert_eq!((bench.state(), bench.typed()), ((Tool::Crop, None), None));
    bench.keys("backspace delete right shift-down");
    assert_eq!(bench.shown(), start);
    bench.drag((80., 50.), (120., 90.));
    assert_eq!(bench.frame(), Some(pixel_rect(80, 50, 40, 40)));
    bench.press("color-blue");
    bench.press("line-5");
    assert_eq!(bench.edits(), objects(start));
    assert!(bench.frame().is_some());
    assert!(!bench.has_steps());
}

#[gpui::test]
fn choosing_the_tool_while_typing_keeps_the_text(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.start_text((100., 100.), "a");
    bench.press("tool-crop");
    assert_eq!((bench.state(), bench.typed()), ((Tool::Crop, None), None));
    assert_eq!(bench.frame(), Some(WHOLE));
    assert_eq!(bench.edits().objects.len(), 1);
}

/// Ohne Bild gibt es nichts zuzuschneiden.
#[gpui::test]
fn crop_needs_an_image(cx: &mut TestAppContext) {
    let library = start(&[("a", 40, 30)], cx);
    fs::write(entry("a", cx).original_path(), "kein Bild").unwrap();
    let (editor, window) = open("a", cx);
    let mut bench = Bench {
        library,
        editor,
        window,
    };
    bench.press("tool-crop");
    bench.keys("c enter");
    assert_eq!((bench.state().0, bench.frame()), (Tool::Select, None));
}

// ---- Speichern, Schließen, Weitergeben

#[gpui::test]
fn saving_and_renaming_elsewhere_do_not_disturb_the_frame(cx: &mut TestAppContext) {
    let start = vec![frame(50., 50., 100., 60.)];
    let mut bench = bench(start.clone(), cx);
    let (a, b) = (entry("a", cx).id, entry("b", cx).id);
    bench.keys("c");
    bench.drag((100., 50.), (200., 150.));
    bench.down((210., 200.));
    bench.drag_to((260., 250.), NONE);
    save("b", crop(0, 0, 12, 12), cx);
    // Eine andere App hat das Original verändert, der Zuschnitt ist neu.
    save("a", crop(10, 10, 60, 60), cx);
    cx.run_until_parked();
    cx.update(|cx| {
        AppState::model(cx).update(cx, |model, cx| {
            model.rename(&b, "c", cx).unwrap();
            model.rename(&a, "a", cx).unwrap();
        })
    });
    cx.run_until_parked();
    assert_eq!(bench.frame(), Some(pixel_rect(210, 200, 50, 50)));
    assert_eq!(bench.visible(), area(0, 0, 400, 300));
    bench.up((270., 250.), NONE);
    fail_to_save("a", cx);
    assert_eq!(bench.frame(), Some(pixel_rect(210, 200, 60, 50)));
    bench.keys("enter");
    assert_eq!(bench.edits(), crop(210, 200, 60, 50));
}

#[gpui::test]
fn closing_drops_the_frame(cx: &mut TestAppContext) {
    let start = vec![frame(50., 50., 100., 60.)];
    let mut bench = bench(start.clone(), cx);
    bench.keys("c");
    bench.drag((100., 50.), (200., 150.));
    bench.down((210., 200.));
    bench.drag_to((260., 250.), NONE);
    bench.keys("cmd-w");
    assert_eq!(cx.windows().len(), 0);
    assert_eq!(bench.edits(), objects(start));
}

#[gpui::test]
fn quitting_drops_the_frame(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("c");
    bench.drag((100., 50.), (200., 150.));
    quit(cx);
    assert_eq!(bench.library.exits.get(), 1);
    assert_eq!(bench.edits(), Edits::default());
}

/// Was abgedunkelt ist, sieht schon wie entfernt aus und darf nicht hinaus.
#[gpui::test]
fn finished_input_contains_what_was_open(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.finish_input();
    assert!(!bench.has_steps());

    bench.start_text((100., 100.), "a");
    bench.finish_input();
    assert_eq!(bench.edits().objects.len(), 1);
    assert_eq!((bench.state().0, bench.typed()), (Tool::Select, None));

    // Auch ein Ziehen, das noch läuft.
    bench.keys("c");
    bench.down((100., 50.));
    bench.drag_to((200., 150.), NONE);
    bench.finish_input();
    assert_eq!(bench.edits().crop, Some(pixel_rect(100, 50, 100, 100)));
    assert_eq!((bench.state().0, bench.frame()), (Tool::Select, None));
    let asked = bench.asked();
    bench.keys("c");
    bench.finish_input();
    assert_eq!(bench.asked(), asked, "unverändert ist kein Schritt");
}

// ---- „Original“

#[gpui::test]
fn original_removes_everything_as_one_step(cx: &mut TestAppContext) {
    let start = Edits {
        crop: Some(pixel_rect(100, 50, 200, 100)),
        ..objects(vec![frame(120., 60., 30., 30.), frame(200., 60., 30., 30.)])
    };
    let mut bench = cropped(start.clone(), cx);
    bench.click((130., 60.));
    assert!(bench.state().1.is_some());
    bench.press("original");
    assert_eq!(entry("a", cx).edits, None);
    assert!(!entry("a", cx).dir.join(EDITS_FILE).exists());
    assert_eq!(bench.visible(), area(0, 0, 400, 300));
    assert_eq!(bench.state(), (Tool::Select, None));
    let asked = bench.asked();
    bench.press("original");
    assert_eq!(bench.asked(), asked, "jetzt gesperrt");
    bench.keys("cmd-z");
    assert_eq!(bench.edits(), start);
    assert_eq!(bench.visible(), area(100, 50, 300, 150));
    bench.keys("cmd-shift-z");
    assert_eq!(bench.edits(), Edits::default());
}

#[gpui::test]
fn original_drops_an_open_frame_or_text(cx: &mut TestAppContext) {
    let start = vec![text(50., 50., "Text")];
    let mut bench = bench(start.clone(), cx);
    bench.keys("c");
    bench.drag((100., 50.), (200., 150.));
    bench.press("original");
    assert_eq!((bench.frame(), bench.state().0), (None, Tool::Select));
    assert_eq!(bench.edits(), Edits::default());
    bench.keys("cmd-z");
    assert_eq!(bench.edits(), objects(start.clone()));

    bench.double_click((60., 65.));
    bench.insert("neu");
    assert!(bench.typed().is_some());
    bench.press("original");
    assert_eq!((bench.typed(), bench.state().0), (None, Tool::Select));
    assert_eq!(bench.edits(), Edits::default());
    bench.keys("cmd-z");
    assert_eq!(bench.edits(), objects(start));
    assert!(!bench.has_steps());
}

/// Nur Gespeichertes lässt sich zurückholen, deshalb zählt Offenes allein nicht.
#[gpui::test]
fn original_is_locked_without_edits(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    let asked = bench.asked();
    bench.press("original");
    bench.keys("c");
    bench.drag((100., 50.), (200., 150.));
    bench.press("original");
    assert_eq!(bench.frame(), Some(pixel_rect(100, 50, 100, 100)));
    bench.start_text((100., 100.), "a");
    bench.press("original");
    bench
        .editor
        .update(cx, |editor, cx| editor.restore_original(cx));
    assert_eq!(bench.typed().as_deref(), Some("a|"));
    assert_eq!(bench.asked(), asked);
}

/// Mit der Tastatur ist der Knopf auch während eines Ziehens zu erreichen.
#[gpui::test]
fn original_waits_for_the_end_of_a_drag(cx: &mut TestAppContext) {
    let start = vec![frame(50., 50., 100., 60.)];
    let mut bench = bench(start.clone(), cx);
    bench.down((80., 50.));
    bench.drag_to((100., 50.), NONE);
    bench
        .editor
        .update(cx, |editor, cx| editor.restore_original(cx));
    bench.up((100., 50.), NONE);
    assert_eq!(bench.edits(), objects(vec![frame(70., 50., 100., 60.)]));
    bench.keys("cmd-z");
    assert_eq!(bench.edits(), objects(start), "nur ein Schritt");
}

#[gpui::test]
fn tool_row_fits_into_the_narrowest_window(cx: &mut TestAppContext) {
    tool_row_fits(cx);
}

#[gpui::test]
fn english_tool_row_fits_into_the_narrowest_window(cx: &mut TestAppContext) {
    with_language(Language::English, || tool_row_fits(cx));
}

fn tool_row_fits(cx: &mut TestAppContext) {
    let mut bench = bench(vec![frame(50., 50., 100., 60.)], cx);
    for keys in ["v", "c", "t"] {
        bench.keys(keys);
        bench.window.simulate_resize(size(px(640.), px(420.)));
        let tools = bench.window.debug_bounds("tool-text").unwrap();
        let mut left = tools.right();
        for control in ["original", "grip", "copy"] {
            let bounds = bench.window.debug_bounds(control).unwrap();
            assert_eq!(bounds.center().y, tools.center().y, "{control}");
            assert!(bounds.left() > left, "{control}: {bounds:?}");
            left = bounds.right();
        }
        assert!(left <= px(628.), "{left:?}");
    }
}
