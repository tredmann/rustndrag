//! Kopieren und Herausziehen aus dem Editor. Zwischenablage und Ziehen sind die der
//! Testplattform.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui::{ClipboardEntry, ExternalDragPayload, InputEvent as _};
use image::GenericImageView as _;

use super::tools::{Bench, LEFT, bench};
use super::*;
use crate::library::{OutputError, Ticket};
use crate::ui::handout;
use crate::ui::language::{Language, with_language};
use crate::ui::strings::{copy_failed, crop_dropped, drag_failed, quit_after_failure};

const UNSAVED: &str =
    "Die letzte Änderung ist nicht gespeichert (edits.json ist ungültig (Zeile 1, Spalte 1))";

fn copied(cx: &TestAppContext) -> Option<Vec<u8>> {
    let item = cx.read_from_clipboard()?;
    item.entries().iter().find_map(|entry| match entry {
        ClipboardEntry::Image(image) => Some(image.bytes.clone()),
        _ => None,
    })
}

fn size_of(png: &[u8]) -> (u32, u32) {
    image::load_from_memory(png).unwrap().dimensions()
}

fn copied_size(cx: &TestAppContext) -> Option<(u32, u32)> {
    copied(cx).map(|png| size_of(&png))
}

fn library_errors(cx: &TestAppContext) -> Vec<SharedString> {
    cx.read(|cx| AppState::model(cx).read(cx).errors().to_vec())
}

/// Ab jetzt scheitert jedes Speichern von „a“, bis die Datei wieder weg ist.
fn block_saving(cx: &mut TestAppContext) -> PathBuf {
    let path = entry("a", cx).dir.join(EDITS_FILE);
    fs::write(&path, "{").unwrap();
    path
}

fn has_drag(cx: &TestAppContext) -> bool {
    cx.read(|cx| cx.has_active_drag())
}

impl Bench {
    fn messages(&self) -> Vec<String> {
        self.editor.read_with(&self.window, |editor, _| {
            editor.messages.iter().map(|m| m.to_string()).collect()
        })
    }

    fn is_grip_free(&self) -> bool {
        self.editor
            .read_with(&self.window, |editor, cx| editor.is_grip_free(cx))
    }

    fn press_grip(&mut self) -> Point<Pixels> {
        let grip = self.window.debug_bounds("grip").unwrap().center();
        self.window
            .simulate_mouse_down(grip, LEFT, Modifiers::none());
        grip
    }

    /// Drückt den Griff und zieht ein Stück, ohne loszulassen.
    fn pull_grip(&mut self) {
        let grip = self.press_grip();
        let to = grip + point(px(-20.), px(10.));
        self.window.simulate_mouse_move(to, LEFT, Modifiers::none());
    }

    fn let_go(&mut self) {
        let beside = point(px(5.), px(5.));
        self.window
            .simulate_mouse_up(beside, LEFT, Modifiers::none());
        self.window.run_until_parked();
    }

    /// Was beim Verlassen des Fensters an macOS ginge.
    fn handed_over(&mut self) -> Option<PathBuf> {
        let payload = self
            .editor
            .update_in(&mut self.window, |editor, window, cx| {
                handout::drag_payload(editor, window, cx)
            })?;
        let ExternalDragPayload::Files(files) = payload;
        assert_eq!(files.entries().len(), 1);
        Some(files.entries()[0].0.clone())
    }

    /// Öffnet den Rahmen und zieht ihn auf 100 × 80 Pixel auf.
    fn open_frame(&mut self) {
        self.keys("c");
        self.drag((100., 50.), (200., 130.));
    }
}

fn open_library(cx: &mut TestAppContext) -> VisualTestContext {
    let before = cx.windows();
    cx.update(AppState::show_library);
    cx.run_until_parked();
    let is_new = |window: &AnyWindowHandle| !before.contains(window);
    let window = cx.windows().into_iter().find(is_new).unwrap();
    VisualTestContext::from_window(window, cx)
}

// ---- Kopieren

#[gpui::test]
fn copying_takes_over_the_open_text_and_frame(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.start_text((110., 90.), "Ä");
    bench.keys("cmd-c");
    assert_eq!(copied(cx), None, "beim Tippen gilt die Taste dem Text");
    bench.press("copy");
    assert_eq!(copied_size(cx), Some((400, 300)));
    assert_eq!((bench.typed(), bench.saved().len()), (None, 1));

    bench.open_frame();
    bench.keys("cmd-c");
    assert_eq!(copied_size(cx), Some((100, 80)));
    assert_eq!((bench.state().0, bench.saved().len()), (Tool::Select, 1));
    let entry = entry("a", cx);
    assert_eq!(copied(cx), Some(fs::read(entry.shown_path()).unwrap()));
    // Der Text ist auf dem ausgeschnittenen Bild zu sehen.
    let image = image::open(entry.shown_path()).unwrap().into_rgba8();
    assert!(
        image
            .pixels()
            .any(|pixel| *pixel != Rgba([10, 20, 30, 255]))
    );
    assert_eq!(bench.messages(), [""; 0]);
}

