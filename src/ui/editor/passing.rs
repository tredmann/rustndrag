//! Weitergeben aus dem Editor: „Kopieren“ und der Griff zum Herausziehen.

use std::path::Path;
use std::rc::Weak;
use std::sync::Arc;

use gpui::{
    App, Context, KeyBinding, MouseButton, MouseUpEvent, Pixels, Point, RenderImage, SharedString,
    Window, actions, div, prelude::*, px,
};
use gpui_component::ActiveTheme as _;
use gpui_component::tooltip::Tooltip;

use super::{EditorWindow, NOT_TYPING};
use crate::library::{Entry, OutputError, Stamp};
use crate::thumbs;
use crate::ui::app::AppState;
use crate::ui::flights::{self, CopyFrom};
use crate::ui::handout::{self, Copied, DragLook, DragOut, DragPicture, DragSource, Start};
use crate::ui::motion::Track;
use crate::ui::strings;
use crate::ui::thumb_cache::to_render;

actions!(editor, [CopyImage]);

pub(super) fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("cmd-c", CopyImage, Some(NOT_TYPING))]);
}

/// Die Ziehdatei entsteht schon vor dem Ziehen, damit der Griff nur frei ist, wenn das
/// Bild fertig ist. Das Ziehen selbst bereitet sie wie in der Library noch einmal vor.
#[derive(Default)]
pub(super) struct DragFile {
    /// Für welches Bild und welchen Namen.
    of: Option<(Stamp, String)>,
    state: FileState,
}

#[derive(Default)]
enum FileState {
    #[default]
    Preparing,
    Ready,
    /// Mit der Meldung dazu.
    Failed(SharedString),
}

impl DragSource for EditorWindow {
    fn drag_out(&mut self) -> &mut DragOut {
        &mut self.drag_out
    }

