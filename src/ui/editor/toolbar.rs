//! Die Leiste des Editors: Werkzeuge in der oberen Zeile und darunter die Eigenschaften.

use gpui::{App, Context, Div, SharedString, Window, div, prelude::*, px, rgb};
use gpui_component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_component::{ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _};

use super::EditorWindow;
use super::tools::Tool;
use crate::edit::{Color, LINES, Shape, TEXT_SIZES};
use crate::platform::draw;
use crate::ui::app::AppState;
use crate::ui::flights;
use crate::ui::strings;
use crate::ui::title_row::{self, control, title_row, with_title};

/// Erst ab dieser Fensterbreite ist zwischen den Knöpfen Platz für den Namen.
const NAME_FROM: f32 = 900.;
/// Was neben dem Namen frei bleibt. Er steht in der Mitte des Fensters, deshalb zählt
/// die breitere Seite doppelt: Die deutschen Werkzeuge enden erst bei gut 370 Punkt.
const BESIDE_NAME: f32 = 780.;

impl EditorWindow {
    pub(super) fn toolbar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let tools = Tool::ALL.map(|tool| {
            // Ohne Zeichen steht der Name auf dem Knopf.
            let (id, symbol, name) = match tool {
                Tool::Select => ("tool-select", None, strings::select()),
                Tool::Crop => ("tool-crop", None, strings::crop()),
                Tool::Rect => ("tool-rect", Some("▭"), strings::rect()),
                Tool::Arrow => ("tool-arrow", Some("→"), strings::arrow()),
                Tool::Text => ("tool-text", Some("T"), strings::text_tool()),
            };
            let hint = strings::tool(&name, &tool.key().to_uppercase());
            let label = symbol.map_or_else(|| name.clone(), SharedString::from);
            choice(id, label, self.tool == tool)
                .accessibility_label(name)
                .tooltip(hint)
                .disabled(!self.can_use(tool))
                .on_click(cx.listener(move |this, _, _, cx| this.use_tool(tool, cx)))
        });
        let row = title_row(title_row::HEIGHT, window)
            .child(
                control("tools-control").child(ButtonGroup::new("tools").outline().children(tools)),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        control("original-control").child(
                            Button::new("original")
                                .debug_selector(|| "original".to_string())
                                .outline()
                                .label(strings::original())
                                .tooltip(strings::original_hint())
                                // Offenes allein ließe sich nicht zurückholen.
                                .disabled(self.edits.is_empty())
                                .on_click(cx.listener(|this, _, _, cx| this.restore_original(cx))),
                        ),
                    )
                    .child(control("grip-control").child(self.grip(cx)))
                    .child(
                        control("copy-control").child(
                            Button::new("copy")
                                .debug_selector(|| "copy".to_string())
                                .outline()
                                .accessibility_label(strings::copy())
                                .child(self.copy_label(cx))
                                .child(flights::record(self.flights.read(cx).target()))
                                .tooltip(strings::tool(&strings::copy(), "⌘C"))
                                .on_click(cx.listener(|this, _, _, cx| this.copy_image(cx))),
                        ),
                    ),
            );
        div()
            .flex()
            .flex_col()
            .flex_none()
            .text_sm()
            .child(with_title(row, self.title(window, cx)))
            .child(
                div()
                    .flex()
                    // Immer gleich hoch, sonst verschöbe sich das Bild beim Auswählen.
                    .h_6()
                    .items_center()
                    .gap_3()
                    .mx_3()
                    .mb_3()
                    .child(strings::color_label())
                    .child(self.colors(cx))
                    .children(self.measures(cx)),
            )
    }

    /// Nach dem Kopieren liegt das Häkchen über der Beschriftung. Sie bleibt unsichtbar
    /// stehen, damit der Knopf gleich breit bleibt.
    fn copy_label(&self, cx: &App) -> Div {
        let mark = self.flights.read(cx).mark();
        let label = div()
            .whitespace_nowrap()
            .when(mark.is_some(), |label| label.opacity(0.))
            .child(strings::copy());
        let check = mark.map(|mark| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(flights::copy_sign(Some(mark), cx))
        });
        div().relative().child(label).children(check)
    }

    /// Der Name des Bildes, ohne eigene Reaktion auf die Maus.
    fn title(&self, window: &Window, cx: &App) -> Option<Div> {
        let width = window.viewport_size().width;
        (width >= px(NAME_FROM)).then(|| {
            div()
                .debug_selector(|| "editor-name".to_string())
                .max_w(width - px(BESIDE_NAME))
                .truncate()
                .text_color(cx.theme().muted_foreground)
                .child(self.name.clone())
        })
    }

    fn colors(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let remembered = AppState::settings(cx).edit_color;
        let current = self.marked_object().map_or(remembered, |o| o.color);
        let swatches = Color::ALL.map(|color| {
            let name = strings::color(color);
            let [r, g, b] = draw::srgb(color).map(u32::from);
            let chosen = color == current;
            let theme = cx.theme();
            let ring = if chosen {
                theme.foreground
            } else {
                theme.transparent
            };
            let swatch = div()
                .size_5()
                .p_0p5()
                .rounded_full()
                .border_2()
                .border_color(ring)
                .child(
                    div()
                        .size_full()
                        .rounded_full()
                        .border_1()
                        .border_color(theme.border)
                        .bg(rgb(r << 16 | g << 8 | b)),
                );
            Button::new(SharedString::from(format!("color-{color:?}")))
                .debug_selector(move || format!("color-{color:?}").to_lowercase())
                .ghost()
                .small()
                .compact()
                .px_0p5()
                .toggled(chosen)
                .accessibility_label(name)
                .tooltip(strings::color_hint(color))
                .child(swatch)
                .on_click(cx.listener(move |this, _, _, cx| this.set_color(color, cx)))
        });
        div().flex().children(swatches)
    }

    /// Linie oder, beim Textwerkzeug und einem markierten Text, Schriftgröße.
    fn measures(&self, cx: &mut Context<Self>) -> [gpui::AnyElement; 2] {
        let settings = AppState::settings(cx);
        let (line, size) = match self.marked_object().map(|object| object.shape) {
            Some(Shape::Text { size, .. }) => (None, size),
            Some(Shape::Rect { line, .. } | Shape::Arrow { line, .. }) => (Some(line), 0.),
            None if self.tool == Tool::Text => (None, settings.edit_text_size),
            None => (Some(settings.edit_line), 0.),
        };
        let (name, group) = if let Some(line) = line {
            let lines = LINES.map(|points| {
                choice(format!("line-{points}"), points.to_string(), points == line)
                    .tooltip(strings::line_hint(points))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_line(points, cx)))
            });
            (strings::line(), ButtonGroup::new("line").children(lines))
        } else {
            let sizes = TEXT_SIZES.map(|points| {
                choice(format!("size-{points}"), points.to_string(), points == size)
                    .tooltip(strings::text_size_hint(points))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_text_size(points, cx)))
            });
            (
                strings::text_size(),
                ButtonGroup::new("size").children(sizes),
            )
        };
        [
            name.into_any_element(),
            group.outline().small().into_any_element(),
        ]
    }
}

/// Ein Knopf einer Gruppe, in der genau einer gilt.
fn choice(id: impl Into<SharedString>, label: impl Into<SharedString>, chosen: bool) -> Button {
    let id = id.into();
    let selector = id.to_string();
    // `selected` allein hebt sich im dunklen Modus kaum ab.
    Button::new(id)
        .debug_selector(move || selector)
        .label(label)
        .selected(chosen)
        .when(chosen, |button| button.primary())
}
