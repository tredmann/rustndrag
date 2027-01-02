//! Das Einstellungsfenster. Jede Änderung gilt und wird gespeichert, sobald sie
//! gemacht ist.

use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, SharedString, Subscription, Window, div,
    prelude::*, px,
};
use gpui_component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::switch::Switch;
use gpui_component::{ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, Theme};

use super::app::AppState;
use super::library_window::{error_strip, text_menu};
use super::model::LibraryModel;
use super::strings;
use super::title_row::{self, title_row, with_title};
use super::updates::Updater;
use crate::hotkeys::{self, HotkeyError};
use crate::library::{CaptureMode, next_name};
use crate::platform;
use crate::settings::{AfterCapture, NAME_DIGITS, Settings, is_valid_prefix};

/// So lange sammelt das Tippen des Präfixes Änderungen bis zum Schreiben.
const TYPING: Duration = Duration::from_millis(400);

pub struct SettingsWindow {
    model: Entity<LibraryModel>,
    prefix: Entity<InputState>,
    /// Das Präfix, als das Feld den Fokus bekam. Es gilt wieder, sobald das Feld
    /// leer ist.
    prefix_before: String,
    /// Ein Knopf je Modus, in der Reihenfolge von `CaptureMode::ALL`.
    fields: [(CaptureMode, FocusHandle); 3],
    /// Das Feld, das auf eine Kombination wartet. Die Hotkeys ruhen so lange.
    recording: Option<CaptureMode>,
    /// Warum die letzte Taste beim Aufnehmen nicht ging.
    rejected: Option<HotkeyError>,
    /// Tastencode, der das Aufnehmen beendet hat. Seine Wiederholungen sollen
    /// nichts auslösen, sonst beendete ein gehaltenes ⌘Q die App.
    held: Option<u16>,
    _subscriptions: Vec<Subscription>,
}