#[gpui::test]
fn copying_ignores_the_selected_object(cx: &mut TestAppContext) {
    let mut bench = bench(vec![frame(50., 50., 100., 60.)], cx);
    bench.click((80., 50.));
    assert_eq!(bench.state().1, Some(0));
    bench.keys("cmd-c");
    assert_eq!(copied_size(cx), Some((400, 300)));
    assert_eq!(bench.state().1, Some(0));
}

#[gpui::test]
fn nothing_is_copied_during_a_drag(cx: &mut TestAppContext) {
    let start = vec![frame(50., 50., 100., 60.)];
    let mut bench = bench(start.clone(), cx);
    bench.down((80., 50.));
    bench.drag_to((120., 50.), Modifiers::none());
    bench.keys("cmd-c");
    cx.run_until_parked();
    assert_eq!((copied(cx), bench.saved()), (None, start));
    bench.up((120., 50.), Modifiers::none());
    bench.keys("cmd-c");
    assert_eq!(copied_size(cx), Some((400, 300)));
    assert_eq!(bench.saved(), [frame(90., 50., 100., 60.)]);
}

#[gpui::test]
fn copy_after_a_failed_save_keeps_the_clipboard_and_says_why(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.keys("cmd-c");
    let before = copied(cx);
    let path = block_saving(cx);
    bench.open_frame();
    bench.keys("cmd-c");
    assert_eq!(copied(cx), before);
    let refused = format!("Kopieren fehlgeschlagen: {UNSAVED}");
    assert_eq!(bench.messages(), std::slice::from_ref(&refused));
    assert!(bench.error().is_some());
    assert_eq!(library_errors(cx), [""; 0], "steht schon im Editor");
    assert!(bench.window.debug_bounds("messages").is_some());
    assert!(bench.window.debug_bounds("edits-error").is_some());

    // Dieselbe Meldung steht nicht zweimal da.
    bench.press("copy");
    assert_eq!((copied(cx), bench.messages()), (before, vec![refused]));
    bench.press("hide-messages");
    assert!(bench.window.debug_bounds("messages").is_none());

    fs::remove_file(path).unwrap();
    bench.keys("c");
    bench.drag((100., 50.), (150., 100.));
    bench.press("copy");
    // Gezogen hat die linke obere Ecke.
    assert_eq!(copied_size(cx), Some((50, 30)));
    assert_eq!(bench.messages(), [""; 0]);
}

#[gpui::test]
fn change_refused_while_quitting_is_not_copied(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.open_frame();
    let jobs = cx.read(|cx| AppState::model(cx).read(cx).jobs().clone());
    jobs.close();
    bench.keys("cmd-c");
    assert_eq!(copied(cx), None);
    assert!(bench.window.debug_bounds("edits-error").is_some());
    jobs.reopen();
    bench.keys("cmd-c");
    assert_eq!(copied(cx), None);
    assert_eq!(bench.messages().len(), 1);
}

/// Das frühere Kopieren wartet noch auf das Speichern.
#[gpui::test]
fn last_copy_wins_across_editor_and_library(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    let mut library = open_library(cx);
    let store = bench.library.store.clone();
    let wait = |name: &str, cx: &mut TestAppContext| store.announce(&entry(name, cx).id);

    // Die Library zeigt das neueste zuerst, hier „b“.
    let waiting = wait("a", cx);
    bench.keys("cmd-c");
    library.simulate_keystrokes("right cmd-c");
    assert_eq!(copied_size(cx), Some((40, 30)));
    let a = entry("a", cx);
    store.save_edits(&a, &Edits::default(), waiting).unwrap();
    cx.run_until_parked();
    assert_eq!(copied_size(cx), Some((40, 30)));

    let waiting = wait("b", cx);
    library.simulate_keystrokes("cmd-c");
    bench.keys("cmd-c");
    assert_eq!(copied_size(cx), Some((400, 300)));
    let b = entry("b", cx);
    store.save_edits(&b, &Edits::default(), waiting).unwrap();
    cx.run_until_parked();
    assert_eq!(copied_size(cx), Some((400, 300)));

    // Auch kopierter Text löst ein Bild ab, das noch wartet.
    let waiting = wait("b", cx);
    library.simulate_keystrokes("cmd-c");
    bench.start_text((100., 60.), "Hallo");
    bench.keys("cmd-a cmd-c");
    store.save_edits(&b, &Edits::default(), waiting).unwrap();
    cx.run_until_parked();
    let text = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(text.as_deref(), Some("Hallo"));
}

#[gpui::test]
fn dropped_crop_is_reported_in_editor_and_library(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    save("a", crop(300, 200, 50, 50), cx);
    cx.run_until_parked();
    RgbaImage::new(100, 90)
        .save(entry("a", cx).original_path())
        .unwrap();
    bench.keys("cmd-c");
    assert_eq!(copied_size(cx), Some((100, 90)));
    assert_eq!(bench.messages(), [crop_dropped("a")]);
    assert_eq!(library_errors(cx), [crop_dropped("a")]);
}

/// Der Grund kommt erst, wenn der Editor schon zu ist.
#[gpui::test]
fn failure_after_closing_shows_up_in_the_library(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    let _library = open_library(cx);
    let waiting = bench.library.store.announce(&entry("a", cx).id);
    bench.keys("cmd-c");
    bench.keys("cmd-w");
    assert_eq!(cx.windows().len(), 1);
    drop(waiting);
    cx.run_until_parked();
    let errors = library_errors(cx);
    assert_eq!(errors.len(), 1);
    assert!(errors[0].starts_with("Kopieren fehlgeschlagen"));
}

