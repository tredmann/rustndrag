//! App-Zustand und Library-Fenster auf der GPUI-Testplattform: keine echten
//! Fenster, keine echte Zwischenablage, Dateien nur in Temp-Ordnern.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, Local, TimeZone};
use futures::FutureExt as _;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use gpui::{
    AnyWindowHandle, KeyDownEvent, Keystroke, Modifiers, MouseButton, Pixels, Point,
    TestAppContext, VisualTestContext, Window, point, px,
};
use gpui_component::Root;
use image::RgbaImage;
use rustndrag::capture::{CaptureBackend, CaptureError, DisplayInfo, WindowInfo};
use rustndrag::edit::{Color, Edits, Object, PixelRect, Rect, Shape};
use rustndrag::geometry::RectF;
use rustndrag::hotkeys::{HotKey, HotkeyError, Hotkeys, Registrar};
use rustndrag::library::{CaptureMode, EDITS_FILE, Entry, Meta, NewEntry, Store, StoreError};
use rustndrag::settings::{AfterCapture, Settings};
use rustndrag::ui::language::{Language, set_language};
use rustndrag::ui::{AppState, Direction, EditorWindow, Job, Paths, Viewer, strings};
use tempfile::TempDir;

struct FakeBackend {
    permission: AtomicBool,
    requested: AtomicUsize,
    displays: Mutex<Vec<DisplayInfo>>,
    /// Monitore, die sich nicht aufnehmen lassen, anfangs der zweite.
    failing: Mutex<Vec<u32>>,
}

impl CaptureBackend for FakeBackend {
    fn has_permission(&self) -> bool {
        self.permission.load(Ordering::SeqCst)
    }
    fn request_permission(&self) {
        self.requested.fetch_add(1, Ordering::SeqCst);
    }
    fn displays(&self) -> Result<Vec<DisplayInfo>, CaptureError> {
        Ok(self.displays.lock().unwrap().clone())
    }
    fn display_under_cursor(&self) -> Result<u32, CaptureError> {
        Ok(self.displays.lock().unwrap()[0].id)
    }
    fn capture_display(&self, id: u32, _: bool) -> Result<RgbaImage, CaptureError> {
        if self.failing.lock().unwrap().contains(&id) {
            return Err(CaptureError::DisplayGone);
        }
        Ok(RgbaImage::new(1920, 1080))
    }
    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
        Ok(vec![WindowInfo {
            id: 7,
            frame: rect(100., 100., 200., 200.),
            app_name: "App".into(),
            title: None,
        }])
    }
    /// Das Fenster ist zwischen Auswahl und Aufnahme verschwunden.
    fn capture_window(&self, _: u32, _: bool, _: bool) -> Result<RgbaImage, CaptureError> {
        Err(CaptureError::WindowGone)
    }
}

/// Diese Tests setzen keine Hotkeys, beim System darf nie einer landen.
struct NoHotkeys;

