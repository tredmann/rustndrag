use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use image::{Rgba, RgbaImage};
use rustndrag::capture::{
    CaptureBackend, CaptureError, CaptureFlow, DisplayInfo, Frozen, Selection, WindowInfo,
};
use rustndrag::geometry::RectF;
use rustndrag::library::{CaptureMode, Entry, Store};
use rustndrag::settings::Settings;

fn rect(x: f64, y: f64, w: f64, h: f64) -> RectF {
    RectF { x, y, w, h }
}

/// Jedes Pixel kodiert seine Position: r = x % 256, g = y % 256, b = Monitor-Id.
fn coded_image(w: u32, h: u32, display: u32) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        Rgba([(x % 256) as u8, (y % 256) as u8, display as u8, 255])
    })
}

struct FakeBackend {
    permission: AtomicBool,
    displays: Vec<DisplayInfo>,
    cursor_display: u32,
    windows: Vec<WindowInfo>,
    fail_displays: AtomicBool,
    window_gone: bool,
    capture_calls: AtomicUsize,
    shown_cursor: Mutex<Vec<bool>>,
    /// (Mauszeiger, Schatten) je Fensteraufnahme.
    window_flags: Mutex<Vec<(bool, bool)>>,
    first_display_capture_at: Mutex<Option<chrono::DateTime<chrono::Local>>>,
}

impl FakeBackend {
    fn new(displays: Vec<DisplayInfo>) -> FakeBackend {
        FakeBackend {
            permission: AtomicBool::new(true),
            cursor_display: displays[0].id,
            displays,
            windows: Vec::new(),
            fail_displays: AtomicBool::new(false),
            window_gone: false,
            capture_calls: AtomicUsize::new(0),
            shown_cursor: Mutex::new(Vec::new()),
            window_flags: Mutex::new(Vec::new()),
            first_display_capture_at: Mutex::new(None),
        }
    }

    fn retina() -> FakeBackend {
        FakeBackend::new(vec![display(1, rect(0., 0., 100., 80.), 2.)])
    }

    fn calls(&self) -> usize {
        self.capture_calls.load(Ordering::SeqCst)
    }
}

fn display(id: u32, frame: RectF, scale: f32) -> DisplayInfo {
    DisplayInfo { id, frame, scale }
}

fn window(id: u32, frame: RectF, app: &str, title: Option<&str>) -> WindowInfo {
    WindowInfo {
        id,
        frame,
        app_name: app.to_string(),
        title: title.map(str::to_string),
    }
}

impl CaptureBackend for FakeBackend {
    fn has_permission(&self) -> bool {
        self.permission.load(Ordering::SeqCst)
    }
    fn request_permission(&self) {}
    fn displays(&self) -> Result<Vec<DisplayInfo>, CaptureError> {
        if self.fail_displays.load(Ordering::SeqCst) {
            return Err(CaptureError::System("kaputt".into()));
        }
        Ok(self.displays.clone())
    }
    fn display_under_cursor(&self) -> Result<u32, CaptureError> {
        Ok(self.cursor_display)
    }
    fn capture_display(&self, id: u32, show_cursor: bool) -> Result<RgbaImage, CaptureError> {
        self.capture_calls.fetch_add(1, Ordering::SeqCst);
        self.shown_cursor.lock().unwrap().push(show_cursor);
        self.first_display_capture_at
            .lock()
            .unwrap()
            .get_or_insert_with(chrono::Local::now);
        std::thread::sleep(std::time::Duration::from_millis(5));
        let d = self
            .displays
            .iter()
            .find(|d| d.id == id)
            .ok_or(CaptureError::DisplayGone)?;
        Ok(coded_image(
            (d.frame.w * f64::from(d.scale)) as u32,
            (d.frame.h * f64::from(d.scale)) as u32,
            id,
        ))
    }
    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
        Ok(self.windows.clone())
    }
    fn capture_window(
        &self,
        id: u32,
        show_cursor: bool,
        shadow: bool,
    ) -> Result<RgbaImage, CaptureError> {
        self.capture_calls.fetch_add(1, Ordering::SeqCst);
        self.window_flags
            .lock()
            .unwrap()
            .push((show_cursor, shadow));
        if self.window_gone {
            return Err(CaptureError::WindowGone);
        }
        let w = self.windows.iter().find(|w| w.id == id).unwrap();
        // Immer 2x; mit Schatten ist das Bild 20 Pixel breiter als das Fenster.
        let extra = if shadow { 20 } else { 0 };
        Ok(coded_image(
            (w.frame.w * 2.) as u32 + extra,
            (w.frame.h * 2.) as u32,
            99,
        ))
    }
}

