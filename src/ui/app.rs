//! App-Zustand: Pfade, Einstellungen, die Fenster und der einzige Weg, eine
//! Aufnahme zu starten.

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt as _;
use futures::future::{Either, select};
use gpui::{
    AnyView, AnyWindowHandle, App, AppContext as _, AsyncApp, Entity, Global, SharedString,
    WeakEntity, Window, WindowId, WindowOptions, px, size,
};
use gpui_component::Root;

use super::jobs::{Job, JobGuard, Jobs};
use super::library_window::LibraryWindow;
use super::model::LibraryModel;
use super::preview::{Preview, Viewer};
use super::strings;
use super::theme;
use super::title_row;
use super::updates::{UpdateGate, Updater};
use crate::capture::{CaptureBackend, CaptureError, CaptureFlow, Captured, Frozen, Selection};
use crate::hotkeys::{HotkeyError, Hotkeys, SystemRegistrar};
use crate::library::{CaptureMode, Store, StoreError};
use crate::overlay::{OverlayMode, PreviewLoader, preview_loader, run_overlay};
use crate::platform::KeyPress;
use crate::platform::quick_look::QuickLook;
use crate::settings::{self, AfterCapture, Settings};
use crate::{output, platform, thumbs};

mod editors;
mod menus;
mod preferences;
#[cfg(test)]
mod preferences_tests;
mod quit;
#[cfg(test)]
mod tests;
mod updates;

use editors::Editor;
use quit::Quitting;

const LIBRARY_VARIABLE: &str = "RUSTNDRAG_LIBRARY";
const SCREEN_CAPTURE_SETTINGS: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";
const DRAG_FILES_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// Wo die App liest und schreibt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub library: PathBuf,
    pub cache: PathBuf,
    pub settings: PathBuf,
}

impl Paths {
    /// `~/Pictures/Rustndrag Library` samt den üblichen Orten für Cache und
    /// Einstellungen, oder alles in dem Ordner aus `RUSTNDRAG_LIBRARY`.
    pub fn from_env() -> Result<Paths, String> {
        Paths::resolve(env::var_os(LIBRARY_VARIABLE))
    }

    /// Mit `library` liegen Cache und Einstellungen versteckt in diesem Ordner,
    /// damit Tests nie die echten des Nutzers berühren.
    pub fn resolve(library: Option<OsString>) -> Result<Paths, String> {
        if let Some(library) = library {
            // Leer ist fast immer ein Versehen im Skript. Die echte Library wäre
            // dann genau das, was nicht gemeint war.
            if library.is_empty() {
                return Err(strings::empty_library_variable().to_string());
            }
            // Das Herausziehen braucht absolute Pfade.
            let library = std::path::absolute(library).map_err(|err| err.to_string())?;
            return Ok(Paths {
                cache: library.join(".cache"),
                settings: library.join(".settings.json"),
                library,
            });
        }
        let home = env::var_os("HOME").filter(|home| !home.is_empty());
        let (Some(home), Some(cache), Some(settings)) =
            (home, output::default_cache_dir(), settings::default_path())
        else {
            return Err(strings::no_home().to_string());
        };
        Ok(Paths {
            library: Path::new(&home).join("Pictures").join("Rustndrag Library"),
            cache,
            settings,
        })
    }
}

/// Ein Fenster, das es höchstens einmal gibt.
enum WindowSlot {
    Closed,
    Opening,
    Open(AnyWindowHandle),
}

impl WindowSlot {
    fn is(&self, id: WindowId) -> bool {
        matches!(self, WindowSlot::Open(handle) if handle.window_id() == id)
    }
}

/// Wie `AppState::show_window` ein Fenster öffnet.
struct WindowKind {
    slot: fn(&mut AppState) -> &mut WindowSlot,
    options: fn(&App) -> WindowOptions,
    build: fn(&mut Window, &mut App) -> AnyView,
    /// Meldet, dass es sich nicht öffnen ließ.
    failed: fn(&mut App),
}

const LIBRARY_WINDOW: WindowKind = WindowKind {
    slot: |state| &mut state.window,
    options: window_options,
    build: |window, cx| {
        let view = cx.new(|cx| LibraryWindow::new(window, cx));
        cx.global_mut::<AppState>().view = view.downgrade();
        view.into()
    },
    failed: |cx| AppState::report(strings::window_not_opened(), cx),
};