/// Die Library hat diese Meldung schon.
#[gpui::test]
fn dropped_crop_is_not_reported_twice_on_closing(cx: &mut TestAppContext) {
    let bench = bench(vec![], cx);
    cx.update(|cx| AppState::report(crop_dropped("a"), cx));
    bench.editor.update(cx, |editor, cx| {
        editor.show_message(crop_dropped("a").into(), cx);
    });
    delete("a", cx);
    cx.run_until_parked();
    assert_library_shows(&[&crop_dropped("a")], 0, &bench, cx);
}

/// Das Fenster wartet auf das Speichern und schließt sich gleich danach.
#[gpui::test]
fn message_just_before_closing_moves_to_the_library(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    let _library = open_library(cx);
    save("a", crop(0, 0, 12, 12), cx);
    assert!(!bench.window.simulate_close());
    bench.editor.update(cx, |editor, cx| {
        editor.show_message("Hinweis".into(), cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    assert_eq!(library_errors(cx), ["Hinweis"]);
}

// ---- Aus der Library, bei offener Eingabe im Editor

fn drag_cell(cell: &'static str, library: &mut VisualTestContext) {
    let from = library.debug_bounds(cell).unwrap().center();
    library.simulate_mouse_down(from, LEFT, Modifiers::none());
    let to = from + point(px(20.), px(5.));
    library.simulate_mouse_move(to, LEFT, Modifiers::none());
    library.run_until_parked();
}

fn select_cell(cell: &'static str, modifiers: Modifiers, library: &mut VisualTestContext) {
    let at = library.debug_bounds(cell).unwrap().center();
    library.simulate_click(at, modifiers);
}

/// Die Ziehdatei dieser Aufnahme.
fn drag_file(name: &str, cx: &mut TestAppContext) -> Vec<u8> {
    let id = entry(name, cx).id;
    let cache = cx.read(|cx| AppState::cache_dir(cx).to_path_buf());
    fs::read(cache.join("drag").join(id).join(format!("{name}.png"))).unwrap()
}

/// Gibt „a“ aus der Library weiter und liefert die Bytes.
fn pass_on_from_library(
    by_drag: bool,
    library: &mut VisualTestContext,
    cx: &mut TestAppContext,
) -> Vec<u8> {
    if by_drag {
        drag_cell("cell-a", library);
        assert!(has_drag(cx));
        drag_file("a", cx)
    } else {
        select_cell("cell-a", Modifiers::none(), library);
        library.simulate_keystrokes("cmd-c");
        copied(cx).unwrap()
    }
}

#[gpui::test]
fn library_takes_over_the_open_frame(cx: &mut TestAppContext) {
    for by_drag in [false, true] {
        let mut bench = bench(vec![], cx);
        let mut library = open_library(cx);
        bench.open_frame();
        let png = pass_on_from_library(by_drag, &mut library, cx);
        assert_eq!(size_of(&png), (100, 80));
        let crop = entry("a", cx).edits.unwrap().crop;
        assert_eq!(crop, Some(pixel_rect(100, 50, 100, 80)));
        assert_eq!((bench.state().0, bench.has_steps()), (Tool::Select, true));
        assert_eq!(library_errors(cx), [""; 0]);
        end_round(&mut library, cx);
    }
}

#[gpui::test]
fn library_takes_over_the_open_text(cx: &mut TestAppContext) {
    for by_drag in [false, true] {
        let mut bench = bench(vec![], cx);
        let mut library = open_library(cx);
        bench.start_text((110., 90.), "Ä");
        let png = pass_on_from_library(by_drag, &mut library, cx);
        let image = image::load_from_memory(&png).unwrap().into_rgba8();
        assert!(image.pixels().any(|p| *p != Rgba([10, 20, 30, 255])));
        assert_eq!((bench.typed(), bench.saved().len()), (None, 1));
        end_round(&mut library, cx);
    }
}

/// Der Rahmen wird gerade noch aufgezogen.
#[gpui::test]
fn library_ends_a_running_drag_in_the_editor(cx: &mut TestAppContext) {
    for by_drag in [false, true] {
        let mut bench = bench(vec![], cx);
        let mut library = open_library(cx);
        bench.keys("c");
        bench.down((100., 50.));
        bench.drag_to((200., 130.), Modifiers::none());
        let png = pass_on_from_library(by_drag, &mut library, cx);
        assert_eq!(size_of(&png), (100, 80));
        end_round(&mut library, cx);
    }
}

#[gpui::test]
fn untouched_frame_is_no_step_for_the_library(cx: &mut TestAppContext) {
    for by_drag in [false, true] {
        let mut bench = bench(vec![], cx);
        let mut library = open_library(cx);
        bench.keys("c");
        let png = pass_on_from_library(by_drag, &mut library, cx);
        assert_eq!(size_of(&png), (400, 300));
        assert_eq!(entry("a", cx).edits, None);
        // Wie beim Weitergeben aus dem Editor endet das Zuschneiden trotzdem.
        assert_eq!((bench.state().0, bench.has_steps()), (Tool::Select, false));
        end_round(&mut library, cx);
    }
}

#[gpui::test]
fn library_ends_input_only_for_what_it_passes_on(cx: &mut TestAppContext) {
    // Kopiert wird nur das erste ausgewählte, hier „b“.
    let mut first = bench(vec![], cx);
    let mut library = open_library(cx);
    first.open_frame();
    select_cell("cell-b", Modifiers::none(), &mut library);
    select_cell("cell-a", Modifiers::command(), &mut library);
    library.simulate_keystrokes("cmd-c");
    assert_eq!(copied_size(cx), Some((40, 30)));
    assert_eq!(first.state().0, Tool::Crop);
    assert_eq!(entry("a", cx).edits, None);

    drag_cell("cell-b", &mut library);
    assert!(has_drag(cx));
    assert_eq!(size_of(&drag_file("a", cx)), (100, 80));
    assert_eq!(size_of(&drag_file("b", cx)), (40, 30));
    assert_eq!(first.state().0, Tool::Select);
    assert_eq!(library_errors(cx), [""; 0]);
}

#[gpui::test]
fn failed_save_of_open_input_is_reported_in_the_library(cx: &mut TestAppContext) {
    for by_drag in [false, true] {
        let mut bench = bench(vec![], cx);
        let mut library = open_library(cx);
        block_saving(cx);
        bench.open_frame();
        if by_drag {
            drag_cell("cell-a", &mut library);
            assert!(!has_drag(cx));
        } else {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string("vorher".into()));
            select_cell("cell-a", Modifiers::none(), &mut library);
            library.simulate_keystrokes("cmd-c");
            assert_eq!(copied(cx), None);
        }
        let errors = library_errors(cx);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].ends_with(UNSAVED), "{errors:?}");
        assert!(bench.error().is_some());
        end_round(&mut library, cx);
    }
}