struct Fixture {
    backend: Arc<FakeBackend>,
    flow: CaptureFlow,
    store: Store,
    settings: Settings,
    _dir: tempfile::TempDir,
}

fn fixture(backend: FakeBackend) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("library")).unwrap();
    let backend = Arc::new(backend);
    Fixture {
        flow: CaptureFlow::new(backend.clone(), store.clone()),
        backend,
        store,
        settings: Settings::default(),
        _dir: dir,
    }
}

impl Fixture {
    fn entries(&self) -> Vec<Entry> {
        let mut entries = self.store.load().unwrap().entries;
        entries.sort_by(|a, b| a.meta.name.cmp(&b.meta.name));
        entries
    }
    fn begin(&self) -> Frozen {
        self.flow.begin().unwrap().expect("begin lief schon")
    }
}

#[test]
fn missing_permission_stores_nothing() {
    let mut backend = FakeBackend::retina();
    backend.permission = AtomicBool::new(false);
    let f = fixture(backend);

    assert!(matches!(
        f.flow.begin(),
        Err(CaptureError::PermissionMissing)
    ));
    assert!(matches!(
        f.flow.capture_screens(&f.settings),
        Err(CaptureError::PermissionMissing)
    ));
    assert_eq!(f.backend.calls(), 0);
    assert!(f.entries().is_empty());
}

#[test]
fn region_is_cropped_from_frozen_image() {
    let f = fixture(FakeBackend::retina());
    let frozen = f.begin();
    let sel = Selection::Region {
        display: 1,
        rect: rect(10., 20., 50., 10.),
    };
    // 2x-Monitor: 10/20/50/10 Punkte sind 20/40/100/20 Pixel.
    let entry = f.flow.finish(frozen, sel, &f.settings).unwrap().unwrap();

    assert_eq!((entry.meta.width, entry.meta.height), (100, 20));
    assert_eq!(entry.meta.scale, 2.0);
    assert_eq!(entry.meta.mode, CaptureMode::Region);
    let stored = image::open(entry.original_path()).unwrap().to_rgba8();
    assert_eq!(stored.dimensions(), (100, 20));
    assert_eq!(stored.get_pixel(0, 0), &Rgba([20, 40, 1, 255]));
    assert_eq!(stored.get_pixel(99, 19), &Rgba([119, 59, 1, 255]));
}

#[test]
fn cancel_stores_nothing() {
    let f = fixture(FakeBackend::retina());
    let frozen = f.begin();
    assert!(
        f.flow
            .finish(frozen, Selection::Cancelled, &f.settings)
            .unwrap()
            .is_none()
    );
    assert!(f.entries().is_empty());
}

#[test]
fn click_without_drag_stores_nothing() {
    let f = fixture(FakeBackend::retina());
    let frozen = f.begin();
    let sel = Selection::Region {
        display: 1,
        rect: rect(30., 30., 1., 1.),
    };
    assert!(f.flow.finish(frozen, sel, &f.settings).unwrap().is_none());
    assert!(f.entries().is_empty());
}

