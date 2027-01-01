//! Texteingabe. Bei 100 % und Faktor 2 ist die Schrift mit 20 Punkten 40 Bildpixel
//! groß, eine Zeile 20 bis 30 Fensterpunkte hoch.

use std::slice;

use gpui::{ClipboardItem, EntityInputHandler as _};

use super::tools::{Bench, LEFT, bench, text};
use super::*;
use crate::ui::handout;

impl Bench {
    fn input<R>(
        &mut self,
        input: impl FnOnce(&mut EditorWindow, &mut Window, &mut Context<EditorWindow>) -> R,
    ) -> R {
        let editor = self.editor.clone();
        let result = self
            .window
            .update(|window, cx| editor.update(cx, |editor, cx| input(editor, window, cx)));
        self.window.run_until_parked();
        result
    }

    /// Wie von macOS, nach Tottaste oder aus der Emoji-Palette.
    pub(super) fn insert(&mut self, text: &str) {
        self.input(|editor, window, cx| editor.replace_text_in_range(None, text, window, cx));
    }

    fn mark(&mut self, text: &str) {
        let end = text.encode_utf16().count();
        self.input(|editor, window, cx| {
            editor.replace_and_mark_text_in_range(None, text, Some(end..end), window, cx);
        });
    }

    /// Ein neuer Text, der hier beginnt und noch offen ist.
    pub(super) fn start_text(&mut self, place: (f64, f64), text: &str) {
        self.keys("t");
        self.click(place);
        self.insert(text);
    }

    pub(super) fn double_click(&mut self, place: (f64, f64)) {
        let position = self.place(place);
        let (modifiers, button) = (Modifiers::none(), LEFT);
        for click_count in [1, 2] {
            self.window.simulate_event(MouseDownEvent {
                position,
                modifiers,
                button,
                click_count,
                first_mouse: false,
            });
            self.window.simulate_event(MouseUpEvent {
                position,
                modifiers,
                button,
                click_count,
            });
        }
    }

    /// Der offene Text, mit `|` an der Einfügemarke oder `[` und `]` um die Auswahl.
    pub(super) fn typed(&self) -> Option<String> {
        self.editor.read_with(&self.window, |editor, _| {
            let edit = &editor.typing.as_ref()?.edit;
            let (text, at) = (edit.text(), edit.selection());
            let (before, after) = (&text[..at.start], &text[at.end..]);
            Some(match edit.selected_text() {
                "" => format!("{before}|{after}"),
                selected => format!("{before}[{selected}]{after}"),
            })
        })
    }

    /// Wo ein Zeichen im Fenster steht, in UTF-16 gezählt.
    fn bounds_of(&mut self, range: std::ops::Range<usize>) -> Bounds<Pixels> {
        self.input(|editor, window, cx| {
            editor.bounds_for_range(range, Bounds::default(), window, cx)
        })
        .expect("keine Eingabe offen")
    }

    /// Die Mitte der Einfügemarke vor diesem Zeichen.
    fn before(&mut self, index: usize) -> Point<Pixels> {
        let bounds = self.bounds_of(index..index);
        point(bounds.left(), bounds.center().y)
    }

    fn texts(&mut self) -> Vec<String> {
        let texts = self.saved().into_iter().map(|object| match object.shape {
            Shape::Text { text, .. } => text,
            _ => panic!("kein Text"),
        });
        texts.collect()
    }

    pub(super) fn asked(&self) -> u64 {
        self.editor.read_with(&self.window, |editor, cx| {
            editor.model.read(cx).edits_asked(&editor.id)
        })
    }
}

#[gpui::test]
fn clicking_and_typing_makes_one_text(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("t");
    assert_eq!(bench.state(), (Tool::Text, None));
    bench.click((100., 100.));
    let asked = bench.asked();
    // Lauter Werkzeugtasten.
    bench.keys("r a t space v c enter");
    bench.insert("Grüße 👩‍👩‍👧");
    assert_eq!(bench.typed().unwrap(), "rat vc\nGrüße 👩‍👩‍👧|");
    assert_eq!(bench.state(), (Tool::Text, None));
    assert_eq!(bench.asked(), asked, "beim Tippen wird nichts gespeichert");
    assert_eq!(bench.saved(), []);

    bench.keys("escape");
    assert_eq!(bench.typed(), None);
    assert_eq!(bench.state(), (Tool::Select, Some(0)));
    assert_eq!(bench.asked(), asked + 1);
    let saved = bench.saved();
    let Shape::Text { at, text, size } = &saved[0].shape else {
        panic!("kein Text");
    };
    assert_eq!((text.as_str(), *size), ("rat vc\nGrüße 👩‍👩‍👧", 20.));
    // Die erste Zeile liegt mittig auf dem Klick.
    let (_, height) = draw::text_size("", 20., 2.);
    assert_near(*at, (100., 100. - height / 2.));
    assert_eq!(saved[0].color, Color::Red);

    bench.keys("cmd-z");
    assert_eq!(bench.saved(), []);
    assert!(!bench.has_steps(), "die ganze Eingabe ist ein Schritt");
}

