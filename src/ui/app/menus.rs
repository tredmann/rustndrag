//! Menüs, Tastenbefehle und was sie auslösen.

use gpui::{App, KeyBinding, Menu, MenuItem, actions};

use super::AppState;
use crate::library::CaptureMode;
use crate::ui::{editor, library_window, strings};

actions!(
    rustndrag,
    [
        CaptureRegion,
        CaptureWindow,
        CaptureScreen,
        CheckForUpdates,
        ShowSettings,
        Quit
    ]
);

pub(super) fn bind_actions(cx: &mut App) {
    cx.on_action(|_: &CaptureRegion, cx| AppState::start_capture(CaptureMode::Region, cx));
    cx.on_action(|_: &CaptureWindow, cx| AppState::start_capture(CaptureMode::Window, cx));
    cx.on_action(|_: &CaptureScreen, cx| AppState::start_capture(CaptureMode::Screen, cx));
    cx.on_action(|_: &CheckForUpdates, cx| AppState::check_for_updates(cx));
    cx.on_action(|_: &ShowSettings, cx| AppState::show_settings(cx));
    cx.on_action(|_: &Quit, cx| AppState::quit(cx));
    cx.bind_keys([
        KeyBinding::new("cmd-,", ShowSettings, None),
        KeyBinding::new("cmd-q", Quit, None),
    ]);
    library_window::bind_keys(cx);
    editor::bind_keys(cx);
    set_menus(cx);
}

/// Noch einmal nötig, sobald es einen Updater gibt.
pub(super) fn set_menus(cx: &mut App) {
    cx.set_menus([
        app_menu(AppState::updater(cx).is_some()),
        Menu::new(strings::menu_capture()).items([
            MenuItem::action(strings::region(), CaptureRegion),
            MenuItem::action(strings::window(), CaptureWindow),
            MenuItem::action(strings::screen(), CaptureScreen),
        ]),
    ]);
}

pub(super) fn app_menu(has_updater: bool) -> Menu {
    let updates =
        has_updater.then(|| MenuItem::action(strings::menu_check_updates(), CheckForUpdates));
    Menu::new(strings::APP_NAME).items(updates.into_iter().chain([
        MenuItem::action(strings::menu_settings(), ShowSettings),
        MenuItem::separator(),
        MenuItem::action(strings::menu_quit(), Quit),
    ]))
}
