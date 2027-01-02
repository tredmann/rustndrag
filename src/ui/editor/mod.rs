//! Das Editor-Fenster einer Aufnahme.

use std::rc::Weak;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, KeyBinding, MouseButton,
    RenderImage, ScrollEvent, SharedString, Subscription, Window, actions, div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{ActiveTheme as _, Sizable as _, Theme};
use image::ImageResult;

use self::canvas::{Layers, Original, View};
use self::cropping::{OpenCrop, TakeCrop};
use self::passing::{CopyImage, DragFile};
use self::tools::{Cancel, DeleteObject, Drag, Redo, Tool, Undo, UseTool};
use self::typing::Typing;
use super::app::AppState;
use super::flights::{Flights, Place};
use super::handout::{DragOut, DragSource as _};
use super::library_window::strip;
use super::model::{LibraryEvent, LibraryModel};
use super::strings;
use crate::edit::{Edits, History};
use crate::library::Stamp;

mod canvas;
mod cropping;
mod passing;
#[cfg(test)]
mod tests;
mod toolbar;
mod tools;
mod typing;

const CONTEXT: &str = "Editor";
/// Für Tasten, die beim Tippen dem Text gehören.
const NOT_TYPING: &str = "Editor && !typing";
const TYPING: &str = "Editor && typing";
const CROPPING: &str = "Editor && cropping";

actions!(editor, [ZoomIn, ZoomOut, ZoomToFit, CloseWindow]);

pub(super) fn bind_keys(cx: &mut App) {
    let context = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("cmd-+", ZoomIn, context),
        // Auf einer US-Tastatur liegt das Plus auf dieser Taste.
        KeyBinding::new("cmd-=", ZoomIn, context),
        KeyBinding::new("cmd--", ZoomOut, context),
        KeyBinding::new("cmd-0", ZoomToFit, context),
        KeyBinding::new("cmd-w", CloseWindow, context),
    ]);
    tools::bind_keys(cx);
    typing::bind_keys(cx);
    cropping::bind_keys(cx);
    passing::bind_keys(cx);
}

enum Picture {
    Loading,
    Ready(Original),
    /// Mit Ursache.
    Failed(SharedString),
}

/// Was aus dem Wunsch wurde, das Fenster zu schließen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Closing {
    No,
    /// Es schließt sich, sobald alles gespeichert ist.
    Waiting,
    /// Der letzte Stand ist nicht gespeichert. Das nächste Schließen verwirft ihn,
    /// solange `LibraryModel::edits_asked` noch diesen Wert hat.
    Warned(u64),
}

pub struct EditorWindow {
    model: Entity<LibraryModel>,
    id: String,
    name: SharedString,
    /// Retina-Faktor der Aufnahme.
    factor: f64,
    picture: Picture,
    /// Der gezeigte Stand, ohne laufendes Ziehen oder Tippen.
    edits: Edits,
    /// Seit dem Öffnen, der aktuelle Stand ist immer `edits`.
    history: History,
    tool: Tool,
    /// Das markierte Objekt.
    selected: Option<usize>,
    drag: Option<Drag>,
    typing: Option<Typing>,
    /// Der offene Zuschnittrahmen, genau solange das Werkzeug gewählt ist. Er steht für
    /// sich, `edits` ändert sich erst mit Enter.
    cropping: Option<OpenCrop>,
    /// Der letzte Schritt kam von einer Pfeiltaste. Wird sie gehalten, wächst er.
    nudging: bool,
    view: View,
    layers: Layers,
    closing: Closing,
    /// Das Fenster geht gerade zu. Die Ansicht kann es kurz überleben.
    closed: bool,
    /// Die Meldung des Fehlers ist ausgeblendet, solange `LibraryModel::edits_asked`
    /// diesen Wert hat oder noch gespeichert wird.
    hidden_error: Option<u64>,
    /// Was beim Weitergeben schiefging, sichtbar bis zum Ausblenden.
    messages: Vec<SharedString>,
    /// Die Ziehdatei, auf die der Griff wartet.
    drag_file: DragFile,
    drag_out: DragOut,
    /// Der Griff ist gedrückt und war dabei frei. Dann lässt er sich auch ziehen,
    /// während das gerade Übernommene noch gespeichert wird.
    gripped: bool,
    /// Lebt so lange wie ein Ziehen am Griff.
    dragging: Weak<()>,
    flights: Entity<Flights>,
    /// Wo der Griff liegt, dorthin kehrt ein Bild zurück.
    grip_place: Place,
    /// Das kleine Bild zum Ziehen und der gespeicherte Stand, den es zeigt.
    sheet: Option<(Stamp, Arc<RenderImage>)>,
    focus: FocusHandle,
    _subscriptions: [Subscription; 7],
}

