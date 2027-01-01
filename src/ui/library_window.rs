//! Das Library-Fenster: das Raster über die ganze Fläche, darüber obere Zeile und
//! Fußzeile, dazu die Hinweise.

use gpui::{
    AnyElement, App, Context, Div, Entity, Focusable as _, KeyBinding, PromptButton, PromptLevel,
    SharedString, Subscription, Window, actions, div, prelude::*, px,
};
use gpui_component::button::Button;
use gpui_component::input::{self, Escape, Input, InputEvent, InputState};
use gpui_component::native_menu::NativeMenu;
use gpui_component::slider::{Slider, SliderEvent, SliderState, SliderValue};
use gpui_component::{ActiveTheme as _, Sizable as _, Theme};

use super::app::AppState;
use super::grid::{self, Grid};
use super::model::{LibraryEvent, LibraryModel};
use super::strings;
use super::title_row;
use crate::settings::THUMB_SIZES;

mod bars;
#[cfg(test)]
mod tests;

const CONTEXT: &str = "Library";
/// So viele Gründe defekter Einträge stehen höchstens im Hinweis.
const SHOWN_REASONS: usize = 3;

/// Knöpfe im Hinweis auf die fehlende Berechtigung, in dieser Reihenfolge.
const PERMISSION_OPEN: usize = 0;
pub(super) const PERMISSION_CANCEL: usize = 1;

actions!(library, [FocusSearch, EditName]);

pub(super) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-f", FocusSearch, Some(CONTEXT)),
        // Nur im Raster, damit Enter in einem Textfeld dem Feld gehört.
        KeyBinding::new("enter", EditName, Some(grid::CONTEXT)),
    ]);
    grid::bind_keys(cx);
}

/// Der Eintrag, dessen Name im Feld unten steht.
#[derive(Clone, PartialEq)]
struct NameTarget {
    id: String,
    name: String,
}

pub struct LibraryWindow {
    model: Entity<LibraryModel>,
    grid: Entity<Grid>,
    search: Entity<InputState>,
    name: Entity<InputState>,
    /// `None`, wenn nicht genau ein Eintrag ausgewählt ist.
    name_target: Option<NameTarget>,
    zoom: Entity<SliderState>,
    asking_permission: bool,
    _subscriptions: [Subscription; 6],
}