#[test]
fn window_metadata_is_kept() {
    let mut backend = FakeBackend::retina();
    let win = window(7, rect(10., 10., 40., 30.), "Safari", Some("Startseite"));
    backend.windows = vec![win.clone()];
    let f = fixture(backend);
    let frozen = f.begin();

    let entry = f
        .flow
        .finish(frozen, Selection::Window(win), &f.settings)
        .unwrap()
        .unwrap();

    assert_eq!(entry.meta.mode, CaptureMode::Window);
    assert_eq!(entry.meta.app_name.as_deref(), Some("Safari"));
    assert_eq!(entry.meta.window_title.as_deref(), Some("Startseite"));
    assert_eq!((entry.meta.width, entry.meta.height), (80, 60));
    assert_eq!(entry.meta.scale, 2.0);
    assert_eq!(f.entries().len(), 1);
}

#[test]
fn closed_window_reports_error() {
    let mut backend = FakeBackend::retina();
    let win = window(7, rect(10., 10., 40., 30.), "Safari", None);
    backend.windows = vec![win.clone()];
    backend.window_gone = true;
    let f = fixture(backend);
    let frozen = f.begin();

    let result = f.flow.finish(frozen, Selection::Window(win), &f.settings);

    assert!(matches!(result, Err(CaptureError::WindowGone)));
    assert!(f.entries().is_empty());
}

#[test]
fn second_begin_is_ignored() {
    let mut backend = FakeBackend::retina();
    let win = window(7, rect(10., 10., 40., 30.), "Safari", None);
    backend.windows = vec![win.clone()];
    backend.window_gone = true;
    let f = fixture(backend);

    let first = f.begin();
    assert!(f.flow.begin().unwrap().is_none());

    // Nach Abbruch geht es wieder.
    f.flow
        .finish(first, Selection::Cancelled, &f.settings)
        .unwrap();
    let second = f.begin();
    assert!(f.flow.begin().unwrap().is_none());

    // Auch nach einem Fehler in finish.
    assert!(
        f.flow
            .finish(second, Selection::Window(win), &f.settings)
            .is_err()
    );
    let third = f.begin();
    assert!(f.flow.begin().unwrap().is_none());

    // Und nach einer normalen Aufnahme.
    let sel = Selection::Region {
        display: 1,
        rect: rect(0., 0., 20., 20.),
    };
    f.flow.finish(third, sel, &f.settings).unwrap().unwrap();
    assert!(f.flow.begin().unwrap().is_some());
}

#[test]
fn all_displays_creates_one_entry_each() {
    let mut backend = FakeBackend::new(vec![
        display(1, rect(0., 0., 100., 80.), 2.),
        display(2, rect(100., 0., 60., 40.), 1.),
    ]);
    backend.cursor_display = 2;
    let mut f = fixture(backend);

    // Aus: nur der Monitor unter dem Mauszeiger.
    f.settings.all_displays = false;
    let one = f.flow.capture_screens(&f.settings).unwrap().entries;
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].meta.name, "screenshot_1");
    assert_eq!((one[0].meta.width, one[0].meta.height), (60, 40));
    assert_eq!(one[0].meta.mode, CaptureMode::Screen);
    assert_eq!(one[0].meta.app_name, None);

    // An: ein Eintrag pro Monitor, die Namen laufen weiter.
    f.settings.all_displays = true;
    let both = f.flow.capture_screens(&f.settings).unwrap().entries;
    assert_eq!(both.len(), 2);
    assert_eq!(both[0].meta.name, "screenshot_2");
    assert_eq!(both[1].meta.name, "screenshot_3");
    assert_eq!((both[0].meta.width, both[0].meta.scale), (200, 2.0));
    assert_eq!(f.entries().len(), 3);
}

