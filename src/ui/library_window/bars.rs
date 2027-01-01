//! Was im Library-Fenster über dem Raster liegt: die obere Zeile und der Verlauf,
//! in dem gescrollte Bilder darunter verschwinden.

use gpui::{
    App, Div, SharedString, Window, div, linear_color_stop, linear_gradient, prelude::*, px,
};
use gpui_component::button::{Button, ButtonGroup};
use gpui_component::input::Input;
use gpui_component::{ActiveTheme as _, Sizable as _};

use super::{LibraryWindow, text_menu};
use crate::library::CaptureMode;
use crate::ui::app::AppState;
use crate::ui::title_row::{self, control, title_row};
use crate::ui::{icons, strings};

/// Der Verlauf endet, wo ungescrollt die ersten Bilder beginnen.
const FADE_HEIGHT: f32 = 68.;
/// Bis hier verdeckt er fast ganz, danach läuft er aus.
const FADE_BEND: f32 = 41.;
const FADE_BEND_OPACITY: f32 = 0.9;

impl LibraryWindow {
    /// Nimmt alle Klicks an, lässt Scrollen aber zum Raster durch.
    pub(super) fn top_row(&self, window: &Window, cx: &App) -> impl IntoElement + use<> {
        let capture = |id: &'static str, label: SharedString, mode: CaptureMode| {
            Button::new(id)
                .debug_selector(move || id.to_string())
                .label(label)
                .on_click(move |_, _, cx| AppState::start_capture(mode, cx))
        };
        // Deckend, damit kein Bild durchscheint.
        let (background, radius) = (cx.theme().background, cx.theme().radius);
        let row = title_row(title_row::HEIGHT, window)
            .child(
                control("capture-control")
                    .bg(background)
                    .rounded(radius)
                    .child(
                        ButtonGroup::new("capture")
                            .outline()
                            .child(capture("region", strings::region(), CaptureMode::Region))
                            .child(capture("window", strings::window(), CaptureMode::Window))
                            .child(capture("screen", strings::screen(), CaptureMode::Screen)),
                    ),
            )
            .child(
                control("search-control")
                    .debug_selector(|| "search".to_string())
                    .w(px(240.))
                    .bg(background)
                    .rounded(radius)
                    .child(
                        Input::new(&self.search)
                            .prefix(icons::search().small())
                            .aria_label(strings::search())
                            .context_menu(text_menu),
                    ),
            );
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .block_mouse_except_scroll()
            .child(row)
    }
}

/// Zwei Flächen untereinander, weil GPUI je Verlauf nur zwei Farbpunkte kennt.
/// Ohne Ereignisse, Klicks gehen an das Raster.
pub(super) fn fade(cx: &App) -> impl IntoElement + use<> {
    let color = cx.theme().background;
    let part = |height: f32, from: f32, to: f32| -> Div {
        div().h(px(height)).bg(linear_gradient(
            180.,
            linear_color_stop(color.opacity(from), 0.),
            linear_color_stop(color.opacity(to), 1.),
        ))
    };
    div()
        .debug_selector(|| "fade".to_string())
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .child(part(FADE_BEND, 1., FADE_BEND_OPACITY))
        .child(part(FADE_HEIGHT - FADE_BEND, FADE_BEND_OPACITY, 0.))
}
