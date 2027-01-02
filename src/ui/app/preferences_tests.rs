//! Einstellungsfenster, Hotkeys und das Ende nach dem letzten Fenster. Nichts
//! wird beim System angemeldet, Dateien liegen nur in Temp-Ordnern.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, MenuItem, Modifiers, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, point, px,
};
use tempfile::TempDir;

use super::tests::OneDisplay;
use super::*;
use crate::hotkeys::{HotKey, Registrar, notation, parse_hotkey};
use crate::ui::Updater;
use crate::ui::language::{Language, with_language};

const A: u16 = 0x00;
const Q: u16 = 0x0c;
/// „Z“ auf einer deutschen Tastatur.
const KEY_Y: u16 = 0x10;

thread_local! {
    static PRESS: Cell<Option<KeyPress>> = const { Cell::new(None) };
}

#[derive(Default)]
struct Registered {
    now: Vec<String>,
    taken: Vec<&'static str>,
}

struct Fake(Rc<RefCell<Registered>>);

impl Registrar for Fake {
    fn register(&mut self, hotkey: HotKey) -> Result<(), HotkeyError> {
        let mut system = self.0.borrow_mut();
        let name = notation(&hotkey);
        if system.taken.contains(&name.as_str()) {
            return Err(HotkeyError::Taken);
        }
        system.now.push(name);
        Ok(())
    }
    fn unregister(&mut self, hotkey: HotKey) -> Result<(), HotkeyError> {
        let name = notation(&hotkey);
        self.0.borrow_mut().now.retain(|other| *other != name);
        Ok(())
    }
}

/// Steht für Sparkle. `checks` zählt die Suchen von Hand.
#[derive(Default)]
struct FakeUpdater {
    checks: Cell<usize>,
    checks_automatically: Cell<bool>,
    installs_automatically: Cell<bool>,
}

impl Updater for FakeUpdater {
    fn check(&self) {
        self.checks.set(self.checks.get() + 1);
    }
    fn checks_automatically(&self) -> bool {
        self.checks_automatically.get()
    }
    fn set_checks_automatically(&self, on: bool) {
        self.checks_automatically.set(on);
    }
    fn installs_automatically(&self) -> bool {
        self.installs_automatically.get()
    }
    fn set_installs_automatically(&self, on: bool) {
        self.installs_automatically.set(on);
    }
}

fn with_updater(cx: &mut TestAppContext) -> Rc<FakeUpdater> {
    let updater = Rc::new(FakeUpdater::default());
    cx.update(|cx| AppState::set_updater(updater.clone(), cx));
    updater
}

struct Harness {
    dir: TempDir,
    store: Store,
    system: Rc<RefCell<Registered>>,
    /// Für jedes Ende der App, was dabei gespeichert war.
    exits: Rc<RefCell<Vec<(usize, Settings)>>>,
}