#[test]
fn region_on_second_display_uses_its_image_and_global_position() {
    let mut backend = FakeBackend::new(vec![
        display(1, rect(0., 0., 100., 80.), 2.),
        display(2, rect(-60., -10., 60., 40.), 1.),
    ]);
    backend.windows = vec![
        // Vorderstes zuerst: das kleine Fenster verdeckt das große.
        window(10, rect(-40., 0., 20., 20.), "Notizen", None),
        window(11, rect(-60., -10., 60., 40.), "Terminal", None),
        window(12, rect(0., 0., 100., 80.), "Safari", None),
    ];
    let f = fixture(backend);
    let frozen = f.begin();
    // Mitte global: (-60+10+10, -10+5+5) = (-40, 0), das ist die obere linke Ecke von Notizen.
    let sel = Selection::Region {
        display: 2,
        rect: rect(10., 5., 20., 10.),
    };

    let entry = f.flow.finish(frozen, sel, &f.settings).unwrap().unwrap();

    assert_eq!(entry.meta.app_name.as_deref(), Some("Notizen"));
    assert_eq!(entry.meta.scale, 1.0);
    let stored = image::open(entry.original_path()).unwrap().to_rgba8();
    assert_eq!(stored.dimensions(), (20, 10));
    assert_eq!(stored.get_pixel(0, 0), &Rgba([10, 5, 2, 255]));
}

#[test]
fn begin_releases_flag_when_backend_fails() {
    let f = fixture(FakeBackend::retina());
    f.backend.fail_displays.store(true, Ordering::SeqCst);
    assert!(matches!(f.flow.begin(), Err(CaptureError::System(_))));

    f.backend.fail_displays.store(false, Ordering::SeqCst);
    assert!(f.flow.begin().unwrap().is_some());
}

#[test]
fn capture_screens_is_ignored_while_a_capture_runs() {
    let f = fixture(FakeBackend::retina());
    let frozen = f.begin();
    let calls = f.backend.calls();

    let ignored = f.flow.capture_screens(&f.settings).unwrap();
    assert!(ignored.entries.is_empty() && ignored.failure.is_none());
    assert_eq!(f.backend.calls(), calls);
    assert!(f.entries().is_empty());

    // Das Flag gehört weiter dem laufenden begin.
    assert!(f.flow.begin().unwrap().is_none());
    f.flow
        .finish(frozen, Selection::Cancelled, &f.settings)
        .unwrap();
    let captured = f.flow.capture_screens(&f.settings).unwrap();
    assert_eq!(captured.entries.len(), 1);
}

#[test]
fn window_capture_checks_permission_again_in_finish() {
    let mut backend = FakeBackend::retina();
    let win = window(7, rect(10., 10., 40., 30.), "Safari", None);
    backend.windows = vec![win.clone()];
    let f = fixture(backend);
    let frozen = f.begin();
    let calls = f.backend.calls();

    f.backend.permission.store(false, Ordering::SeqCst);
    let result = f.flow.finish(frozen, Selection::Window(win), &f.settings);

    assert!(matches!(result, Err(CaptureError::PermissionMissing)));
    assert_eq!(f.backend.calls(), calls);
    assert!(f.entries().is_empty());
    f.backend.permission.store(true, Ordering::SeqCst);
    assert!(f.flow.begin().unwrap().is_some());
}

#[test]
fn window_scale_comes_from_the_display_with_most_overlap() {
    let mut backend = FakeBackend::new(vec![
        display(1, rect(0., 0., 100., 80.), 2.),
        display(2, rect(100., 0., 60., 40.), 1.),
    ]);
    // 10 Punkte liegen auf Monitor 1, 50 auf Monitor 2.
    let straddling = window(7, rect(90., 0., 60., 40.), "Safari", None);
    // Liegt auf keinem Monitor: der erste Monitor gilt.
    let nowhere = window(8, rect(500., 500., 50., 50.), "Notizen", None);
    backend.windows = vec![straddling.clone(), nowhere.clone()];
    let mut f = fixture(backend);
    // Mit Schatten ist das Bild breiter als das Fenster mal Skala.
    f.settings.window_shadow = true;

    let frozen = f.begin();
    let a = f
        .flow
        .finish(frozen, Selection::Window(straddling), &f.settings)
        .unwrap()
        .unwrap();
    assert_eq!(a.meta.scale, 1.0);
    assert_eq!(a.meta.width, 140);

    let frozen = f.begin();
    let b = f
        .flow
        .finish(frozen, Selection::Window(nowhere), &f.settings)
        .unwrap()
        .unwrap();
    assert_eq!(b.meta.scale, 2.0);
}

