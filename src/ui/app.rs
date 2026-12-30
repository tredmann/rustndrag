//! App-Zustand: Pfade, Einstellungen, das Library-Fenster und der einzige Weg,
//! eine Aufnahme zu starten.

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
    AnyWindowHandle, App, AppContext as _, AsyncApp, Entity, Global, KeyBinding, Menu, MenuItem,
    SharedString, Task, TitlebarOptions, WeakEntity, WindowOptions, actions, px, size,
};
use gpui_component::Root;

use super::jobs::{Job, JobGuard, Jobs};
use super::library_window::{self, LibraryWindow};
use super::model::LibraryModel;
use super::strings;
use crate::capture::{CaptureBackend, CaptureError, CaptureFlow, Frozen, Selection};
use crate::library::{CaptureMode, Entry, Store, StoreError};
use crate::overlay::{OverlayMode, PreviewLoader, preview_loader, run_overlay};
use crate::settings::{self, AfterCapture, Settings};
use crate::{output, platform, thumbs};

#[cfg(test)]
mod tests;

const LIBRARY_VARIABLE: &str = "RUSTNDRAG_LIBRARY";
const SCREEN_CAPTURE_SETTINGS: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";
const DRAG_FILES_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// So lange wartet das Beenden höchstens auf offene Aufträge.
const QUIT_WAIT: Duration = Duration::from_secs(10);

actions!(
    rustndrag,
    [CaptureRegion, CaptureWindow, CaptureScreen, Quit]
);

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
                return Err(strings::EMPTY_LIBRARY_VARIABLE.to_string());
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
            return Err(strings::NO_HOME.to_string());
        };
        Ok(Paths {
            library: Path::new(&home).join("Pictures").join("Rustndrag Library"),
            cache,
            settings,
        })
    }
}

enum LibrarySlot {
    Closed,
    Opening,
    Open(AnyWindowHandle),
}

enum Quitting {
    No,
    Waiting,
    /// Nicht beendet und gemeldet. Kam seither kein Auftrag dazu, bei dieser
    /// Zahl von Aufträgen, endet die App beim nächsten Mal sofort.
    Warned(u64),
}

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
    window: LibrarySlot,
    view: WeakEntity<LibraryWindow>,
    /// Ob die Kopien fehlender Einträge schon aufgeräumt sind.
    swept: bool,
    /// Letztes Speichern der Einstellungen, das nächste wartet darauf.
    saving: Task<()>,
}

impl Global for AppState {}

/// Startet die Oberfläche: Einstellungen und Library öffnen, Fenster zeigen,
/// dann die Einträge laden.
pub fn launch(paths: Paths, backend: Arc<dyn CaptureBackend>, cx: &mut App) {
    gpui_component::init(cx);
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
        let ((settings, backup), store) = cx
            .background_spawn(async move {
                (
                    Settings::load(&on_disk.settings),
                    Store::open(on_disk.library),
                )
            })
            .await;
        cx.update(|cx| {
            AppState::init(paths, store, settings, backend, cx);
            if let Some(backup) = backup {
                AppState::report(strings::settings_reset(&backup), cx);
            }
            AppState::show_library(cx);
            AppState::load_library(cx);
            AppState::clean_drag_files(cx);
        });
    })
    .detach();
}

impl AppState {
    /// Legt den Zustand an und bindet Menü und Tasten. Öffnet noch kein Fenster.
    pub fn init(
        paths: Paths,
        store: Result<Store, StoreError>,
        settings: Settings,
        backend: Arc<dyn CaptureBackend>,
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
        cx.set_global(AppState {
            model,
            store,
            flow,
            backend,
            settings,
            paths,
            exit: Rc::new(|cx| cx.quit()),
            quitting: Quitting::No,
            window: LibrarySlot::Closed,
            view: WeakEntity::new_invalid(),
            swept: false,
            saving: Task::ready(()),
        });
        bind_actions(cx);
        // Nur ein Netz für Wege an `quit` vorbei: GPUI wartet hier 200 ms.
        cx.on_app_quit(|cx| {
            AppState::commit_open_name(cx);
            let jobs = AppState::jobs(cx);
            jobs.close();
            async move { jobs.settled().await }
        })
        .detach();
        cx.on_window_closed(|cx, id| {
            let state = cx.global_mut::<AppState>();
            if matches!(state.window, LibrarySlot::Open(handle) if handle.window_id() == id) {
                state.window = LibrarySlot::Closed;
            }
        })
        .detach();
    }