impl Harness {
    fn new(settings: Settings, taken: &[&'static str], cx: &mut TestAppContext) -> Harness {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(dir.path().into())).unwrap();
        let store = Store::open(paths.library.clone()).unwrap();
        let system = Rc::new(RefCell::new(Registered {
            now: Vec::new(),
            taken: taken.to_vec(),
        }));
        let exits = Rc::new(RefCell::new(Vec::new()));
        let hotkeys = Hotkeys::new(Box::new(Fake(system.clone())));
        let (file, at_exit, seen) = (paths.settings.clone(), store.clone(), exits.clone());
        cx.update(|cx| {
            crate::ui::theme::init(cx);
            let backend = Arc::new(OneDisplay);
            AppState::init(paths, Ok(store.clone()), settings, backend, hotkeys, cx);
            AppState::set_exit(
                move |_| {
                    let entries = at_exit.load().unwrap().entries.len();
                    let settings = Settings::load(&file).0;
                    seen.borrow_mut().push((entries, settings));
                },
                cx,
            );
            cx.global_mut::<AppState>().key_press = || PRESS.get();
        });
        Harness {
            dir,
            store,
            system,
            exits,
        }
    }

    fn registered(&self) -> Vec<String> {
        self.system.borrow().now.clone()
    }

    fn saved(&self) -> Settings {
        Settings::load(&self.dir.path().join(".settings.json")).0
    }
}

fn with_region(hotkey: &str) -> Settings {
    Settings {
        hotkey_region: Some(hotkey.to_string()),
        ..Settings::default()
    }
}

fn open(show: fn(&mut App), cx: &mut TestAppContext) -> VisualTestContext {
    let before = cx.windows();
    cx.update(show);
    cx.run_until_parked();
    let is_new = |handle: &AnyWindowHandle| !before.contains(handle);
    let window = cx.windows().into_iter().find(is_new).unwrap();
    let mut window = VisualTestContext::from_window(window, cx);
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    window
}

fn click(selector: &'static str, window: &mut VisualTestContext) {
    let bounds = window.debug_bounds(selector);
    let center = bounds
        .unwrap_or_else(|| panic!("{selector} fehlt"))
        .center();
    window.simulate_click(center, Modifiers::none());
}

fn cmd(code: u16) -> KeyPress {
    KeyPress {
        code,
        cmd: true,
        ..KeyPress::default()
    }
}

/// `keystroke` ist, was GPUI dabei meldet.
fn press(press: KeyPress, keystroke: &str, window: &mut VisualTestContext) {
    PRESS.set(Some(press));
    window.simulate_keystrokes(keystroke);
    PRESS.set(None);
}

fn hotkeys_of(cx: &mut TestAppContext) -> [Option<String>; 3] {
    cx.read(|cx| {
        let settings = AppState::settings(cx);
        CaptureMode::ALL.map(|mode| settings.hotkey(mode).map(str::to_string))
    })
}

fn error(mode: CaptureMode, cx: &mut TestAppContext) -> Option<HotkeyError> {
    cx.read(|cx| AppState::hotkey_error(mode, cx).cloned())
}

fn close(window: &mut VisualTestContext) {
    // Ohne eigene Prüfung beim Schließen meldet das Fenster hier `false`.
    window.simulate_close();
    window.update(|window, _| window.remove_window());
    window.run_until_parked();
}

#[gpui::test]
fn existing_combination_is_recorded_and_captures_nothing(cx: &mut TestAppContext) {
    let app = Harness::new(with_region("cmd+KeyA"), &[], cx);
    let mut window = open(AppState::show_settings, cx);
    assert_eq!(app.registered(), ["cmd+KeyA"]);

    click("hotkey-Bereich", &mut window);
    assert_eq!(app.registered(), [""; 0], "ruht beim Aufnehmen");
    press(cmd(A), "cmd-a", &mut window);
    assert_eq!(app.registered(), ["cmd+KeyA"]);
    assert_eq!(app.store.load().unwrap().entries.len(), 0);

    click("hotkey-Bildschirm", &mut window);
    press(cmd(KEY_Y), "cmd-z", &mut window);
    let expected = [Some("cmd+KeyA".into()), None, Some("cmd+KeyY".into())];
    assert_eq!(hotkeys_of(cx), expected);
    assert_eq!(app.saved().hotkey_screen.as_deref(), Some("cmd+KeyY"));
    assert_eq!(app.registered(), ["cmd+KeyA", "cmd+KeyY"]);

    let id = parse_hotkey("cmd+KeyY").unwrap().id();
    cx.update(|cx| AppState::hotkey_pressed(id, cx));
    cx.run_until_parked();
    assert_eq!(app.store.load().unwrap().entries.len(), 1);
}

#[gpui::test]
fn escape_keeps_the_combination(cx: &mut TestAppContext) {
    let app = Harness::new(with_region("cmd+KeyA"), &[], cx);
    let mut window = open(AppState::show_settings, cx);
    click("hotkey-Bereich", &mut window);
    press(KeyPress::ESCAPE, "escape", &mut window);
    assert_eq!(app.registered(), ["cmd+KeyA"]);
    assert_eq!(hotkeys_of(cx)[0].as_deref(), Some("cmd+KeyA"));
}

#[gpui::test]
fn title_is_in_the_middle_of_the_window(cx: &mut TestAppContext) {
    let _app = Harness::new(Settings::default(), &[], cx);
    let mut window = open(AppState::show_settings, cx);
    let row = window.debug_bounds("title-row").unwrap();
    assert_eq!((row.top(), row.size.height), (px(0.), px(44.)));
    let title = window.debug_bounds("settings-title").unwrap();
    let width = window.update(|window, _| window.viewport_size().width);
    assert_eq!(title.center().x, width / 2.);
    // Zeilenhöhen sind auf ganze Pixel gerundet.
    assert!((title.center().y - px(22.)).abs() < px(0.5));
}

/// Auf der Testplattform ist `start_window_move` `unimplemented!()`.
#[gpui::test]
#[should_panic(expected = "not implemented")]
fn title_moves_the_window(cx: &mut TestAppContext) {
    let _app = Harness::new(Settings::default(), &[], cx);
    let mut window = open(AppState::show_settings, cx);
    let title = window
        .debug_bounds("settings-title")
        .expect("title")
        .center();
    let (left, none) = (gpui::MouseButton::Left, Modifiers::none());
    window.simulate_mouse_down(title, left, none);
    window.simulate_mouse_move(title + point(px(20.), px(0.)), left, none);
}

#[gpui::test]
fn losing_the_focus_ends_the_recording(cx: &mut TestAppContext) {
    let app = Harness::new(with_region("cmd+KeyA"), &[], cx);
    let mut window = open(AppState::show_settings, cx);

    click("hotkey-Bereich", &mut window);
    assert_eq!(app.registered(), [""; 0]);
    window.simulate_click(point(px(5.), px(5.)), Modifiers::none());
    assert_eq!(app.registered(), ["cmd+KeyA"], "Klick daneben");

    click("hotkey-Bereich", &mut window);
    assert_eq!(app.registered(), [""; 0]);
    window.update(|window, cx| window.blur(cx));
    window.run_until_parked();
    assert_eq!(app.registered(), ["cmd+KeyA"], "Fokus weg");

    click("hotkey-Bereich", &mut window);
    assert_eq!(app.registered(), [""; 0]);
    window.deactivate_window();
    assert_eq!(app.registered(), ["cmd+KeyA"], "andere App vorn");
}

#[gpui::test]
fn closing_the_window_ends_the_recording(cx: &mut TestAppContext) {
    let app = Harness::new(with_region("cmd+KeyA"), &[], cx);
    let mut window = open(AppState::show_settings, cx);
    click("hotkey-Bereich", &mut window);
    assert_eq!(app.registered(), [""; 0]);
    close(&mut window);
    assert_eq!(app.registered(), ["cmd+KeyA"]);
    assert!(
        app.exits.borrow().is_empty(),
        "der Hotkey hält die App offen"
    );
}

#[gpui::test]
fn unusable_key_keeps_recording(cx: &mut TestAppContext) {
    let app = Harness::new(Settings::default(), &[], cx);
    let mut window = open(AppState::show_settings, cx);
    click("hotkey-Fenster", &mut window);
    let shift_a = KeyPress {
        cmd: false,
        shift: true,
        ..cmd(A)
    };
    press(shift_a, "shift-a", &mut window);
    assert_eq!(hotkeys_of(cx), [None, None, None]);
    press(cmd(A), "cmd-a", &mut window);
    assert_eq!(app.registered(), ["cmd+KeyA"]);

    click("hotkey-clear-Fenster", &mut window);
    assert_eq!(app.registered(), [""; 0]);
    assert_eq!(app.saved().hotkey_window, None);
}

/// Bei gehaltener Taste kommen Wiederholungen erst nach dem Aufnehmen an.
#[gpui::test]
fn holding_the_recorded_key_triggers_nothing(cx: &mut TestAppContext) {
    let app = Harness::new(Settings::default(), &[], cx);
    let mut window = open(AppState::show_settings, cx);
    click("hotkey-Bereich", &mut window);
    press(cmd(Q), "cmd-q", &mut window);
    let repeat = KeyPress {
        repeat: true,
        ..cmd(Q)
    };
    press(repeat, "cmd-q", &mut window);
    assert_eq!(app.registered(), ["cmd+KeyQ"]);
    assert!(app.exits.borrow().is_empty());

    press(cmd(Q), "cmd-q", &mut window);
    assert_eq!(
        app.exits.borrow().len(),
        1,
        "neu gedrückt beendet es wieder"
    );
}

#[gpui::test]
fn taken_and_invalid_combinations_are_reported(cx: &mut TestAppContext) {
    let settings = Settings {
        hotkey_region: Some("Quatsch".into()),
        hotkey_window: Some("cmd+KeyB".into()),
        hotkey_screen: Some("cmd+KeyA".into()),
        ..Settings::default()
    };
    let app = Harness::new(settings, &["cmd+KeyB"], cx);
    open(AppState::show_settings, cx);
    assert_eq!(error(CaptureMode::Region, cx), Some(HotkeyError::Invalid));
    assert_eq!(error(CaptureMode::Window, cx), Some(HotkeyError::Taken));
    assert_eq!(error(CaptureMode::Screen, cx), None);
    assert_eq!(app.registered(), ["cmd+KeyA"]);
}

#[gpui::test]
fn last_window_ends_the_app_without_an_active_hotkey(cx: &mut TestAppContext) {
    let app = Harness::new(Settings::default(), &[], cx);
    let mut library = open(AppState::show_library, cx);
    let mut settings = open(AppState::show_settings, cx);
    close(&mut library);
    assert!(
        app.exits.borrow().is_empty(),
        "die Einstellungen sind offen"
    );
    close(&mut settings);
    assert_eq!(app.exits.borrow().len(), 1);
}

#[gpui::test]
fn active_hotkey_keeps_the_app_running(cx: &mut TestAppContext) {
    let app = Harness::new(with_region("cmd+KeyA"), &[], cx);
    let mut library = open(AppState::show_library, cx);
    close(&mut library);
    assert!(app.exits.borrow().is_empty());
    // Wie der Klick auf das Dock-Symbol.
    open(AppState::show_library, cx);
}

#[gpui::test]
fn failed_hotkey_does_not_keep_the_app_running(cx: &mut TestAppContext) {
    let app = Harness::new(with_region("cmd+KeyA"), &["cmd+KeyA"], cx);
    let mut library = open(AppState::show_library, cx);
    close(&mut library);
    assert_eq!(app.exits.borrow().len(), 1);
}

fn drag_region(overlay: AnyWindowHandle, cx: &mut TestAppContext) {
    let mut overlay = VisualTestContext::from_window(overlay, cx);
    let button = gpui::MouseButton::Left;
    overlay.simulate_mouse_down(point(px(50.), px(40.)), button, Modifiers::none());
    overlay.simulate_mouse_move(point(px(90.), px(70.)), button, Modifiers::none());
    overlay.simulate_mouse_up(point(px(90.), px(70.)), button, Modifiers::none());
    overlay.run_until_parked();
}

#[gpui::test]
fn capture_outlives_the_last_window(cx: &mut TestAppContext) {
    let app = Harness::new(Settings::default(), &[], cx);
    let mut library = open(AppState::show_library, cx);
    cx.update(|cx| AppState::start_capture(CaptureMode::Region, cx));
    cx.run_until_parked();
    let overlay = *cx.windows().last().unwrap();
    close(&mut library);
    assert_eq!(cx.windows(), [overlay], "die Auswahl bleibt offen");
    assert!(app.exits.borrow().is_empty());

    drag_region(overlay, cx);
    let entries: Vec<usize> = app.exits.borrow().iter().map(|exit| exit.0).collect();
    assert_eq!(entries, [1], "erst gespeichert, dann beendet");
    assert_eq!(cx.windows().len(), 0);
}

/// Der zweite Auslöser endet sofort ohne Bild, die erste Auswahl ist noch offen.
#[gpui::test]
fn second_start_leaves_the_open_selection_alone(cx: &mut TestAppContext) {
    let app = Harness::new(Settings::default(), &[], cx);
    let mut library = open(AppState::show_library, cx);
    cx.update(|cx| AppState::start_capture(CaptureMode::Region, cx));
    cx.run_until_parked();
    let overlay = *cx.windows().last().unwrap();
    close(&mut library);
    cx.update(|cx| AppState::start_capture(CaptureMode::Region, cx));
    cx.run_until_parked();
    assert_eq!(cx.windows(), [overlay], "die Auswahl bleibt offen");
    assert!(app.exits.borrow().is_empty());

    drag_region(overlay, cx);
    let entries: Vec<usize> = app.exits.borrow().iter().map(|exit| exit.0).collect();
    assert_eq!(entries, [1], "erst gespeichert, dann beendet");
    assert_eq!(cx.windows().len(), 0);
}

#[gpui::test]
fn reopened_library_cancels_the_pending_end(cx: &mut TestAppContext) {
    let app = Harness::new(Settings::default(), &[], cx);
    let mut library = open(AppState::show_library, cx);
    cx.update(|cx| AppState::start_capture(CaptureMode::Region, cx));
    cx.run_until_parked();
    let overlay = *cx.windows().last().unwrap();
    close(&mut library);
    open(AppState::show_library, cx);
    cx.simulate_keystrokes(overlay, "escape");
    cx.run_until_parked();
    assert!(app.exits.borrow().is_empty());
}

#[gpui::test]
fn changes_survive_a_quit_right_after(cx: &mut TestAppContext) {
    let app = Harness::new(Settings::default(), &[], cx);
    let mut window = open(AppState::show_settings, cx);
    click("window-shadow", &mut window);
    window.update(|_, cx| {
        for prefix in ["b", "bi", "bild_"] {
            let typing = Duration::from_secs(3600);
            AppState::change_settings(typing, |s| s.name_prefix = prefix.into(), cx);
        }
        AppState::set_thumb_size(250., cx);
        AppState::quit(cx);
    });
    cx.run_until_parked();
    let expected = Settings {
        window_shadow: true,
        name_prefix: "bild_".into(),
        thumb_size: 250.,
        ..Settings::default()
    };
    let expected = [(0, expected)];
    assert_eq!(*app.exits.borrow(), expected);
}

#[gpui::test]
fn typing_is_saved_after_a_pause(cx: &mut TestAppContext) {
    let app = Harness::new(Settings::default(), &[], cx);
    let file = app.dir.path().join(".settings.json");
    let mut window = open(AppState::show_settings, cx);
    click("prefix", &mut window);
    window.simulate_keystrokes("cmd-a");
    window.simulate_input("bild");
    // Gilt schon, steht aber noch nicht auf der Platte.
    cx.read(|cx| assert_eq!(AppState::settings(cx).name_prefix, "bild"));
    assert!(!file.exists());
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(app.saved().name_prefix, "bild");
}

/// Öffnet die Einstellungen und löscht das Präfix „ab_“ Zeichen für Zeichen.
/// Dazwischen vergeht genug Zeit, dass jeder Zwischenstand auf die Platte kommt.
fn delete_prefix(app: &Harness, cx: &mut TestAppContext) -> VisualTestContext {
    let mut window = open(AppState::show_settings, cx);
    click("prefix", &mut window);
    window.simulate_keystrokes("end");
    for left in ["ab", "a"] {
        window.simulate_keystrokes("backspace");
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(app.saved().name_prefix, left);
    }
    window.simulate_keystrokes("backspace");
    window
}

fn with_prefix() -> Settings {
    Settings {
        name_prefix: "ab_".into(),
        ..Settings::default()
    }
}

#[gpui::test]
fn leaving_an_emptied_prefix_restores_it(cx: &mut TestAppContext) {
    let app = Harness::new(with_prefix(), &[], cx);
    let mut window = delete_prefix(&app, cx);
    window.update(|window, cx| window.blur(cx));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    cx.read(|cx| assert_eq!(AppState::settings(cx).name_prefix, "ab_"));
    assert_eq!(app.saved().name_prefix, "ab_");

    // Auch im Feld steht es wieder, Weitertippen hängt daran an.
    click("prefix", &mut window);
    window.simulate_keystrokes("end");
    window.simulate_input("x");
    cx.read(|cx| assert_eq!(AppState::settings(cx).name_prefix, "ab_x"));
}

#[gpui::test]
fn closing_or_quitting_restores_an_emptied_prefix(cx: &mut TestAppContext) {
    let app = Harness::new(with_prefix(), &[], cx);
    let _library = open(AppState::show_library, cx);
    let mut window = delete_prefix(&app, cx);
    close(&mut window);
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(app.saved().name_prefix, "ab_", "Fenster geschlossen");

    delete_prefix(&app, cx);
    cx.update(AppState::quit);
    cx.run_until_parked();
    let saved: Vec<_> = app
        .exits
        .borrow()
        .iter()
        .map(|exit| exit.1.name_prefix.clone())
        .collect();
    assert_eq!(saved, ["ab_"], "beendet");
}

#[gpui::test]
fn failed_save_is_reported(cx: &mut TestAppContext) {
    let app = Harness::new(Settings::default(), &[], cx);
    // Ein Ordner an dieser Stelle lässt sich nicht durch eine Datei ersetzen.
    std::fs::create_dir(app.dir.path().join(".settings.json")).unwrap();
    cx.update(|cx| AppState::set_thumb_size(250., cx));
    cx.run_until_parked();
    let errors = cx.read(|cx| AppState::model(cx).read(cx).errors().to_vec());
    assert_eq!(errors.len(), 1);
    assert!(errors[0].starts_with("Die Einstellungen konnten nicht gespeichert werden"));
}

fn errors(cx: &TestAppContext) -> Vec<String> {
    cx.read(|cx| {
        let errors = AppState::model(cx).read(cx).errors().to_vec();
        errors.iter().map(|error| error.to_string()).collect()
    })
}

/// Eine defekte Datei ohne Sicherung ist der einzige Stand, den es noch gibt.
#[gpui::test]
fn broken_settings_without_a_backup_are_never_overwritten(cx: &mut TestAppContext) {
    let app = Harness::new(Settings::default(), &[], cx);
    let file = app.dir.path().join(".settings.json");
    std::fs::write(&file, "{ kaputt").unwrap();
    std::fs::create_dir(app.dir.path().join(".settings.json.bak")).unwrap();
    let (_, problem) = Settings::load(&file);
    cx.update(|cx| AppState::report_start_problems(problem, cx));
    let reported = errors(cx);
    assert_eq!(reported.len(), 1, "{reported:?}");
    assert!(reported[0].starts_with("Die Einstellungen sind defekt"));

    cx.update(|cx| AppState::set_thumb_size(250., cx));
    cx.run_until_parked();
    cx.read(|cx| assert_eq!(AppState::settings(cx).thumb_size, 250., "gilt trotzdem"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ kaputt");
    assert_eq!(errors(cx), reported, "kein weiterer Hinweis");
    cx.update(AppState::quit);
    cx.run_until_parked();
    assert_eq!(app.exits.borrow().len(), 1);
}

#[gpui::test]
fn unreadable_settings_are_reported_and_not_saved(cx: &mut TestAppContext) {
    let app = Harness::new(Settings::default(), &[], cx);
    let file = app.dir.path().join(".settings.json");
    std::fs::create_dir(&file).unwrap();
    let (_, problem) = Settings::load(&file);
    cx.update(|cx| {
        AppState::report_start_problems(problem, cx);
        AppState::set_thumb_size(250., cx);
    });
    cx.run_until_parked();
    let reported = errors(cx);
    assert_eq!(reported.len(), 1, "{reported:?}");
    assert!(reported[0].starts_with("Die Einstellungen konnten nicht gelesen werden"));
}

/// Nach einer gelungenen Sicherung ist der Platz frei.
#[gpui::test]
fn settings_are_saved_again_after_a_reset(cx: &mut TestAppContext) {
    let app = Harness::new(Settings::default(), &[], cx);
    let file = app.dir.path().join(".settings.json");
    std::fs::write(&file, "{ kaputt").unwrap();
    let (_, problem) = Settings::load(&file);
    cx.update(|cx| {
        AppState::report_start_problems(problem, cx);
        AppState::set_thumb_size(250., cx);
    });
    cx.run_until_parked();
    assert_eq!(errors(cx).len(), 1);
    assert_eq!(app.saved().thumb_size, 250.);
}

#[gpui::test]
fn failed_hotkeys_are_reported_once_at_launch(cx: &mut TestAppContext) {
    let settings = Settings {
        hotkey_window: Some("cmd+KeyB".into()),
        hotkey_screen: Some("cmd+KeyA".into()),
        ..Settings::default()
    };
    let _app = Harness::new(settings, &["cmd+KeyB"], cx);
    cx.update(|cx| AppState::report_start_problems(None, cx));
    let expected = [
        "Das Tastenkürzel für „Fenster“ gilt nicht: Schon von einer anderen App belegt. In den Einstellungen lässt es sich ändern.",
    ];
    assert_eq!(errors(cx), expected);

    let clear = |s: &mut Settings| s.set_hotkey(CaptureMode::Screen, None);
    cx.update(|cx| AppState::change_settings(Duration::ZERO, clear, cx));
    open(AppState::show_library, cx);
    assert_eq!(errors(cx), expected, "danach nur noch in den Einstellungen");
}

#[gpui::test]
fn settings_open_only_once(cx: &mut TestAppContext) {
    let _app = Harness::new(Settings::default(), &[], cx);
    let mut library = open(AppState::show_library, cx);
    library.simulate_keystrokes("cmd-,");
    library.run_until_parked();
    assert_eq!(cx.windows().len(), 2);
    library.simulate_keystrokes("cmd-,");
    library.run_until_parked();
    assert_eq!(cx.windows().len(), 2);
}

#[gpui::test]
fn everything_fits_without_scrolling(cx: &mut TestAppContext) {
    nothing_to_scroll(cx);
}

#[gpui::test]
fn everything_fits_without_scrolling_in_english(cx: &mut TestAppContext) {
    with_language(Language::English, || nothing_to_scroll(cx));
}

fn nothing_to_scroll(cx: &mut TestAppContext) {
    let _app = Harness::new(Settings::default(), &[], cx);
    let mut window = open(AppState::show_settings, cx);
    stays_in_place(&mut window);
}

#[gpui::test]
fn updates_fit_without_scrolling(cx: &mut TestAppContext) {
    let _app = Harness::new(Settings::default(), &[], cx);
    with_updater(cx);
    stays_in_place(&mut open_update_settings(cx));
}

/// Breiter als in Wirklichkeit: Die Testschrift bräche sonst Hinweise um, die in der
/// App in eine Zeile passen.
fn open_update_settings(cx: &mut TestAppContext) -> VisualTestContext {
    let mut window = open(AppState::show_settings, cx);
    let height = window.update(|window, _| window.viewport_size().height);
    window.simulate_resize(size(px(760.), height));
    window.run_until_parked();
    window
}

fn stays_in_place(window: &mut VisualTestContext) {
    let before = window.debug_bounds("after-show").unwrap();
    window.simulate_event(ScrollEvent {
        position: before.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-500.))),
        ..Default::default()
    });
    assert_eq!(window.debug_bounds("after-show").unwrap(), before);
}

