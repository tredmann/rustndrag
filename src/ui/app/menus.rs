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
        ShowSettings,
        Quit
    ]
);

pub(super) fn bind_actions(cx: &mut App) {
    cx.on_action(|_: &CaptureRegion, cx| AppState::start_capture(CaptureMode::Region, cx));
    cx.on_action(|_: &CaptureWindow, cx| AppState::start_capture(CaptureMode::Window, cx));
    cx.on_action(|_: &CaptureScreen, cx| AppState::start_capture(CaptureMode::Screen, cx));
    cx.on_action(|_: &ShowSettings, cx| AppState::show_settings(cx));
    cx.on_action(|_: &Quit, cx| AppState::quit(cx));
    cx.bind_keys([
        KeyBinding::new("cmd-,", ShowSettings, None),
        KeyBinding::new("cmd-q", Quit, None),
    ]);
    library_window::bind_keys(cx);
    editor::bind_keys(cx);
    cx.set_menus([
        Menu::new(strings::APP_NAME).items([
            MenuItem::action(strings::menu_settings(), ShowSettings),
            MenuItem::separator(),
            MenuItem::action(strings::menu_quit(), Quit),
        ]),
        Menu::new(strings::menu_capture()).items([
            MenuItem::action(strings::region(), CaptureRegion),
            MenuItem::action(strings::window(), CaptureWindow),
            MenuItem::action(strings::screen(), CaptureScreen),
        ]),
    ]);
}