/// Lässt los und schließt alles, sonst reichte es in die nächste Runde hinein.
fn end_round(library: &mut VisualTestContext, cx: &mut TestAppContext) {
    library.simulate_mouse_up(point(px(5.), px(5.)), LEFT, Modifiers::none());
    close_all(cx);
}

// ---- Meldungen nach dem letzten Fenster

/// Offen ist nur die Library, sie zeigt diese Meldungen, und die App ist `exits` mal
/// zu Ende gegangen.
#[track_caller]
fn assert_library_shows(messages: &[&str], exits: usize, bench: &Bench, cx: &mut TestAppContext) {
    assert_eq!(library_errors(cx), messages);
    assert_eq!(bench.library.exits.get(), exits);
    assert_eq!((cx.windows().len(), editors(cx).len()), (1, 0));
}

/// Schließt das einzige Fenster, das danach auch zu bleibt.
#[track_caller]
fn close_library(cx: &mut TestAppContext) {
    let window = cx.windows()[0];
    window
        .update(cx, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
}

/// Das Ende der App ist im Test nur gezählt, ihre Fenster bleiben sonst stehen.
fn close_all(cx: &mut TestAppContext) {
    for window in cx.windows() {
        window
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
    }
    cx.run_until_parked();
}

fn activate_hotkey(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let hotkey = Some("cmd+KeyY".to_string());
        AppState::change_settings(Duration::ZERO, |s| s.hotkey_region = hotkey, cx);
        AppState::suspend_hotkeys(cx);
        AppState::resume_hotkeys(cx);
    });
    cx.run_until_parked();
}

/// Der Zuschnitt passt nicht mehr, und jede Ausgabe wartet noch auf das Ticket.
fn lose_the_crop(bench: &Bench, cx: &mut TestAppContext) -> Ticket {
    save("a", crop(300, 200, 50, 50), cx);
    cx.run_until_parked();
    let a = entry("a", cx);
    RgbaImage::new(100, 90).save(a.original_path()).unwrap();
    bench.library.store.announce(&a.id)
}

fn finish_saving(waiting: Ticket, bench: &Bench, cx: &mut TestAppContext) {
    let a = entry("a", cx);
    let edits = a.edits.clone().unwrap();
    bench.library.store.save_edits(&a, &edits, waiting).unwrap();
    cx.run_until_parked();
}

/// Kopiert oder zieht, während die Ausgabe noch wartet.
fn pass_on(by_drag: bool, bench: &mut Bench) {
    if by_drag {
        bench.pull_grip();
    } else {
        bench.keys("cmd-c");
    }
}

fn unsaved(by_drag: bool) -> String {
    let err = OutputError::Unsaved(None);
    if by_drag {
        drag_failed("a", &err)
    } else {
        copy_failed(&err)
    }
}

/// Jede Verbindung aus Kopieren oder Ziehen, ohne und mit Hotkey.
const CASES: [(bool, bool); 4] = [(false, false), (false, true), (true, false), (true, true)];

