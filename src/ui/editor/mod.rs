//! Das Editor-Fenster einer Aufnahme.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, KeyBinding, ScrollEvent,
    SharedString, Subscription, Window, actions, div, prelude::*,
};
use gpui_component::{ActiveTheme as _, Theme};
use image::ImageResult;

use self::canvas::{Layers, Original, View};
use super::app::AppState;
use super::library_window::strip;
use super::model::LibraryModel;
use super::strings;
use crate::edit::{Edits, PixelRect};

mod canvas;
#[cfg(test)]
mod tests;

const CONTEXT: &str = "Editor";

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
    /// Der letzte Stand ist nicht gespeichert. Das nächste Schließen verwirft ihn.
    Warned,
}

pub struct EditorWindow {
    model: Entity<LibraryModel>,
    id: String,
    name: SharedString,
    /// Retina-Faktor der Aufnahme.
    factor: f64,
    picture: Picture,
    /// Der gezeigte Stand.
    edits: Edits,
    view: View,
    layers: Layers,
    closing: Closing,
    focus: FocusHandle,
    /// Ob beim jeweiligen `commit` schon keine Aufträge mehr angenommen wurden.
    #[cfg(test)]
    commits: Vec<bool>,
    _subscriptions: [Subscription; 3],
}

impl EditorWindow {
    /// Braucht `AppState` als Global. Gibt es die Aufnahme nicht mehr, schließt sich
    /// das Fenster gleich wieder.
    pub fn new(id: &str, window: &mut Window, cx: &mut Context<Self>) -> EditorWindow {
        Theme::sync_system_appearance(Some(window), cx);
        let model = AppState::model(cx);
        let _subscriptions = [
            cx.observe_in(&model, window, |this, _, window, cx| {
                this.model_changed(window, cx)
            }),
            cx.observe_window_appearance(window, |_, window, cx| {
                Theme::sync_system_appearance(Some(window), cx);
            }),
            cx.on_release(|this, cx| {
                let original = this.original().into_iter().flat_map(Original::images);
                let layers = this.layers.sprites().map(|(_, image)| image);
                for image in original.chain(layers) {
                    cx.drop_image(image, None);
                }
            }),
        ];
        let entry = model.read(cx).entry(id).cloned();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut this = EditorWindow {
            model,
            id: id.to_string(),
            name: SharedString::default(),
            factor: entry.as_ref().map_or(1., |entry| entry.meta.scale.into()),
            picture: Picture::Loading,
            edits: entry
                .as_ref()
                .and_then(|e| e.edits.clone())
                .unwrap_or_default(),
            view: View::new(),
            layers: Layers::default(),
            closing: Closing::No,
            focus,
            #[cfg(test)]
            commits: Vec::new(),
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
        self.edits = edits;
        let Some(original) = self.original() else {
            return;
        };
        let (w, h) = (original.width, original.height);
        self.edits.clamp_crop(w, h);
        let whole = PixelRect { x: 0, y: 0, w, h };
        self.view.show(self.edits.crop.unwrap_or(whole));
    }

    fn model_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let Some(entry) = model.entry(&self.id) else {
            return close(window, cx);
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
            self.show(saved);
        }
        self.closing = match self.closing {
            Closing::Waiting if pending => Closing::Waiting,
            Closing::Waiting if failed => Closing::Warned,
            Closing::Waiting => {
                close(window, cx);
                Closing::Waiting
            }
            // Ein neuerer Stand ist unterwegs, er zählt von vorn.
            Closing::Warned if pending || !failed => Closing::No,
            closing => closing,
        };
        cx.notify();
    }

    /// Ob das Fenster jetzt zugehen darf. Sonst schließt es sich nach dem Speichern
    /// von selbst oder zeigt, warum es offen bleibt.
    fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.commit(window, cx);
        let model = self.model.read(cx);
        if model.entry(&self.id).is_none() {
            return true;
        }
        self.closing = if model.edits_pending(&self.id) {
            Closing::Waiting
        } else if model.edits_error(&self.id).is_none() {
            return true;
        } else if self.closing == Closing::Warned {
            let id = self.id.clone();
            self.model
                .update(cx, |model, cx| model.discard_edits(&id, cx));
            return true;
        } else {
            Closing::Warned
        };
        cx.notify();
        false
    }

    /// Übernimmt eine offene Eingabe, vor dem Schließen und dem Beenden.
    pub fn commit(&mut self, _: &mut Window, _cx: &mut Context<Self>) {
        #[cfg(test)]
        self.commits.push(self.model.read(_cx).jobs().is_closed());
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

    fn change_view(&mut self, change: impl FnOnce(&mut View), cx: &mut Context<Self>) {
        if self.original().is_some() {
            change(&mut self.view);
            cx.notify();
        }
    }

    /// Warum der letzte Stand nicht gespeichert ist, und was das Schließen aufhält.
    fn notice(&self, cx: &App) -> Option<AnyElement> {
        let theme = cx.theme();
        if self.closing == Closing::Waiting {
            let waiting = strip()
                .debug_selector(|| "closing".to_string())
                .bg(theme.muted)
                .child(strings::CLOSING_AFTER_SAVE);
            return Some(waiting.into_any_element());
        }
        let error = self.model.read(cx).edits_error(&self.id)?.clone();
        let warned = self.closing == Closing::Warned;
        let failed = strip()
            .debug_selector(|| "edits-error".to_string())
            .bg(theme.danger.opacity(0.12))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(error)
                    .children(warned.then_some(strings::CLOSE_DISCARDS)),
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
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                        let delta = event.delta.pixel_delta(window.line_height());
                        this.change_view(|view| view.scroll(delta), cx);
                    }))
                    .child(canvas::surface(cx.entity()))
                    .into_any_element();
            }
            Picture::Loading => strings::EDITOR_LOADING.into(),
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

/// Nicht sofort, denn das Fenster ist gerade selbst an der Reihe.
fn close(window: &Window, cx: &mut App) {
    let handle = window.window_handle();
    cx.defer(move |cx| {
        // Scheitert nur, wenn es schon zu ist.
        handle
            .update(cx, |_, window, _| window.remove_window())
            .ok();
    });
}

impl Render for EditorWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context(CONTEXT)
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
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .children(self.notice(cx))
            .child(div().flex_1().min_h_0().child(self.content(cx)))
    }
}