pub struct AppState {
    model: Entity<LibraryModel>,
    store: Option<Store>,
    /// Sonst die Meldung, warum sich die Library nicht öffnen ließ.
    flow: Result<Arc<CaptureFlow>, SharedString>,
    backend: Arc<dyn CaptureBackend>,
    settings: Settings,
    paths: Paths,
    exit: Rc<dyn Fn(&mut App)>,
    quitting: Quitting,
    window: WindowSlot,
    settings_window: WindowSlot,
    editors: Vec<Editor>,
    /// Das letzte Fenster ging während einer Aufnahme zu.
    quit_after_capture: bool,
    hotkeys: Hotkeys,
    /// Modi, deren Kombination aus den Einstellungen nicht gilt.
    hotkey_errors: Vec<(CaptureMode, HotkeyError)>,
    /// Ein Feld nimmt gerade eine Kombination auf.
    hotkeys_suspended: bool,
    /// Woher die Hotkey-Felder den Tastendruck bekommen, der gerade ankommt.
    key_press: fn() -> Option<KeyPress>,
    /// Ob die linke Maustaste gerade gedrückt ist.
    mouse_pressed: fn() -> bool,
    view: WeakEntity<LibraryWindow>,
    /// Nur in Releases, siehe `start_updater`.
    updater: Option<Rc<dyn Updater>>,
    update_gate: Rc<UpdateGate>,
    /// Fehlt in Tests, dann gibt es keine Vorschau.
    preview: Option<Rc<Preview>>,
    /// Ob die Kopien fehlender Einträge schon aufgeräumt sind.
    swept: bool,
    /// Ob Änderungen auf die Platte dürfen. Sonst gelten sie nur bis zum Beenden.
    keeps_settings: bool,
    /// Ob gerade Einstellungen gespeichert werden. Das übernimmt auch `unsaved`.
    saving: bool,
    /// Ein Auftrag für jede Änderung, die beim laufenden Speichern noch fehlt.
    unsaved: Vec<JobGuard>,
}

impl Global for AppState {}