#[gpui::test]
fn dropped_crop_after_the_last_editor_opens_the_library(cx: &mut TestAppContext) {
    for (by_drag, hotkey) in CASES {
        let mut bench = bench(vec![], cx);
        if hotkey {
            activate_hotkey(cx);
        }
        // Der Griff muss vorher frei sein, sein Ziehen wartet erst danach.
        let waiting = lose_the_crop(&bench, cx);
        pass_on(by_drag, &mut bench);
        bench.keys("cmd-w");
        assert_eq!((cx.windows().len(), bench.library.exits.get()), (0, 0));
        finish_saving(waiting, &bench, cx);
        let reason = crop_dropped("a");
        // Ohne Hotkey wollte die App schon enden.
        let all = [reason.as_str(), &quit_after_failure()];
        let shown = if hotkey { &all[..1] } else { &all[..] };
        assert_library_shows(shown, 0, &bench, cx);
        close_library(cx);
        assert_eq!(bench.library.exits.get(), usize::from(!hotkey));
    }
}

#[gpui::test]
fn failure_after_the_last_editor_opens_the_library(cx: &mut TestAppContext) {
    for (by_drag, hotkey) in CASES {
        let mut bench = bench(vec![], cx);
        if hotkey {
            activate_hotkey(cx);
        }
        let waiting = bench.library.store.announce(&entry("a", cx).id);
        pass_on(by_drag, &mut bench);
        bench.keys("cmd-w");
        drop(waiting);
        cx.run_until_parked();
        let reason = unsaved(by_drag);
        // Ohne Hotkey wollte die App schon enden.
        let all = [reason.as_str(), &quit_after_failure()];
        let shown = if hotkey { &all[..1] } else { &all[..] };
        assert_library_shows(shown, 0, &bench, cx);
        close_library(cx);
        assert_eq!(bench.library.exits.get(), usize::from(!hotkey));
    }
}

#[gpui::test]
fn message_of_the_last_closing_editor_opens_the_library(cx: &mut TestAppContext) {
    for hotkey in [false, true] {
        let mut bench = bench(vec![], cx);
        if hotkey {
            activate_hotkey(cx);
        }
        save("a", crop(0, 0, 12, 12), cx);
        assert!(!bench.window.simulate_close());
        bench.editor.update(cx, |editor, cx| {
            editor.show_message("Hinweis".into(), cx);
        });
        cx.run_until_parked();
        assert_library_shows(&["Hinweis"], 0, &bench, cx);
        close_library(cx);
        assert_eq!(bench.library.exits.get(), usize::from(!hotkey));
    }
}

/// Beendet wird, während das Weitergeben aus einem schon geschlossenen Editor wartet.
#[gpui::test]
fn quitting_stays_open_once_for_a_message_of_a_closed_editor(cx: &mut TestAppContext) {
    for (by_drag, fails) in CASES {
        let mut bench = bench(vec![], cx);
        activate_hotkey(cx);
        let waiting = lose_the_crop(&bench, cx);
        pass_on(by_drag, &mut bench);
        bench.keys("cmd-w");
        quit(cx);
        assert_eq!(bench.library.exits.get(), 0, "die Ausgabe wartet noch");
        let reason = if fails {
            drop(waiting);
            cx.run_until_parked();
            unsaved(by_drag)
        } else {
            finish_saving(waiting, &bench, cx);
            crop_dropped("a")
        };
        assert_library_shows(&[&reason, &quit_after_failure()], 0, &bench, cx);
        quit(cx);
        assert_eq!(bench.library.exits.get(), 1);
        close_all(cx);
    }
}

/// Der Editor ist noch offen, liegt aber vielleicht hinter der Library.
#[gpui::test]
fn quitting_names_the_reason_in_library_and_editor(cx: &mut TestAppContext) {
    for (by_drag, fails) in CASES {
        let mut bench = bench(vec![], cx);
        let waiting = lose_the_crop(&bench, cx);
        pass_on(by_drag, &mut bench);
        quit(cx);
        let reason = if fails {
            drop(waiting);
            cx.run_until_parked();
            unsaved(by_drag)
        } else {
            finish_saving(waiting, &bench, cx);
            crop_dropped("a")
        };
        assert_eq!(bench.messages(), [reason.as_str()]);
        assert_eq!(library_errors(cx), [reason.as_str(), &quit_after_failure()]);
        assert_eq!((cx.windows().len(), bench.library.exits.get()), (2, 0));
        quit(cx);
        assert_eq!(bench.library.exits.get(), 1);
        // Ein Ziehen liefe sonst in die nächste Runde hinein.
        bench.let_go();
        close_all(cx);
    }
}

// ---- Griff

#[gpui::test]
fn grip_is_free_once_the_file_is_there(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    assert!(bench.is_grip_free());
    let waiting = bench.library.store.announce(&entry("a", cx).id);
    save("b", crop(0, 0, 12, 12), cx);
    cx.run_until_parked();
    assert!(
        bench.is_grip_free(),
        "eine andere Aufnahme ändert daran nichts"
    );
    drop(waiting);

    save("a", crop(0, 0, 120, 110), cx);
    assert!(!bench.is_grip_free(), "noch nicht gespeichert");
    bench.pull_grip();
    assert!(bench.is_grip_free(), "inzwischen schon");
    assert!(!has_drag(cx), "beim Drücken war er gesperrt");
    bench.let_go();

    // Gespeichert, aber die Datei fehlt noch: Ihre Ausgabe wartet auf dieses Ticket.
    save("a", crop(0, 0, 130, 110), cx);
    let waiting = bench.library.store.announce(&entry("a", cx).id);
    cx.run_until_parked();
    assert_eq!(entry("a", cx).edits, Some(crop(0, 0, 130, 110)));
    assert!(!bench.is_grip_free());
    bench.pull_grip();
    assert!(!has_drag(cx));
    bench.let_go();
    let a = entry("a", cx);
    let edits = crop(0, 0, 130, 110);
    bench.library.store.save_edits(&a, &edits, waiting).unwrap();
    cx.run_until_parked();
    assert!(bench.is_grip_free());
}

