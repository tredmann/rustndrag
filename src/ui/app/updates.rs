//! Der Updater im App-Zustand.

use std::env;
use std::rc::Rc;

use gpui::App;

use super::{AppState, LIBRARY_VARIABLE, menus};
use crate::platform::sparkle::{self, Sparkle};
use crate::ui::strings;
use crate::ui::updates::{UpdateGate, Updater, is_wanted};

impl AppState {
    /// Startet die Suche nach Updates, falls dieses Programm welche bekommt.
    pub(super) fn start_updater(cx: &mut App) {
        let feed = sparkle::info_string("SUFeedURL");
        let own_library = env::var_os(LIBRARY_VARIABLE).is_some();
        let trial = sparkle::info_flag("RustndragUpdateTrial");
        if !is_wanted(feed.as_deref(), own_library, trial) {
            return;
        }
        let gate = AppState::update_gate(cx);
        cx.spawn(async move |cx| {
            let started = Sparkle::start(gate);
            let started = started.map(|updater| Rc::new(updater) as Rc<dyn Updater>);
            cx.update(|cx| AppState::updater_started(started, cx));
        })
        .detach();
    }

    pub(super) fn updater_started(started: Result<Rc<dyn Updater>, String>, cx: &mut App) {
        match started {
            Ok(updater) => AppState::set_updater(updater, cx),
            Err(cause) => AppState::report(strings::updater_failed(&cause), cx),
        }
    }

    /// Ab jetzt gibt es den Menüpunkt und die Einstellungen dazu.
    pub fn set_updater(updater: Rc<dyn Updater>, cx: &mut App) {
        cx.global_mut::<AppState>().updater = Some(updater);
        menus::set_menus(cx);
    }

    pub(in crate::ui) fn updater(cx: &App) -> Option<Rc<dyn Updater>> {
        cx.global::<AppState>().updater.clone()
    }

    pub(super) fn update_gate(cx: &App) -> Rc<UpdateGate> {
        cx.global::<AppState>().update_gate.clone()
    }

    /// Während einer Aufnahme erst danach.
    pub(super) fn check_for_updates(cx: &mut App) {
        let Some(updater) = AppState::updater(cx) else {
            return;
        };
        if AppState::update_gate(cx).may_show() {
            cx.spawn(async move |_| updater.check()).detach();
        }
    }

    /// Holt nach der letzten Aufnahme nach, was sie aufgehalten hat.
    pub(super) fn show_postponed_update(cx: &mut App) {
        let postponed = AppState::update_gate(cx).take_postponed();
        // Beim Beenden käme es gleich wieder weg, der nächste Start findet es neu.
        if postponed && !AppState::jobs(cx).is_closed() {
            AppState::check_for_updates(cx);
        }
    }
}