impl EditorWindow {
    /// Braucht `AppState` als Global. Gibt es die Aufnahme nicht mehr, schließt sich
    /// das Fenster gleich wieder.
    pub fn new(id: &str, window: &mut Window, cx: &mut Context<Self>) -> EditorWindow {
        Theme::sync_system_appearance(Some(window), cx);
        let model = AppState::model(cx);
        let flights = cx.new(Flights::new);
        let _subscriptions = [
            cx.observe(&flights, |_, _, cx| cx.notify()),
            cx.observe_in(&model, window, |this, _, window, cx| {
                this.model_changed(window, cx)
            }),
            cx.observe_window_appearance(window, |_, window, cx| {
                Theme::sync_system_appearance(Some(window), cx);
            }),
            cx.subscribe(&model, |this, _, event, cx| {
                if matches!(event, LibraryEvent::CropDropped(id) if *id == this.id) {
                    this.show_message(strings::crop_dropped(&this.name).into(), cx);
                }
            }),
            // Farbe und Linie gelten für alle Editoren.
            cx.observe_global::<AppState>(|_, cx| cx.notify()),
            // Der Knopf mit dem Fokus kann verschwinden, die Tasten sollen bleiben.
            cx.on_focus_lost(window, |this, window, cx| this.focus.focus(window, cx)),
            cx.on_release(|this, cx| {
                let original = this.original().into_iter().flat_map(Original::images);
                let layers = this.layers.sprites().map(|(_, image)| image);
                let sheet = this.sheet.iter().map(|(_, image)| image.clone());
                for image in original.chain(layers).chain(sheet) {
                    cx.drop_image(image, None);
                }
            }),
        ];
        let entry = model.read(cx).entry(id).cloned();
        let edits = entry
            .as_ref()
            .and_then(|entry| entry.edits.clone())
            .unwrap_or_default();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut this = EditorWindow {
            model,
            id: id.to_string(),
            name: SharedString::default(),
            factor: entry.as_ref().map_or(1., |entry| entry.meta.scale.into()),
            picture: Picture::Loading,
            history: History::new(edits.clone()),
            edits,
            tool: Tool::Select,
            selected: None,
            drag: None,
            typing: None,
            cropping: None,
            nudging: false,
            view: View::new(),
            layers: Layers::default(),
            closing: Closing::No,
            closed: false,
            hidden_error: None,
            messages: Vec::new(),
            drag_file: DragFile::default(),
            drag_out: DragOut::default(),
            gripped: false,
            dragging: Weak::new(),
            flights,
            grip_place: Place::default(),
            sheet: None,
            focus,
            _subscriptions,
        };
        this.model_changed(window, cx);
        if let Some(entry) = entry {
            let path = entry.original_path();
            cx.spawn(async move |this, cx| {
                let loaded = cx
                    .background_spawn(async move {
                        let image = image::open(path)?;
                        Ok(Original::new(image.into_rgba8()))
                    })
                    .await;
                // Scheitert nur, wenn das Fenster inzwischen geschlossen ist.
                this.update(cx, |this, cx| this.loaded(loaded, cx)).ok();
            })
            .detach();
        }
        let editor = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            // Scheitert nur, wenn die Ansicht schon weg ist.
            editor
                .update(cx, |this, cx| this.may_close(window, cx))
                .unwrap_or(true)
        });
        this
    }

    fn original(&self) -> Option<&Original> {
        match &self.picture {
            Picture::Ready(original) => Some(original),
            Picture::Loading | Picture::Failed(_) => None,
        }
    }

    fn loaded(&mut self, loaded: ImageResult<Original>, cx: &mut Context<Self>) {
        self.picture = match loaded {
            Ok(original) => Picture::Ready(original),
            Err(err) => Picture::Failed(strings::editor_failed(&err).into()),
        };
        self.show(self.edits.clone());
        cx.notify();
    }

    /// Zeigt diesen Stand. Der Zuschnitt kann außerhalb liegen, wenn eine andere App
    /// das Original verändert hat.
    fn show(&mut self, edits: Edits) {
        if edits.objects.len() != self.edits.objects.len() {
            self.selected = None;
        }
        self.edits = edits;
        let Some(whole) = self.whole() else {
            return;
        };
        self.edits.clamp_crop(whole.w, whole.h);
        let crop = self.edits.crop.filter(|_| self.cropping.is_none());
        self.view.show(crop.unwrap_or(whole));
    }

    /// Der einzige Weg für einen Schritt: Er kommt in den Verlauf und wird gespeichert.
    /// `false`, wenn sich nichts geändert hat.
    pub(super) fn apply(&mut self, edits: Edits, cx: &mut Context<Self>) -> bool {
        let changed = self.history.push(edits);
        if changed {
            self.save_step(cx);
        }
        changed
    }

    /// Zeigt und speichert den aktuellen Stand des Verlaufs.
    fn save_step(&mut self, cx: &mut Context<Self>) {
        self.nudging = false;
        self.show(self.history.current().clone());
        let edits = self.edits.clone();
        self.model
            .update(cx, |model, cx| model.save_edits(&self.id, edits, cx));
        cx.notify();
    }

    fn model_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let Some(entry) = model.entry(&self.id) else {
            self.pass_on_messages(cx);
            return self.close(window, cx);
        };
        let name = SharedString::from(entry.meta.name.clone());
        let pending = model.edits_pending(&self.id);
        let failed = model.edits_error(&self.id).is_some();
        // Sonst ist der gezeigte Stand neuer als der gespeicherte.
        let saved = (!pending && !failed).then(|| entry.edits.clone().unwrap_or_default());
        if name != self.name {
            window.set_window_title(&name);
            self.name = name;
        }
        if let Some(saved) = saved {
            if saved != self.edits {
                // Eine andere App hat das Original oder die Bearbeitung verändert.
                self.history.replace(saved.clone());
            }
            self.show(saved);
            if self.closing == Closing::Waiting {
                // Erst während des Wartens begonnen. Das speichert noch einmal.
                self.commit(cx);
            }
        }
        let model = self.model.read(cx);
        let pending = model.edits_pending(&self.id);
        let failed = model.edits_error(&self.id).is_some();
        let asked = model.edits_asked(&self.id);
        if !pending && self.hidden_error != Some(asked) {
            self.hidden_error = None;
        }
        self.closing = match self.closing {
            Closing::Waiting if pending => Closing::Waiting,
            Closing::Waiting if failed => Closing::Warned(asked),
            Closing::Waiting => {
                self.pass_on_messages(cx);
                self.close(window, cx);
                Closing::Waiting
            }
            // Ein neuerer Stand ist unterwegs, er zählt von vorn.
            Closing::Warned(at) if !failed || at != asked => Closing::No,
            closing => closing,
        };
        self.prepare_drag_file(cx);
        cx.notify();
    }

    /// Nicht sofort, denn das Fenster ist gerade selbst an der Reihe.
    fn close(&mut self, window: &mut Window, cx: &mut App) {
        self.closed = true;
        self.stop_drag_out(window, cx);
        let handle = window.window_handle();
        cx.defer(move |cx| {
            // Scheitert nur, wenn es schon zu ist.
            handle
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        });
    }

    /// Ob das Fenster jetzt zugehen darf. Sonst schließt es sich nach dem Speichern
    /// von selbst oder zeigt, warum es offen bleibt.
    fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.stop_drag_out(window, cx);
        self.closed = self.can_close(cx);
        self.closed
    }

    fn can_close(&mut self, cx: &mut Context<Self>) -> bool {
        self.commit(cx);
        let model = self.model.read(cx);
        if model.entry(&self.id).is_none() {
            return true;
        }
        let asked = model.edits_asked(&self.id);
        self.closing = if model.edits_pending(&self.id) {
            Closing::Waiting
        } else if model.edits_error(&self.id).is_none() {
            return true;
        } else if self.closing == Closing::Warned(asked) {
            let id = self.id.clone();
            self.model
                .update(cx, |model, cx| model.discard_edits(&id, cx));
            return true;
        } else {
            // Ohne die Meldung bliebe das Fenster grundlos offen.
            self.hidden_error = None;
            Closing::Warned(asked)
        };
        cx.notify();
        false
    }

    /// Übernimmt ein laufendes Ziehen oder Tippen, vor dem Schließen und dem Beenden.
    /// Ein offener Zuschnittrahmen verfällt mit dem Fenster.
    pub fn commit(&mut self, cx: &mut Context<Self>) {
        self.finish_drag(cx);
        self.finish_typing(cx);
    }

    /// Blendet die Meldung aus. Am ungespeicherten Stand ändert das nichts.
    fn hide_error(&mut self, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let asked = model.edits_asked(&self.id);
        // Was gerade noch gespeichert wird, kann neu scheitern.
        let pending = model.edits_pending(&self.id);
        self.hidden_error = Some(if pending { asked - 1 } else { asked });
        cx.notify();
    }

    fn close_window(&mut self, _: &CloseWindow, window: &mut Window, cx: &mut Context<Self>) {
        let (handle, editor) = (window.window_handle(), cx.entity());
        cx.defer(move |cx| {
            let closed = handle.update(cx, |_, window, cx| {
                if editor.update(cx, |editor, cx| editor.may_close(window, cx)) {
                    window.remove_window();
                }
            });
            if let Err(err) = closed {
                eprintln!("Editor-Fenster nicht erreichbar: {err:#}");
            }
        });
    }

    /// Was beim Weitergeben schiefging.
    fn messages(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.messages.is_empty() {
            return None;
        }
        let texts = self.messages.iter().cloned();
        let messages = strip()
            .debug_selector(|| "messages".to_string())
            .bg(cx.theme().danger.opacity(0.12))
            .child(
                div()
                    .id("message-texts")
                    .flex_1()
                    .min_w_0()
                    .max_h(px(110.))
                    .overflow_y_scroll()
                    .children(texts.map(|text| div().child(text))),
            )
            .child(
                hide_button("hide-messages").on_click(cx.listener(|this, _, _, cx| {
                    this.messages.clear();
                    cx.notify();
                })),
            );
        Some(messages.into_any_element())
    }

    /// Warum der letzte Stand nicht gespeichert ist, und was das Schließen aufhält.
    fn notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.closing == Closing::Waiting {
            let waiting = strip()
                .debug_selector(|| "closing".to_string())
                .bg(cx.theme().muted)
                .child(strings::closing_after_save());
            return Some(waiting.into_any_element());
        }
        if self.hidden_error.is_some() {
            return None;
        }
        let error = self.model.read(cx).edits_error(&self.id)?.clone();
        let warned = matches!(self.closing, Closing::Warned(_));
        let failed = strip()
            .debug_selector(|| "edits-error".to_string())
            .bg(cx.theme().danger.opacity(0.12))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(error)
                    .children(warned.then_some(strings::close_discards())),
            )
            .child(
                hide_button("hide-error")
                    .on_click(cx.listener(|this, _, _, cx| this.hide_error(cx))),
            );
        Some(failed.into_any_element())
    }

    fn content(&self, cx: &mut Context<Self>) -> AnyElement {
        let hint: SharedString = match &self.picture {
            Picture::Ready(_) => {
                return div()
                    .debug_selector(|| "canvas".to_string())
                    .size_full()
                    .bg(cx.theme().muted)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event, _, cx| this.mouse_down(event, cx)),
                    )
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                        let delta = event.delta.pixel_delta(window.line_height());
                        this.change_view(|view| view.scroll(delta), cx);
                    }))
                    .child(canvas::surface(cx.entity()))
                    .into_any_element();
            }
            Picture::Loading => strings::editor_loading(),
            Picture::Failed(cause) => cause.clone(),
        };
        div()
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
}