#[gpui::test]
fn letters_choose_tools_again_after_typing(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.start_text((100., 100.), "a");
    bench.keys("escape r");
    assert_eq!(bench.state(), (Tool::Rect, None));
    assert_eq!(bench.texts(), ["a"]);
}

#[gpui::test]
fn editing_keys_go_to_the_text(cx: &mut TestAppContext) {
    let mut bench = bench(vec![text(10., 200., "bleibt")], cx);
    bench.start_text((100., 60.), "Häuser");
    let cases = [
        ("left", "Häuse|r"),
        ("shift-left", "Häus[e]r"),
        ("backspace", "Häus|r"),
        ("left left backspace", "H|usr"),
        ("delete", "H|sr"),
        ("right shift-enter", "Hs\n|r"),
        ("up", "|Hs\nr"),
        ("shift-down", "[Hs\n]r"),
        ("right down", "Hs\nr|"),
        ("tab", "Hs\nr\t|"),
        ("shift-tab", "Hs\nr\t|"),
        ("cmd-a", "[Hs\nr\t]"),
        ("x", "x|"),
    ];
    for (keys, expected) in cases {
        bench.keys(keys);
        assert_eq!(bench.typed().as_deref(), Some(expected), "{keys}");
    }
    assert_eq!(bench.texts(), ["bleibt"]);
    assert_eq!(bench.state(), (Tool::Text, None));
}

#[gpui::test]
fn far_keys_move_select_and_delete_in_the_text(cx: &mut TestAppContext) {
    let start = vec![text(10., 200., "bleibt")];
    let mut bench = bench(start.clone(), cx);
    bench.start_text((60., 60.), "eins zwei\ndrei vier");
    let view = bench.place((0., 0.));
    let cases = [
        ("cmd-left", "eins zwei\n|drei vier"),
        ("cmd-right", "eins zwei\ndrei vier|"),
        ("home", "eins zwei\n|drei vier"),
        ("shift-end", "eins zwei\n[drei vier]"),
        ("cmd-up", "|eins zwei\ndrei vier"),
        ("alt-right", "eins| zwei\ndrei vier"),
        ("alt-shift-right", "eins[ zwei]\ndrei vier"),
        ("alt-shift-left", "eins[ ]zwei\ndrei vier"),
        ("cmd-shift-right", "eins[ zwei]\ndrei vier"),
        ("cmd-shift-left", "[eins] zwei\ndrei vier"),
        ("cmd-shift-down", "eins[ zwei\ndrei vier]"),
        ("cmd-shift-up", "[eins] zwei\ndrei vier"),
        ("end", "eins zwei|\ndrei vier"),
        ("shift-home", "[eins zwei]\ndrei vier"),
        ("cmd-down", "eins zwei\ndrei vier|"),
        ("alt-left", "eins zwei\ndrei |vier"),
        ("alt-backspace", "eins zwei\n|vier"),
        ("alt-delete", "eins zwei\n|"),
        ("cmd-backspace", "eins zwei\n|"),
        ("up end cmd-backspace", "|\n"),
        ("cmd-backspace alt-backspace", "|\n"),
    ];
    for (keys, expected) in cases {
        bench.keys(keys);
        assert_eq!(bench.typed().as_deref(), Some(expected), "{keys}");
    }
    for keys in ["alt-backspace", "alt-delete", "cmd-backspace"] {
        bench.keys("cmd-a");
        bench.insert("ab cd");
        bench.keys("left shift-left");
        bench.keys(keys);
        assert_eq!(bench.typed().unwrap(), "ab |d", "nur die Auswahl, {keys}");
    }
    assert_eq!(bench.place((0., 0.)), view);
    assert_eq!(bench.saved(), start);
    assert_eq!(bench.state(), (Tool::Text, None));
    let captures = cx.read(|cx| AppState::model(cx).read(cx).entries().len());
    assert_eq!(captures, 2);
}

#[gpui::test]
fn double_click_selects_the_word(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.start_text((60., 60.), "Grüße, Welt\nzwei");
    for (index, expected) in [
        (2, "[Grüße], Welt\nzwei"),
        (9, "Grüße, [Welt]\nzwei"),
        (14, "Grüße, Welt\n[zwei]"),
    ] {
        let place = bench.before(index);
        let place = bench
            .editor
            .read_with(&bench.window, |editor, _| editor.view.to_image(place));
        bench.double_click((place.x, place.y));
        assert_eq!(bench.typed().as_deref(), Some(expected));
    }
    // Ein Zittern vor dem Loslassen ändert die Auswahl nicht.
    let position = bench.before(2);
    for click_count in [1, 2] {
        bench.window.simulate_event(MouseDownEvent {
            position,
            modifiers: Modifiers::none(),
            button: LEFT,
            click_count,
            first_mouse: false,
        });
    }
    let none = Modifiers::none();
    let nearby = position + point(px(1.), px(0.));
    bench.window.simulate_mouse_move(nearby, LEFT, none);
    bench.window.simulate_mouse_up(nearby, LEFT, none);
    assert_eq!(bench.typed().unwrap(), "[Grüße], Welt\nzwei");
}