    pub fn model(cx: &App) -> Entity<LibraryModel> {
        cx.global::<AppState>().model.clone()
    }

    fn jobs(cx: &App) -> Jobs {
        cx.global::<AppState>().model.read(cx).jobs().clone()
    }

    pub(super) fn settings(cx: &App) -> &Settings {
        &cx.global::<AppState>().settings
    }

    pub(super) fn cache_dir(cx: &App) -> &Path {
        &cx.global::<AppState>().paths.cache
    }

    /// Der einzige Einstieg für Knöpfe, Menü und Hotkeys. Läuft schon eine
    /// Aufnahme oder wird die App beendet, passiert nichts.
    pub fn start_capture(mode: CaptureMode, cx: &mut App) {
        let state = cx.global::<AppState>();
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
            cx.update(|cx| AppState::capture_ended(mode, result, job, cx));
        })
        .detach();
    }

    fn capture_ended(
        mode: CaptureMode,
        result: Result<Vec<Entry>, CaptureError>,
        job: JobGuard,
        cx: &mut App,
    ) {
        let model = AppState::model(cx);
        if result.is_err() {
            job.fail();
        }
        match result {
            // Abgebrochen, zu klein oder es lief schon eine Aufnahme.
            Ok(entries) if entries.is_empty() => {}
            Ok(entries) => {
                model.update(cx, |model, cx| {
                    for entry in entries {
                        model.added(entry, cx);
                    }
                });
                let show = AppState::settings(cx).after_capture == AfterCapture::ShowLibrary;
                if show && !AppState::jobs(cx).is_closed() {
                    AppState::show_library(cx);
                }
            }
            // Fehler zeigen das Fenster immer, sonst blieben sie unbemerkt.
            Err(CaptureError::PermissionMissing) => {
                model.update(cx, |model, cx| model.report_missing_permission(cx));
                AppState::show_library(cx);
            }
            Err(err) => {
                AppState::report(strings::capture_failed(&err), cx);
                // Von mehreren Monitoren können die ersten schon gespeichert sein.
                if mode == CaptureMode::Screen {
                    AppState::load_library(cx);
                }
                AppState::show_library(cx);
            }
        }
    }

    /// Ersetzt das Ende des Programms, für Tests.
    pub fn set_exit(exit: impl Fn(&mut App) + 'static, cx: &mut App) {
        cx.global_mut::<AppState>().exit = Rc::new(exit);
    }

    /// Beendet die App, sobald alles Angenommene fertig ist. Scheitert dabei etwas
    /// oder dauert es länger als `QUIT_WAIT`, bleibt sie offen und sagt warum;
    /// erst der nächste Aufruf beendet sie dann in jedem Fall.
    pub fn quit(cx: &mut App) {
        // Während eines Fenster-Ereignisses fehlt das Fenster in der App-Liste.
        cx.defer(|cx| {
            if matches!(cx.global::<AppState>().quitting, Quitting::Waiting) {
                return;
            }
            AppState::commit_open_name(cx);
            let jobs = AppState::jobs(cx);
            let warned = matches!(
                cx.global::<AppState>().quitting,
                Quitting::Warned(started) if started == jobs.started()
            );
            if warned || jobs.pending().is_empty() {
                return AppState::exit(cx);
            }
            // Bricht auch eine offene Auswahl ab.
            jobs.close();
            cx.global_mut::<AppState>().quitting = Quitting::Waiting;
            AppState::model(cx).update(cx, |_, cx| cx.notify());
            cx.spawn(async move |cx| {
                let timeout = cx.background_executor().timer(QUIT_WAIT);
                let settled = match select(pin!(jobs.settled()), pin!(timeout)).await {
                    Either::Left(_) => true,
                    Either::Right(_) => false,
                };
                cx.update(|cx| AppState::waited_to_quit(settled, cx));
            })
            .detach();
        });
    }

    fn waited_to_quit(settled: bool, cx: &mut App) {
        let jobs = AppState::jobs(cx);
        if settled && !jobs.has_failed() {
            return AppState::exit(cx);
        }
        let message = if settled {
            strings::QUIT_AFTER_FAILURE.to_string()
        } else {
            strings::quit_timeout(&jobs.pending())
        };
        jobs.reopen();
        cx.global_mut::<AppState>().quitting = Quitting::Warned(jobs.started());
        AppState::report(message, cx);
        AppState::show_library(cx);
    }

    /// macOS kann das Beenden noch ablehnen, ohne es zu melden. Deshalb ist die
    /// App schon vorher wieder benutzbar und das nächste Beenden möglich.
    fn exit(cx: &mut App) {
        let state = cx.global_mut::<AppState>();
        if matches!(state.quitting, Quitting::Waiting) {
            state.quitting = Quitting::No;
        }
        let exit = state.exit.clone();
        let window = match state.window {
            LibrarySlot::Open(handle) => Some(handle),
            LibrarySlot::Opening | LibrarySlot::Closed => None,
        };
        AppState::model(cx).update(cx, |model, cx| {
            model.jobs().reopen();
            cx.notify();
        });
        let sheet = window.and_then(|handle| {
            let sheet = handle.update(cx, |_, window, _| platform::open_sheet(window));
            sheet
                .map_err(|err| format!("{err:#}"))
                .flatten()
                .unwrap_or_else(|err| {
                    eprintln!("Ein offener Hinweis kann das Beenden verhindern: {err}");
                    None
                })
        });
        let Some(sheet) = sheet else {
            return exit(cx);
        };
        // Der Hinweis auf die fehlende Berechtigung hielte die App offen.
        cx.spawn(async move |cx| {
            sheet.answer(library_window::PERMISSION_CANCEL);
            cx.update(|cx| exit(cx));
        })
        .detach();
    }

    /// Schreibt einen Namen, der gerade noch getippt wird.
    fn commit_open_name(cx: &mut App) {
        let state = cx.global::<AppState>();
        let (LibrarySlot::Open(handle), Some(view)) = (&state.window, state.view.upgrade()) else {
            return;
        };
        let handle = *handle;
        let committed = handle.update(cx, |_, window, cx| {
            view.update(cx, |view, cx| view.commit_name(window, cx))
        });
        if let Err(err) = committed {
            eprintln!("Library-Fenster nicht erreichbar: {err:#}");
        }
    }

    pub fn report(message: impl Into<SharedString>, cx: &mut App) {
        AppState::model(cx).update(cx, |model, cx| model.report(message, cx));
    }

    /// Holt das Library-Fenster nach vorn und öffnet es, falls es zu ist.
    pub fn show_library(cx: &mut App) {
        // Während eines Fenster-Ereignisses fehlt das Fenster in der App-Liste.
        cx.defer(|cx| {
            match cx.global::<AppState>().window {
                LibrarySlot::Opening => return,
                LibrarySlot::Open(handle) => {
                    let shown = handle.update(cx, |_, window, _| window.activate_window());
                    match shown {
                        Ok(()) => return cx.activate(true),
                        Err(err) => eprintln!("Library-Fenster nicht erreichbar: {err:#}"),
                    }
                }
                LibrarySlot::Closed => {}
            }
            cx.global_mut::<AppState>().window = LibrarySlot::Opening;
            let opening = cx.open_window(window_options(cx), |window, cx| {
                let view = cx.new(|cx| LibraryWindow::new(window, cx));
                cx.global_mut::<AppState>().view = view.downgrade();
                cx.new(|cx| Root::new(view, window, cx))
            });
            cx.spawn(async move |cx| {
                let opened = opening.await;
                cx.update(|cx| match opened {
                    Ok(handle) => {
                        cx.global_mut::<AppState>().window = LibrarySlot::Open(handle.into());
                        cx.activate(true);
                    }
                    Err(err) => {
                        let message = strings::window_not_opened(&format!("{err:#}"));
                        eprintln!("{message}");
                        cx.global_mut::<AppState>().window = LibrarySlot::Closed;
                        AppState::report(message, cx);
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

    /// Merkt sich die Größe der Vorschaubilder und speichert sie.
    pub fn set_thumb_size(thumb_size: f32, cx: &mut App) {
        let jobs = AppState::jobs(cx);
        let state = cx.global_mut::<AppState>();
        if state.settings.thumb_size == thumb_size {
            return;
        }
        let Some(job) = jobs.start(Job::Settings) else {
            return;
        };
        state.settings.thumb_size = thumb_size;
        let settings = state.settings.clone();
        let path = state.paths.settings.clone();
        let previous = std::mem::replace(&mut state.saving, Task::ready(()));
        let saving = cx.spawn(async move |cx| {
            previous.await;
            let saved = cx
                .background_spawn(async move { settings.save(&path) })
                .await;
            if let Err(err) = saved {
                job.fail();
                cx.update(|cx| AppState::report(strings::settings_not_saved(&err), cx));
            }
            drop(job);
        });
        cx.global_mut::<AppState>().saving = saving;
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
/// `run_overlay` endet immer, bei Fehlern mit `Cancelled`, und wird die App
/// beendet, zählt die Auswahl als abgebrochen.
async fn capture(
    flow: Arc<CaptureFlow>,
    mode: CaptureMode,
    settings: Settings,
    previews: PreviewLoader,
    job: &JobGuard,
    cx: &mut AsyncApp,
) -> Result<Vec<Entry>, CaptureError> {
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
            let (flow, settings) = (flow.clone(), settings.clone());
            async move { flow.begin(&settings) }
        })
        .await?;
    let Some(frozen) = begun else {
        return Ok(Vec::new());
    };
    let (frozen, selection) = if job.is_cancelled() {
        (frozen, Selection::Cancelled)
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
                (frozen, Selection::Cancelled)
            }
        }
    };
    let entry = cx
        .background_spawn(async move { flow.finish(frozen, selection, &settings) })
        .await?;
    Ok(entry.into_iter().collect())
}

fn window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(gpui::WindowBounds::centered(
            None,
            size(px(960.), px(680.)),
            cx,
        )),
        window_min_size: Some(size(px(620.), px(360.))),
        titlebar: Some(TitlebarOptions {
            title: Some(strings::APP_NAME.into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn bind_actions(cx: &mut App) {
    cx.on_action(|_: &CaptureRegion, cx| AppState::start_capture(CaptureMode::Region, cx));
    cx.on_action(|_: &CaptureWindow, cx| AppState::start_capture(CaptureMode::Window, cx));
    cx.on_action(|_: &CaptureScreen, cx| AppState::start_capture(CaptureMode::Screen, cx));
    cx.on_action(|_: &Quit, cx| AppState::quit(cx));
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    library_window::bind_keys(cx);
    cx.set_menus([
        Menu::new(strings::APP_NAME).items([MenuItem::action(strings::MENU_QUIT, Quit)]),
        Menu::new(strings::MENU_CAPTURE).items([
            MenuItem::action(strings::REGION, CaptureRegion),
            MenuItem::action(strings::WINDOW, CaptureWindow),
            MenuItem::action(strings::SCREEN, CaptureScreen),
        ]),
    ]);
}