impl LibraryWindow {
    /// Braucht `AppState` als Global.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> LibraryWindow {
        Theme::sync_system_appearance(Some(window), cx);
        let model = AppState::model(cx);
        let thumb_size = AppState::settings(cx).thumb_size;
        let grid = cx.new(|cx| Grid::new(model.clone(), thumb_size, window, cx));
        let query = model.read(cx).query().to_string();
        let search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(strings::search())
                .default_value(query)
                .clean_on_escape()
        });
        let name = cx.new(|cx| InputState::new(window, cx));
        let zoom = cx.new(|_| {
            SliderState::new()
                .min(*THUMB_SIZES.start())
                .max(*THUMB_SIZES.end())
                .step(1.)
                .default_value(thumb_size)
        });
        let _subscriptions = [
            cx.observe_in(&model, window, |this, _, window, cx| {
                this.model_changed(window, cx)
            }),
            cx.subscribe_in(&model, window, Self::on_library_event),
            cx.subscribe_in(&search, window, Self::on_search_event),
            cx.subscribe_in(&name, window, Self::on_name_event),
            cx.subscribe_in(&zoom, window, Self::on_zoom_event),
            cx.observe_window_appearance(window, |_, window, cx| {
                Theme::sync_system_appearance(Some(window), cx);
            }),
        ];
        let mut this = LibraryWindow {
            model,
            grid,
            search,
            name,
            name_target: None,
            zoom,
            asking_permission: false,
            _subscriptions,
        };
        this.focus_grid(window, cx);
        this.model_changed(window, cx);
        let view = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            // Scheitert nur, wenn die Ansicht schon weg ist.
            view.update(cx, |this, cx| this.commit_name(window, cx))
                .ok();
            true
        });
        this
    }

    fn focus_grid(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.grid.focus_handle(cx).focus(window, cx);
    }

    /// Gleicht Suchfeld und Namensfeld mit dem Model ab.
    fn model_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.model.read(cx).query().to_string();
        if self.search.read(cx).value() != query.as_str() {
            self.search
                .update(cx, |search, cx| search.set_value(query, window, cx));
        }
        self.sync_name(window, cx);
        // Unter einem Hinweis ist die obere Zeile schon frei.
        let top_inset = if self.has_notice(cx) {
            0.
        } else {
            title_row::HEIGHT
        };
        self.grid
            .update(cx, |grid, cx| grid.set_top_inset(top_inset, cx));
        if self
            .model
            .update(cx, |model, _| model.take_missing_permission())
        {
            self.ask_permission(window, cx);
        }
        cx.notify();
    }

    fn sync_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = match self.model.read(cx).selected()[..] {
            [entry] => Some(NameTarget {
                id: entry.id.clone(),
                name: entry.meta.name.clone(),
            }),
            _ => None,
        };
        if target == self.name_target {
            return;
        }
        let id = |target: &Option<NameTarget>| target.as_ref().map(|t| t.id.clone());
        if id(&target) != id(&self.name_target) {
            // Eine unfertige Eingabe gehört noch zum bisherigen Eintrag. Beim
            // Klick auf ein anderes Bild ist der Fokus hier schon weg, `Blur`
            // kommt aber erst danach.
            self.commit_name(window, cx);
            if self.name_focused(window, cx) {
                // Weitertippen träfe sonst den neuen Eintrag.
                self.focus_grid(window, cx);
            }
        }
        self.show_name(target, window, cx);
    }

    fn show_name(
        &mut self,
        target: Option<NameTarget>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = target.as_ref().map(|t| t.name.clone()).unwrap_or_default();
        self.name_target = target;
        self.name
            .update(cx, |name, cx| name.set_value(text, window, cx));
    }

    fn name_focused(&self, window: &Window, cx: &App) -> bool {
        self.name.focus_handle(cx).is_focused(window)
    }

    /// Schreibt den Inhalt des Namensfelds zu dem Eintrag, für den es gefüllt wurde.
    pub(super) fn commit_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Beim Beenden ist das Feld gesperrt und schon geschrieben.
        if self.model.read(cx).jobs().is_closed() {
            return;
        }
        let Some(target) = self.name_target.clone() else {
            return;
        };
        let value = self.name.read(cx).value();
        let name = value.trim();
        if name == target.name {
            return self.show_name(Some(target), window, cx);
        }
        let renamed = self
            .model
            .update(cx, |model, cx| model.rename(&target.id, name, cx));
        match renamed {
            // Gilt schon als neuer Name, damit das folgende `Blur` nicht noch
            // einmal schreibt. Scheitert das Schreiben, setzt `RenameFailed` zurück.
            Ok(()) => {
                self.name_target = Some(NameTarget {
                    name: name.to_string(),
                    ..target
                })
            }
            Err(err) => {
                self.show_name(Some(target), window, cx);
                self.model.update(cx, |model, cx| {
                    model.report(strings::rename_failed(&err), cx)
                });
            }
        }
    }

    fn on_library_event(
        &mut self,
        _: &Entity<LibraryModel>,
        event: &LibraryEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if *event == LibraryEvent::RenameFailed {
            self.sync_name(window, cx);
        }
    }

    fn on_search_event(
        &mut self,
        search: &Entity<InputState>,
        event: &InputEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            let query = search.read(cx).value().to_string();
            self.model
                .update(cx, |model, cx| model.set_query(query, cx));
        }
    }

    fn on_name_event(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::PressEnter { .. } => {
                self.commit_name(window, cx);
                self.focus_grid(window, cx);
            }
            InputEvent::Blur => self.commit_name(window, cx),
            InputEvent::Change | InputEvent::Focus => {}
        }
    }

    fn on_zoom_event(
        &mut self,
        _: &Entity<SliderState>,
        event: &SliderEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SliderEvent::Change(SliderValue::Single(size)) => self
                .grid
                .update(cx, |grid, cx| grid.set_thumb_size(*size, window, cx)),
            SliderEvent::Release(SliderValue::Single(size)) => AppState::set_thumb_size(*size, cx),
            SliderEvent::Change(SliderValue::Range(..))
            | SliderEvent::Release(SliderValue::Range(..)) => {}
        }
    }

    fn focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| {
            search.focus(window, cx);
            search.select_all(window, cx);
        });
    }

    fn edit_name(&mut self, _: &EditName, window: &mut Window, cx: &mut Context<Self>) {
        if self.name_target.is_some() {
            self.name.update(cx, |name, cx| {
                name.focus(window, cx);
                name.select_all(window, cx);
            });
        }
    }

    /// Esc im Namensfeld verwirft die Eingabe.
    fn discard_name(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        self.show_name(self.name_target.clone(), window, cx);
        self.focus_grid(window, cx);
    }

    fn ask_permission(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.asking_permission, true) {
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            &strings::permission_title(),
            Some(&strings::permission_detail()),
            &[
                PromptButton::ok(strings::open_system_settings()),
                PromptButton::cancel(strings::cancel()),
            ],
            cx,
        );
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            // Scheitert nur, wenn das Fenster inzwischen geschlossen ist.
            this.update(cx, |this, cx| {
                this.asking_permission = false;
                if answer == Ok(PERMISSION_OPEN) {
                    AppState::open_permission_settings(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Fehler und defekte Einträge. Solange es welche gibt, beginnt das Raster darunter.
    fn notice(&self, cx: &App) -> Option<AnyElement> {
        self.has_notice(cx).then(|| {
            div()
                .debug_selector(|| "notice".to_string())
                .flex_none()
                .mt(px(title_row::HEIGHT))
                .children(error_strip(&self.model, cx))
                .children(self.broken_entries(cx))
                .into_any_element()
        })
    }

    fn has_notice(&self, cx: &App) -> bool {
        let model = self.model.read(cx);
        !model.errors().is_empty() || !model.broken().is_empty()
    }

    fn broken_entries(&self, cx: &App) -> Option<AnyElement> {
        let broken = self.model.read(cx).broken();
        let first = broken.first()?.0.clone();
        let theme = cx.theme();
        let reasons = broken
            .iter()
            .take(SHOWN_REASONS)
            .map(|(dir, reason)| div().truncate().child(strings::broken_reason(dir, reason)))
            .collect::<Vec<_>>();
        let strip = strip()
            .bg(theme.warning.opacity(0.12))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(strings::broken_entries(broken.len()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .children(reasons),
                    ),
            )
            .child(
                Button::new("reveal-broken")
                    .label(strings::show_in_finder())
                    .small()
                    .on_click(move |_, _, cx| cx.reveal_path(&first)),
            );
        Some(strip.into_any_element())
    }

    /// Das Raster oder der Grund, warum es leer ist.
    fn content(&self, cx: &App) -> AnyElement {
        let model = self.model.read(cx);
        let hint: SharedString = if !model.visible().is_empty() {
            return self.grid.clone().into_any_element();
        } else if !model.entries().is_empty() {
            strings::no_hits(model.query()).into()
        } else if model.is_loading() {
            strings::loading()
        } else {
            strings::empty()
        };
        // Der Fokus des Rasters braucht auch ohne Raster einen Platz, sonst
        // kämen die Tasten des Fensters nicht mehr an.
        div()
            .track_focus(&self.grid.focus_handle(cx))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p_8()
            .text_center()
            .text_color(cx.theme().muted_foreground)
            .child(hint)
            .into_any_element()
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let model = self.model.read(cx);
        let quitting = model.jobs().is_closed();
        let status = if quitting {
            strings::quitting().to_string()
        } else if model.selected().len() > 1 {
            strings::selection_status(model.selected().len(), model.visible().len())
        } else {
            strings::selection_count(model.selected().len(), model.visible().len())
        };
        let theme = cx.theme();
        div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .block_mouse_except_scroll()
            .bg(theme.background)
            .flex()
            .items_center()
            .gap_3()
            .p_3()
            .border_t_1()
            .border_color(theme.border)
            .text_sm()
            .child(strings::name())
            .child(
                div()
                    .w(px(240.))
                    .on_action(cx.listener(Self::discard_name))
                    .child(
                        Input::new(&self.name)
                            .small()
                            .aria_label(strings::name())
                            .disabled(quitting || self.name_target.is_none())
                            .context_menu(text_menu),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .text_center()
                    .text_color(theme.muted_foreground)
                    .child(status),
            )
            .child(
                div().w(px(140.)).child(
                    Slider::new(&self.zoom)
                        .horizontal()
                        .accessibility_label(strings::zoom()),
                ),
            )
            .child(strings::zoom())
    }
}

/// Fehlermeldungen, sichtbar bis zum Ausblenden.
pub(super) fn error_strip(model: &Entity<LibraryModel>, cx: &App) -> Option<AnyElement> {
    let errors = model.read(cx).errors();
    if errors.is_empty() {
        return None;
    }
    let messages = errors
        .iter()
        .map(|error| div().child(error.clone()))
        .collect::<Vec<_>>();
    let model = model.clone();
    let strip = strip()
        .bg(cx.theme().danger.opacity(0.12))
        .child(
            div()
                .id("errors")
                .flex_1()
                .min_w_0()
                .max_h(px(110.))
                .overflow_y_scroll()
                .children(messages),
        )
        .child(
            Button::new("dismiss")
                .label(strings::dismiss())
                .small()
                .on_click(move |_, _, cx| model.update(cx, |model, cx| model.clear_errors(cx))),
        );
    Some(strip.into_any_element())
}

/// Hinweiszeile unter der oberen Zeile.
pub(super) fn strip() -> Div {
    div()
        .flex()
        .flex_none()
        .items_start()
        .gap_3()
        .px_3()
        .py_2()
        .text_sm()
}

/// Das Kontextmenü der Textfelder; `gpui-component` hat es nicht auf Deutsch.
pub(super) fn text_menu(menu: NativeMenu, _: &mut Window, _: &mut App) -> NativeMenu {
    menu.menu(strings::cut(), Box::new(input::Cut))
        .menu(strings::copy(), Box::new(input::Copy))
        .menu(strings::paste(), Box::new(input::Paste))
        .separator()
        .menu(strings::select_all(), Box::new(input::SelectAll))
}

impl Render for LibraryWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let notice = self.notice(cx);
        let fade = notice.is_none().then(|| bars::fade(cx));
        div()
            .key_context(CONTEXT)
            .on_action(cx.listener(Self::focus_search))
            .on_action(cx.listener(Self::edit_name))
            .size_full()
            .relative()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                div()
                    // Mit Tab kommt die obere Zeile zuerst, obwohl sie darüber und
                    // deshalb später gezeichnet wird.
                    .tab_group()
                    .tab_index(1)
                    .size_full()
                    .flex()
                    .flex_col()
                    .children(notice)
                    .child(div().flex_1().min_h_0().child(self.content(cx))),
            )
            .children(fade)
            .child(self.top_row(window, cx))
            .child(self.footer(cx).tab_group().tab_index(1))
    }
}