/// Die Testschrift ist breiter als die echte, deshalb nicht bei der kleinsten Breite.
#[gpui::test]
fn every_choice_after_a_capture_fits_and_is_saved(cx: &mut TestAppContext) {
    choices_after_a_capture_fit(cx);
}

#[gpui::test]
fn english_choices_after_a_capture_fit(cx: &mut TestAppContext) {
    with_language(Language::English, || choices_after_a_capture_fit(cx));
}

fn choices_after_a_capture_fit(cx: &mut TestAppContext) {
    let app = Harness::new(Settings::default(), &[], cx);
    let mut window = open(AppState::show_settings, cx);
    for (button, chosen) in [
        ("after-edit", AfterCapture::OpenEditor),
        ("after-stay", AfterCapture::StayInBackground),
        ("after-show", AfterCapture::ShowLibrary),
    ] {
        let bounds = window.debug_bounds(button).unwrap();
        assert!(
            bounds.left() >= px(16.) && bounds.right() <= px(544.),
            "{button}: {bounds:?}"
        );
        click(button, &mut window);
        window.run_until_parked();
        assert_eq!(app.saved().after_capture, chosen);
    }
}

#[test]
fn menu_offers_updates_only_with_an_updater() {
    let names = |has_updater| -> Vec<SharedString> {
        let items = menus::app_menu(has_updater).items.into_iter();
        let name = |item| match item {
            MenuItem::Action { name, .. } => Some(name),
            _ => None,
        };
        items.filter_map(name).collect()
    };
    let usual = [strings::menu_settings(), strings::menu_quit()];
    assert_eq!(names(false), usual);
    assert_eq!(names(true)[0], strings::menu_check_updates());
    assert_eq!(names(true)[1..], usual);
}