/// Die Schrift ist danach breiter, die alte Stelle läge weiter links.
#[gpui::test]
fn up_after_a_new_font_size_goes_straight_up(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.start_text((60., 60.), "abcd\nabcd");
    bench.keys("cmd-up right right down");
    assert_eq!(bench.typed().unwrap(), "abcd\nab|cd");
    bench.press("size-64");
    bench.keys("up");
    assert_eq!(bench.typed().unwrap(), "ab|cd\nabcd");
}

// ---- Die Ansicht folgt der Einfügemarke

impl Bench {
    /// Ob die Einfügemarke ganz zu sehen ist.
    fn sees_caret(&mut self) -> bool {
        let canvas = self.canvas();
        let caret = self.input(|editor, window, cx| {
            let at = editor.selected_text_range(false, window, cx).unwrap();
            let at = if at.reversed {
                at.range.start
            } else {
                at.range.end
            };
            editor.bounds_for_range(at..at, Bounds::default(), window, cx)
        });
        let caret = caret.unwrap();
        canvas.contains(&caret.origin) && canvas.contains(&caret.bottom_right())
    }

    fn scroll(&mut self, x: f32, y: f32) {
        let position = self.canvas().center();
        self.window.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(x), px(y))),
            ..Default::default()
        });
    }
}

#[gpui::test]
fn view_follows_the_caret(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("cmd-+ cmd-+ cmd-+ cmd-+");
    bench.start_text((80., 100.), "");
    let start = bench.place((0., 0.));
    bench.insert("ab");
    assert_eq!(bench.place((0., 0.)), start, "noch ist alles zu sehen");
    for _ in 0..3 {
        bench.insert("cdef");
        assert!(bench.sees_caret());
    }
    let moved = bench.place((0., 0.));
    assert!(moved.x < start.x);
    let edge = bench.canvas().right() - bench.before(14).x;
    assert!(
        edge > px(8.) && edge < px(24.),
        "nur so weit wie nötig: {edge:?}"
    );

    cx.write_to_clipboard(ClipboardItem::new_string("\na\nb\nc".into()));
    bench.keys("cmd-v");
    assert!(bench.sees_caret());
    bench.keys("cmd-up");
    assert!(bench.sees_caret());
    bench.keys("cmd-down");
    assert!(bench.sees_caret());
    bench.mark("´");
    assert!(bench.sees_caret());

    // Wer selbst schiebt, bleibt dort bis zur nächsten Taste.
    bench.scroll(0., 3000.);
    let scrolled = bench.place((0., 0.));
    assert!(!bench.sees_caret());
    bench.press("color-blue");
    bench.keys("cmd-c");
    assert_eq!(bench.place((0., 0.)), scrolled);
    bench.insert("x");
    assert!(bench.sees_caret());
}

/// Höher als die Fläche: Die Oberkante bleibt zu sehen, und nichts springt.
#[gpui::test]
fn view_stays_calm_when_the_caret_is_taller_than_it(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.window.simulate_resize(size(px(640.), px(420.)));
    bench.keys("cmd-+ cmd-+ cmd-+ cmd-+ cmd-+ cmd-+ cmd-+ cmd-+ t");
    bench.press("size-64");
    bench.click((180., 150.));
    bench.insert("i");
    let canvas = bench.canvas();
    assert!(bench.bounds_of(1..1).size.height > canvas.size.height);
    let place = bench.place((0., 0.));
    assert!((bench.bounds_of(1..1).top() - canvas.top()).abs() < px(1.));
    for key in ["left", "right", "left"] {
        bench.keys(key);
        let off = bench.place((0., 0.)).y - place.y;
        assert!(off.abs() < px(1.), "{off:?}");
    }
}

#[gpui::test]
fn fitted_view_does_not_follow(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.window.simulate_resize(size(px(640.), px(420.)));
    bench.start_text((380., 290.), "");
    let start = bench.place((0., 0.));
    for _ in 0..10 {
        bench.insert("lang\n");
    }
    bench.insert(&"lang ".repeat(30));
    assert!(!bench.sees_caret());
    assert_eq!(bench.place((0., 0.)), start);
}

/// Eine gehaltene Pfeiltaste wiederholt sich und verschiebt dabei kein Objekt.
#[gpui::test]
fn held_arrow_key_moves_the_caret(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.start_text((100., 60.), "abcd");
    bench.hold("left", 2);
    assert_eq!(bench.typed().unwrap(), "a|bcd");
}

#[gpui::test]
fn clipboard_keys_take_only_the_text(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.start_text((100., 60.), "Hallo");
    let clipboard = |cx: &TestAppContext| cx.read_from_clipboard().and_then(|item| item.text());
    cx.write_to_clipboard(ClipboardItem::new_string("vorher".into()));
    bench.keys("cmd-c cmd-x");
    assert_eq!(clipboard(cx).as_deref(), Some("vorher"), "nichts markiert");
    bench.keys("shift-left shift-left cmd-c");
    assert_eq!(clipboard(cx).as_deref(), Some("lo"));
    assert_eq!(bench.typed().unwrap(), "Hal[lo]");
    bench.keys("cmd-a cmd-x");
    assert_eq!(clipboard(cx).as_deref(), Some("Hallo"));
    assert_eq!(bench.typed().unwrap(), "|");
    cx.write_to_clipboard(ClipboardItem::new_string("a\r\nb\u{2028}c\td\u{0}".into()));
    bench.keys("cmd-v");
    assert_eq!(bench.typed().unwrap(), "a\nb\nc\td|");
    cx.write_to_clipboard(ClipboardItem::new_string("x".into()));
    bench.mark("´");
    bench.keys("cmd-v");
    assert_eq!(bench.typed().unwrap(), "a\nb\nc\td´x|", "nach dem Akzent");
}

