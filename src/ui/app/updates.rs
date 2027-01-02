//! Der Updater im App-Zustand.

use std::env;
use std::rc::Rc;

use gpui::App;

use super::{AppState, LIBRARY_VARIABLE, menus};
use crate::platform::sparkle::{self, Sparkle};
use crate::ui::strings;
use crate::ui::updates::{Updater, is_wanted};

impl AppState {
    /// Startet die Suche nach Updates, falls dieses Programm welche bekommt.
    pub(super) fn start_updater(cx: &mut App) {
        let feed = sparkle::info_string("SUFeedURL");
        let own_library = env::var_os(LIBRARY_VARIABLE).is_some();
        let trial = sparkle::info_flag("RustndragUpdateTrial");
        if !is_wanted(feed.as_deref(), own_library, trial) {
            return;
        }
        cx.spawn(async move |cx| {
            let started = Sparkle::start();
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

    pub(super) fn check_for_updates(cx: &mut App) {
        if let Some(updater) = AppState::updater(cx) {
            cx.spawn(async move |_| updater.check()).detach();
        }
    }
}