#[gpui::test]
fn checking_from_the_menu_asks_the_updater(cx: &mut TestAppContext) {
    let _app = Harness::new(Settings::default(), &[], cx);
    let mut library = open(AppState::show_library, cx);
    library.dispatch_action(menus::CheckForUpdates);
    library.run_until_parked();
    let updater = with_updater(cx);
    assert_eq!(updater.checks.get(), 0);
    library.dispatch_action(menus::CheckForUpdates);
    library.run_until_parked();
    assert_eq!(updater.checks.get(), 1);
}

#[gpui::test]
fn updater_that_fails_to_start_is_reported(cx: &mut TestAppContext) {
    let _app = Harness::new(Settings::default(), &[], cx);
    cx.update(|cx| AppState::updater_started(Err("kaputt".to_string()), cx));
    cx.read(|cx| {
        assert!(AppState::updater(cx).is_none());
        let model = AppState::model(cx);
        assert_eq!(
            model.read(cx).errors(),
            ["Die Suche nach Updates ist nicht verfügbar: kaputt"]
        );
    });
}

fn end_capture(job: JobGuard, cx: &mut TestAppContext) {
    cx.update(|cx| AppState::capture_ended(Ok(Captured::default()), job, cx));
    cx.run_until_parked();
}

#[gpui::test]
fn postponed_update_is_shown_after_the_last_capture(cx: &mut TestAppContext) {
    let _app = Harness::new(Settings::default(), &[], cx);
    let updater = with_updater(cx);
    let (jobs, gate) = cx.read(|cx| (AppState::jobs(cx), AppState::update_gate(cx)));
    let first = jobs.start(Job::Capture).unwrap();
    let second = jobs.start(Job::Capture).unwrap();
    assert!(!gate.may_show());
    end_capture(first, cx);
    assert_eq!(updater.checks.get(), 0);
    end_capture(second, cx);
    assert_eq!(updater.checks.get(), 1);
    let third = jobs.start(Job::Capture).unwrap();
    end_capture(third, cx);
    assert_eq!(updater.checks.get(), 1);
}

