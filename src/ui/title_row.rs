//! Die obere Zeile der Fenster. Sie ersetzt die Titelleiste: Die Ampelknöpfe von
//! macOS liegen darin, freie Flächen verschieben das Fenster.

use gpui::{
    AnyElement, App, Div, MouseButton, SharedString, Stateful, TitlebarOptions, Window,
    WindowOptions, div, point, prelude::*, px,
};
use gpui_component::TitleBar;

pub(super) const HEIGHT: f32 = 52.;
pub(super) const SETTINGS_HEIGHT: f32 = 44.;

/// Höhe der Ampelknöpfe.
const TRAFFIC_LIGHTS: f32 = 14.;
/// Hier beginnt der Inhalt, rechts neben den Ampelknöpfen.
const CONTENT_START: f32 = 97.;
/// Abstand zum Rand, im Vollbild auch links.
const MARGIN: f32 = 12.;

/// Die Grundlage für jedes Fenster mit einer `title_row` dieser Höhe.
pub(super) fn window_options(title: SharedString, height: f32) -> WindowOptions {
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(title),
            appears_transparent: true,
            traffic_light_position: Some(point(px(20.), px((height - TRAFFIC_LIGHTS) / 2.))),
        }),
        ..TitleBar::window_options()
    }
}

#[derive(IntoElement)]
pub(super) struct TitleRow(TitleBar);

/// Bedienelemente darin gehören in ein `control`.
pub(super) fn title_row(height: f32, window: &Window) -> TitleRow {
    let start = if window.is_fullscreen() {
        MARGIN
    } else {
        CONTENT_START
    };
    let bar = TitleBar::new()
        .h(px(height))
        .pl(px(start))
        .pr(px(MARGIN))
        .border_b_0()
        .bg(gpui::transparent_black());
    TitleRow(bar)
}

impl ParentElement for TitleRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.0.extend(elements);
    }
}

impl RenderOnce for TitleRow {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .debug_selector(|| "title-row".to_string())
            .flex_none()
            .child(self.0)
    }
}

/// Legt einen Titel in die Mitte des Fensters, über die Zeile, denn deren Inhalt
/// beginnt erst neben den Ampelknöpfen. Ohne eigene Reaktion auf die Maus verschiebt
/// auch der Titel das Fenster.
pub(super) fn with_title(row: TitleRow, title: Option<Div>) -> Div {
    div()
        .relative()
        .flex_none()
        .child(row)
        .children(title.map(|title| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(title)
        }))
}

/// Hülle für ein Bedienelement in der oberen Zeile: Dort verschiebt Ziehen das
/// Fenster nicht, und ein Doppelklick gilt nicht der Zeile.
pub(super) fn control(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        // Daran erkennt `TitleBar`, dass der Druck schon jemandem gehört.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .on_click(|_, _, cx| cx.stop_propagation())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Modifiers, MouseDownEvent, MouseUpEvent, TestAppContext};

    use super::*;

    /// Eine obere Zeile mit einem 100 Punkt breiten Bedienelement. Was die Zeile an
    /// Klicks erreicht, erreicht auch die Fläche darum.
    struct Row(Rc<Cell<usize>>);

    impl Render for Row {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.0.clone();
            let content = div().w(px(100.)).h_6();
            div()
                .id("around")
                .on_click(move |_, _, _| clicks.set(clicks.get() + 1))
                .child(title_row(HEIGHT, window).child(control("control").child(content)))
        }
    }

    /// Ein Doppelklick auf einen Knopf oder ein Wort im Suchfeld soll das Fenster
    /// nicht zoomen.
    #[gpui::test]
    fn only_clicks_beside_a_control_reach_the_row(cx: &mut TestAppContext) {
        cx.update(crate::ui::theme::init);
        let clicks = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, _| Row(clicks.clone()));
        for (x, expected) in [(CONTENT_START + 50., 0), (CONTENT_START + 150., 2)] {
            let (position, modifiers) = (point(px(x), px(HEIGHT / 2.)), Modifiers::none());
            for click_count in [1, 2] {
                cx.simulate_event(MouseDownEvent {
                    position,
                    modifiers,
                    button: MouseButton::Left,
                    click_count,
                    first_mouse: false,
                });
                cx.simulate_event(MouseUpEvent {
                    position,
                    modifiers,
                    button: MouseButton::Left,
                    click_count,
                });
            }
            assert_eq!(clicks.get(), expected, "bei {x}");
        }
    }

    #[test]
    fn traffic_lights_are_centred_and_the_title_stays() {
        for (height, top) in [(HEIGHT, 19.), (SETTINGS_HEIGHT, 15.)] {
            let options = window_options("Titel".into(), height);
            // Sonst behandelte macOS einen Doppelklick zusätzlich selbst.
            assert!(options.app_owns_titlebar_drag);
            let titlebar = options.titlebar.unwrap();
            assert!(titlebar.appears_transparent);
            assert_eq!(titlebar.title, Some("Titel".into()));
            let place = titlebar.traffic_light_position;
            assert_eq!(place, Some(point(px(20.), px(top))));
        }
    }
}
