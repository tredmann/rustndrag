//! Was im Library-Fenster über dem Raster liegt: die obere Zeile, der Verlauf, in dem
//! gescrollte Bilder darunter verschwinden, und unten die schwebenden Leisten.

use gpui::{
    App, BoxShadow, Context, Div, SharedString, Window, black, div, linear_color_stop,
    linear_gradient, point, prelude::*, px,
};
use gpui_component::button::{Button, ButtonCustomVariant, ButtonGroup, ButtonVariants as _};
use gpui_component::input::Input;
use gpui_component::slider::Slider;
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme as _, Icon, Sizable as _};

use super::{LibraryWindow, text_menu};
use crate::library::CaptureMode;
use crate::ui::app::AppState;
use crate::ui::model::LibraryModel;
use crate::ui::title_row::{self, control, title_row};
use crate::ui::{icons, strings, theme};

/// Der Verlauf endet, wo ungescrollt die ersten Bilder beginnen.
const FADE_HEIGHT: f32 = 68.;

/// Abstand der Leisten zum Rand des Fensters.
const BAR_MARGIN: f32 = 16.;
const BAR_GAP: f32 = 10.;
const SELECTION_HEIGHT: f32 = 44.;
/// Treffer und Zoom, mittig zur Auswahlleiste.
const SMALL_HEIGHT: f32 = 36.;
const ICON_BUTTON: f32 = 32.;
/// Unter dieser Fensterbreite wird die Auswahlleiste kürzer.
const NARROW: f32 = 760.;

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

    /// Links Auswahl oder Treffer, rechts der Zoom. Eine gemeinsame Zeile, damit sie
    /// sich nie überlappen; zwischen ihnen gehen Klicks an das Raster.
    pub(super) fn bottom_bars(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        // Zuerst hier, bevor Namensfeld oder Symbole den Druck bekommen.
        let left = self.render_left_bar(window, cx).map(|bar| {
            bar.capture_any_mouse_down(cx.listener(|this, event, _, cx| {
                if this
                    .grid
                    .update(cx, |grid, cx| grid.press_over_bar(event, cx))
                {
                    cx.stop_propagation();
                }
            }))
        });
        let zoom = bar("zoom-bar", SMALL_HEIGHT, cx).flex_none().child(
            div().w(px(140.)).child(
                Slider::new(&self.zoom)
                    .horizontal()
                    .accessibility_label(strings::zoom()),
            ),
        );
        div()
            .absolute()
            .left(px(BAR_MARGIN))
            .right(px(BAR_MARGIN))
            .bottom(px(BAR_MARGIN))
            .h(px(SELECTION_HEIGHT))
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(div().min_w_0().flex().children(left))
            .child(zoom)
    }

    fn render_left_bar(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let narrow = window.viewport_size().width < px(NARROW);
        let copy = icon_button(
            "copy-icon",
            icons::copy(),
            strings::copy(),
            strings::tool(&strings::copy(), "⌘C"),
            cx,
        )
        .on_click(cx.listener(|this, _, window, cx| this.copy_selected(window, cx)));
        let small = |text: SharedString| bar("hits-bar", SMALL_HEIGHT, cx).child(text);
        let selection = || bar("selection-bar", SELECTION_HEIGHT, cx).pr(px(8.));
        match left_bar(self.model.read(cx)) {
            LeftBar::Hidden => None,
            LeftBar::Quitting => Some(small(strings::quitting())),
            LeftBar::Hits(count) => Some(small(strings::hits(count).into())),
            LeftBar::One { total } => {
                let edit = icon_button(
                    "edit-icon",
                    icons::edit(),
                    strings::edit(),
                    strings::edit(),
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| this.edit_selected(window, cx)));
                let count = div()
                    .flex_none()
                    .text_color(theme::bar(cx).count)
                    .child(strings::selection_count(1, total));
                Some(
                    selection()
                        .pl(px(10.))
                        .child(self.name_field(narrow, cx))
                        .child(count)
                        .child(divider(cx))
                        .child(edit)
                        .child(copy),
                )
            }
            LeftBar::Many { selected, total } => {
                let status: SharedString = strings::selection_status(selected, total).into();
                let text = div().id("selection-text").min_w_0().truncate();
                let text = if narrow {
                    text.child(strings::selection_count(selected, total))
                        .tooltip(move |window, cx| {
                            let status = status.clone();
                            let text = move |_: &mut Window, _: &mut App| {
                                let name = status.to_string();
                                div().debug_selector(|| name).child(status.clone())
                            };
                            Tooltip::element(text).build(window, cx)
                        })
                } else {
                    text.child(status)
                };
                Some(
                    selection()
                        .pl(px(18.))
                        .child(text)
                        .child(divider(cx))
                        .child(copy),
                )
            }
        }
    }

    fn name_field(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let colors = theme::bar(cx);
        div()
            .debug_selector(|| "name-field".to_string())
            .flex_none()
            .w(px(if narrow { 130. } else { 180. }))
            .on_action(cx.listener(Self::discard_name))
            .child(
                Input::new(&self.name)
                    .small()
                    // `Input::h` gilt nur für mehrzeilige Felder.
                    .min_h(px(28.))
                    .px(px(10.))
                    .rounded_full()
                    .bg(colors.field)
                    .border_color(colors.field_border)
                    .aria_label(strings::name())
                    .context_menu(text_menu),
            )
    }
}