#[gpui::test]
fn mouse_places_the_caret_and_marks(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.start_text((60., 60.), "Hallo Welt\nzwei");
    let places = [2, 7, 13].map(|index| bench.before(index));
    let none = Modifiers::none();
    bench.window.simulate_click(places[0], none);
    assert_eq!(bench.typed().unwrap(), "Ha|llo Welt\nzwei");
    bench.window.simulate_click(places[1], Modifiers::shift());
    assert_eq!(bench.typed().unwrap(), "Ha[llo W]elt\nzwei");

    bench.window.simulate_mouse_down(places[2], LEFT, none);
    bench.window.simulate_mouse_move(places[1], LEFT, none);
    assert_eq!(bench.typed().unwrap(), "Hallo W[elt\nzw]ei");
    // Losgelassen wird über der Leiste, die nichts davon merkt.
    let button = bench.window.debug_bounds("tool-rect").unwrap().center();
    bench.window.simulate_mouse_move(button, LEFT, none);
    bench.window.simulate_mouse_up(button, LEFT, none);
    let marked = bench.typed();
    assert!(marked.as_ref().unwrap().contains("\nzw]ei"));
    // Ein Druck auf die Leiste markiert auch beim Ziehen nichts.
    bench.window.simulate_mouse_down(button, LEFT, none);
    bench.window.simulate_mouse_move(places[0], LEFT, none);
    bench.window.simulate_mouse_up(places[0], LEFT, none);
    assert_eq!(bench.typed(), marked);
    bench.window.simulate_mouse_move(places[0], None, none);
    assert_eq!(bench.typed(), marked);

    // Kommt das Loslassen nie an, endet das Markieren mit der nächsten Bewegung.
    bench.window.simulate_mouse_down(places[0], LEFT, none);
    bench.window.simulate_mouse_move(places[1], None, none);
    bench.window.simulate_mouse_move(places[1], LEFT, none);
    assert_eq!(bench.typed().unwrap(), "Ha|llo Welt\nzwei");
    assert_eq!(bench.saved(), []);
}