/// Blendet eine Meldung aus.
fn hide_button(id: &'static str) -> Button {
    Button::new(id)
        .debug_selector(move || id.to_string())
        .ghost()
        .xsmall()
        .label("✕")
        .accessibility_label(strings::hide_message())
        .tooltip(strings::hide_message())
}

impl Render for EditorWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.flights.read(cx).target().set(None);
        let notices: Vec<_> = [self.notice(cx), self.messages(cx)]
            .into_iter()
            .flatten()
            .collect();
        div()
            .key_context(if self.typing.is_some() {
                "Editor typing"
            } else if self.cropping.is_some() {
                "Editor cropping"
            } else {
                CONTEXT
            })
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                this.change_view(View::zoom_in, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                this.change_view(View::zoom_out, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomToFit, _, cx| {
                this.change_view(View::fit, cx);
            }))
            .on_action(cx.listener(Self::close_window))
            .on_action(cx.listener(|this, UseTool(tool), _, cx| this.use_tool(*tool, cx)))
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.undo(cx)))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.redo(cx)))
            .on_action(cx.listener(|this, _: &DeleteObject, _, cx| this.delete_object(cx)))
            .on_action(cx.listener(|this, _: &Cancel, _, cx| this.cancel(cx)))
            .on_action(cx.listener(|this, _: &TakeCrop, window, cx| {
                if this.drag.is_none() {
                    // Sonst drückte ein gehaltenes Enter noch den Knopf mit dem Fokus.
                    this.focus.focus(window, cx);
                    this.finish_crop(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CopyImage, _, cx| this.copy_image(cx)))
            .on_action(cx.listener(Self::text_key))
            .on_key_down(cx.listener(|this, event, _, cx| this.key_down(event, cx)))
            .on_modifiers_changed(
                cx.listener(|this, event, _, cx| this.modifiers_changed(event, cx)),
            )
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.toolbar(window, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(self.content(cx))
                    .children((!notices.is_empty()).then(|| {
                        // Über dem Bild, damit es sich nicht unter der Maus verschiebt.
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .w_full()
                            .occlude()
                            .bg(cx.theme().background)
                            .children(notices)
                    })),
            )
            .child(self.flights.clone())
    }
}