/// Inhalt der Leiste unten links.
#[derive(Debug, PartialEq)]
pub(super) enum LeftBar {
    Hidden,
    Hits(usize),
    One { total: usize },
    Many { selected: usize, total: usize },
    Quitting,
}

pub(super) fn left_bar(model: &LibraryModel) -> LeftBar {
    if model.jobs().is_closed() {
        return LeftBar::Quitting;
    }
    let total = model.visible().len();
    match model.selected().len() {
        0 if total > 0 && !model.query().is_empty() => LeftBar::Hits(total),
        0 => LeftBar::Hidden,
        1 => LeftBar::One { total },
        selected => LeftBar::Many { selected, total },
    }
}

/// Die Fläche einer schwebenden Leiste. Klicks gehen nicht hindurch, Scrollen schon.
fn bar(name: &'static str, height: f32, cx: &App) -> Div {
    let colors = theme::bar(cx);
    div()
        .debug_selector(move || name.to_string())
        .block_mouse_except_scroll()
        .h(px(height))
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(BAR_GAP))
        .px(px(14.))
        .rounded_full()
        .border_1()
        .border_color(colors.border)
        .bg(colors.fill)
        .shadow(vec![BoxShadow {
            color: black().opacity(0.4),
            offset: point(px(0.), px(6.)),
            blur_radius: px(20.),
            spread_radius: px(0.),
            inset: false,
        }])
        .text_sm()
}

fn divider(cx: &App) -> Div {
    let color = theme::bar(cx).border;
    div().flex_none().w(px(1.)).h(px(18.)).bg(color)
}

/// Runder Knopf, der nur aus einem Symbol besteht.
fn icon_button(
    id: &'static str,
    icon: Icon,
    name: SharedString,
    tooltip: impl Into<SharedString>,
    cx: &App,
) -> Button {
    // `ghost` leuchtet in der Farbe der Leiste auf, das sähe man nicht.
    let hover = theme::bar(cx).border;
    let colors = ButtonCustomVariant::new(cx)
        .hover(hover)
        .active(hover.opacity(0.7));
    Button::new(id)
        .debug_selector(move || id.to_string())
        .custom(colors)
        .icon(icon)
        .size(px(ICON_BUTTON))
        .rounded(px(ICON_BUTTON / 2.))
        .accessibility_label(name)
        .tooltip(tooltip)
}

/// Wird gleichmäßig schwächer und deckt erst am Fensterrand ganz, damit die Bilder
/// neben den Knöpfen durchscheinen. Ohne Ereignisse, Klicks gehen an das Raster.
pub(super) fn fade(cx: &App) -> impl IntoElement + use<> {
    let color = cx.theme().background;
    div()
        .debug_selector(|| "fade".to_string())
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(FADE_HEIGHT))
        .bg(linear_gradient(
            180.,
            linear_color_stop(color, 0.),
            linear_color_stop(color.opacity(0.), 1.),
        ))
}