#[test]
fn region_time_is_the_time_of_begin() {
    let f = fixture(FakeBackend::retina());
    let frozen = f.begin();
    std::thread::sleep(std::time::Duration::from_millis(30));
    let sel = Selection::Region {
        display: 1,
        rect: rect(0., 0., 20., 20.),
    };

    let entry = f.flow.finish(frozen, sel, &f.settings).unwrap().unwrap();

    // Genommen vor der ersten Monitoraufnahme, nicht danach und nicht in finish.
    let first_capture = f.backend.first_display_capture_at.lock().unwrap().unwrap();
    assert!(entry.meta.captured_at <= first_capture);
}

#[test]
fn cursor_and_shadow_settings_reach_the_backend() {
    let mut backend = FakeBackend::retina();
    let win = window(7, rect(10., 10., 40., 30.), "Safari", None);
    backend.windows = vec![win.clone()];
    let mut f = fixture(backend);
    f.settings.show_cursor = false;
    f.settings.window_shadow = true;

    let frozen = f.begin();
    f.flow
        .finish(frozen, Selection::Window(win), &f.settings)
        .unwrap();
    f.flow.capture_screens(&f.settings).unwrap();
    assert_eq!(*f.backend.shown_cursor.lock().unwrap(), vec![false, false]);
    assert_eq!(*f.backend.window_flags.lock().unwrap(), vec![(false, true)]);

    f.backend.shown_cursor.lock().unwrap().clear();
    f.backend.window_flags.lock().unwrap().clear();
    f.settings.show_cursor = true;
    f.settings.window_shadow = false;
    let win = f.backend.windows[0].clone();
    let frozen = f.begin();
    f.flow
        .finish(frozen, Selection::Window(win), &f.settings)
        .unwrap();
    f.flow.capture_screens(&f.settings).unwrap();
    // Das Standbild ist immer ohne Mauszeiger, sonst stünde er im Bereich dort,
    // wo er beim Auslösen war.
    assert_eq!(*f.backend.shown_cursor.lock().unwrap(), vec![false, true]);
    assert_eq!(*f.backend.window_flags.lock().unwrap(), vec![(true, false)]);
}

/// Die Library lässt sich nicht auflisten, neue Ordner entstehen aber noch.
#[test]
fn capture_is_saved_even_if_the_names_are_unknown() {
    let f = fixture(FakeBackend::retina());
    f.flow.capture_screens(&f.settings).unwrap();
    let root = f._dir.path().join("library");
    let mode = |mode| fs::set_permissions(&root, fs::Permissions::from_mode(mode)).unwrap();

    let frozen = f.begin();
    mode(0o300);
    assert!(
        f.store.load().is_err(),
        "der Test braucht eine Library ohne Leserecht"
    );
    let sel = Selection::Region {
        display: 1,
        rect: rect(0., 0., 20., 20.),
    };
    let region = f.flow.finish(frozen, sel, &f.settings);
    let screens = f.flow.capture_screens(&f.settings);
    mode(0o755);

    assert_eq!(region.unwrap().unwrap().meta.name, "screenshot_1");
    assert_eq!(screens.unwrap().entries[0].meta.name, "screenshot_1");
    assert_eq!(f.entries().len(), 3);
}

#[test]
fn app_name_uses_the_centre_of_the_clamped_selection() {
    let mut backend = FakeBackend::retina();
    backend.windows = vec![window(10, rect(0., 0., 30., 80.), "Links", None)];
    let f = fixture(backend);
    let frozen = f.begin();
    // Roh liegt die Mitte bei x = -30 (kein Fenster), begrenzt auf den Monitor bei x = 20.
    let sel = Selection::Region {
        display: 1,
        rect: rect(-100., 10., 140., 20.),
    };

    let entry = f.flow.finish(frozen, sel, &f.settings).unwrap().unwrap();

    assert_eq!(entry.meta.app_name.as_deref(), Some("Links"));
}