#[gpui::test]
fn postponed_update_does_not_disturb_quitting(cx: &mut TestAppContext) {
    let _app = Harness::new(Settings::default(), &[], cx);
    let updater = with_updater(cx);
    let (jobs, gate) = cx.read(|cx| (AppState::jobs(cx), AppState::update_gate(cx)));
    let capture = jobs.start(Job::Capture).unwrap();
    assert!(!gate.may_show());
    jobs.close();
    end_capture(capture, cx);
    assert_eq!(updater.checks.get(), 0);
}

#[gpui::test]
fn search_during_a_capture_waits_for_its_end(cx: &mut TestAppContext) {
    let _app = Harness::new(Settings::default(), &[], cx);
    let updater = with_updater(cx);
    let capture = cx.read(AppState::jobs).start(Job::Capture).unwrap();
    cx.update(AppState::check_for_updates);
    cx.run_until_parked();
    assert_eq!(updater.checks.get(), 0);
    end_capture(capture, cx);
    assert_eq!(updater.checks.get(), 1);
}

#[gpui::test]
fn no_capture_starts_beside_a_modal_alert(cx: &mut TestAppContext) {
    let _app = Harness::new(Settings::default(), &[], cx);
    let (jobs, gate) = cx.read(|cx| (AppState::jobs(cx), AppState::update_gate(cx)));
    gate.set_alert_open(true);
    cx.update(|cx| AppState::start_capture(CaptureMode::Screen, cx));
    assert!(jobs.pending().is_empty());
    gate.set_alert_open(false);
    cx.update(|cx| AppState::start_capture(CaptureMode::Screen, cx));
    assert_eq!(jobs.pending(), [Job::Capture]);
    cx.run_until_parked();
}