impl SettingsWindow {
    /// Braucht `AppState` als Global.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> SettingsWindow {
        Theme::sync_system_appearance(Some(window), cx);
        let model = AppState::model(cx);
        let name_prefix = AppState::settings(cx).name_prefix.clone();
        let prefix = cx.new(|cx| InputState::new(window, cx).default_value(name_prefix.clone()));
        let fields = CaptureMode::ALL.map(|mode| (mode, cx.focus_handle()));
        let this = cx.weak_entity();
        let id = window.window_handle().window_id();
        let mut _subscriptions = vec![
            cx.observe_global::<AppState>(|_, cx| cx.notify()),
            cx.observe(&model, |_, _, cx| cx.notify()),
            cx.subscribe_in(&prefix, window, Self::on_prefix_event),
            // Vor allen Tastenbefehlen, damit auch ⌘Q und ⇥ aufgenommen werden.
            cx.intercept_keystrokes(move |_, window, cx| {
                if window.window_handle().window_id() == id {
                    // Scheitert nur, wenn die Ansicht schon weg ist.
                    this.update(cx, |this, cx| this.on_key_press(cx)).ok();
                }
            }),
            // `on_blur` käme erst mit dem nächsten Zeichnen, und ein verdecktes
            // Fenster zeichnet nicht.
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.stop_recording(cx);
                }
            }),
            cx.observe_window_appearance(window, |_, window, cx| {
                Theme::sync_system_appearance(Some(window), cx);
            }),
            cx.on_keyboard_layout_change({
                let this = cx.weak_entity();
                // Scheitert nur, wenn die Ansicht schon weg ist.
                move |cx| this.update(cx, |_, cx| cx.notify()).unwrap_or_default()
            }),
        ];
        for (mode, focus) in &fields {
            let mode = *mode;
            _subscriptions.push(cx.on_blur(focus, window, move |this, _, cx| {
                if this.recording == Some(mode) {
                    this.stop_recording(cx);
                }
            }));
        }
        SettingsWindow {
            model,
            prefix,
            prefix_before: name_prefix,
            fields,
            recording: None,
            rejected: None,
            held: None,
            _subscriptions,
        }
    }

    fn on_prefix_event(
        &mut self,
        prefix: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = prefix.read(cx).value().to_string();
        match event {
            InputEvent::Focus => self.prefix_before = AppState::settings(cx).name_prefix.clone(),
            InputEvent::Change => {
                // Sofort und nicht erst beim Verlassen, dann stimmt es auch, wenn
                // das Fenster zugeht oder die App endet.
                let prefix = if is_valid_prefix(&value) {
                    value
                } else {
                    self.prefix_before.clone()
                };
                AppState::change_settings(TYPING, |s| s.name_prefix = prefix, cx)
            }
            InputEvent::PressEnter { .. } | InputEvent::Blur if !is_valid_prefix(&value) => {
                let valid = AppState::settings(cx).name_prefix.clone();
                prefix.update(cx, |prefix, cx| prefix.set_value(valid, window, cx));
            }
            _ => {}
        }
        cx.notify();
    }

    fn start_recording(&mut self, mode: CaptureMode, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.read(cx).jobs().is_closed() {
            return;
        }
        self.recording = Some(mode);
        self.rejected = None;
        for (field, focus) in &self.fields {
            if *field == mode {
                focus.focus(window, cx);
            }
        }
        AppState::suspend_hotkeys(cx);
        cx.notify();
    }

    fn stop_recording(&mut self, cx: &mut Context<Self>) {
        if self.recording.take().is_some() {
            self.rejected = None;
            AppState::resume_hotkeys(cx);
            cx.notify();
        }
    }

    fn on_key_press(&mut self, cx: &mut Context<Self>) {
        let press = AppState::key_press(cx);
        let Some(mode) = self.recording else {
            match press {
                Some(press) if press.repeat && self.held == Some(press.code) => {
                    cx.stop_propagation()
                }
                Some(_) => self.held = None,
                None => {}
            }
            return;
        };
        cx.stop_propagation();
        let Some(press) = press.filter(|press| !press.repeat) else {
            return;
        };
        if press == platform::KeyPress::ESCAPE {
            self.held = Some(press.code);
            return self.stop_recording(cx);
        }
        match hotkeys::from_key_press(&press) {
            Ok(hotkey) => {
                self.held = Some(press.code);
                let text = hotkeys::notation(&hotkey);
                // Angemeldet wird erst beim Ende der Aufnahme.
                AppState::change_settings(Duration::ZERO, |s| s.set_hotkey(mode, Some(text)), cx);
                self.stop_recording(cx);
            }
            Err(err) => {
                self.rejected = Some(err);
                cx.notify();
            }
        }
    }

    fn capture_section(&self, settings: &Settings, quitting: bool, cx: &App) -> AnyElement {
        let toggle = |id: &'static str,
                      label: SharedString,
                      hint: Option<SharedString>,
                      checked: bool,
                      set: fn(&mut Settings, bool)| {
            let switch = Switch::new(id)
                .checked(checked)
                .disabled(quitting)
                .accessibility_label(label.clone())
                .on_click(move |on, _, cx| {
                    AppState::change_settings(Duration::ZERO, |s| set(s, *on), cx)
                });
            row(label, hint, marked(id, switch), cx)
        };
        let after = |id: &'static str, label: SharedString, value: AfterCapture| {
            choice(
                Button::new(id)
                    .debug_selector(move || id.to_string())
                    .label(label),
                settings.after_capture == value,
            )
            .on_click(move |_, _, cx| {
                AppState::change_settings(Duration::ZERO, |s| s.after_capture = value, cx)
            })
        };
        section(strings::settings_capture(), cx)
            .child(toggle(
                "show-cursor",
                strings::show_cursor(),
                Some(strings::show_cursor_hint()),
                settings.show_cursor,
                |s, on| s.show_cursor = on,
            ))
            .child(toggle(
                "window-shadow",
                strings::window_shadow(),
                Some(strings::window_shadow_hint()),
                settings.window_shadow,
                |s, on| s.window_shadow = on,
            ))
            .child(toggle(
                "all-displays",
                strings::all_displays(),
                Some(strings::all_displays_hint()),
                settings.all_displays,
                |s, on| s.all_displays = on,
            ))
            .child(toggle(
                "dim",
                strings::dim(),
                None,
                settings.dim,
                |s, on| s.dim = on,
            ))
            .child(toggle(
                "crosshair",
                strings::crosshair(),
                None,
                settings.crosshair,
                |s, on| s.crosshair = on,
            ))
            // Neben der Beschriftung reicht der Platz in einem schmalen Fenster nicht.
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_x_4()
                    .gap_y_1()
                    .child(strings::after_capture())
                    .child(
                        ButtonGroup::new("after-capture")
                            .outline()
                            .small()
                            .disabled(quitting)
                            .child(after(
                                "after-show",
                                strings::after_capture_show(),
                                AfterCapture::ShowLibrary,
                            ))
                            .child(after(
                                "after-edit",
                                strings::after_capture_edit(),
                                AfterCapture::OpenEditor,
                            ))
                            .child(after(
                                "after-stay",
                                strings::after_capture_stay(),
                                AfterCapture::StayInBackground,
                            )),
                    ),
            )
            .into_any_element()
    }

    fn name_section(&self, settings: &Settings, quitting: bool, cx: &App) -> AnyElement {
        let example = next_name(&[], &settings.name_prefix, settings.name_digits);
        let digits = NAME_DIGITS.map(|digits| {
            let button = Button::new(("digits", digits)).label(digits.to_string());
            choice(button, settings.name_digits == digits).on_click(move |_, _, cx| {
                AppState::change_settings(Duration::ZERO, |s| s.name_digits = digits, cx)
            })
        });
        let empty = !is_valid_prefix(&self.prefix.read(cx).value());
        section(strings::settings_names(), cx)
            .child(row(
                strings::name_prefix(),
                None,
                marked(
                    "prefix",
                    Input::new(&self.prefix)
                        .small()
                        .aria_label(strings::name_prefix())
                        .disabled(quitting)
                        .context_menu(text_menu),
                )
                .w(px(240.)),
                cx,
            ))
            .children(empty.then(|| error_line(strings::name_prefix_empty(), cx)))
            .child(row(
                strings::name_digits(),
                None,
                ButtonGroup::new("name-digits")
                    .outline()
                    .small()
                    .disabled(quitting)
                    .children(digits),
                cx,
            ))
            .child(hint_line(strings::name_example(&example), cx))
            .into_any_element()
    }

    /// Nur, wenn es einen Updater gibt. Er speichert beide Werte selbst und ändert
    /// sie auch aus seinem eigenen Fenster, deshalb immer frisch lesen.
    fn update_section(&self, quitting: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let updater = AppState::updater(cx)?;
        let checks = updater.checks_automatically();
        let installs = updater.installs_automatically();
        let toggle = |id: &'static str,
                      label: SharedString,
                      hint: SharedString,
                      checked: bool,
                      enabled: bool,
                      set: fn(&dyn Updater, bool)| {
            let updater = updater.clone();
            let switch = Switch::new(id)
                .checked(checked)
                .disabled(!enabled)
                .accessibility_label(label.clone())
                .on_click(cx.listener(move |_, on: &bool, _, cx| {
                    set(&*updater, *on);
                    cx.notify();
                }));
            row(label, Some(hint), marked(id, switch), cx)
        };
        let section = section(strings::settings_updates(), cx)
            .child(toggle(
                "check-updates",
                strings::check_updates(),
                strings::check_updates_hint(),
                checks,
                !quitting,
                |updater, on| updater.set_checks_automatically(on),
            ))
            .child(toggle(
                "install-updates",
                strings::install_updates(),
                strings::install_updates_hint(),
                installs,
                checks && !quitting,
                |updater, on| updater.set_installs_automatically(on),
            ));
        Some(section.into_any_element())
    }

    fn hotkey_section(
        &self,
        settings: &Settings,
        quitting: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut section =
            section(strings::settings_hotkeys(), cx).child(hint_line(strings::hotkeys_hint(), cx));
        for (mode, focus) in &self.fields {
            section = section.child(self.hotkey_row(*mode, focus, settings, quitting, cx));
        }
        section.into_any_element()
    }

    fn hotkey_row(
        &self,
        mode: CaptureMode,
        focus: &FocusHandle,
        settings: &Settings,
        quitting: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let name = strings::mode(mode);
        let recording = self.recording == Some(mode);
        let current = settings.hotkey(mode);
        let label = match current {
            _ if recording => strings::hotkey_recording().to_string(),
            None => strings::hotkey_none().to_string(),
            Some(text) => match hotkeys::parse_hotkey(text) {
                Ok(hotkey) => {
                    let label = hotkeys::key_code(&hotkey).and_then(platform::key_label);
                    strings::hotkey(&hotkey, label)
                }
                // Unlesbar, dann zeigt das Feld, was in der Datei steht.
                Err(_) => text.to_string(),
            },
        };
        let error = if recording {
            self.rejected.as_ref()
        } else {
            AppState::hotkey_error(mode, cx)
        };
        let field = Button::new(("hotkey", mode as usize))
            .accessibility_label(format!("{name}: {label}"))
            .label(label)
            .small()
            .outline()
            .w(px(180.))
            .track_focus(focus)
            .selected(recording)
            .disabled(quitting)
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.recording == Some(mode) {
                    this.stop_recording(cx);
                } else {
                    this.start_recording(mode, window, cx);
                }
            }));
        let clear = Button::new(("hotkey-clear", mode as usize))
            .label(strings::hotkey_clear())
            .accessibility_label(format!("{name}: {}", strings::hotkey_clear()))
            .small()
            .ghost()
            .disabled(quitting || current.is_none())
            .on_click(move |_, _, cx| {
                AppState::change_settings(Duration::ZERO, |s| s.set_hotkey(mode, None), cx)
            });
        let field_name = name.clone();
        let field = div()
            .debug_selector(move || format!("hotkey-{field_name}"))
            .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
                if this.recording == Some(mode) {
                    this.stop_recording(cx);
                }
            }))
            .child(field);
        let clear_name = name.clone();
        let clear = div()
            .debug_selector(move || format!("hotkey-clear-{clear_name}"))
            .child(clear);
        let controls = div()
            .flex()
            .items_center()
            .gap_2()
            .child(field)
            .child(clear);
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(row(name, None, controls, cx))
            .children(error.map(|err| error_line(strings::hotkey_error(err), cx)))
    }
}

