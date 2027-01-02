//! Einstellungen ändern und speichern, Hotkeys anmelden und das Fenster dazu.

use std::pin::pin;
use std::time::Duration;

use futures::StreamExt as _;
use futures::future::select;
use gpui::{App, AppContext as _, WindowBounds, WindowOptions, px, size};

use super::{AppState, WindowKind};
use crate::hotkeys::{self, HotkeyError};
use crate::library::CaptureMode;
use crate::platform::KeyPress;
use crate::settings::{Settings, SettingsProblem};
use crate::ui::jobs::{Job, JobGuard};
use crate::ui::settings_window::SettingsWindow;
use crate::ui::strings;
use crate::ui::title_row;

const SETTINGS_WINDOW: WindowKind = WindowKind {
    slot: |state| &mut state.settings_window,
    options: window_options,
    build: |window, cx| cx.new(|cx| SettingsWindow::new(window, cx)).into(),
    failed: |cx| {
        AppState::report(strings::settings_not_opened(), cx);
        AppState::show_library(cx);
    },
};

impl AppState {
    /// Meldet einmal beim Start im Library-Fenster, was von den Einstellungen nicht
    /// gilt. Steht auf der Platte ein Stand, den es sonst nirgends gibt, wird ab
    /// jetzt nichts mehr gespeichert.
    pub(super) fn report_start_problems(problem: Option<SettingsProblem>, cx: &mut App) {
        if let Some(problem) = problem {
            cx.global_mut::<AppState>().keeps_settings = !problem.forbids_saving();
            AppState::report(strings::settings_problem(&problem), cx);
        }
        for (mode, err) in cx.global::<AppState>().hotkey_errors.clone() {
            AppState::report(strings::hotkey_failed(mode, &err), cx);
        }
    }

    /// Holt das Einstellungsfenster nach vorn und öffnet es, falls es zu ist.
    pub fn show_settings(cx: &mut App) {
        AppState::show_window(&SETTINGS_WINDOW, cx);
    }

    /// Merkt sich die Größe der Vorschaubilder und speichert sie.
    pub fn set_thumb_size(thumb_size: f32, cx: &mut App) {
        AppState::change_settings(Duration::ZERO, |s| s.thumb_size = thumb_size, cx);
    }

    /// Ändert die Einstellungen. Das gilt sofort, geschrieben wird im Hintergrund.
    /// `delay` sammelt schnell folgende Änderungen; Beenden wartet das nicht ab,
    /// sondern schreibt gleich. Darf die Datei nicht überschrieben werden, gilt die
    /// Änderung nur bis zum Beenden. Während die App beendet wird, passiert nichts.
    pub(in crate::ui) fn change_settings(
        delay: Duration,
        change: impl FnOnce(&mut Settings),
        cx: &mut App,
    ) {
        let mut settings = AppState::settings(cx).clone();
        change(&mut settings);
        if settings == *AppState::settings(cx) {
            return;
        }
        let Some(job) = AppState::jobs(cx).start(Job::Settings) else {
            return;
        };
        let state = cx.global_mut::<AppState>();
        let same = |mode: &CaptureMode| settings.hotkey(*mode) == state.settings.hotkey(*mode);
        let rebind = !CaptureMode::ALL.iter().all(same);
        state.settings = settings;
        if rebind {
            AppState::apply_hotkeys(cx);
        }
        if cx.global::<AppState>().keeps_settings {
            AppState::save_settings(job, delay, cx);
        }
    }

    /// Schreibt immer den neuesten Stand und nie zweimal gleichzeitig.
    fn save_settings(job: JobGuard, delay: Duration, cx: &mut App) {
        let state = cx.global_mut::<AppState>();
        if std::mem::replace(&mut state.saving, true) {
            state.unsaved.push(job);
            return;
        }
        cx.spawn(async move |cx| {
            if !delay.is_zero() {
                let timer = cx.background_executor().timer(delay);
                select(pin!(timer), pin!(job.cancelled())).await;
            }
            let mut jobs = vec![job];
            while !jobs.is_empty() {
                let (settings, path) = cx.update(|cx| {
                    let state = cx.global_mut::<AppState>();
                    jobs.append(&mut state.unsaved);
                    (state.settings.clone(), state.paths.settings.clone())
                });
                let saved = cx
                    .background_spawn(async move { settings.save(&path) })
                    .await;
                jobs = cx.update(|cx| {
                    if let Err(err) = saved {
                        jobs.iter().for_each(JobGuard::fail);
                        AppState::report(strings::settings_not_saved(&err), cx);
                    }
                    let state = cx.global_mut::<AppState>();
                    state.saving = !state.unsaved.is_empty();
                    std::mem::take(&mut state.unsaved)
                });
            }
        })
        .detach();
    }

    /// Meldet die Hotkeys aus den Einstellungen an. Solange ein Feld aufnimmt,
    /// übernimmt das erst `resume_hotkeys`.
    pub(super) fn apply_hotkeys(cx: &mut App) {
        let state = cx.global_mut::<AppState>();
        if !state.hotkeys_suspended {
            state.hotkey_errors = state.hotkeys.apply(&state.settings);
        }
    }

    /// Gibt alle Hotkeys frei, damit ihre Tasten im Fenster ankommen.
    pub(in crate::ui) fn suspend_hotkeys(cx: &mut App) {
        let state = cx.global_mut::<AppState>();
        state.hotkeys_suspended = true;
        state.hotkeys.release_all();
    }

    pub(in crate::ui) fn resume_hotkeys(cx: &mut App) {
        let state = cx.global_mut::<AppState>();
        if std::mem::take(&mut state.hotkeys_suspended) {
            AppState::apply_hotkeys(cx);
        }
    }

    /// Warum die Kombination dieses Modus nicht gilt.
    pub(in crate::ui) fn hotkey_error(mode: CaptureMode, cx: &App) -> Option<&HotkeyError> {
        let errors = &cx.global::<AppState>().hotkey_errors;
        let found = errors.iter().find(|(failed, _)| *failed == mode);
        found.map(|(_, err)| err)
    }

    /// Der Tastendruck, der gerade verteilt wird.
    pub(in crate::ui) fn key_press(cx: &App) -> Option<KeyPress> {
        (cx.global::<AppState>().key_press)()
    }

    /// Startet ab jetzt bei jedem Hotkey die passende Aufnahme.
    pub(super) fn listen_for_hotkeys(cx: &mut App) {
        let mut presses = hotkeys::presses(AppState::update_gate(cx).alert_flag());
        cx.spawn(async move |cx| {
            while let Some(id) = presses.next().await {
                cx.update(|cx| AppState::hotkey_pressed(id, cx));
            }
        })
        .detach();
    }

    pub(super) fn hotkey_pressed(id: u32, cx: &mut App) {
        // Inzwischen kann die Kombination geändert sein.
        if let Some(mode) = cx.global::<AppState>().hotkeys.mode_for(id) {
            AppState::start_capture(mode, cx);
        }
    }
}

fn window_options(cx: &App) -> WindowOptions {
    // Mit dem Abschnitt zu Updates, den es nur in Releases gibt, ist mehr zu zeigen.
    let height = if AppState::updater(cx).is_some() {
        930.
    } else {
        810.
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(560.), px(height)), cx)),
        window_min_size: Some(size(px(480.), px(320.))),
        ..title_row::window_options(strings::settings(), title_row::SETTINGS_HEIGHT)
    }
}