#[gpui::test]
fn updates_section_needs_an_updater(cx: &mut TestAppContext) {
    let _app = Harness::new(Settings::default(), &[], cx);
    let mut window = open(AppState::show_settings, cx);
    assert!(window.debug_bounds("check-updates").is_none());
    with_updater(cx);
    window.run_until_parked();
    assert!(window.debug_bounds("check-updates").is_some());
}

#[gpui::test]
fn update_switches_set_the_updater(cx: &mut TestAppContext) {
    let app = Harness::new(Settings::default(), &[], cx);
    let updater = with_updater(cx);
    let mut window = open_update_settings(cx);
    click("check-updates", &mut window);
    window.run_until_parked();
    assert!(updater.checks_automatically.get());
    click("install-updates", &mut window);
    window.run_until_parked();
    assert!(updater.installs_automatically.get());
    click("check-updates", &mut window);
    window.run_until_parked();
    assert!(!updater.checks_automatically.get());
    assert!(!app.dir.path().join(".settings.json").exists());
}

#[gpui::test]
fn installing_needs_checking(cx: &mut TestAppContext) {
    let _app = Harness::new(Settings::default(), &[], cx);
    let updater = with_updater(cx);
    let mut window = open_update_settings(cx);
    click("install-updates", &mut window);
    window.run_until_parked();
    assert!(!updater.installs_automatically.get());
}

/// Das Häkchen im Update-Fenster ändert den Wert an der App vorbei.
#[gpui::test]
fn returning_to_the_window_shows_the_current_value(cx: &mut TestAppContext) {
    let _app = Harness::new(Settings::default(), &[], cx);
    let updater = with_updater(cx);
    let mut window = open_update_settings(cx);
    let _library = open(AppState::show_library, cx);
    updater.checks_automatically.set(true);
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    click("check-updates", &mut window);
    window.run_until_parked();
    assert!(!updater.checks_automatically.get());
}

#[gpui::test]
fn no_capture_starts_while_a_search_may_show_its_result(cx: &mut TestAppContext) {
    let _app = Harness::new(Settings::default(), &[], cx);
    let (jobs, gate) = cx.read(|cx| (AppState::jobs(cx), AppState::update_gate(cx)));
    gate.search_started();
    cx.update(|cx| AppState::start_capture(CaptureMode::Screen, cx));
    assert!(jobs.pending().is_empty());
    gate.search_ended();
    cx.update(|cx| AppState::start_capture(CaptureMode::Screen, cx));
    assert_eq!(jobs.pending(), [Job::Capture]);
    cx.run_until_parked();
}