/// Die obere Zeile mit dem Namen des Fensters in der Mitte.
fn title(window: &Window) -> impl IntoElement + use<> {
    let name = marked("settings-title", strings::settings());
    with_title(
        title_row(title_row::SETTINGS_HEIGHT, window),
        Some(name.font_weight(gpui::FontWeight::SEMIBOLD)),
    )
}

fn section(title: SharedString, cx: &App) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(title))
}

/// Ein Knopf einer Gruppe, in der genau einer gilt.
fn choice(button: Button, chosen: bool) -> Button {
    // `selected` allein hebt sich im dunklen Modus kaum ab.
    button
        .selected(chosen)
        .when(chosen, |button| button.primary())
}

/// Eine Zeile mit Name und Erklärung links und dem Bedienelement rechts.
fn row(
    label: SharedString,
    hint: Option<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(label)
                .children(hint.map(|hint| hint_line(hint, cx))),
        )
        .child(div().flex_none().child(control))
}

/// Macht ein Bedienelement für Tests auffindbar.
fn marked(id: &'static str, control: impl IntoElement) -> gpui::Div {
    div().debug_selector(move || id.to_string()).child(control)
}

fn hint_line(text: impl Into<SharedString>, cx: &App) -> gpui::Div {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

fn error_line(text: impl Into<SharedString>, cx: &App) -> gpui::Div {
    div()
        .text_xs()
        .text_color(cx.theme().danger)
        .child(text.into())
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = AppState::settings(cx).clone();
        let quitting = self.model.read(cx).jobs().is_closed();
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_sm()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(title(window))
            .children(error_strip(&self.model, cx))
            .child(
                div()
                    .id("settings")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.capture_section(&settings, quitting, cx))
                    .child(self.name_section(&settings, quitting, cx))
                    .child(self.hotkey_section(&settings, quitting, cx))
                    .children(self.update_section(quitting, cx)),
            )
    }
}