/// Startet die Oberfläche: Einstellungen und Library öffnen, Fenster zeigen,
/// dann die Einträge laden.
pub fn launch(paths: Paths, backend: Arc<dyn CaptureBackend>, cx: &mut App) {
    theme::init(cx);
    cx.activate(true);
    let mut requests = platform::quit_requests();
    cx.spawn(async move |cx| {
        while requests.next().await.is_some() {
            cx.update(|cx| {
                if cx.has_global::<AppState>() {
                    AppState::quit(cx);
                } else {
                    // Noch beim Start, es gibt nichts zu verlieren.
                    cx.quit();
                }
            });
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        let on_disk = paths.clone();
        let ((settings, problem), store) = cx
            .background_spawn(async move {
                (
                    Settings::load(&on_disk.settings),
                    Store::open(on_disk.library),
                )
            })
            .await;
        cx.update(|cx| {
            let hotkeys = Hotkeys::new(Box::new(SystemRegistrar::new()));
            AppState::init(paths, store, settings, backend, hotkeys, cx);
            match QuickLook::new() {
                Some(viewer) => AppState::set_viewer(Rc::new(viewer), cx),
                None => eprintln!("Keine Vorschau: nicht auf dem Hauptthread gestartet"),
            }
            AppState::listen_for_hotkeys(cx);
            AppState::report_start_problems(problem, cx);
            AppState::show_library(cx);
            AppState::load_library(cx);
            AppState::clean_drag_files(cx);
            AppState::start_updater(cx);
        });
    })
    .detach();
}

impl AppState {
    /// Legt den Zustand an, bindet Menü und Tasten und meldet die Hotkeys an.
    /// Öffnet noch kein Fenster.
    pub fn init(
        paths: Paths,
        store: Result<Store, StoreError>,
        settings: Settings,
        backend: Arc<dyn CaptureBackend>,
        hotkeys: Hotkeys,
        cx: &mut App,
    ) {
        let (store, flow) = match store {
            Ok(store) => {
                let flow = CaptureFlow::new(backend.clone(), store.clone());
                (Some(store), Ok(Arc::new(flow)))
            }
            Err(err) => (None, Err(SharedString::from(strings::open_failed(&err)))),
        };
        let model = cx.new(|_| LibraryModel::new(store.clone()));
        model.update(cx, |model, _| model.set_cache(paths.cache.clone()));
        if let Err(reason) = &flow {
            let reason = reason.clone();
            model.update(cx, |model, cx| model.report(reason, cx));
        }
        let update_gate = Rc::new(UpdateGate::new(model.read(cx).jobs().clone()));
        cx.set_global(AppState {
            model,
            store,
            flow,
            backend,
            settings,
            paths,
            exit: Rc::new(|cx| cx.quit()),
            quitting: Quitting::No,
            window: WindowSlot::Closed,
            settings_window: WindowSlot::Closed,
            editors: Vec::new(),
            quit_after_capture: false,
            hotkeys,
            hotkey_errors: Vec::new(),
            hotkeys_suspended: false,
            key_press: platform::current_key_press,
            mouse_pressed: platform::is_left_mouse_pressed,
            view: WeakEntity::new_invalid(),
            updater: None,
            update_gate,
            preview: None,
            swept: false,
            keeps_settings: true,
            saving: false,
            unsaved: Vec::new(),
        });
        menus::bind_actions(cx);
        // Nur ein Netz für Wege an `quit` vorbei: GPUI wartet hier 200 ms.
        cx.on_app_quit(|cx| {
            AppState::commit_open_name(cx);
            AppState::commit_editors(cx);
            let jobs = AppState::jobs(cx);
            jobs.close();
            async move { jobs.settled().await }
        })
        .detach();
        cx.on_window_closed(|cx, id| AppState::window_closed(id, cx))
            .detach();
        AppState::apply_hotkeys(cx);
    }

    pub fn model(cx: &App) -> Entity<LibraryModel> {
        cx.global::<AppState>().model.clone()
    }

    pub(super) fn jobs(cx: &App) -> Jobs {
        cx.global::<AppState>().model.read(cx).jobs().clone()
    }

    pub(super) fn settings(cx: &App) -> &Settings {
        &cx.global::<AppState>().settings
    }

    pub(super) fn cache_dir(cx: &App) -> &Path {
        &cx.global::<AppState>().paths.cache
    }

    /// Ob die linke Maustaste gedrückt ist, unabhängig von wartenden Ereignissen.
    pub(super) fn is_mouse_pressed(cx: &App) -> bool {
        (cx.global::<AppState>().mouse_pressed)()
    }

    /// Ersetzt die Abfrage der Maustaste, für Tests.
    pub fn set_mouse_pressed(pressed: fn() -> bool, cx: &mut App) {
        cx.global_mut::<AppState>().mouse_pressed = pressed;
    }

    /// Der einzige Einstieg für Knöpfe, Menü und Hotkeys. Läuft schon eine
    /// Aufnahme, wird die App beendet oder zeigt Sparkle gerade das Ergebnis einer
    /// Suche, passiert nichts.
    pub fn start_capture(mode: CaptureMode, cx: &mut App) {
        let state = cx.global::<AppState>();
        if state.update_gate.blocks_capture() {
            return;
        }
        let settings = state.settings.clone();
        let flow = match &state.flow {
            Ok(flow) => flow.clone(),
            Err(reason) => {
                let reason = reason.clone();
                AppState::report(reason, cx);
                AppState::show_library(cx);
                return;
            }
        };
        let previews = preview_loader(state.backend.clone());
        let jobs = AppState::jobs(cx);
        let Some(job) = jobs.start(Job::Capture) else {
            return;
        };
        cx.spawn(async move |cx| {
            let result = capture(flow, mode, settings, previews, &job, cx).await;
            cx.update(|cx| AppState::capture_ended(result, job, cx));
        })
        .detach();
    }

    fn capture_ended(result: Result<Captured, CaptureError>, job: JobGuard, cx: &mut App) {
        let model = AppState::model(cx);
        let Captured { entries, failure } = result.unwrap_or_else(|err| Captured {
            entries: Vec::new(),
            failure: Some(err),
        });
        if failure.is_some() {
            job.fail();
        }
        drop(job);
        let leaving = cx.global::<AppState>().quit_after_capture
            && AppState::is_unattended(cx)
            && failure.is_none();
        // Ein zweiter Auslöser endet sofort, während die erste Auswahl noch offen
        // ist. Beenden bräche sie ab, also entscheidet erst die letzte Aufnahme.
        let last = !AppState::jobs(cx).pending().contains(&Job::Capture);
        cx.global_mut::<AppState>().quit_after_capture = leaving && !last;
        let only = match &entries[..] {
            [entry] => Some(entry.id.clone()),
            _ => None,
        };
        let is_empty = entries.is_empty();
        // Auch neben einem Fehler: Von mehreren Monitoren können einzelne gelingen.
        model.update(cx, |model, cx| {
            for entry in entries {
                model.added(entry, cx);
            }
        });
        match failure {
            // Abgebrochen, zu klein oder es lief schon eine Aufnahme.
            None if is_empty => {}
            None => {
                if leaving || AppState::jobs(cx).is_closed() {
                    // Die App endet gleich.
                } else {
                    match (AppState::settings(cx).after_capture, only) {
                        (AfterCapture::StayInBackground, _) => {}
                        (AfterCapture::OpenEditor, Some(id)) => AppState::show_editor(&id, cx),
                        (AfterCapture::OpenEditor, None) | (AfterCapture::ShowLibrary, _) => {
                            AppState::show_library(cx)
                        }
                    }
                }
            }
            // Fehler zeigen das Fenster immer, sonst blieben sie unbemerkt.
            Some(CaptureError::PermissionMissing) => {
                model.update(cx, |model, cx| model.report_missing_permission(cx));
                AppState::show_library(cx);
            }
            Some(err) => {
                AppState::report(strings::capture_failed(&err), cx);
                AppState::show_library(cx);
            }
        }
        if leaving && last {
            AppState::quit(cx);
        } else if last {
            AppState::show_postponed_update(cx);
        }
    }

    /// Ersetzt das Ende des Programms, für Tests.
    pub fn set_exit(exit: impl Fn(&mut App) + 'static, cx: &mut App) {
        cx.global_mut::<AppState>().exit = Rc::new(exit);
    }

    /// Gilt für Library-Fenster, die danach geöffnet werden.
    pub fn set_viewer(viewer: Rc<dyn Viewer>, cx: &mut App) {
        cx.global_mut::<AppState>().preview = Some(Rc::new(Preview::new(viewer)));
    }

    pub(super) fn preview(cx: &App) -> Option<Rc<Preview>> {
        cx.global::<AppState>().preview.clone()
    }

    pub fn report(message: impl Into<SharedString>, cx: &mut App) {
        AppState::model(cx).update(cx, |model, cx| model.report(message, cx));
    }

    /// Sorgt dafür, dass gerade Gemeldetes zu sehen ist, obwohl das Fenster dazu fehlt.
    /// Ein laufendes Beenden zeigt es selbst und bleibt dafür einmal offen.
    pub(super) fn show_reported(cx: &mut App) {
        let jobs = AppState::jobs(cx);
        if jobs.is_closed() {
            jobs.fail();
        } else {
            AppState::show_library(cx);
        }
    }

    /// Holt das Library-Fenster nach vorn und öffnet es, falls es zu ist.
    pub fn show_library(cx: &mut App) {
        AppState::show_window(&LIBRARY_WINDOW, cx);
    }

    fn show_window(kind: &'static WindowKind, cx: &mut App) {
        // Während eines Fenster-Ereignisses fehlt das Fenster in der App-Liste.
        cx.defer(move |cx| {
            let slot = (kind.slot)(cx.global_mut::<AppState>());
            match *slot {
                WindowSlot::Opening => return,
                WindowSlot::Open(handle) => {
                    let shown = handle.update(cx, |_, window, _| window.activate_window());
                    match shown {
                        Ok(()) => return cx.activate(true),
                        Err(err) => eprintln!("Fenster nicht erreichbar: {err:#}"),
                    }
                }
                WindowSlot::Closed => {}
            }
            *(kind.slot)(cx.global_mut::<AppState>()) = WindowSlot::Opening;
            let opening = cx.open_window((kind.options)(cx), |window, cx| {
                let view = (kind.build)(window, cx);
                cx.new(|cx| Root::new(view, window, cx))
            });
            cx.spawn(async move |cx| {
                let opened = opening.await;
                cx.update(|cx| match opened {
                    Ok(handle) => {
                        *(kind.slot)(cx.global_mut::<AppState>()) = WindowSlot::Open(handle.into());
                        cx.activate(true);
                    }
                    Err(err) => {
                        eprintln!("Fenster nicht geöffnet: {err:#}");
                        *(kind.slot)(cx.global_mut::<AppState>()) = WindowSlot::Closed;
                        (kind.failed)(cx);
                    }
                });
            })
            .detach();
        });
    }

    /// Liest alle Einträge im Hintergrund und gleicht sie mit den bekannten ab.
    pub fn load_library(cx: &mut App) {
        let state = cx.global::<AppState>();
        let model = state.model.clone();
        let Some(store) = state.store.clone() else {
            return;
        };
        model.update(cx, |model, cx| model.begin_loading(cx));
        cx.spawn(async move |cx| {
            let loaded = cx
                .background_spawn({
                    let store = store.clone();
                    async move { store.load() }
                })
                .await;
            let readable = loaded.is_ok();
            model.update(cx, |model, cx| match loaded {
                Ok(loaded) => model.loaded(loaded, cx),
                Err(err) => model.load_failed(&err, cx),
            });
            if readable {
                cx.update(|cx| AppState::sweep_cache(store, cx));
            }
        })
        .detach();
    }

    /// Entfernt einmal pro Start Kopien von Einträgen, die es nicht mehr gibt.
    fn sweep_cache(store: Store, cx: &mut App) {
        if std::mem::replace(&mut cx.global_mut::<AppState>().swept, true) {
            return;
        }
        let cache = AppState::cache_dir(cx).to_path_buf();
        cx.background_spawn(async move {
            let exists = |id: &str| store.contains(id);
            for swept in [
                thumbs::sweep_thumbnails(&cache, exists),
                output::sweep_drag_files(&cache, exists),
            ] {
                if let Err(err) = swept {
                    eprintln!("Cache nicht vollständig aufgeräumt: {err}");
                }
            }
        })
        .detach();
    }

    fn clean_drag_files(cx: &mut App) {
        let cache = AppState::cache_dir(cx).to_path_buf();
        cx.spawn(async move |cx| {
            let cleaned = cx
                .background_spawn(
                    async move { output::cleanup_drag_files(&cache, DRAG_FILES_MAX_AGE) },
                )
                .await;
            if let Err(err) = cleaned {
                cx.update(|cx| AppState::report(strings::drag_cleanup_failed(&err), cx));
            }
        })
        .detach();
    }

    /// Fragt die Berechtigung an und öffnet die passende Systemeinstellung. Ohne
    /// die Anfrage steht die App dort nicht in der Liste.
    pub(super) fn open_permission_settings(cx: &mut App) {
        let backend = cx.global::<AppState>().backend.clone();
        cx.spawn(async move |cx| {
            cx.background_spawn(async move { backend.request_permission() })
                .await;
            cx.update(|cx| cx.open_url(SCREEN_CAPTURE_SETTINGS));
        })
        .detach();
    }
}

/// Nach einem erfolgreichen `begin` führt hier jeder Weg zu `finish`:
/// `run_overlay` endet immer. Lässt sich die Auswahl nicht öffnen oder wird die
/// App beendet, zählt sie dort als abgebrochen, der Fehler kommt danach zurück.
async fn capture(
    flow: Arc<CaptureFlow>,
    mode: CaptureMode,
    settings: Settings,
    previews: PreviewLoader,
    job: &JobGuard,
    cx: &mut AsyncApp,
) -> Result<Captured, CaptureError> {
    let overlay_mode = match mode {
        CaptureMode::Region => OverlayMode::Region,
        CaptureMode::Window => OverlayMode::Window,
        CaptureMode::Screen => {
            return cx
                .background_spawn(async move { flow.capture_screens(&settings) })
                .await;
        }
    };
    let begun = cx
        .background_spawn({
            let flow = flow.clone();
            async move { flow.begin() }
        })
        .await?;
    let Some(frozen) = begun else {
        return Ok(Captured::default());
    };
    let (frozen, selection) = if job.is_cancelled() {
        (frozen, Ok(Selection::Cancelled))
    } else {
        let overlay = cx.update(|cx| run_overlay(frozen, overlay_mode, &settings, previews, cx));
        match select(overlay, pin!(job.cancelled())).await {
            Either::Left((ended, _)) => ended,
            Either::Right(((), overlay)) => {
                // Verworfen schließt das Overlay seine Fenster selbst. Das
                // Standbild ist damit weg, ein Abbruch braucht es nicht.
                drop(overlay);
                let frozen = Frozen {
                    displays: Vec::new(),
                    windows: Vec::new(),
                };
                (frozen, Ok(Selection::Cancelled))
            }
        }
    };
    let (selection, failure) = match selection {
        Ok(selection) => (selection, None),
        Err(err) => (Selection::Cancelled, Some(err)),
    };
    let entry = cx
        .background_spawn(async move { flow.finish(frozen, selection, &settings) })
        .await?;
    if let Some(err) = failure {
        return Err(err);
    }
    Ok(Captured {
        entries: entry.into_iter().collect(),
        failure: None,
    })
}

fn window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(gpui::WindowBounds::centered(
            None,
            size(px(960.), px(680.)),
            cx,
        )),
        window_min_size: Some(size(px(620.), px(360.))),
        ..title_row::window_options(strings::APP_NAME.into(), title_row::HEIGHT)
    }
}