#[gpui::test]
fn dragged_file_has_name_and_content_of_the_edited_image(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    save("a", crop(0, 0, 120, 110), cx);
    cx.run_until_parked();
    let id = entry("a", cx).id;
    cx.update(|cx| AppState::model(cx).update(cx, |model, cx| model.rename(&id, "Ärger/1", cx)))
        .unwrap();
    cx.run_until_parked();
    assert!(bench.is_grip_free());
    bench.pull_grip();
    assert!(has_drag(cx));
    let file = bench.handed_over().unwrap();
    assert_eq!(file.file_name().unwrap(), "Ärger-1.png");
    let edited = fs::read(entry("Ärger/1", cx).shown_path()).unwrap();
    assert_eq!(fs::read(&file).unwrap(), edited);
    assert_eq!(size_of(&edited), (120, 110));
    bench.let_go();
    assert!(!has_drag(cx));
    assert_eq!(bench.messages(), [""; 0]);
}

#[gpui::test]
fn pressing_the_grip_takes_over_what_is_open(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.start_text((110., 90.), "a");
    bench.press_grip();
    bench.let_go();
    assert_eq!((bench.typed(), bench.saved().len()), (None, 1));
    assert!(!has_drag(cx));

    // In einem Zug: drücken, ziehen, hinaus.
    bench.open_frame();
    bench.pull_grip();
    assert!(has_drag(cx));
    let file = bench.handed_over().unwrap();
    assert_eq!(size_of(&fs::read(file).unwrap()), (100, 80));
    assert_eq!(bench.saved().len(), 1);
    bench.let_go();
    assert!(bench.is_grip_free());
}

/// Der Griff war beim Drücken frei, das Übernommene wird beim Ziehen noch gespeichert.
#[gpui::test]
fn drag_waits_for_what_the_press_took_over(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.open_frame();
    let grip = bench.window.debug_bounds("grip").unwrap().center();
    let model = bench.editor.read_with(cx, |editor, _| editor.model.clone());
    let id = entry("a", cx).id;
    // Beides, bevor das Speichern an die Reihe kommt.
    bench.window.update(|window, cx| {
        let down = MouseDownEvent {
            position: grip,
            button: LEFT,
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        };
        window.dispatch_event(down.to_platform_input(), cx);
        window.draw(cx).clear(cx);
        assert!(model.read(cx).edits_pending(&id));
        let moved = gpui::MouseMoveEvent {
            position: grip + point(px(-20.), px(10.)),
            pressed_button: Some(LEFT),
            modifiers: Modifiers::none(),
        };
        window.dispatch_event(moved.to_platform_input(), cx);
        assert!(model.read(cx).edits_pending(&id));
        assert!(cx.has_active_drag());
    });
    cx.run_until_parked();
    let file = bench.handed_over().unwrap();
    assert_eq!(size_of(&fs::read(file).unwrap()), (100, 80));
}

#[gpui::test]
fn failed_save_drags_nothing_and_says_why(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    block_saving(cx);
    bench.open_frame();
    bench.pull_grip();
    assert!(!has_drag(cx));
    assert!(bench.error().is_some());
    assert_eq!(library_errors(cx), [""; 0]);
    bench.let_go();

    // Danach ist er gesperrt. Ein Druck zeigt, warum.
    bench.press("hide-error");
    assert!(bench.window.debug_bounds("edits-error").is_none());
    bench.pull_grip();
    assert!(!has_drag(cx));
    assert!(bench.window.debug_bounds("edits-error").is_some());
    bench.let_go();
}

/// Ohne Ziehdatei bleibt der Griff gesperrt, und der nächste Druck versucht es neu.
#[gpui::test]
fn missing_file_is_explained_and_tried_again(cx: &mut TestAppContext) {
    let library = start(&[("a", 400, 300)], cx);
    let cache = cx.read(|cx| AppState::cache_dir(cx).to_path_buf());
    let drag = cache.join("drag");
    fs::create_dir_all(&cache).unwrap();
    if drag.exists() {
        fs::remove_dir_all(&drag).unwrap();
    }
    fs::write(&drag, "im Weg").unwrap();
    let (editor, window) = open("a", cx);
    let mut bench = Bench {
        library,
        editor,
        window,
    };
    assert!(!bench.is_grip_free());
    assert_eq!(bench.messages(), [""; 0], "noch wollte niemand ziehen");
    bench.pull_grip();
    bench.let_go();
    assert!(!has_drag(cx));
    let messages = bench.messages();
    assert_eq!(messages.len(), 1);
    assert!(messages[0].starts_with("Herausziehen von „a“ fehlgeschlagen: "));

    fs::remove_file(&drag).unwrap();
    bench.pull_grip();
    bench.let_go();
    assert!(bench.is_grip_free());
    bench.pull_grip();
    assert!(has_drag(cx));
    assert!(bench.handed_over().is_some());
}