#[gpui::test]
fn every_way_out_keeps_the_text_as_one_step(cx: &mut TestAppContext) {
    let mut bench = bench(vec![text(10., 200., "alt")], cx);
    let start = bench.saved();
    type Way = (&'static str, fn(&mut Bench), Tool, Option<usize>);
    let ways: [Way; 5] = [
        (
            "Klick daneben",
            |b| b.click((350., 250.)),
            Tool::Select,
            Some(1),
        ),
        (
            "Klick auf anderes",
            |b| b.click((20., 220.)),
            Tool::Select,
            Some(1),
        ),
        ("Esc", |b| b.keys("escape"), Tool::Select, Some(1)),
        ("Pfeil", |b| b.press("tool-arrow"), Tool::Arrow, None),
        ("Text", |b| b.press("tool-text"), Tool::Text, None),
    ];
    for (name, end, tool, selected) in ways {
        bench.start_text((100., 60.), "neu");
        end(&mut bench);
        assert_eq!(bench.typed(), None, "{name}");
        assert_eq!(bench.texts(), ["alt", "neu"], "{name}");
        assert_eq!(bench.state(), (tool, selected), "{name}");
        bench.keys("escape escape cmd-z");
        assert_eq!(bench.saved(), start, "{name}");
    }
}

#[gpui::test]
fn blank_text_disappears_and_the_tool_stays(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    for blank in ["", " \n\t "] {
        bench.start_text((100., 60.), blank);
        // Daneben geklickt beginnt dort ein neuer.
        bench.click((200., 200.));
        assert_eq!(bench.typed().as_deref(), Some("|"));
        assert_eq!(bench.state(), (Tool::Text, None));
        bench.keys("escape");
        assert_eq!(bench.state(), (Tool::Select, None));
    }
    assert_eq!(bench.saved(), []);
    assert!(!bench.has_steps());
}

/// Dort wäre vom Text nichts zu sehen.
#[gpui::test]
fn click_beside_the_image_starts_no_text(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("t");
    for place in [(-10., 50.), (50., -10.), (410., 50.), (50., 310.)] {
        bench.click(place);
        assert_eq!(bench.typed(), None, "{place:?}");
    }
    assert_eq!(bench.state(), (Tool::Text, None));
}

#[gpui::test]
fn double_click_changes_an_existing_text(cx: &mut TestAppContext) {
    let start = vec![text(100., 100., "Text"), text(100., 200., "anderer")];
    let mut bench = bench(start.clone(), cx);
    bench.double_click((102., 120.));
    assert_eq!(bench.typed().unwrap(), "|Text", "dort, wo geklickt wurde");
    assert_eq!(bench.state(), (Tool::Text, None));
    bench.keys("escape");
    assert_eq!(bench.state(), (Tool::Select, Some(0)));
    assert!(!bench.has_steps(), "unverändert ist kein Schritt");

    bench.double_click((102., 120.));
    bench.insert("Kon");
    assert_eq!(bench.shown().len(), 2, "nicht zweimal zu sehen");
    bench.click((350., 20.));
    assert_eq!(
        bench.saved(),
        [text(100., 100., "KonText"), start[1].clone()]
    );
    assert_eq!(bench.state(), (Tool::Select, Some(0)));
    bench.keys("cmd-z");
    assert_eq!(bench.saved(), start);

    // Mit jedem Werkzeug, auch wenn beim Text der erste Klick etwas Neues beginnt.
    for tool in ["t", "r", "a"] {
        bench.keys(tool);
        bench.double_click((102., 120.));
        assert_eq!(bench.typed().unwrap(), "|Text", "{tool}");
        bench.keys("escape");
        assert_eq!(bench.saved(), start);
    }

    // Getipptes geht dabei nicht verloren.
    bench.start_text((102., 120.), "neu");
    bench.double_click((102., 120.));
    assert_eq!(bench.typed().unwrap(), "[neu]");
    bench.keys("cmd-z");
    assert_eq!(bench.saved(), start);

    // Nur Texte lassen sich so öffnen.
    bench.double_click((350., 20.));
    assert_eq!(bench.typed(), None);
}

#[gpui::test]
fn emptied_text_is_deleted_as_one_step(cx: &mut TestAppContext) {
    let start = vec![text(100., 100., "Text"), text(100., 200., "anderer")];
    let mut bench = bench(start.clone(), cx);
    bench.double_click((110., 120.));
    bench.keys("cmd-a space enter escape");
    assert_eq!(bench.saved(), start[1..]);
    assert_eq!(bench.state(), (Tool::Select, None));
    bench.keys("cmd-z");
    assert_eq!(bench.saved(), start);
    assert!(!bench.has_steps());
}

#[gpui::test]
fn undo_while_typing_takes_back_the_whole_input(cx: &mut TestAppContext) {
    let start = vec![text(100., 100., "Text")];
    let mut bench = bench(start.clone(), cx);
    bench.start_text((100., 220.), "neu");
    bench.keys("cmd-z");
    assert_eq!((bench.typed(), bench.saved()), (None, start.clone()));
    bench.keys("cmd-shift-z");
    assert_eq!(bench.texts(), ["Text", "neu"]);

    // Ohne Änderung endet nur die Eingabe, der Schritt davor bleibt.
    for keys in ["cmd-z", "cmd-shift-z"] {
        bench.double_click((110., 120.));
        bench.keys(keys);
        assert_eq!(bench.typed(), None);
        assert_eq!(bench.texts(), ["Text", "neu"], "{keys}");
    }
}

#[gpui::test]
fn color_and_size_change_the_open_text(cx: &mut TestAppContext) {
    let start = vec![text(10., 200., "alt")];
    let mut bench = bench(start.clone(), cx);
    bench.keys("t");
    bench.press("size-28");
    bench.click((100., 60.));
    bench.insert("a");
    // Die Knöpfe nehmen der Eingabe den Fokus nicht.
    bench.press("size-40");
    bench.press("color-blue");
    bench.keys("b");
    assert_eq!(bench.typed().unwrap(), "ab|");
    assert_eq!(bench.saved(), start);
    let shown = bench.shown().pop().unwrap();
    assert!(matches!(shown.shape, Shape::Text { size: 40., .. }));
    bench.keys("escape");
    assert_eq!(bench.saved(), [start[0].clone(), shown.clone()]);
    assert_eq!(shown.color, Color::Blue);
    let settings = bench.settings();
    assert_eq!(
        (settings.edit_text_size, settings.edit_color),
        (40., Color::Blue)
    );
    bench.keys("cmd-z");
    assert_eq!(bench.saved(), start, "alles ein Schritt");

    // Auch eine Änderung nur der Farbe zählt.
    bench.double_click((20., 220.));
    bench.press("color-green");
    bench.keys("escape");
    assert_eq!(bench.saved()[0].color, Color::Green);
    bench.keys("cmd-z");
    assert_eq!(bench.saved(), start);
}

/// Das Werkzeug mit der Tastatur gewählt, dann geklickt.
#[gpui::test]
fn clicking_into_the_image_takes_the_focus_from_a_button(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("tab tab t");
    bench.click((100., 100.));
    bench.keys("a enter b");
    assert_eq!(bench.typed().unwrap(), "a\nb|");
}

// ---- Tottasten, Akzente und Palette

#[gpui::test]
fn dead_key_is_shown_and_becomes_one_letter(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.start_text((100., 60.), "Caf");
    assert_eq!(bench.marks(), 1, "nur die Einfügemarke");
    bench.mark("´");
    assert_eq!(bench.typed().unwrap(), "Caf´|");
    assert_eq!(bench.marks(), 2, "dazu der Strich darunter");
    let marked = bench.input(|e, window, cx| e.marked_text_range(window, cx));
    assert_eq!(marked, Some(3..4));
    bench.insert("é");
    assert_eq!(bench.typed().unwrap(), "Café|");
    assert_eq!(bench.marks(), 1);

    // ⌥U, dann doch kein Buchstabe.
    bench.mark("¨");
    bench.input(|editor, window, cx| editor.unmark_text(window, cx));
    assert_eq!(bench.marks(), 1);
    // Mitten in der Komposition beendet bleibt das Zeichen stehen.
    bench.mark("`");
    bench.keys("escape");
    assert_eq!(bench.texts(), ["Café¨`"]);
}

/// Gehaltenes „e“ und danach ein Emoji, macOS zählt in UTF-16.
#[gpui::test]
fn system_sees_the_text_in_utf16(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.start_text((60., 60.), "👍e");
    bench.input(|editor, window, cx| {
        editor.replace_text_in_range(Some(2..3), "é", window, cx);
        editor.replace_text_in_range(None, "👩‍👩‍👧", window, cx);
        let selection = editor.selected_text_range(false, window, cx).unwrap();
        assert_eq!((selection.range, selection.reversed), (11..11, false));
        assert_eq!(editor.text_length_utf16(window, cx), Some(11));
        let mut adjusted = None;
        let found = editor.text_for_range(1..3, &mut adjusted, window, cx);
        assert_eq!((found.as_deref(), adjusted), (Some("👍é"), Some(0..3)));
        editor.set_selected_text_range(0..2, window, cx);
        assert!(editor.accepts_text_input(window, cx));
    });
    assert_eq!(bench.typed().unwrap(), "[👍]é👩‍👩‍👧");
    bench.keys("right shift-right shift-left shift-left");
    let reversed = bench.input(|e, window, cx| e.selected_text_range(false, window, cx));
    assert!(reversed.unwrap().reversed);
    let place = bench.before(3);
    let index = bench.input(|e, window, cx| e.character_index_for_point(place, window, cx));
    assert_eq!(index, Some(3));

    // Danach gibt es nichts mehr zu fragen, und Verspätetes stört nicht.
    bench.keys("escape");
    let saved = bench.saved();
    bench.insert("x");
    bench.mark("´");
    bench.input(|editor, window, cx| {
        assert!(!editor.accepts_text_input(window, cx));
        assert!(editor.selected_text_range(false, window, cx).is_none());
        assert!(editor.marked_text_range(window, cx).is_none());
        let bounds = editor.bounds_for_range(0..0, Bounds::default(), window, cx);
        assert!(bounds.is_none());
    });
    assert_eq!(bench.saved(), saved);
}

/// Dort erscheinen Emoji-Palette und Akzentauswahl.
#[gpui::test]
fn caret_is_reported_where_it_is_drawn(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.start_text((200., 150.), "ab\ncd");
    let (width, _) = draw::text_size("c", 20., 2.);
    for zoom in ["cmd-0", "cmd--", "cmd-+ cmd-+ cmd-+ cmd-+ cmd-+"] {
        bench.keys(zoom);
        for scroll in [0., -30.] {
            let position = bench.place((200., 150.));
            bench.window.simulate_event(ScrollEvent {
                position,
                delta: ScrollDelta::Pixels(point(px(scroll), px(scroll))),
                ..Default::default()
            });
            let (corner, scale) = bench.editor.read_with(&bench.window, |editor, _| {
                let Shape::Text { at, .. } = editor.shown_objects()[0].shape else {
                    panic!("kein Text");
                };
                let scale = 1. / editor.view.image_pixels(1.);
                (editor.view.to_window(at), scale)
            });
            let (_, height) = draw::text_size("", 20., 2.);
            let bounds = bench.bounds_of(4..4);
            let near = |a: Pixels, b: f64| (f64::from(a) - b).abs() < 0.01;
            assert!(near(bounds.left() - corner.x, width * scale), "{zoom}");
            assert!(near(bounds.top() - corner.y, height * scale), "{zoom}");
            assert!(near(bounds.size.height, height * scale), "{zoom}");
            assert!(bounds.size.width > px(0.));
            let drawn = bench.editor.read_with(&bench.window, |editor, cx| {
                editor.marks(cx).last().unwrap().bounds
            });
            let caret = bench.bounds_of(5..5);
            assert!((drawn.center().x - caret.left()).abs() < px(0.01));
            assert!((drawn.center().y - caret.center().y).abs() < px(0.01));
        }
    }
    let wide = bench.bounds_of(3..5);
    let end = bench.bounds_of(5..5);
    assert!((wide.right() - end.left()).abs() < px(0.01));
}

#[gpui::test]
fn selection_is_drawn_line_by_line(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.start_text((60., 60.), "ab\n\ncd");
    bench.keys("cmd-a");
    let marks = |bench: &Bench| -> Vec<Bounds<Pixels>> {
        bench.editor.read_with(&bench.window, |editor, cx| {
            editor.marks(cx).iter().map(|mark| mark.bounds).collect()
        })
    };
    let all = marks(&bench);
    assert_eq!(all.len(), 3, "auch die leere Zeile");
    assert!(all.windows(2).all(|two| two[0].top() < two[1].top()));
    assert!(all.iter().all(|line| line.size.width > px(0.)));
    bench.keys("right shift-left");
    let last = marks(&bench);
    assert_eq!(last.len(), 1);
    assert_eq!(last[0], bench.bounds_of(5..6));
}

// ---- Was nebenher geschieht

#[gpui::test]
fn saving_and_renaming_elsewhere_do_not_disturb_typing(cx: &mut TestAppContext) {
    let first = text(100., 100., "Text");
    let mut bench = bench(vec![first.clone()], cx);
    let (a, b) = (entry("a", cx).id, entry("b", cx).id);
    bench.double_click((102., 120.));
    bench.insert("Kon");
    save("b", crop(0, 0, 12, 12), cx);
    cx.run_until_parked();
    cx.update(|cx| {
        AppState::model(cx).update(cx, |model, cx| {
            model.rename(&b, "c", cx).unwrap();
            model.rename(&a, "a", cx).unwrap();
        })
    });
    // Davor ist ein Objekt dazugekommen.
    let other = frame(10., 10., 50., 50.);
    save("a", objects(vec![other.clone(), first.clone()]), cx);
    cx.run_until_parked();
    bench.window.deactivate_window();
    bench.keys("x");
    assert_eq!(bench.typed().unwrap(), "Konx|Text");
    assert_eq!(bench.shown().len(), 2);
    bench.keys("escape");
    let changed = text(100., 100., "KonxText");
    assert_eq!(bench.saved(), [other.clone(), changed]);
    assert_eq!(bench.state().1, Some(1));

    // Ist das Objekt weg, bleibt das Getippte trotzdem.
    bench.double_click((102., 120.));
    save("a", objects(vec![other.clone()]), cx);
    cx.run_until_parked();
    bench.insert("!");
    bench.keys("escape");
    assert_eq!(bench.saved(), [other, text(100., 100., "!KonxText")]);
}

/// Nur geöffnet und nichts getippt: Dann bringt das Ende es nicht zurück.
#[gpui::test]
fn untouched_text_removed_elsewhere_stays_away(cx: &mut TestAppContext) {
    let (first, other) = (text(100., 100., "Text"), frame(10., 10., 50., 50.));
    let mut bench = bench(vec![first.clone(), other.clone()], cx);
    let ways: [fn(&mut Bench); 4] = [
        |b| b.keys("escape"),
        |b| b.keys("cmd-z"),
        |b| b.click((350., 280.)),
        // Getippt und wieder gelöscht ist auch nichts Neues.
        |b| b.keys("x backspace escape"),
    ];
    for end in ways {
        save("a", objects(vec![first.clone(), other.clone()]), cx);
        cx.run_until_parked();
        bench.double_click((102., 120.));
        save("a", objects(vec![other.clone()]), cx);
        cx.run_until_parked();
        let asked = bench.asked();
        end(&mut bench);
        assert_eq!(bench.typed(), None);
        assert_eq!(bench.saved(), slice::from_ref(&other));
        assert_eq!(bench.asked(), asked);
        assert_eq!(bench.state(), (Tool::Select, None));
    }
    assert!(!bench.has_steps());
}

#[gpui::test]
fn failed_save_during_typing_keeps_the_input(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.start_text((100., 150.), "ab");
    fail_to_save("a", cx);
    assert!(bench.window.debug_bounds("edits-error").is_some());
    bench.press("hide-error");
    bench.keys("c");
    assert_eq!(bench.typed().unwrap(), "abc|");
    bench.keys("escape");
    assert_eq!(bench.texts(), ["abc"]);
    assert_eq!(bench.error(), None);
}

#[gpui::test]
fn closing_while_typing_keeps_the_text(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.start_text((100., 100.), "bleibt");
    bench.keys("cmd-w");
    assert_eq!(cx.windows().len(), 0);
    assert_eq!(bench.texts(), ["bleibt"]);
    let on_disk = bench.library.store.load().unwrap().entries;
    let on_disk = on_disk.into_iter().find(|e| e.meta.name == "a").unwrap();
    assert_eq!(on_disk.edits.unwrap().objects, bench.saved());
}

/// Erst begonnen, als das Fenster schon auf das Speichern wartet.
#[gpui::test]
fn typing_begun_while_waiting_to_close_is_kept(cx: &mut TestAppContext) {
    let first = frame(10., 10., 50., 50.);
    let mut bench = bench(vec![], cx);
    bench.start_text((100., 150.), "");
    save("a", objects(vec![first.clone()]), cx);
    let (window, editor) = (bench.window.window_handle(), bench.editor.clone());
    window
        .update(cx, |_, window, cx| {
            editor.update(cx, |editor, cx| {
                editor.closing = Closing::Waiting;
                editor.replace_text_in_range(None, "spät", window, cx);
            })
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
    let saved = bench.saved();
    assert_eq!(saved.len(), 2);
    assert_eq!(saved[0], first);
    assert!(matches!(&saved[1].shape, Shape::Text { text, .. } if text == "spät"));
}

#[gpui::test]
fn quitting_while_typing_keeps_the_text_of_every_editor(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.start_text((100., 100.), "a bleibt");
    let (other, mut window) = open("b", cx);
    window.simulate_keystrokes("t");
    let middle = window.debug_bounds("canvas").unwrap().center();
    window.simulate_click(middle, Modifiers::none());
    window.simulate_keystrokes("b");
    assert!(other.read_with(cx, |editor, _| editor.typing.is_some()));
    quit(cx);
    assert_eq!(bench.library.exits.get(), 1);
    let on_disk = bench.library.store.load().unwrap().entries;
    let text_of = |name: &str| {
        let entry = on_disk.iter().find(|e| e.meta.name == name).unwrap();
        match &entry.edits.as_ref().expect("nicht gespeichert").objects[0].shape {
            Shape::Text { text, .. } => text.clone(),
            _ => panic!("kein Text"),
        }
    };
    assert_eq!([text_of("a"), text_of("b")], ["a bleibt", "b"]);
}

// ---- Die Meldung

#[gpui::test]
fn error_can_be_hidden_until_the_next_one(cx: &mut TestAppContext) {
    let start = vec![text(100., 100., "Text")];
    let mut bench = bench(start.clone(), cx);
    let visible = |bench: &mut Bench| bench.window.debug_bounds("edits-error").is_some();
    fail_to_save("a", cx);
    assert!(visible(&mut bench));
    bench.press("hide-error");
    assert!(!visible(&mut bench));
    assert!(bench.error().is_some(), "nur die Meldung ist weg");
    // Anderes im Model holt sie nicht zurück.
    save("b", crop(0, 0, 12, 12), cx);
    cx.run_until_parked();
    assert!(!visible(&mut bench));
    fail_to_save("a", cx);
    assert!(visible(&mut bench), "ein neuer Fehler");

    // Gelingt es, und scheitert später wieder, erscheint sie auch.
    bench.press("hide-error");
    save("a", objects(start), cx);
    let hidden = bench.editor.read_with(cx, |e, _| e.hidden_error.is_some());
    assert!(hidden, "sonst blitzte sie beim Speichern auf");
    cx.run_until_parked();
    assert_eq!(bench.error(), None);
    fail_to_save("a", cx);
    assert!(visible(&mut bench));
}

/// Ausgeblendet, während der nächste Versuch schon läuft.
#[gpui::test]
fn error_of_a_running_save_is_shown_after_hiding(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    fail_to_save("a", cx);
    let path = entry("a", cx).dir.join(EDITS_FILE);
    fs::write(&path, "{").unwrap();
    save("a", crop(0, 0, 12, 12), cx);
    let (window, editor) = (bench.window.window_handle(), bench.editor.clone());
    window
        .update(cx, |_, _, cx| {
            editor.update(cx, |editor, cx| editor.hide_error(cx))
        })
        .unwrap();
    cx.run_until_parked();
    assert!(bench.window.debug_bounds("edits-error").is_some());
    fs::remove_file(&path).unwrap();
}

#[gpui::test]
fn hiding_the_error_does_not_change_closing(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    fail_to_save("a", cx);
    bench.press("hide-error");
    assert!(!bench.window.simulate_close());
    bench.window.run_until_parked();
    assert!(
        bench.window.debug_bounds("edits-error").is_some(),
        "sonst bliebe das Fenster ohne Grund offen"
    );
    // Auch danach ausgeblendet, verwirft das zweite Schließen.
    bench.press("hide-error");
    bench.keys("cmd-w");
    assert_eq!(cx.windows().len(), 0);
    assert_eq!(bench.saved(), []);
}

#[gpui::test]
fn text_tool_shows_the_font_size_and_the_row_still_fits(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.window.simulate_resize(size(px(640.), px(420.)));
    let canvas = bench.canvas();
    assert!(bench.window.debug_bounds("size-64").is_none());
    bench.keys("t");
    let size = bench.window.debug_bounds("size-64").unwrap();
    assert!(size.right() <= px(628.));
    bench.click((100., 100.));
    bench.insert("a");
    assert!(bench.window.debug_bounds("size-64").is_some());
    assert!(bench.window.debug_bounds("line-3").is_none());
    assert_eq!(bench.canvas(), canvas);
    bench.keys("escape");
    assert!(bench.window.debug_bounds("size-64").is_some(), "markiert");
}

/// 640 / 7 ist ein Wert, der beim Lesen aus JSON um die letzte Stelle daneben lag. Der
/// offene Text fand sein Objekt dann nicht wieder und kam ein zweites Mal dazu.
#[gpui::test]
fn text_finds_its_object_again_after_reading_the_file(cx: &mut TestAppContext) {
    let x = 640. / 7.;
    let mut bench = bench(vec![text(x, 90., "Hallo")], cx);
    bench.double_click((x + 10., 110.));
    assert!(bench.typed().is_some());
    // Eine andere App ändert das Original. Die nächste Ausgabe liest `edits.json`.
    let a = entry("a", cx);
    RgbaImage::new(400, 301).save(a.original_path()).unwrap();
    bench.editor.update(cx, |_, cx| {
        handout::prepare_ahead(cx.weak_entity(), a, cx).detach();
    });
    cx.run_until_parked();
    bench.keys("cmd-a");
    bench.insert("Neu");
    bench.keys("escape");
    assert_eq!(bench.saved(), [text(x, 90., "Neu")]);
}
