//! App-Zustand und Library-Fenster auf der GPUI-Testplattform: keine echten
//! Fenster, keine echte Zwischenablage, Dateien nur in Temp-Ordnern.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use chrono::{DateTime, Local, TimeZone};
use gpui::{
    AnyWindowHandle, KeyDownEvent, Keystroke, Modifiers, MouseButton, Pixels, Point,
    TestAppContext, VisualTestContext, point, px,
};
use image::RgbaImage;
use rustndrag::capture::{CaptureBackend, CaptureError, DisplayInfo, WindowInfo};
use rustndrag::geometry::RectF;
use rustndrag::library::{CaptureMode, Meta, NewEntry, Store, StoreError};
use rustndrag::settings::{AfterCapture, Settings};
use rustndrag::ui::{AppState, Paths, strings};
use tempfile::TempDir;

struct FakeBackend {
    permission: AtomicBool,
    requested: AtomicUsize,
    /// Monitore; nur der erste lässt sich aufnehmen.
    displays: Vec<DisplayInfo>,
}

impl CaptureBackend for FakeBackend {
    fn has_permission(&self) -> bool {
        self.permission.load(Ordering::SeqCst)
    }
    fn request_permission(&self) {
        self.requested.fetch_add(1, Ordering::SeqCst);
    }
    fn displays(&self) -> Result<Vec<DisplayInfo>, CaptureError> {
        Ok(self.displays.clone())
    }
    fn display_under_cursor(&self) -> Result<u32, CaptureError> {
        Ok(self.displays[0].id)
    }
    fn capture_display(&self, id: u32, _: bool) -> Result<RgbaImage, CaptureError> {
        if id != self.displays[0].id {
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
    let dir = tempfile::tempdir().unwrap();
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
        displays: if settings.all_displays {
            vec![display(1), display(2)]
        } else {
            vec![display(1)]
        },
    });
    cx.update(|cx| {
        gpui_component::init(cx);
        AppState::init(paths, Ok(store.clone()), settings, backend.clone(), cx);
        AppState::model(cx).update(cx, |model, _| {
            // Endgültig im Temp-Ordner, nie in den echten Papierkorb.
            model.set_delete(|entry| {
                std::fs::remove_dir_all(&entry.dir).map_err(|source| StoreError::Io {
                    path: entry.dir.clone(),
                    source,
                })
            });
        });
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
    assert_eq!(title, strings::PERMISSION_TITLE);
    assert_eq!(app.backend.requested.load(Ordering::SeqCst), 0);

    cx.simulate_prompt_answer(strings::OPEN_SYSTEM_SETTINGS);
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
    let expected = rustndrag::output::clipboard_item(newest).unwrap();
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