/// Die andere App liest die Datei vielleicht erst beim Hochladen.
#[gpui::test]
fn file_handed_to_another_app_stays_as_it_is(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.pull_grip();
    let file = bench.handed_over().unwrap();
    bench.let_go();
    let before = fs::read(&file).unwrap();
    save("a", crop(0, 0, 120, 110), cx);
    cx.run_until_parked();
    assert_eq!(fs::read(&file).unwrap(), before);
    assert!(bench.is_grip_free());
    bench.pull_grip();
    let file = bench.handed_over().unwrap();
    assert_eq!(size_of(&fs::read(file).unwrap()), (120, 110));
}

/// Die Vorbereitung im Voraus räumt Dateien mit altem Namen weg. Eine überholte darf
/// dabei nicht die treffen, die gerade eine andere App bekommt.
#[gpui::test(iterations = 30)]
fn outdated_preparation_leaves_the_dragged_file_alone(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    let a = entry("a", cx);
    let waiting = bench.library.store.announce(&a.id);
    for name in ["b", "c"] {
        cx.update(|cx| AppState::model(cx).update(cx, |model, cx| model.rename(&a.id, name, cx)))
            .unwrap();
        cx.run_until_parked();
    }
    let running = Rc::new(());
    let c = cx.read(|cx| AppState::model(cx).read(cx).entry(&a.id).cloned());
    bench
        .editor
        .update_in(&mut bench.window, |editor, window, cx| {
            let running = Rc::downgrade(&running);
            handout::begin_drag(editor, vec![c.unwrap()], running, window, cx);
        });
    let edits = Edits::default();
    bench.library.store.save_edits(&a, &edits, waiting).unwrap();
    cx.run_until_parked();
    let file = bench.handed_over().unwrap();
    assert_eq!(file.file_name().unwrap(), "c.png");
    assert!(file.exists());
}

/// Auch ein älteres Ziehen, das noch wartet, räumt dem neueren nichts weg.
#[gpui::test(iterations = 30)]
fn outdated_drag_leaves_the_file_of_the_newer_one_alone(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    let id = entry("a", cx).id;
    let waiting = bench.library.store.announce(&id);
    // Lebt, bis das nächste Ziehen beginnt.
    let mut running = Rc::new(());
    for name in ["b", "c"] {
        cx.update(|cx| AppState::model(cx).update(cx, |model, cx| model.rename(&id, name, cx)))
            .unwrap();
        cx.run_until_parked();
        running = Rc::new(());
        let entry = cx.read(|cx| AppState::model(cx).read(cx).entry(&id).cloned());
        let dragged = Rc::downgrade(&running);
        bench
            .editor
            .update_in(&mut bench.window, |editor, window, cx| {
                handout::begin_drag(editor, vec![entry.unwrap()], dragged, window, cx);
            });
    }
    let a = cx.read(|cx| AppState::model(cx).read(cx).entry(&id).cloned());
    let edits = Edits::default();
    let store = &bench.library.store;
    store.save_edits(&a.unwrap(), &edits, waiting).unwrap();
    cx.run_until_parked();
    let file = bench.handed_over().unwrap();
    assert_eq!(file.file_name().unwrap(), "c.png");
    assert!(file.exists());
    drop(running);
}

/// Wie die Library: Gültig ist, was beim Ziehen auf der Platte steht.
#[gpui::test]
fn drag_notices_an_original_changed_by_another_app(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    assert!(bench.is_grip_free());
    RgbaImage::new(70, 60)
        .save(entry("a", cx).original_path())
        .unwrap();
    bench.pull_grip();
    let file = bench.handed_over().unwrap();
    assert_eq!(size_of(&fs::read(file).unwrap()), (70, 60));
}

#[gpui::test]
fn closing_the_editor_ends_only_its_own_drag(cx: &mut TestAppContext) {
    for how in ["cmd-w", "knopf", "gelöscht"] {
        let mut bench = bench(vec![], cx);
        bench.pull_grip();
        assert!(has_drag(cx));
        match how {
            "cmd-w" => bench.keys("cmd-w"),
            "knopf" => assert!(bench.window.simulate_close()),
            _ => delete("a", cx),
        }
        cx.run_until_parked();
        assert!(!has_drag(cx), "{how}");
        if how == "knopf" {
            bench.window.update(|window, _| window.remove_window());
        }
    }

    let mut bench = bench(vec![], cx);
    let mut library = open_library(cx);
    let cell = library.debug_bounds("cell-b").unwrap().center();
    library.simulate_mouse_down(cell, LEFT, Modifiers::none());
    let to = cell + point(px(20.), px(5.));
    library.simulate_mouse_move(to, LEFT, Modifiers::none());
    assert!(has_drag(cx));
    bench.keys("cmd-w");
    assert!(has_drag(cx));
}