impl Registrar for NoHotkeys {
    fn register(&mut self, hotkey: HotKey) -> Result<(), HotkeyError> {
        panic!("{hotkey} angemeldet")
    }
    fn unregister(&mut self, hotkey: HotKey) -> Result<(), HotkeyError> {
        panic!("{hotkey} abgemeldet")
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> RectF {
    RectF { x, y, w, h }
}

struct App {
    dir: TempDir,
    store: Store,
    backend: Arc<FakeBackend>,
}

/// Der Zustand ohne Fenster, mit den Einträgen `names`; der letzte ist der neueste.
fn start_with(names: &[&str], settings: Settings, cx: &mut TestAppContext) -> App {
    start_in(tempfile::tempdir().unwrap(), names, settings, cx)
}

fn start_in(dir: TempDir, names: &[&str], settings: Settings, cx: &mut TestAppContext) -> App {
    set_language(Language::German);
    let paths = Paths::resolve(Some(dir.path().into())).unwrap();
    let store = Store::open(paths.library.clone()).unwrap();
    for (index, name) in names.iter().enumerate() {
        add(&store, name, index as i64);
    }
    let display = |id: u32| DisplayInfo {
        id,
        frame: rect(1920. * f64::from(id - 1), 0., 1920., 1080.),
        scale: 1.,
    };
    let backend = Arc::new(FakeBackend {
        permission: AtomicBool::new(true),
        requested: AtomicUsize::new(0),
        displays: Mutex::new(if settings.all_displays {
            vec![display(1), display(2)]
        } else {
            vec![display(1)]
        }),
        failing: Mutex::new(vec![2]),
    });
    cx.update(|cx| {
        gpui_component::init(cx);
        let hotkeys = Hotkeys::new(Box::new(NoHotkeys));
        AppState::init(
            paths,
            Ok(store.clone()),
            settings,
            backend.clone(),
            hotkeys,
            cx,
        );
        AppState::model(cx).update(cx, |model, _| {
            // Endgültig im Temp-Ordner, nie in den echten Papierkorb.
            model.set_delete(|entry| {
                std::fs::remove_dir_all(&entry.dir).map_err(|source| StoreError::Io {
                    path: entry.dir.clone(),
                    source,
                })
            });
        });
        AppState::set_mouse_pressed(|| true, cx);
        AppState::load_library(cx);
    });
    cx.run_until_parked();
    App {
        dir,
        store,
        backend,
    }
}

fn start(names: &[&str], cx: &mut TestAppContext) -> App {
    start_with(names, Settings::default(), cx)
}

fn add(store: &Store, name: &str, secs: i64) {
    let captured_at: DateTime<Local> = Local.timestamp_opt(1_700_000_000 + secs, 0).unwrap();
    store
        .add(NewEntry {
            image: RgbaImage::new(8, 6),
            meta: Meta {
                version: 1,
                name: name.to_string(),
                captured_at,
                mode: CaptureMode::Region,
                app_name: None,
                window_title: None,
                width: 8,
                height: 6,
                scale: 1.0,
                extra: Default::default(),
            },
        })
        .unwrap();
}

fn capture(mode: CaptureMode, cx: &mut TestAppContext) {
    cx.update(|cx| AppState::start_capture(mode, cx));
    cx.run_until_parked();
}

fn open_library(cx: &mut TestAppContext) -> VisualTestContext {
    cx.update(AppState::show_library);
    cx.run_until_parked();
    VisualTestContext::from_window(only_window(cx), cx)
}

fn only_window(cx: &TestAppContext) -> AnyWindowHandle {
    let windows = cx.windows();
    assert_eq!(windows.len(), 1);
    windows[0]
}

fn visible(cx: &TestAppContext) -> Vec<String> {
    cx.read(|cx| {
        let model = AppState::model(cx);
        let model = model.read(cx);
        (0..model.visible().len())
            .map(|at| model.visible_entry(at).unwrap().meta.name.clone())
            .collect()
    })
}

fn selected(cx: &TestAppContext) -> Vec<String> {
    cx.read(|cx| {
        let model = AppState::model(cx);
        let selected = model.read(cx).selected();
        selected.iter().map(|e| e.meta.name.clone()).collect()
    })
}

fn errors(cx: &TestAppContext) -> Vec<String> {
    cx.read(|cx| {
        let model = AppState::model(cx);
        let errors = model.read(cx).errors();
        errors.iter().map(|e| e.to_string()).collect()
    })
}

fn names_on_disk(app: &App) -> Vec<String> {
    let entries = app.store.load().unwrap().entries;
    let mut names: Vec<String> = entries.into_iter().map(|e| e.meta.name).collect();
    names.sort();
    names
}

fn center(cell: &'static str, window: &mut VisualTestContext) -> Point<Pixels> {
    let bounds = window.debug_bounds(cell);
    bounds
        .unwrap_or_else(|| panic!("{cell} ist nicht zu sehen"))
        .center()
}

fn drag_region(cx: &mut TestAppContext) {
    let mut overlay = VisualTestContext::from_window(*cx.windows().last().unwrap(), cx);
    overlay.simulate_mouse_down(
        point(px(50.), px(40.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    overlay.simulate_mouse_move(
        point(px(90.), px(70.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    overlay.simulate_mouse_up(
        point(px(90.), px(70.)),
        MouseButton::Left,
        Modifiers::none(),
    );
}

#[gpui::test]
fn cancelled_selection_allows_the_next_capture(cx: &mut TestAppContext) {
    let app = start(&[], cx);
    capture(CaptureMode::Region, cx);
    // Ein zweiter Auslöser während der Auswahl wird still ignoriert.
    capture(CaptureMode::Region, cx);
    capture(CaptureMode::Screen, cx);
    let overlay = only_window(cx);
    cx.simulate_keystrokes(overlay, "escape");
    assert_eq!(cx.windows().len(), 0, "nach Esc bleibt alles zu");
    assert_eq!(errors(cx), [""; 0]);

    capture(CaptureMode::Region, cx);
    assert_eq!(cx.windows().len(), 1, "die Aufnahme läuft noch immer");
    drag_region(cx);
    assert_eq!(names_on_disk(&app), ["screenshot_1"]);
    assert_eq!(selected(cx), ["screenshot_1"]);
    // `ShowLibrary` hat das Fenster geöffnet.
    only_window(cx);
}

#[gpui::test]
fn failed_capture_is_reported_and_allows_the_next(cx: &mut TestAppContext) {
    let app = start(&[], cx);
    capture(CaptureMode::Window, cx);
    let mut overlay = VisualTestContext::from_window(only_window(cx), cx);
    overlay.simulate_click(point(px(150.), px(150.)), Modifiers::none());
    assert_eq!(
        errors(cx),
        ["Aufnahme fehlgeschlagen: Das Fenster ist nicht mehr vorhanden"]
    );
    only_window(cx);

    capture(CaptureMode::Screen, cx);
    assert_eq!(names_on_disk(&app), ["screenshot_1"]);
}

/// GPUI kennt den Monitor nicht, den das Standbild zeigt.
#[gpui::test]
fn overlay_that_cannot_open_is_reported_and_allows_the_next(cx: &mut TestAppContext) {
    let app = start(&[], cx);
    let set_display = |id| app.backend.displays.lock().unwrap()[0].id = id;
    for mode in [CaptureMode::Region, CaptureMode::Window] {
        set_display(9);
        capture(mode, cx);
        assert_eq!(
            errors(cx),
            ["Aufnahme fehlgeschlagen: Der Monitor ist nicht mehr vorhanden"]
        );
        let library = only_window(cx);
        cx.update(|cx| AppState::model(cx).update(cx, |model, cx| model.clear_errors(cx)));

        set_display(1);
        capture(mode, cx);
        assert_eq!(cx.windows().len(), 2, "die Aufnahme läuft noch immer");
        let overlay = *cx.windows().last().unwrap();
        cx.simulate_keystrokes(overlay, "escape");
        cx.run_until_parked();
        assert_eq!(cx.windows(), [library]);
        assert_eq!(errors(cx), [""; 0], "Esc ist kein Fehler");
    }
    assert_eq!(names_on_disk(&app), [""; 0]);
}

#[gpui::test]
fn staying_in_background_opens_no_window(cx: &mut TestAppContext) {
    let settings = Settings {
        after_capture: AfterCapture::StayInBackground,
        ..Settings::default()
    };
    let _app = start_with(&[], settings, cx);
    capture(CaptureMode::Screen, cx);
    assert_eq!(selected(cx), ["screenshot_1"]);
    assert_eq!(cx.windows().len(), 0);
}

/// Wie viele Editoren offen sind, und wie viele Fenster insgesamt.
fn editors_and_windows(cx: &mut TestAppContext) -> (usize, usize) {
    cx.update(|cx| {
        let windows = cx.windows();
        let is_editor = |window: &&AnyWindowHandle| {
            let root = window.downcast::<Root>().unwrap().read(cx).unwrap();
            root.view().clone().downcast::<EditorWindow>().is_ok()
        };
        (windows.iter().filter(is_editor).count(), windows.len())
    })
}

fn open_editor_after_capture(all_displays: bool) -> Settings {
    Settings {
        after_capture: AfterCapture::OpenEditor,
        all_displays,
        ..Settings::default()
    }
}

#[gpui::test]
fn a_single_capture_opens_its_editor(cx: &mut TestAppContext) {
    let _app = start_with(&["alt"], open_editor_after_capture(false), cx);
    capture(CaptureMode::Screen, cx);
    assert_eq!(selected(cx), ["screenshot_1"]);
    assert_eq!(editors_and_windows(cx), (1, 1), "ohne Library");
    capture(CaptureMode::Screen, cx);
    assert_eq!(editors_and_windows(cx), (2, 2));
    assert_eq!(errors(cx), [""; 0]);
}

#[gpui::test]
fn several_captures_at_once_open_the_library_instead(cx: &mut TestAppContext) {
    let app = start_with(&[], open_editor_after_capture(true), cx);
    app.backend.failing.lock().unwrap().clear();
    capture(CaptureMode::Screen, cx);
    assert_eq!(names_on_disk(&app), ["screenshot_1", "screenshot_2"]);
    assert_eq!(editors_and_windows(cx), (0, 1));
}

/// Auch wenn genau ein Bild gelungen ist: Der Editor läge über der Meldung.
#[gpui::test]
fn a_failing_display_does_not_stop_the_other(cx: &mut TestAppContext) {
    let gone = "Aufnahme fehlgeschlagen: Der Monitor ist nicht mehr vorhanden";
    for after_capture in [
        AfterCapture::ShowLibrary,
        AfterCapture::OpenEditor,
        AfterCapture::StayInBackground,
    ] {
        for failing in [1, 2] {
            let mut cx = cx.new_app();
            let cx = &mut cx;
            let settings = Settings {
                after_capture,
                ..open_editor_after_capture(true)
            };
            let app = start_with(&["alt"], settings, cx);
            *app.backend.failing.lock().unwrap() = vec![failing];
            capture(CaptureMode::Screen, cx);
            let case = format!("{after_capture:?}, Monitor {failing}");
            assert_eq!(names_on_disk(&app), ["alt", "screenshot_1"], "{case}");
            assert_eq!(selected(cx), ["screenshot_1"], "{case}");
            assert_eq!(errors(cx), [gone], "{case}");
            assert_eq!(editors_and_windows(cx), (0, 1), "{case}");
        }
    }
}

#[gpui::test]
fn all_displays_failing_gives_one_message(cx: &mut TestAppContext) {
    let app = start_with(&[], open_editor_after_capture(true), cx);
    *app.backend.failing.lock().unwrap() = vec![1, 2];
    capture(CaptureMode::Screen, cx);
    assert_eq!(names_on_disk(&app), [""; 0]);
    assert_eq!(errors(cx).len(), 1);
    assert_eq!(editors_and_windows(cx), (0, 1));
}

#[gpui::test]
fn cancelled_capture_opens_no_editor(cx: &mut TestAppContext) {
    let _app = start_with(&[], open_editor_after_capture(false), cx);
    capture(CaptureMode::Region, cx);
    let overlay = only_window(cx);
    cx.simulate_keystrokes(overlay, "escape");
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
}

/// Der zweite Monitor scheitert, die Aufnahme des ersten ist schon gespeichert.
#[gpui::test]
fn screens_saved_before_a_failure_are_shown(cx: &mut TestAppContext) {
    let settings = Settings {
        all_displays: true,
        ..Settings::default()
    };
    let _app = start_with(&[], settings, cx);
    capture(CaptureMode::Screen, cx);
    assert_eq!(visible(cx), ["screenshot_1"]);
    assert_eq!(
        errors(cx),
        ["Aufnahme fehlgeschlagen: Der Monitor ist nicht mehr vorhanden"]
    );
}

#[gpui::test]
fn missing_permission_explains_and_opens_the_settings(cx: &mut TestAppContext) {
    let app = start(&[], cx);
    app.backend.permission.store(false, Ordering::SeqCst);
    capture(CaptureMode::Region, cx);
    let (title, _) = cx.pending_prompt().expect("kein Hinweis");
    assert_eq!(title, strings::permission_title());
    assert_eq!(app.backend.requested.load(Ordering::SeqCst), 0);

    cx.simulate_prompt_answer(&strings::open_system_settings());
    cx.run_until_parked();
    assert_eq!(app.backend.requested.load(Ordering::SeqCst), 1);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
    );
    assert_eq!(names_on_disk(&app), [""; 0]);

    app.backend.permission.store(true, Ordering::SeqCst);
    capture(CaptureMode::Screen, cx);
    assert_eq!(names_on_disk(&app), ["screenshot_1"]);
}

#[gpui::test]
fn closed_window_opens_again(cx: &mut TestAppContext) {
    let _app = start(&["a"], cx);
    open_library(cx);
    // Schon offen: kein zweites Fenster.
    open_library(cx);
    only_window(cx)
        .update(cx, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
    capture(CaptureMode::Screen, cx);
    let window = only_window(cx);

    // Offen, aber im Hintergrund: Die nächste Aufnahme holt es nach vorn.
    let is_active = |cx: &mut TestAppContext| {
        let active = window.update(cx, |_, window, _| window.is_window_active());
        active.unwrap()
    };
    VisualTestContext::from_window(window, cx).deactivate_window();
    assert!(!is_active(cx));
    capture(CaptureMode::Screen, cx);
    only_window(cx);
    assert!(is_active(cx));
}

#[gpui::test]
fn entry_keys_do_nothing_while_the_search_has_the_focus(cx: &mut TestAppContext) {
    let app = start(&["a1", "a2"], cx);
    let mut window = open_library(cx);
    window.simulate_keystrokes("right");
    assert_eq!(selected(cx), ["a2"]);

    window.simulate_keystrokes("cmd-f");
    window.simulate_input("a");
    // Die ersten Male mit Text im Feld, dann im leeren.
    window.simulate_keystrokes("backspace backspace delete right down cmd-backspace enter");
    assert_eq!(selected(cx), ["a2"]);
    assert_eq!(names_on_disk(&app), ["a1", "a2"]);
    // Enter hat nicht ins Namensfeld gewechselt.
    window.simulate_input("a1");
    assert_eq!(visible(cx), ["a1"]);

    // Gegenprobe: Im Raster wirken dieselben Tasten.
    let cell = center("cell-a1", &mut window);
    window.simulate_click(cell, Modifiers::none());
    window.simulate_keystrokes("backspace");
    assert_eq!(names_on_disk(&app), ["a2"]);
}

#[gpui::test]
fn held_delete_key_deletes_nothing_more(cx: &mut TestAppContext) {
    let app = start(&["a", "b", "c"], cx);
    let mut window = open_library(cx);
    window.simulate_keystrokes("right");
    for is_held in [false, true, true] {
        window.simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse("backspace").unwrap(),
            is_held,
            prefer_character_input: false,
        });
    }
    assert_eq!(names_on_disk(&app), ["a", "b"]);
}

#[gpui::test]
fn enter_renames_the_selected_entry(cx: &mut TestAppContext) {
    let app = start(&["a", "b"], cx);
    let mut window = open_library(cx);
    window.simulate_keystrokes("right enter");
    window.simulate_input("Karte");
    window.simulate_keystrokes("backspace enter");
    assert_eq!(names_on_disk(&app), ["Kart", "a"]);
    // Der Fokus ist zurück im Raster.
    window.simulate_keystrokes("right");
    assert_eq!(selected(cx), ["a"]);

    // Esc verwirft.
    window.simulate_keystrokes("enter");
    window.simulate_input("nie");
    window.simulate_keystrokes("escape");
    assert_eq!(names_on_disk(&app), ["Kart", "a"]);
}

/// Der Klick auf ein anderes Bild beendet die Eingabe, die noch zum alten gehört.
#[gpui::test]
fn unfinished_name_goes_to_the_entry_it_was_typed_for(cx: &mut TestAppContext) {
    let app = start(&["a", "b"], cx);
    let mut window = open_library(cx);
    window.simulate_keystrokes("right enter");
    window.simulate_input("Karte");
    let cell = center("cell-a", &mut window);
    window.simulate_click(cell, Modifiers::none());
    assert_eq!(selected(cx), ["a"]);
    assert_eq!(names_on_disk(&app), ["Karte", "a"]);
}

#[gpui::test]
fn empty_name_is_rejected_with_a_message(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let mut window = open_library(cx);
    window.simulate_keystrokes("right enter backspace enter");
    assert_eq!(names_on_disk(&app), ["a"]);
    assert_eq!(
        errors(cx),
        ["Umbenennen fehlgeschlagen: Der Name darf nicht leer sein"]
    );
}

#[gpui::test]
fn copy_takes_the_first_selected_in_display_order(cx: &mut TestAppContext) {
    let app = start(&["a", "b", "c"], cx);
    let mut window = open_library(cx);
    window.simulate_keystrokes("cmd-a cmd-c");
    let newest = app.store.load().unwrap().entries;
    let newest = newest.iter().find(|e| e.meta.name == "c").unwrap();
    let expected = rustndrag::output::clipboard_item(&newest.original_path()).unwrap();
    assert_eq!(cx.read_from_clipboard(), Some(expected));
}

fn drag_out(cell: &'static str, window: &mut VisualTestContext) {
    let from = center(cell, window);
    let left = Modifiers::none();
    window.simulate_mouse_down(from, MouseButton::Left, left);
    window.simulate_mouse_move(from + point(px(20.), px(5.)), MouseButton::Left, left);
}

fn drag_files(app: &App) -> Vec<String> {
    let mut names = Vec::new();
    let Ok(ids) = std::fs::read_dir(app.dir.path().join(".cache/drag")) else {
        return names;
    };
    for id in ids {
        for file in std::fs::read_dir(id.unwrap().path()).unwrap() {
            names.push(file.unwrap().file_name().into_string().unwrap());
        }
    }
    names.sort();
    names
}

#[gpui::test]
fn dragging_prepares_every_selected_entry(cx: &mut TestAppContext) {
    let app = start(&["a", "b", "c"], cx);
    let mut window = open_library(cx);
    let cell = center("cell-a", &mut window);
    window.simulate_click(cell, Modifiers::none());
    let cell = center("cell-c", &mut window);
    window.simulate_click(cell, Modifiers::command());
    drag_out("cell-a", &mut window);
    assert_eq!(selected(cx), ["c", "a"]);
    assert_eq!(drag_files(&app), ["a.png", "c.png"]);
    assert!(cx.read(|cx| cx.has_active_drag()));
}

#[gpui::test]
fn dragging_an_unselected_entry_selects_it_first(cx: &mut TestAppContext) {
    let app = start(&["a", "b"], cx);
    let mut window = open_library(cx);
    let cell = center("cell-a", &mut window);
    window.simulate_click(cell, Modifiers::none());
    drag_out("cell-b", &mut window);
    assert_eq!(selected(cx), ["b"]);
    assert_eq!(drag_files(&app), ["b.png"]);
}

#[gpui::test]
fn failed_drag_file_stops_the_drag_and_is_reported(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let mut window = open_library(cx);
    let entry = app.store.load().unwrap().entries.remove(0);
    std::fs::remove_file(entry.original_path()).unwrap();
    drag_out("cell-a", &mut window);
    assert!(!cx.read(|cx| cx.has_active_drag()));
    assert_eq!(
        errors(cx),
        ["Herausziehen von „a“ fehlgeschlagen: Datei oder Ordner nicht gefunden"]
    );
}

/// Statt das Programm zu beenden, merkt sich jeder Aufruf die Namen auf der Platte.
fn watch_exit(app: &App, cx: &mut TestAppContext) -> Rc<RefCell<Vec<Vec<String>>>> {
    let exits = Rc::new(RefCell::new(Vec::new()));
    let (store, seen) = (app.store.clone(), exits.clone());
    cx.update(|cx| {
        AppState::set_exit(
            move |_| {
                let entries = store.load().unwrap().entries;
                let mut names: Vec<_> = entries.into_iter().map(|e| e.meta.name).collect();
                names.sort();
                seen.borrow_mut().push(names);
            },
            cx,
        )
    });
    exits
}

fn quit(cx: &mut TestAppContext) {
    cx.update(AppState::quit);
    cx.run_until_parked();
}

fn select(name: &str, cx: &mut TestAppContext) {
    cx.update(|cx| {
        AppState::model(cx).update(cx, |model, cx| {
            let entry = model.entries().iter().find(|e| e.meta.name == name);
            let id = entry.unwrap().id.clone();
            model.select(&id, false, cx);
        })
    });
}

#[gpui::test]
fn quit_without_pending_work_is_immediate(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let exits = watch_exit(&app, cx);
    let mut window = open_library(cx);
    window.simulate_keystrokes("cmd-q");
    assert_eq!(*exits.borrow(), [["a"]]);
}

#[gpui::test]
fn quit_during_a_save_keeps_the_capture(cx: &mut TestAppContext) {
    let app = start(&[], cx);
    let exits = watch_exit(&app, cx);
    cx.update(|cx| {
        AppState::start_capture(CaptureMode::Screen, cx);
        AppState::quit(cx);
    });
    // Während des Wartens beginnt nichts Neues.
    cx.update(|cx| {
        AppState::start_capture(CaptureMode::Screen, cx);
        AppState::quit(cx);
    });
    cx.run_until_parked();
    assert_eq!(*exits.borrow(), [["screenshot_1"]]);
    assert_eq!(names_on_disk(&app), ["screenshot_1"]);
}

#[gpui::test]
fn quit_during_queued_renames_keeps_the_last_name(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let exits = watch_exit(&app, cx);
    select("a", cx);
    cx.update(|cx| {
        AppState::model(cx).update(cx, |model, cx| {
            model.rename_selected("erst", cx).unwrap();
            model.rename_selected("Karte", cx).unwrap();
        });
        AppState::quit(cx);
    });
    cx.run_until_parked();
    assert_eq!(*exits.borrow(), [["Karte"]]);
}

#[gpui::test]
fn quit_commits_the_name_being_typed(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let exits = watch_exit(&app, cx);
    let mut window = open_library(cx);
    window.simulate_keystrokes("right enter");
    window.simulate_input("Karte");
    window.simulate_keystrokes("cmd-q");
    assert_eq!(*exits.borrow(), [["Karte"]]);
}

#[gpui::test]
fn quit_waits_for_the_zoom_to_be_saved(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let settings = app.dir.path().join(".settings.json");
    let saved = Rc::new(RefCell::new(Vec::new()));
    let mut window = open_library(cx);
    let at_exit = saved.clone();
    window.update(|_, cx| {
        AppState::set_exit(move |_| at_exit.borrow_mut().push(settings.exists()), cx);
        AppState::set_thumb_size(250., cx);
        AppState::quit(cx);
    });
    cx.run_until_parked();
    assert_eq!(*saved.borrow(), [true]);
}

#[gpui::test]
fn failed_job_prevents_the_first_quit(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let exits = watch_exit(&app, cx);
    cx.update(|cx| {
        AppState::model(cx).update(cx, |model, _| {
            model.set_delete(|entry| {
                Err(StoreError::Io {
                    path: entry.dir.clone(),
                    source: std::io::ErrorKind::PermissionDenied.into(),
                })
            })
        })
    });
    select("a", cx);
    cx.update(|cx| {
        AppState::model(cx)
            .update(cx, |model, cx| model.delete_selected(cx))
            .unwrap();
        AppState::quit(cx);
    });
    cx.run_until_parked();
    assert!(exits.borrow().is_empty());
    only_window(cx);
    let errors = errors(cx);
    assert!(
        errors[0].starts_with("„a“ konnte nicht gelöscht werden"),
        "{errors:?}"
    );
    assert_eq!(errors[1], strings::quit_after_failure());
    assert_eq!(errors.len(), 2);

    quit(cx);
    assert_eq!(*exits.borrow(), [["a"]]);
}

/// Nach dem Hinweis geht die Arbeit weiter, neue Aufträge sind wieder geschützt.
#[gpui::test]
fn work_after_a_prevented_quit_is_waited_for_again(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let exits = watch_exit(&app, cx);
    app.backend.permission.store(false, Ordering::SeqCst);
    cx.update(|cx| {
        AppState::start_capture(CaptureMode::Screen, cx);
        AppState::quit(cx);
    });
    cx.run_until_parked();
    assert!(exits.borrow().is_empty());

    app.backend.permission.store(true, Ordering::SeqCst);
    cx.update(|cx| {
        AppState::start_capture(CaptureMode::Screen, cx);
        AppState::quit(cx);
    });
    cx.run_until_parked();
    assert_eq!(*exits.borrow(), [["a", "screenshot_1"]]);
}

/// macOS kann das Beenden ablehnen, dann kommt `exit` ohne Wirkung zurück.
#[gpui::test]
fn refused_exit_leaves_the_app_usable(cx: &mut TestAppContext) {
    let app = start(&[], cx);
    let exits = watch_exit(&app, cx);
    cx.update(|cx| {
        AppState::start_capture(CaptureMode::Screen, cx);
        AppState::quit(cx);
    });
    cx.run_until_parked();
    assert_eq!(exits.borrow().len(), 1);

    capture(CaptureMode::Screen, cx);
    assert_eq!(names_on_disk(&app), ["screenshot_1", "screenshot_2"]);
    quit(cx);
    assert_eq!(exits.borrow().len(), 2);
    quit(cx);
    assert_eq!(exits.borrow().len(), 3);
}

#[gpui::test]
fn quit_cancels_an_open_overlay(cx: &mut TestAppContext) {
    let app = start(&[], cx);
    let exits = watch_exit(&app, cx);
    capture(CaptureMode::Region, cx);
    let overlay = only_window(cx);
    cx.simulate_keystrokes(overlay, "cmd-q");
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
    assert_eq!(*exits.borrow(), [[""; 0]]);
}

/// Der Abbruch trifft auch eine Auswahl, die noch nicht zu sehen ist, und gibt
/// die Aufnahme wieder frei.
#[gpui::test]
fn quit_before_the_overlay_opens_cancels_it_too(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let exits = watch_exit(&app, cx);
    cx.update(|cx| {
        AppState::start_capture(CaptureMode::Region, cx);
        AppState::quit(cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
    assert_eq!(*exits.borrow(), [["a"]]);
}

#[gpui::test]
fn quit_gives_up_waiting_and_names_what_is_pending(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let exits = watch_exit(&app, cx);
    let stuck = cx.update(|cx| {
        let model = AppState::model(cx);
        let jobs = model.read(cx).jobs().clone();
        jobs.start(Job::Delete)
    });
    quit(cx);
    cx.executor().advance_clock(Duration::from_secs(9));
    cx.run_until_parked();
    assert_eq!(errors(cx), [""; 0]);
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert!(exits.borrow().is_empty());
    only_window(cx);
    assert_eq!(errors(cx), [strings::quit_timeout(&[Job::Delete])]);

    quit(cx);
    assert_eq!(exits.borrow().len(), 1);
    drop(stuck);
}

/// Das Netz für ein Ende an `AppState::quit` vorbei.
#[gpui::test]
fn sudden_end_still_writes_the_name_being_typed(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let mut window = open_library(cx);
    window.simulate_keystrokes("right enter");
    window.simulate_input("Karte");
    cx.quit();
    assert_eq!(names_on_disk(&app), ["Karte"]);
}

#[gpui::test]
fn closing_the_window_keeps_the_name_being_typed(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let mut window = open_library(cx);
    window.simulate_keystrokes("right enter");
    window.simulate_input("Karte");
    assert!(window.simulate_close());
    cx.run_until_parked();
    assert_eq!(names_on_disk(&app), ["Karte"]);
}

fn put(path: PathBuf) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "x").unwrap();
    path
}

fn cached(cache: &Path, id: &str) -> [PathBuf; 2] {
    [
        put(cache.join("thumbs").join(format!("{id}.png"))),
        put(cache.join("drag").join(id).join("Bild.png")),
    ]
}

#[gpui::test]
fn deleting_removes_the_cached_copies(cx: &mut TestAppContext) {
    let app = start(&["a", "b"], cx);
    let cache = app.dir.path().join(".cache");
    let entries = app.store.load().unwrap().entries;
    let id = |name: &str| {
        let entry = entries.iter().find(|e| e.meta.name == name);
        entry.unwrap().id.clone()
    };
    let (gone, kept) = (cached(&cache, &id("a")), cached(&cache, &id("b")));
    select("a", cx);
    cx.update(|cx| AppState::model(cx).update(cx, |model, cx| model.delete_selected(cx)))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(names_on_disk(&app), ["b"]);
    assert_eq!(gone.map(|path| path.exists()), [false, false]);
    assert_eq!(kept.map(|path| path.exists()), [true, true]);
    assert_eq!(errors(cx), [""; 0]);
}

/// Während des Ziehens bleibt die Datei liegen und verschwindet danach.
#[gpui::test]
fn dragged_file_outlives_the_deletion_until_the_drag_ends(cx: &mut TestAppContext) {
    let app = start(&["a", "b"], cx);
    let mut window = open_library(cx);
    drag_out("cell-a", &mut window);
    assert_eq!(drag_files(&app), ["a.png"]);
    cx.update(|cx| AppState::model(cx).update(cx, |model, cx| model.delete_selected(cx)))
        .unwrap();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(names_on_disk(&app), ["b"]);
    assert_eq!(drag_files(&app), ["a.png"]);
    let thumbs = app.dir.path().join(".cache/thumbs");
    assert_eq!(std::fs::read_dir(thumbs).unwrap().count(), 1);

    window.simulate_mouse_up(point(px(5.), px(5.)), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(drag_files(&app), [""; 0]);
}

/// Das Ziel liest die Datei vielleicht erst nach dem Loslassen, etwa ein Browser
/// beim Hochladen. Der nächste Start räumt sie weg.
#[gpui::test]
fn file_handed_to_another_app_outlives_the_deletion(cx: &mut TestAppContext) {
    let app = start(&["a", "b"], cx);
    let mut window = open_library(cx);
    let entries = app.store.load().unwrap().entries;
    let entry = entries.iter().find(|e| e.meta.name == "a").unwrap();
    let thumb = app
        .dir
        .path()
        .join(format!(".cache/thumbs/{}.png", entry.id));
    assert!(thumb.exists());
    drag_out("cell-a", &mut window);
    let left = MouseButton::Left;
    window.simulate_mouse_move(point(px(-5.), px(50.)), left, Modifiers::none());
    window.simulate_mouse_up(point(px(5.), px(5.)), left, Modifiers::none());
    cx.update(|cx| AppState::model(cx).update(cx, |model, cx| model.delete_selected(cx)))
        .unwrap();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(names_on_disk(&app), ["b"]);
    assert_eq!(drag_files(&app), ["a.png"]);
    assert!(!thumb.exists(), "Vorschaubilder verschwinden immer sofort");
}

#[gpui::test]
fn start_removes_cached_copies_of_missing_entries(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join(".cache");
    let gone = cached(&cache, "20250101-000000-000-dead");
    let half = put(cache.join("thumbs/.20250101-000000-000-dead.12.0.tmp"));
    // Ein defekter Eintrag ist noch da, also auch seine Kopien.
    std::fs::create_dir(dir.path().join("defekt")).unwrap();
    let broken = cached(&cache, "defekt");
    let _app = start_in(dir, &["a"], Settings::default(), cx);
    assert_eq!(gone.map(|path| path.exists()), [false, false]);
    assert!(!half.exists());
    assert!(!cache.join("drag/20250101-000000-000-dead").exists());
    assert_eq!(broken.map(|path| path.exists()), [true, true]);
    assert_eq!(errors(cx), [""; 0]);
}

/// Ohne lesbare Library sähe jede Kopie verwaist aus.
#[gpui::test]
fn failed_load_removes_no_cached_copies(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths {
        library: dir.path().join("library"),
        cache: dir.path().join("cache"),
        settings: dir.path().join("settings.json"),
    };
    let kept = cached(&paths.cache, "a");
    let store = Store::open(paths.library.clone()).unwrap();
    std::fs::remove_dir(&paths.library).unwrap();
    let backend = Arc::new(FakeBackend {
        permission: AtomicBool::new(true),
        requested: AtomicUsize::new(0),
        displays: Mutex::default(),
        failing: Mutex::new(vec![2]),
    });
    cx.update(|cx| {
        gpui_component::init(cx);
        let hotkeys = Hotkeys::new(Box::new(NoHotkeys));
        AppState::init(paths, Ok(store), Settings::default(), backend, hotkeys, cx);
        AppState::load_library(cx);
    });
    cx.run_until_parked();
    assert_eq!(errors(cx).len(), 1);
    assert_eq!(kept.map(|path| path.exists()), [true, true]);
}

#[test]
fn library_variable_moves_cache_and_settings_too() {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(Some(dir.path().into())).unwrap();
    assert_eq!(paths.library, dir.path());
    for path in [&paths.cache, &paths.settings] {
        assert_eq!(path.parent(), Some(dir.path()));
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with('.'), "{name}");
    }
    // Gegenprobe: So benannte Dinge hält die Library nicht für Einträge.
    let store = Store::open(paths.library).unwrap();
    std::fs::create_dir(&paths.cache).unwrap();
    std::fs::write(&paths.settings, "{}").unwrap();
    let loaded = store.load().unwrap();
    assert!(loaded.entries.is_empty() && loaded.broken.is_empty());

    assert!(Paths::resolve(Some("".into())).is_err());
}

#[test]
fn default_library_is_in_pictures() {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    let paths = Paths::resolve(None).unwrap();
    assert_eq!(paths.library, home.join("Pictures/Rustndrag Library"));
    assert_eq!(Some(paths.cache), rustndrag::output::default_cache_dir());
    assert_eq!(Some(paths.settings), rustndrag::settings::default_path());
}

/// Vorschau ohne echtes Fenster.
#[derive(Default)]
struct FakeViewer {
    shown: RefCell<Option<String>>,
    /// Jedes gezeigte Bild mit Titel und Breite.
    history: RefCell<Vec<(String, u32)>>,
    arrows: RefCell<Option<UnboundedSender<Direction>>>,
    /// Zählt nach dem Schließen noch als offen.
    lingers: Cell<bool>,
}

impl FakeViewer {
    fn shown(&self) -> Option<String> {
        self.shown.borrow().clone()
    }
    fn press(&self, arrow: Direction, cx: &mut TestAppContext) {
        let arrows = self.arrows.borrow();
        arrows.as_ref().unwrap().unbounded_send(arrow).unwrap();
        cx.run_until_parked();
    }
}

impl Viewer for FakeViewer {
    fn attach(&self, _: &Window) -> Result<UnboundedReceiver<Direction>, String> {
        let (sender, receiver) = unbounded();
        *self.arrows.borrow_mut() = Some(sender);
        Ok(receiver)
    }
    fn is_open(&self) -> bool {
        self.shown.borrow().is_some() || self.lingers.get()
    }
    fn show(&self, path: &Path, title: &str) -> Result<(), String> {
        let (width, _) = image::image_dimensions(path).unwrap();
        self.history.borrow_mut().push((title.to_string(), width));
        *self.shown.borrow_mut() = Some(title.to_string());
        Ok(())
    }
    fn close(&self) {
        self.shown.borrow_mut().take();
    }
}

fn open_with_viewer(cx: &mut TestAppContext) -> (Rc<FakeViewer>, VisualTestContext) {
    let viewer = Rc::new(FakeViewer::default());
    cx.update(|cx| AppState::set_viewer(viewer.clone(), cx));
    (viewer, open_library(cx))
}

#[gpui::test]
fn space_opens_and_closes_the_preview(cx: &mut TestAppContext) {
    let _app = start(&["a", "b"], cx);
    let (viewer, mut window) = open_with_viewer(cx);
    // Nichts markiert.
    window.simulate_keystrokes("space");
    assert_eq!(viewer.shown(), None);

    window.simulate_keystrokes("right");
    assert_eq!(viewer.shown(), None);
    window.simulate_keystrokes("space");
    assert_eq!(viewer.shown().as_deref(), Some("b"));
    window.simulate_keystrokes("space");
    assert_eq!(viewer.shown(), None);

    // Esc schließt zuerst nur die Vorschau.
    window.simulate_keystrokes("space");
    assert_eq!(viewer.shown().as_deref(), Some("b"));
    window.simulate_keystrokes("escape");
    assert_eq!(viewer.shown(), None);
    assert_eq!(selected(cx), ["b"]);
    window.simulate_keystrokes("escape");
    assert_eq!(viewer.shown(), None);
    assert_eq!(selected(cx), [""; 0]);
}

#[gpui::test]
fn held_space_does_not_toggle_the_preview(cx: &mut TestAppContext) {
    let _app = start(&["a"], cx);
    let (viewer, mut window) = open_with_viewer(cx);
    window.simulate_keystrokes("right");
    for is_held in [false, true, true, true] {
        window.simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse("space").unwrap(),
            is_held,
            prefer_character_input: false,
        });
        assert_eq!(viewer.shown().as_deref(), Some("a"));
    }
}

#[gpui::test]
fn preview_follows_the_selection(cx: &mut TestAppContext) {
    let _app = start(&["a", "b", "c"], cx);
    let (viewer, mut window) = open_with_viewer(cx);
    window.simulate_keystrokes("right space");
    assert_eq!(viewer.shown().as_deref(), Some("c"));
    window.simulate_keystrokes("right");
    assert_eq!(viewer.shown().as_deref(), Some("b"));
    // Die Pfeiltaste kommt aus dem Vorschaufenster.
    viewer.press(Direction::Right, cx);
    assert_eq!(viewer.shown().as_deref(), Some("a"));
    assert_eq!(selected(cx), ["a"]);

    let cell = center("cell-c", &mut window);
    window.simulate_click(cell, Modifiers::none());
    assert_eq!(viewer.shown().as_deref(), Some("c"));
    // Zuletzt angesteuert, obwohl „c“ vorn steht.
    let cell = center("cell-b", &mut window);
    window.simulate_click(cell, Modifiers::command());
    assert_eq!(selected(cx), ["c", "b"]);
    assert_eq!(viewer.shown().as_deref(), Some("b"));

    capture(CaptureMode::Screen, cx);
    assert_eq!(viewer.shown(), selected(cx).pop());
    assert!(!["a", "b", "c"].contains(&viewer.shown().unwrap().as_str()));
}

#[gpui::test]
fn preview_moves_on_after_deleting_and_closes_at_the_end(cx: &mut TestAppContext) {
    let app = start(&["a", "b"], cx);
    let (viewer, mut window) = open_with_viewer(cx);
    window.simulate_keystrokes("right space");
    assert_eq!(viewer.shown().as_deref(), Some("b"));
    window.simulate_keystrokes("backspace");
    assert_eq!(names_on_disk(&app), ["a"]);
    assert_eq!(viewer.shown().as_deref(), Some("a"));
    window.simulate_keystrokes("backspace");
    assert_eq!(viewer.shown(), None);
}

#[gpui::test]
fn space_in_a_text_field_opens_no_preview(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let (viewer, mut window) = open_with_viewer(cx);
    window.simulate_keystrokes("right enter");
    window.simulate_input("x y");
    window.simulate_keystrokes("space");
    window.simulate_input("z");
    assert_eq!(viewer.shown(), None);
    window.simulate_keystrokes("enter");
    let names = names_on_disk(&app);
    assert!(
        names[0].starts_with("x y") && names[0].ends_with('z'),
        "{names:?}"
    );
}

#[gpui::test]
fn preview_closes_with_the_library_and_works_after_reopening(cx: &mut TestAppContext) {
    let _app = start(&["a", "b"], cx);
    let (viewer, mut window) = open_with_viewer(cx);
    window.simulate_keystrokes("right space");
    only_window(cx)
        .update(cx, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    assert_eq!(viewer.shown(), None);

    let mut window = open_library(cx);
    window.simulate_keystrokes("space");
    assert_eq!(viewer.shown().as_deref(), Some("b"));
    viewer.press(Direction::Right, cx);
    assert_eq!(viewer.shown().as_deref(), Some("a"));
}

#[gpui::test]
fn missing_image_closes_the_preview_with_a_message(cx: &mut TestAppContext) {
    let app = start(&["a", "b"], cx);
    let (viewer, mut window) = open_with_viewer(cx);
    window.simulate_keystrokes("right space");
    let entries = app.store.load().unwrap().entries;
    let gone = entries.iter().find(|entry| entry.meta.name == "a").unwrap();
    std::fs::remove_file(gone.original_path()).unwrap();
    window.simulate_keystrokes("right");
    assert_eq!(viewer.shown(), None);
    assert_eq!(
        errors(cx),
        ["Vorschau von „a“ fehlgeschlagen: Die Bilddatei fehlt"]
    );
}

fn crop(w: u32) -> Edits {
    Edits {
        crop: Some(PixelRect {
            x: 0,
            y: 0,
            w,
            h: 2,
        }),
        objects: vec![],
    }
}

fn entry(name: &str, cx: &TestAppContext) -> Entry {
    cx.read(|cx| {
        let model = AppState::model(cx);
        let entries = model.read(cx).entries();
        entries
            .iter()
            .find(|e| e.meta.name == name)
            .unwrap()
            .clone()
    })
}

/// Ohne auf das Ende zu warten.
fn save_edits(name: &str, edits: Edits, cx: &mut TestAppContext) {
    let id = entry(name, cx).id;
    cx.update(|cx| {
        AppState::model(cx).update(cx, |model, cx| model.save_edits(&id, edits, cx));
    });
}

fn edit(name: &str, edits: Edits, cx: &mut TestAppContext) {
    save_edits(name, edits, cx);
    cx.run_until_parked();
}

/// Lässt das nächste Speichern scheitern und danach wieder zu.
fn fail_to_edit(name: &str, cx: &mut TestAppContext) {
    let path = entry(name, cx).dir.join(EDITS_FILE);
    let saved = std::fs::read(&path).ok();
    std::fs::write(&path, "{").unwrap();
    edit(name, crop(1), cx);
    match saved {
        Some(saved) => std::fs::write(&path, saved).unwrap(),
        None => std::fs::remove_file(&path).unwrap(),
    }
}

fn png_width(bytes: &[u8]) -> u32 {
    image::load_from_memory(bytes).unwrap().width()
}

fn copied_width(cx: &TestAppContext) -> Option<u32> {
    let item = cx.read_from_clipboard()?;
    item.entries().iter().find_map(|entry| match entry {
        gpui::ClipboardEntry::Image(image) => Some(png_width(&image.bytes)),
        _ => None,
    })
}

const UNSAVED: &str =
    "Die letzte Änderung ist nicht gespeichert (edits.json ist ungültig (Zeile 1, Spalte 1))";
const CROP_DROPPED: &str =
    "Der Zuschnitt von „a“ passte nicht mehr zum Original und wurde entfernt.";

#[gpui::test(iterations = 10)]
fn copy_right_after_an_edit_takes_the_new_state(cx: &mut TestAppContext) {
    let _app = start(&["a"], cx);
    let mut window = open_library(cx);
    window.simulate_keystrokes("right");
    for w in [5, 3] {
        save_edits("a", crop(w), cx);
        window.simulate_keystrokes("cmd-c");
        assert_eq!(copied_width(cx), Some(w));
    }
}

/// Das erste Kopieren wartet noch auf das Speichern, das zweite ist schon fertig.
#[gpui::test]
fn the_last_copy_wins_even_if_an_older_one_ends_later(cx: &mut TestAppContext) {
    let app = start(&["a", "b"], cx);
    let mut window = open_library(cx);
    edit("a", crop(3), cx);
    let waiting = app.store.announce(&entry("b", cx).id);
    window.simulate_keystrokes("right cmd-c");
    assert_eq!(copied_width(cx), None);
    window.simulate_keystrokes("right cmd-c");
    assert_eq!(copied_width(cx), Some(3));

    let b = entry("b", cx);
    app.store.save_edits(&b, &crop(5), waiting).unwrap();
    cx.run_until_parked();
    assert_eq!(copied_width(cx), Some(3));
    assert_eq!(errors(cx), [""; 0]);
}

#[gpui::test]
fn copy_after_a_failed_save_is_refused_with_the_cause(cx: &mut TestAppContext) {
    let _app = start(&["a"], cx);
    let mut window = open_library(cx);
    edit("a", crop(5), cx);
    window.simulate_keystrokes("right cmd-c");
    fail_to_edit("a", cx);
    window.simulate_keystrokes("cmd-c");
    assert_eq!(copied_width(cx), Some(5), "bleibt, wie sie war");
    assert_eq!(errors(cx), [format!("Kopieren fehlgeschlagen: {UNSAVED}")]);

    edit("a", crop(4), cx);
    window.simulate_keystrokes("cmd-c");
    assert_eq!(copied_width(cx), Some(4));
}

#[gpui::test]
fn dragging_takes_the_edited_image_or_nothing(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let mut window = open_library(cx);
    save_edits("a", crop(3), cx);
    drag_out("cell-a", &mut window);
    assert_eq!(drag_files(&app), ["a.png"]);
    let file = app.dir.path().join(".cache/drag").join(entry("a", cx).id);
    let bytes = std::fs::read(file.join("a.png")).unwrap();
    assert_eq!(png_width(&bytes), 3);
    window.simulate_mouse_up(point(px(5.), px(5.)), MouseButton::Left, Modifiers::none());

    fail_to_edit("a", cx);
    drag_out("cell-a", &mut window);
    assert!(!cx.read(|cx| cx.has_active_drag()));
    assert_eq!(
        errors(cx),
        [format!("Herausziehen von „a“ fehlgeschlagen: {UNSAVED}")]
    );
}

/// Verkleinert das Original so, dass der Zuschnitt daneben liegt.
fn lose_the_crop(cx: &mut TestAppContext) {
    let mut edits = crop(2);
    edits.crop.as_mut().unwrap().x = 6;
    edit("a", edits, cx);
    let path = entry("a", cx).original_path();
    RgbaImage::new(4, 6).save(path).unwrap();
}

#[gpui::test]
fn dropped_crop_is_reported_once_by_whoever_notices(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let mut window = open_library(cx);
    lose_the_crop(cx);
    window.simulate_keystrokes("right cmd-c cmd-c");
    assert_eq!(errors(cx), [CROP_DROPPED]);
    assert_eq!(copied_width(cx), Some(4));
    // Größe und Bearbeitung in der Library stimmen wieder mit der Platte überein.
    assert_eq!(app.store.load().unwrap().entries, [entry("a", cx)]);
}

/// Kopiert hat die Library, und sie ist schon wieder zu.
#[gpui::test]
fn dropped_crop_after_closing_keeps_the_app_open_once(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let exits = watch_exit(&app, cx);
    let mut window = open_library(cx);
    lose_the_crop(cx);
    let a = entry("a", cx);
    let waiting = app.store.announce(&a.id);
    window.simulate_keystrokes("right cmd-c");
    window.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert_eq!((cx.windows().len(), exits.borrow().len()), (0, 0));
    let edits = a.edits.clone().unwrap();
    app.store.save_edits(&a, &edits, waiting).unwrap();
    cx.run_until_parked();
    only_window(cx);
    assert!(exits.borrow().is_empty());
    assert_eq!(errors(cx), [CROP_DROPPED, &strings::quit_after_failure()]);
    quit(cx);
    assert_eq!(exits.borrow().len(), 1);
}

#[gpui::test]
fn dropped_crop_is_reported_by_drag_thumbnail_and_preview(cx: &mut TestAppContext) {
    let _app = start(&["a"], cx);
    let clear = |cx: &mut TestAppContext| {
        cx.update(|cx| AppState::model(cx).update(cx, |model, cx| model.clear_errors(cx)))
    };
    lose_the_crop(cx);
    // Das Vorschaubild.
    let (viewer, mut window) = open_with_viewer(cx);
    assert_eq!(errors(cx), [CROP_DROPPED]);
    clear(cx);

    let grow = |cx: &mut TestAppContext| {
        RgbaImage::new(8, 6)
            .save(entry("a", cx).original_path())
            .unwrap()
    };
    grow(cx);
    lose_the_crop(cx);
    drag_out("cell-a", &mut window);
    assert_eq!(errors(cx), [CROP_DROPPED]);
    window.simulate_mouse_up(point(px(5.), px(5.)), MouseButton::Left, Modifiers::none());
    clear(cx);

    grow(cx);
    lose_the_crop(cx);
    window.simulate_keystrokes("space");
    assert_eq!(errors(cx), [CROP_DROPPED]);
    assert_eq!(viewer.history.borrow().last(), Some(&("a".to_string(), 4)));
}

#[gpui::test]
fn preview_shows_the_edited_image_and_follows_it(cx: &mut TestAppContext) {
    let _app = start(&["a"], cx);
    let (viewer, mut window) = open_with_viewer(cx);
    window.simulate_keystrokes("right space");
    edit("a", crop(5), cx);
    edit("a", crop(3), cx);
    // Der gescheiterte Stand ist nicht zu sehen, die Vorschau bleibt stehen.
    fail_to_edit("a", cx);
    let shown = |width| ("a".to_string(), width);
    assert_eq!(*viewer.history.borrow(), [shown(8), shown(5), shown(3)]);

    window.simulate_keystrokes("space space");
    assert_eq!(viewer.history.borrow().last(), Some(&shown(3)));
    edit("a", Edits::default(), cx);
    assert_eq!(viewer.history.borrow().last(), Some(&shown(8)));
    assert_eq!(viewer.shown().as_deref(), Some("a"));
    assert_eq!(errors(cx), [""; 0]);
}

#[gpui::test]
fn slow_older_picture_never_replaces_the_newer_one(cx: &mut TestAppContext) {
    let app = start(&["a", "b", "c"], cx);
    let (viewer, mut window) = open_with_viewer(cx);
    window.simulate_keystrokes("right space");
    let slow = app.store.announce(&entry("b", cx).id);
    window.simulate_keystrokes("right");
    assert_eq!(
        viewer.shown().as_deref(),
        Some("c"),
        "„b“ ist noch nicht da"
    );
    window.simulate_keystrokes("right");
    assert_eq!(viewer.shown().as_deref(), Some("a"));
    drop(slow);
    cx.run_until_parked();
    assert_eq!(viewer.shown().as_deref(), Some("a"));
    assert_eq!(viewer.history.borrow().len(), 2);
    assert_eq!(errors(cx), [""; 0]);
}

#[gpui::test]
fn closing_wins_over_a_preview_that_is_still_loading(cx: &mut TestAppContext) {
    let app = start(&["a", "b"], cx);
    let (viewer, mut window) = open_with_viewer(cx);
    window.simulate_keystrokes("right");
    let id = entry("b", cx).id;
    for close in ["escape", "space"] {
        let slow = app.store.announce(&id);
        window.simulate_keystrokes("space");
        window.simulate_keystrokes(close);
        drop(slow);
        cx.run_until_parked();
        assert_eq!(viewer.shown(), None, "{close}");
    }

    // Im Vorschaufenster selbst geschlossen, während das nächste Bild noch fehlt.
    window.simulate_keystrokes("right space");
    let slow = app.store.announce(&id);
    window.simulate_keystrokes("left");
    viewer.close();
    drop(slow);
    cx.run_until_parked();
    assert_eq!(viewer.shown(), None);

    window.simulate_keystrokes("right space");
    let slow = app.store.announce(&id);
    window.simulate_keystrokes("left");
    viewer.lingers.set(true);
    window.simulate_keystrokes("escape");
    drop(slow);
    cx.run_until_parked();
    assert_eq!(viewer.shown(), None);
    viewer.lingers.set(false);

    // Noch nicht offen, aber schon bestellt: Das Bild folgt der Auswahl.
    let slow = app.store.announce(&id);
    window.simulate_keystrokes("space right");
    assert_eq!(viewer.shown().as_deref(), Some("a"));
    window.simulate_keystrokes("space left");
    drop(slow);

    let slow = app.store.announce(&id);
    window.simulate_keystrokes("space");
    only_window(cx)
        .update(cx, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();
    drop(slow);
    cx.run_until_parked();
    assert_eq!(viewer.shown(), None);
}

#[gpui::test]
fn quit_waits_for_the_edits(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let widths = Rc::new(RefCell::new(Vec::new()));
    let (store, seen) = (app.store.clone(), widths.clone());
    cx.update(|cx| {
        AppState::set_exit(
            move |_| {
                let edits = store.load().unwrap().entries.remove(0).edits;
                seen.borrow_mut().push(edits);
            },
            cx,
        )
    });
    save_edits("a", crop(5), cx);
    save_edits("a", crop(3), cx);
    quit(cx);
    assert_eq!(*widths.borrow(), [Some(crop(3))]);
}

const A_UNSAVED: &str = "Rustndrag ist noch offen, weil Änderungen an „a“ nicht gespeichert sind. Speichern fehlgeschlagen: edits.json ist ungültig (Zeile 1, Spalte 1). Noch einmal beenden verwirft sie und schließt die App.";

#[gpui::test]
fn edits_that_fail_while_quitting_prevent_the_first_quit(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let exits = watch_exit(&app, cx);
    std::fs::write(entry("a", cx).dir.join(EDITS_FILE), "{").unwrap();
    save_edits("a", crop(5), cx);
    quit(cx);
    assert!(exits.borrow().is_empty());
    assert_eq!(errors(cx), [A_UNSAVED]);
    quit(cx);
    assert_eq!(exits.borrow().len(), 1);
}

#[gpui::test]
fn edits_that_failed_before_quitting_prevent_the_first_quit(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let exits = watch_exit(&app, cx);
    fail_to_edit("a", cx);
    quit(cx);
    assert!(exits.borrow().is_empty());
    assert_eq!(errors(cx), [A_UNSAVED]);
    only_window(cx);

    // Eine neue Änderung nach dem Hinweis zählt wieder von vorn.
    fail_to_edit("a", cx);
    quit(cx);
    assert!(exits.borrow().is_empty());
    assert_eq!(errors(cx), [A_UNSAVED, A_UNSAVED]);
    quit(cx);
    assert_eq!(exits.borrow().len(), 1);
}

#[gpui::test]
fn discarded_edits_no_longer_prevent_quitting(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let exits = watch_exit(&app, cx);
    edit("a", crop(5), cx);
    fail_to_edit("a", cx);
    let id = entry("a", cx).id;
    cx.update(|cx| AppState::model(cx).update(cx, |model, cx| model.discard_edits(&id, cx)));
    let mut window = open_library(cx);
    window.simulate_keystrokes("right cmd-c");
    assert_eq!(copied_width(cx), Some(5));
    quit(cx);
    assert_eq!(exits.borrow().len(), 1);
    assert_eq!(errors(cx), [""; 0]);
}

#[gpui::test]
fn quit_names_what_is_still_unsaved_and_ends_once_all_is_repaired(cx: &mut TestAppContext) {
    let app = start(&["a", "b"], cx);
    let exits = watch_exit(&app, cx);
    fail_to_edit("a", cx);
    fail_to_edit("b", cx);
    quit(cx);
    let found = errors(cx);
    assert_eq!(found.len(), 1);
    assert!(
        found[0].contains("Änderungen an „b“ und einer weiteren Aufnahme nicht gespeichert sind"),
        "{found:?}"
    );
    edit("b", crop(4), cx);
    quit(cx);
    assert!(exits.borrow().is_empty());
    assert_eq!(errors(cx)[1..], [A_UNSAVED]);
    edit("a", crop(4), cx);
    quit(cx);
    assert_eq!(exits.borrow().len(), 1);
    assert_eq!(errors(cx).len(), 2);
}

/// Sonst käme ein entfallener Zuschnitt mit dem nächsten Speichern zurück.
#[gpui::test]
fn entry_has_the_edits_on_disk_after_an_external_change(cx: &mut TestAppContext) {
    let app = start(&["dropped", "clamped"], cx);
    let mut window = open_library(cx);
    let (y, w, h) = (0, 2, 2);
    let object = Object {
        shape: Shape::Rect {
            rect: Rect {
                x: 1.,
                y: 1.,
                w: 2.,
                h: 2.,
            },
            line: 1.,
        },
        color: Color::Red,
    };
    let edits = |x, w| Edits {
        crop: Some(PixelRect { x, y, w, h }),
        objects: vec![object.clone()],
    };
    for (name, before, after) in [
        ("dropped", edits(6, w), None),
        ("clamped", edits(2, 5), edits(2, w).crop),
    ] {
        edit(name, before, cx);
        let path = entry(name, cx).original_path();
        RgbaImage::new(4, 6).save(path).unwrap();
        select(name, cx);
        window.simulate_keystrokes("cmd-c");
        let entry = entry(name, cx);
        let shown = entry.edits.clone().unwrap();
        assert_eq!(shown.crop, after, "{name}");
        assert_eq!(shown.objects, std::slice::from_ref(&object));
        let loaded = app.store.load().unwrap().entries;
        assert!(loaded.contains(&entry), "{name}: {loaded:?}");
    }
}

/// Bleibt die App danach offen, darf der alte Stand nicht als der neue gelten.
#[gpui::test]
fn edits_refused_while_quitting_are_not_forgotten(cx: &mut TestAppContext) {
    let _app = start(&["a"], cx);
    let mut window = open_library(cx);
    let stuck = cx.update(|cx| {
        let model = AppState::model(cx);
        let jobs = model.read(cx).jobs().clone();
        jobs.start(Job::Delete)
    });
    quit(cx);
    edit("a", crop(5), cx);
    let id = entry("a", cx).id;
    let error = |cx: &TestAppContext| {
        cx.read(|cx| {
            let model = AppState::model(cx);
            model.read(cx).edits_error(&id).map(|e| e.to_string())
        })
    };
    assert_eq!(
        error(cx).as_deref(),
        Some(&*strings::edits_while_quitting())
    );
    cx.executor().advance_clock(Duration::from_secs(11));
    cx.run_until_parked();
    drop(stuck);

    window.simulate_keystrokes("right cmd-c");
    assert_eq!(copied_width(cx), None);
    edit("a", crop(4), cx);
    assert_eq!(error(cx), None);
    window.simulate_keystrokes("cmd-c");
    assert_eq!(copied_width(cx), Some(4));
}

/// Der erste Stand scheitert, aber da wartet schon der nächste.
#[gpui::test(iterations = 20)]
fn failure_of_a_superseded_state_does_not_count(cx: &mut TestAppContext) {
    let app = start(&["a"], cx);
    let exits = watch_exit(&app, cx);
    let a = entry("a", cx);
    let path = a.dir.join(EDITS_FILE);
    std::fs::write(&path, "{").unwrap();
    save_edits("a", crop(5), cx);
    while app.store.output(&a).now_or_never().is_none() {
        assert!(cx.executor().tick());
    }
    std::fs::remove_file(&path).unwrap();
    let pending =
        |cx: &TestAppContext| cx.read(|cx| AppState::model(cx).read(cx).edits_pending(&a.id));
    assert!(pending(cx), "der Fehler ist noch nicht übernommen");
    save_edits("a", crop(3), cx);
    quit(cx);
    assert_eq!(exits.borrow().len(), 1);
    assert_eq!(entry("a", cx).edits, Some(crop(3)));
    assert!(!pending(cx));
}