    fn copied(&mut self, copied: Copied, cx: &mut Context<Self>) {
        let cache = AppState::cache_dir(cx).to_path_buf();
        let Copied {
            entry,
            path,
            number,
        } = copied;
        cx.spawn(async move |this, cx| {
            let id = entry.id.clone();
            let sheet = cx
                .background_spawn(async move { load_sheet(&id, &path, &cache) })
                .await;
            // Scheitert nur, wenn das Fenster inzwischen geschlossen ist.
            this.update(cx, |this, cx| {
                // Ein neueres Kopieren zeigt sich selbst.
                if this.model.read(cx).is_newest_copy(number) {
                    this.show_copied(sheet, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn show_message(&mut self, message: SharedString, cx: &mut Context<Self>) {
        if self.closed {
            self.report(message, cx);
            return AppState::show_reported(cx);
        }
        if AppState::jobs(cx).is_closed() {
            // Das Beenden holt die Library nach vorn, vielleicht vor dieses Fenster.
            self.report(message.clone(), cx);
            AppState::show_reported(cx);
        }
        if !self.messages.contains(&message) {
            self.messages.push(message);
            cx.notify();
        }
    }

    fn is_closed(&self) -> bool {
        self.closed
    }
}

/// Das kleine Bild, das beim Kopieren und Ziehen fliegt. Ohne fliegt eben nichts.
fn load_sheet(id: &str, path: &Path, cache: &Path) -> Option<Arc<RenderImage>> {
    match thumbs::load_thumbnail(id, path, cache) {
        Ok(image) => Some(to_render(image)),
        Err(err) => {
            eprintln!("Kein Bild für die Animation von {id}: {err}");
            None
        }
    }
}

impl EditorWindow {
    fn show_copied(&mut self, sheet: Option<Arc<RenderImage>>, cx: &mut Context<Self>) {
        let start = sheet
            .zip(self.view.picture_center())
            .map(|(image, center)| {
                let size = image.size(0).map(|side| px(i32::from(side) as f32));
                (image, CopyFrom::Picture { center, size })
            });
        let id = self.id.clone();
        self.flights
            .update(cx, |flights, cx| flights.copied(&id, start, cx));
    }

    /// Lädt das kleine Bild zum gespeicherten Stand dieser Aufnahme.
    fn prepare_sheet(&mut self, entry: &Entry, cx: &mut Context<Self>) {
        if self
            .sheet
            .as_ref()
            .is_some_and(|(of, _)| *of == entry.stamp)
        {
            return;
        }
        let Some(store) = self.model.read(cx).store().cloned() else {
            return;
        };
        let cache = AppState::cache_dir(cx).to_path_buf();
        let (entry, stamp) = (entry.clone(), entry.stamp);
        cx.spawn(async move |this, cx| {
            let sheet = cx
                .background_spawn(async move {
                    // Was hier scheitert, meldet schon die Ziehdatei.
                    let output = store.output(&entry).await.ok()?;
                    load_sheet(&entry.id, &output.path, &cache)
                })
                .await;
            this.update(cx, |this, cx| {
                let now = this.model.read(cx).entry(&this.id).map(|entry| entry.stamp);
                if now != Some(stamp) {
                    // Inzwischen gibt es einen neueren Stand, der lädt selbst.
                    return;
                }
                let old = match sheet {
                    Some(image) => this.sheet.replace((stamp, image)),
                    None => this.sheet.take(),
                };
                if let Some((_, old)) = old {
                    cx.drop_image(old, None);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Das kleine Bild, aber nur, wenn es den neuesten Stand zeigt.
    fn current_sheet(&self, cx: &App) -> Option<Arc<RenderImage>> {
        let model = self.model.read(cx);
        let (stamp, image) = self.sheet.as_ref()?;
        let is_current = model.entry(&self.id)?.stamp == *stamp
            && !model.edits_pending(&self.id)
            && model.edits_error(&self.id).is_none();
        is_current.then(|| image.clone())
    }

    /// Losgelassen: Ein gezogenes Bild schrumpft in den Griff zurück.
    fn release_grip(&mut self, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        self.gripped = false;
        let Some(grip) = self.grip_place.get() else {
            return;
        };
        let pictures = self.drag_out.at_pointer(pointer, cx).into_iter();
        let sheets = pictures
            .map(|(_, image, from)| (image, Track::into_grip(from, grip.center())))
            .collect();
        self.flights
            .update(cx, |flights, cx| flights.send_home(sheets, cx));
    }

    /// Kopiert das ganze bearbeitete Bild samt allem, was noch offen ist.
    pub(super) fn copy_image(&mut self, cx: &mut Context<Self>) {
        if self.drag.is_some() {
            // Sonst ginge ein halb fertiges Ziehen hinaus.
            return;
        }
        self.finish_input(cx);
        handout::copy(cx.weak_entity(), &self.id, cx);
    }

    /// Gibt noch nicht ausgeblendete Meldungen an die Library weiter und zeigt sie,
    /// weil sich das Fenster gleich von selbst schließt.
    pub(super) fn pass_on_messages(&mut self, cx: &mut Context<Self>) {
        let messages = std::mem::take(&mut self.messages);
        if messages.is_empty() {
            return;
        }
        for message in messages {
            self.report(message, cx);
        }
        AppState::show_reported(cx);
    }

    fn report(&self, message: SharedString, cx: &mut Context<Self>) {
        // Einen entfallenen Zuschnitt hat die Library schon selbst gemeldet.
        if !self.model.read(cx).errors().contains(&message) {
            AppState::report(message, cx);
        }
    }

    /// Bereitet die Ziehdatei für den gespeicherten Stand vor, falls sie fehlt.
    pub(super) fn prepare_drag_file(&mut self, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        if model.edits_pending(&self.id) || model.edits_error(&self.id).is_some() {
            return;
        }
        let Some(entry) = model.entry(&self.id).cloned() else {
            return;
        };
        let wanted = Some((entry.stamp, entry.meta.name.clone()));
        if self.drag_file.of == wanted {
            return;
        }
        let is_out = model.is_out(&self.id);
        self.prepare_sheet(&entry, cx);
        self.drag_file.of = wanted.clone();
        cx.notify();
        if is_out {
            // Eine andere App liest sie vielleicht noch. Erst das nächste Ziehen
            // ersetzt sie.
            self.drag_file.state = FileState::Ready;
            return;
        }
        self.drag_file.state = FileState::Preparing;
        let prepared = handout::prepare_ahead(cx.weak_entity(), entry, cx);
        cx.spawn(async move |this, cx| {
            let failure = prepared.await;
            // Scheitert nur, wenn das Fenster inzwischen geschlossen ist.
            this.update(cx, |this, cx| {
                if this.drag_file.of != wanted {
                    return;
                }
                this.drag_file.state = match failure {
                    None => FileState::Ready,
                    Some((name, err)) => {
                        if !matches!(err, OutputError::Unsaved(_)) {
                            eprintln!("Ziehdatei im Editor nicht vorbereitet: {err}");
                        }
                        FileState::Failed(strings::drag_failed(&name, &err).into())
                    }
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn is_grip_free(&self, cx: &App) -> bool {
        let model = self.model.read(cx);
        matches!(self.drag_file.state, FileState::Ready)
            && !model.edits_pending(&self.id)
            && model.edits_error(&self.id).is_none()
    }

    fn press_grip(&mut self, cx: &mut Context<Self>) {
        self.gripped = self.is_grip_free(cx);
        cx.notify();
        if self.gripped {
            return self.finish_input(cx);
        }
        // Gesperrt: Der Druck sagt wenigstens, warum, und versucht es noch einmal.
        if !self.model.read(cx).edits_pending(&self.id) {
            self.hidden_error = None;
        }
        if let FileState::Failed(message) = &self.drag_file.state {
            let message = message.clone();
            self.show_message(message, cx);
            self.drag_file.of = None;
            self.prepare_drag_file(cx);
        }
    }

    fn begin_drag_out(
        &mut self,
        running: Weak<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> DragLook {
        self.gripped = false;
        self.dragging = running.clone();
        let start = self.grip_place.get().map(|grip| Start::Grip(grip.center()));
        let picture = self.current_sheet(cx).map(|image| DragPicture {
            id: self.id.clone(),
            image,
            start: start.unwrap_or(Start::Pointer),
        });
        let pictures = picture.into_iter().collect();
        // Ohne Eintrag ist die Aufnahme gelöscht, und das Fenster schließt sich gleich.
        if let Some(entry) = self.model.read(cx).entry(&self.id).cloned() {
            handout::begin_drag(self, vec![entry], running, window, cx);
        }
        DragLook {
            label: self.name.clone(),
            pictures,
        }
    }

    /// Vor dem Schließen: Aus einem Fenster, das es nicht mehr gibt, beginnt kein
    /// Ziehen. Eines aus der Library läuft weiter.
    pub(super) fn stop_drag_out(&self, window: &mut Window, cx: &mut App) {
        if self.dragging.strong_count() > 0 {
            cx.stop_active_drag(window);
        }
    }

    pub(super) fn grip(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_free = self.is_grip_free(cx);
        let hint = if is_free {
            strings::drag_out_hint()
        } else if self.model.read(cx).edits_error(&self.id).is_some() {
            strings::drag_out_unsaved()
        } else if matches!(self.drag_file.state, FileState::Failed(_)) {
            strings::drag_out_failed()
        } else {
            strings::drag_out_waits()
        };
        let theme = cx.theme();
        let grip = div()
            .id("grip")
            .debug_selector(|| "grip".to_string())
            .aria_label(strings::drag_out())
            .flex()
            .flex_none()
            .items_center()
            .px_3()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            .map(|grip| {
                if is_free {
                    let hovered = theme.muted;
                    grip.cursor_grab().hover(move |grip| grip.bg(hovered))
                } else {
                    grip.opacity(0.5)
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.press_grip(cx)),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| {
                    this.release_grip(event.position, cx)
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| {
                    this.release_grip(event.position, cx)
                }),
            )
            .child(flights::record(&self.grip_place))
            .child("⠿");
        if is_free || self.gripped {
            handout::draggable(grip, cx.weak_entity(), Self::begin_drag_out)
        } else {
            grip
        }
    }
}