#[gpui::test]
fn failed_drag_after_closing_shows_up_in_the_library(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    let _library = open_library(cx);
    let waiting = bench.library.store.announce(&entry("a", cx).id);
    bench.pull_grip();
    assert!(has_drag(cx));
    bench.keys("cmd-w");
    drop(waiting);
    cx.run_until_parked();
    let unsaved = drag_failed("a", &OutputError::Unsaved(None));
    assert_eq!(library_errors(cx), [unsaved]);
}

// ---- Animation

impl Bench {
    /// Lässt die Uhr weiterlaufen und zeichnet neu.
    fn wait(&mut self, ms: u64) {
        let window = &mut self.window;
        window.executor().advance_clock(Duration::from_millis(ms));
        window.run_until_parked();
        window.update(|window, _| window.refresh());
        window.run_until_parked();
    }

    fn bounds(&mut self, selector: &'static str) -> Option<Bounds<Pixels>> {
        self.window.debug_bounds(selector)
    }
}

#[gpui::test]
fn a_copy_flies_from_the_picture_to_the_button(cx: &mut TestAppContext) {
    copy_flies(cx);
}

#[gpui::test]
fn a_copy_flies_to_the_button_in_english(cx: &mut TestAppContext) {
    with_language(Language::English, || copy_flies(cx));
}

fn copy_flies(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    let button = bench.bounds("copy").expect("copy");
    bench.keys("cmd-c");
    cx.run_until_parked();
    bench.wait(180);
    let middle = bench.place((200., 150.));
    let sheet = bench.bounds("flight-0").expect("flight-0");
    assert!((sheet.center() - middle).magnitude() < 1., "{sheet:?}");
    assert!((sheet.size.width - px(180.)).abs() < px(1.), "{sheet:?}");
    bench.wait(345);
    let sheet = bench.bounds("flight-0").expect("flight-0");
    assert!(button.contains(&sheet.center()));
    assert!(bench.bounds("copy-check").is_none());
    bench.wait(35);
    assert!(bench.bounds("flight-0").is_none());
    let check = bench.bounds("copy-check").expect("copy-check");
    assert!((check.center() - button.center()).magnitude() < 1.);
    assert_eq!(bench.bounds("copy"), Some(button));
    bench.wait(1240);
    assert!(bench.bounds("copy-check").is_none());
    assert_eq!(bench.bounds("copy"), Some(button));
}

#[gpui::test]
fn the_flying_picture_shows_the_edited_state(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.open_frame();
    bench.keys("cmd-c");
    cx.run_until_parked();
    bench.wait(0);
    let size = bench.bounds("flight-0").expect("flight-0").size;
    // Der Zuschnitt ist 100 × 80, das Original 400 × 300.
    assert!((size.width / size.height - 1.25).abs() < 0.01, "{size:?}");
}

#[gpui::test]
fn a_failed_copy_shows_nothing(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    block_saving(cx);
    bench.start_text((110., 90.), "a");
    bench.press("copy");
    cx.run_until_parked();
    bench.wait(0);
    assert_eq!(copied(cx), None);
    assert!(bench.bounds("flight-0").is_none());
    assert!(bench.bounds("copy-check").is_none());
}

#[gpui::test]
fn a_picture_grows_out_of_the_grip_and_goes_back(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    let grip = bench.bounds("grip").expect("grip");
    bench.pull_grip();
    let small = bench.bounds("drag-picture-0").expect("drag-picture-0");
    assert!((small.center() - grip.center()).magnitude() < 1.);
    assert!((small.size.width - px(22.)).abs() < px(0.1), "{small:?}");
    bench.wait(260);
    let grown = bench.bounds("drag-picture-0").expect("drag-picture-0");
    assert_eq!(grown.size.width, px(110.));
    assert_eq!(grown.left(), grip.center().x - px(20.) + px(12.));
    assert!(bench.bounds("drag-label").is_some());

    bench.let_go();
    assert!(bench.bounds("drag-picture-0").is_none());
    let start = bench.bounds("flight-0").expect("flight-0");
    assert_eq!(start.origin, point(px(17.), px(17.)));
    bench.wait(219);
    let end = bench.bounds("flight-0").expect("flight-0");
    assert!((end.center() - grip.center()).magnitude() < 2., "{end:?}");
    bench.wait(1);
    assert!(bench.bounds("flight-0").is_none());
    assert!(bench.bounds("copy-check").is_none());
}

#[gpui::test]
fn an_outdated_sheet_is_not_dragged(cx: &mut TestAppContext) {
    let mut bench = bench(vec![], cx);
    bench.open_frame();
    let grip = bench.bounds("grip").unwrap().center();
    // Beides, bevor das Speichern an die Reihe kommt.
    bench.window.update(|window, cx| {
        let down = MouseDownEvent {
            position: grip,
            button: LEFT,
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        };
        window.dispatch_event(down.to_platform_input(), cx);
        window.draw(cx).clear(cx);
        let moved = gpui::MouseMoveEvent {
            position: grip + point(px(-20.), px(10.)),
            pressed_button: Some(LEFT),
            modifiers: Modifiers::none(),
        };
        window.dispatch_event(moved.to_platform_input(), cx);
        assert!(cx.has_active_drag());
    });
    cx.run_until_parked();
    bench.wait(0);
    assert!(bench.bounds("drag-label").is_some());
    assert!(bench.bounds("drag-picture-0").is_none());
}
