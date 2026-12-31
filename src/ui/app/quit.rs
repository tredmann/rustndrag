//! Beenden: von Hand und nach dem letzten Fenster.

use std::pin::pin;
use std::time::Duration;

use futures::future::{Either, select};
use gpui::{App, WindowId};

use super::{AppState, WindowSlot};
use crate::platform;
use crate::ui::jobs::Job;
use crate::ui::{library_window, strings};

/// So lange wartet das Beenden höchstens auf offene Aufträge.
const QUIT_WAIT: Duration = Duration::from_secs(10);

pub(super) enum Quitting {
    No,
    Waiting,
    /// Nicht beendet und gemeldet. Kam seither kein Auftrag dazu, bei dieser
    /// Zahl von Aufträgen, endet die App beim nächsten Mal sofort.
    Warned(u64),
}

impl AppState {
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
            WindowSlot::Open(handle) => Some(handle),
            WindowSlot::Opening | WindowSlot::Closed => None,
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
    pub(super) fn commit_open_name(cx: &mut App) {
        let state = cx.global::<AppState>();
        let (WindowSlot::Open(handle), Some(view)) = (&state.window, state.view.upgrade()) else {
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

    /// Ein Fenster ist zu. War es das letzte eigene, endet die App, sofern kein
    /// Hotkey sie noch braucht.
    pub(super) fn window_closed(id: WindowId, cx: &mut App) {
        let state = cx.global_mut::<AppState>();
        if state.window.is(id) {
            state.window = WindowSlot::Closed;
            if let Some(preview) = state.preview.clone() {
                // Sie bliebe sonst ohne Library stehen.
                cx.spawn(async move |_| preview.close()).detach();
            }
        } else if state.settings_window.is(id) {
            state.settings_window = WindowSlot::Closed;
            // Vielleicht nahm darin noch ein Feld eine Kombination auf.
            AppState::resume_hotkeys(cx);
        } else {
            return;
        }
        if !AppState::is_unattended(cx) {
            return;
        }
        if AppState::jobs(cx).pending().contains(&Job::Capture) {
            // Beenden bräche eine offene Auswahl ab.
            cx.global_mut::<AppState>().quit_after_capture = true;
            return;
        }
        AppState::quit(cx);
    }

    /// Kein Fenster offen und kein Hotkey aktiv: Außer über das Dock ist die App
    /// nicht mehr zu erreichen.
    pub(super) fn is_unattended(cx: &App) -> bool {
        let state = cx.global::<AppState>();
        matches!(state.window, WindowSlot::Closed)
            && matches!(state.settings_window, WindowSlot::Closed)
            && !state.hotkeys.any_active()
    }
}
