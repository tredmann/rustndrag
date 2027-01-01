//! Das Raster der Vorschaubilder: Zeilen, Auswahl mit Maus und Tasten, Kopieren
//! und Herausziehen.

use std::cell::Cell;
use std::collections::HashSet;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::mpsc;
use std::time::Duration;

use futures::StreamExt as _;
use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, ExternalDragPayload, FileDragPaths, FocusHandle,
    Focusable, Hsla, KeyBinding, KeyDownEvent, MouseButton, MouseDownEvent, ObjectFit, Pixels,
    ScrollStrategy, SharedString, Subscription, UniformListScrollHandle, Window, actions, div, img,
    prelude::*, px, rgb, uniform_list, white,
};
use gpui_component::ActiveTheme as _;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::Tooltip;

use super::app::AppState;
use super::jobs::Job;
use super::model::{Direction, LibraryEvent, LibraryModel};
use super::preview::Target;
use super::strings;
use super::thumb_cache::{Slot, Thumbs};
use crate::library::{Entry, OutputError};
use crate::output;

#[cfg(test)]
pub(super) mod tests;

pub(super) const CONTEXT: &str = "LibraryGrid";

const PADDING: f32 = 16.;
const GAP: f32 = 16.;
/// Höhe eines Vorschaubilds im Verhältnis zur Breite.
const ASPECT: f32 = 0.7;
/// Rand zwischen Rahmen und Bild, samt der Linie von `BORDER`.
const FRAME: f32 = 6.;
const BORDER: f32 = 2.;
/// Markierung der Auswahl. Weiße Schrift bleibt darauf hell wie dunkel lesbar.
const SELECTED: u32 = 0x0a5fd8;
/// Platz für Name und Dateigröße unter dem Bild.
const LABEL_HEIGHT: f32 = 46.;
/// So viele Zeilen ober- und unterhalb der sichtbaren werden vorgeladen.
const MARGIN_ROWS: usize = 2;
/// Reicht zum Klonen der Dateien auf demselben Volume mit großem Abstand. Der
/// Zeiger hat das Fenster dann schon verlassen, länger soll die App nicht stehen.
const DRAG_WAIT: Duration = Duration::from_secs(2);

actions!(
    library_grid,
    [CopyImage, SelectAll, MoveLeft, MoveRight, MoveUp, MoveDown]
);

pub(super) fn bind_keys(cx: &mut App) {
    let context = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("cmd-c", CopyImage, context),
        KeyBinding::new("cmd-a", SelectAll, context),
        KeyBinding::new("left", MoveLeft, context),
        KeyBinding::new("right", MoveRight, context),
        KeyBinding::new("up", MoveUp, context),
        KeyBinding::new("down", MoveDown, context),
    ]);
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Layout {
    columns: usize,
    /// Abstand zwischen zwei Bildern einer Zeile; die Spalten füllen die Breite.
    gap: f32,
    row_height: f32,
}

impl Layout {
    /// So viele Spalten, wie bei Fensterbreite `width` nebeneinander passen.
    fn new(width: Pixels, thumb_size: f32) -> Layout {
        let space = f32::from(width) - 2. * PADDING;
        let columns = (((space + GAP) / (thumb_size + GAP)) as usize).max(1);
        let gaps = columns.saturating_sub(1).max(1) as f32;
        Layout {
            columns,
            gap: ((space - columns as f32 * thumb_size) / gaps).max(GAP),
            row_height: GAP + thumb_size * ASPECT + LABEL_HEIGHT,
        }
    }
}

/// Pfade oder die schon gemeldete Ablehnung.
type DragFiles = Result<Vec<PathBuf>, ()>;

/// Wert des laufenden Ziehens. Die Dateien dazu hält `Grid::drag_files`. GPUI
/// verwirft ihn am Ende des Ziehens, auch außerhalb des Fensters; daran ist es
/// zu erkennen.
struct DraggedImages(Rc<()>);

pub struct Grid {
    model: Entity<LibraryModel>,
    thumbs: Entity<Thumbs>,
    thumb_size: f32,
    layout: Layout,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    /// Nummer des letzten Kopierens.
    copy: Rc<Cell<u64>>,
    drag_files: Option<mpsc::Receiver<DragFiles>>,
    /// Nummer des letzten Ziehens.
    drag: u64,
    /// Jedes Ziehen, dessen Dateien zu spät kamen. Das ist schon gemeldet.
    timed_out: HashSet<u64>,
    /// Was die Vorschau zeigt, wenn sie offen ist.
    target: Option<Target>,
    _subscriptions: [Subscription; 3],
}

impl Focusable for Grid {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Grid {
    pub fn new(
        model: Entity<LibraryModel>,
        thumb_size: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Grid {
        let cache = AppState::cache_dir(cx).to_path_buf();
        let thumbs = cx.new(|_| Thumbs::new(model.clone(), cache));
        let _subscriptions = [
            cx.observe(&model, |this, _, cx| {
                this.follow_selection(cx);
                cx.notify();
            }),
            cx.observe(&thumbs, |_, _, cx| cx.notify()),
            cx.subscribe_in(&model, window, |this, _, event, window, cx| match event {
                LibraryEvent::Reveal => this.reveal_cursor(window, cx),
                LibraryEvent::QueryChanged => {
                    this.scroll.scroll_to_item_strict(0, ScrollStrategy::Top)
                }
                LibraryEvent::RenameFailed | LibraryEvent::EditsChanged(_) => {}
            }),
        ];
        let target = Target::of(model.read(cx));
        let grid = Grid {
            model,
            thumbs,
            thumb_size,
            layout: Layout::new(window.viewport_size().width, thumb_size),
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle().tab_stop(true),
            copy: Rc::default(),
            drag_files: None,
            drag: 0,
            timed_out: HashSet::new(),
            target,
            _subscriptions,
        };
        // Beim Wiederöffnen ist die Auswahl noch da, etwa eine neue Aufnahme.
        grid.reveal_cursor(window, cx);
        Grid::listen_to_preview(window, cx);
        grid
    }

    /// Bewegt die Auswahl auch, während die Vorschau die Tastatur hat.
    fn listen_to_preview(window: &Window, cx: &mut Context<Self>) {
        let Some(preview) = AppState::preview(cx) else {
            return;
        };
        let mut arrows = match preview.attach(window) {
            Ok(arrows) => arrows,
            Err(err) => return eprintln!("Vorschau ohne Verbindung zur Library: {err}"),
        };
        cx.spawn(async move |this, cx| {
            while let Some(direction) = arrows.next().await {
                let moved = this.update(cx, |this, cx| this.move_selection(direction, cx));
                if moved.is_err() {
                    // Das Fenster ist zu.
                    return;
                }
            }
        })
        .detach();
    }

    fn follow_selection(&mut self, cx: &mut Context<Self>) {
        let target = Target::of(self.model.read(cx));
        if target == self.target {
            return;
        }
        self.target = target.clone();
        if let Some(preview) = AppState::preview(cx) {
            cx.spawn(async move |_, cx| preview.follow(target, cx).await)
                .detach();
        }
    }

    fn toggle_preview(&self, cx: &mut Context<Self>) {
        if let Some(preview) = AppState::preview(cx) {
            let target = self.target.clone();
            cx.spawn(async move |_, cx| preview.toggle(target, cx).await)
                .detach();
        }
    }

    fn close_preview(&self, cx: &mut Context<Self>) {
        if let Some(preview) = AppState::preview(cx) {
            cx.spawn(async move |_, _| preview.close()).detach();
        }
    }

    pub fn set_thumb_size(&mut self, thumb_size: f32, window: &Window, cx: &mut Context<Self>) {
        self.thumb_size = thumb_size;
        self.update_layout(window);
        cx.notify();
    }

    fn reveal_cursor(&self, window: &Window, cx: &App) {
        if let Some(position) = self.model.read(cx).cursor_position() {
            let columns = Layout::new(window.viewport_size().width, self.thumb_size).columns;
            self.scroll
                .scroll_to_item(position / columns, ScrollStrategy::Nearest);
        }
    }

    /// Ändern sich Spalten oder Zeilenhöhe, bleibt das oberste sichtbare Bild oben.
    fn update_layout(&mut self, window: &Window) {
        let layout = Layout::new(window.viewport_size().width, self.thumb_size);
        if layout == self.layout {
            return;
        }
        let old = std::mem::replace(&mut self.layout, layout);
        let state = self.scroll.0.borrow();
        let scrolled = -f32::from(state.base_handle.offset().y);
        // Ein angeforderter Sprung zu einem Eintrag hat Vorrang.
        let pending = state.deferred_scroll_to_item.is_some();
        drop(state);
        if !pending {
            // Der Zuschlag gleicht Rundungsfehler an der Zeilengrenze aus.
            let row = (scrolled / old.row_height + 0.01) as usize;
            self.scroll
                .scroll_to_item_strict(row * old.columns / layout.columns, ScrollStrategy::Top);
        }
    }

    fn move_selection(&mut self, direction: Direction, cx: &mut Context<Self>) {
        let columns = self.layout.columns;
        self.model
            .update(cx, |model, cx| model.move_selection(direction, columns, cx));
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        // Keine Aktionen, weil nur das Ereignis `is_held` kennt: Eine gedrückt
        // gehaltene Taste löscht nicht ein Bild nach dem anderen und lässt die
        // Vorschau nicht flackern.
        if event.is_held {
            return;
        }
        match event.keystroke.key.as_str() {
            "backspace" | "delete" => self.delete_selected(cx),
            "space" if !event.keystroke.modifiers.modified() => self.toggle_preview(cx),
            "escape" => self.close_preview(cx),
            _ => {}
        }
    }

    fn delete_selected(&mut self, cx: &mut Context<Self>) {
        let accepted = self.model.update(cx, |model, cx| model.delete_selected(cx));
        if let Err(err) = accepted {
            AppState::report(strings::delete_rejected(&err), cx);
        }
    }

    fn copy(&mut self, _: &CopyImage, _: &mut Window, cx: &mut Context<Self>) {
        let first = self.model.read(cx).selected().first().copied().cloned();
        let store = self.model.read(cx).store().cloned();
        let (Some(entry), Some(store)) = (first, store) else {
            return;
        };
        let Some(job) = self.model.read(cx).jobs().start(Job::Copy) else {
            return;
        };
        let applied = self.model.read(cx).edits_applied(&entry.id);
        let model = self.model.clone();
        let newest = self.copy.clone();
        let number = newest.get() + 1;
        newest.set(number);
        cx.spawn(async move |_, cx| {
            let (entry, copied) = cx
                .background_spawn(async move {
                    let copied = async {
                        let output = store.output(&entry).await?;
                        let item = output::clipboard_item(&output.path);
                        Ok::<_, OutputError>((output, item))
                    };
                    let copied = copied.await;
                    (entry, copied)
                })
                .await;
            let item = copied.and_then(|(output, item)| {
                model.update(cx, |model, cx| {
                    model.output_ready(&entry, applied, &output, cx)
                });
                Ok(item?)
            });
            cx.update(|cx| match item {
                // Ein späteres Kopieren war schneller, weil es nicht warten musste.
                Ok(_) if newest.get() != number => {}
                Ok(item) => cx.write_to_clipboard(item),
                Err(err) => {
                    job.fail();
                    AppState::report(strings::copy_failed(&err), cx);
                }
            });
            drop(job);
        })
        .detach();
    }

    /// Bereitet beim Beginn des Ziehens die Dateien im Hintergrund vor. Ein nicht
    /// ausgewähltes Bild wird vorher allein ausgewählt.
    fn begin_drag(
        &mut self,
        id: &str,
        running: Weak<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> SharedString {
        self.model.update(cx, |model, cx| {
            if !model.is_selected(id) {
                model.select(id, false, cx);
            }
        });
        let model = self.model.read(cx);
        let entries: Vec<Entry> = model.selected().into_iter().cloned().collect();
        let applied: Vec<u64> = entries.iter().map(|e| model.edits_applied(&e.id)).collect();
        let store = model.store().cloned();
        let ids: HashSet<String> = entries.iter().map(|entry| entry.id.clone()).collect();
        self.model
            .update(cx, |model, _| model.set_dragged(running, ids));
        let label = match &entries[..] {
            [entry] => entry.meta.name.clone(),
            entries => strings::entries(entries.len()),
        };
        let cache = AppState::cache_dir(cx).to_path_buf();
        let (sender, receiver) = mpsc::channel();
        self.drag_files = Some(receiver);
        self.drag += 1;
        let drag = self.drag;
        let Some(store) = store else {
            return label.into();
        };
        let model = self.model.clone();
        cx.spawn_in(window, async move |this, cx| {
            let (outputs, failure) = cx
                .background_spawn(async move {
                    let mut outputs = Vec::new();
                    let mut files = Vec::new();
                    let mut failure = None;
                    for entry in entries {
                        let prepared = async {
                            let output = store.output(&entry).await?;
                            let file = output::prepare_drag_file(&entry, &output.path, &cache);
                            outputs.push((entry.clone(), output));
                            Ok::<_, OutputError>(file?)
                        };
                        match prepared.await {
                            Ok(file) => files.push(file),
                            Err(err) => {
                                failure = Some((entry.meta.name, err));
                                break;
                            }
                        }
                    }
                    let files = if failure.is_none() {
                        Ok(files)
                    } else {
                        Err(())
                    };
                    // Der Empfänger fehlt, wenn schon ein neues Ziehen begonnen hat.
                    sender.send(files).ok();
                    (outputs, failure)
                })
                .await;
            model.update(cx, |model, cx| {
                // Bei einem Fehler fehlen die letzten.
                for ((entry, output), applied) in outputs.iter().zip(applied) {
                    model.output_ready(entry, applied, output, cx);
                }
            });
            if let Some((name, err)) = failure {
                let handled = this.update_in(cx, |this, window, cx| {
                    this.drag_failed(drag, &name, &err, window, cx)
                });
                if let Err(err) = handled {
                    eprintln!("Ziehen nicht beendet, das Fenster ist zu: {err:#}");
                }
            }
        })
        .detach();
        label.into()
    }

    /// Die Dateien zum Ziehen Nummer `drag` ließen sich nicht vorbereiten. Ein
    /// neueres Ziehen läuft weiter.
    fn drag_failed(
        &mut self,
        drag: u64,
        name: &str,
        err: &OutputError,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let message = strings::drag_failed(name, err);
        if self.timed_out.remove(&drag) {
            eprintln!("Nach Ablauf der Wartezeit: {message}");
            return;
        }
        if drag == self.drag {
            cx.stop_active_drag(window);
        }
        AppState::report(message, cx);
    }

    /// Die vorbereiteten Dateien, sobald der Zeiger das Fenster verlässt.
    fn drag_payload(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<ExternalDragPayload> {
        match self.drag_files.take()?.recv_timeout(DRAG_WAIT) {
            Ok(Ok(files)) => {
                self.model.update(cx, |model, _| model.dragged_out());
                Some(ExternalDragPayload::Files(FileDragPaths::new(
                    files.into_iter().map(|path| (path, false)),
                )))
            }
            // Schon gemeldet.
            Ok(Err(())) => None,
            Err(_) => {
                self.timed_out.insert(self.drag);
                cx.stop_active_drag(window);
                AppState::report(strings::DRAG_TIMEOUT, cx);
                None
            }
        }
    }

    fn render_rows(
        &mut self,
        rows: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let columns = self.layout.columns;
        let model = self.model.read(cx);
        let count = model.visible().len();
        let wanted = rows.start.saturating_sub(MARGIN_ROWS) * columns
            ..((rows.end + MARGIN_ROWS) * columns).min(count);
        let wanted: Vec<Entry> = wanted
            .filter_map(|position| model.visible_entry(position))
            .cloned()
            .collect();
        let shown: Vec<Vec<(Entry, bool)>> = rows
            .map(|row| {
                (row * columns..((row + 1) * columns).min(count))
                    .filter_map(|position| model.visible_entry(position))
                    .map(|entry| (entry.clone(), model.is_selected(&entry.id)))
                    .collect()
            })
            .collect();
        self.thumbs.update(cx, |thumbs, cx| thumbs.want(wanted, cx));
        shown
            .into_iter()
            .map(|row| {
                let cells = row
                    .iter()
                    .map(|(entry, selected)| self.cell(entry, *selected, cx))
                    .collect::<Vec<_>>();
                div()
                    .h(px(self.layout.row_height))
                    .px(px(PADDING))
                    .pt(px(GAP))
                    .flex()
                    .gap(px(self.layout.gap))
                    .children(cells)
                    .into_any_element()
            })
            .collect()
    }

    fn cell(&self, entry: &Entry, selected: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (accent, muted) = (Hsla::from(rgb(SELECTED)), theme.muted_foreground);
        let border = if selected { accent } else { theme.border };
        let background = theme.muted;
        let picture = match self.thumbs.read(cx).slot(&entry.id) {
            // Das Seitenverhältnis ist das des Rahmens. Ohne Angabe nimmt `img` das
            // des Bildes, und hohe Bilder ragen dann über den Rahmen.
            Some(Slot::Ready { image, .. }) => img(image.clone())
                .size_full()
                .aspect_ratio(
                    (self.thumb_size - 2. * FRAME) / (self.thumb_size * ASPECT - 2. * FRAME),
                )
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            Some(Slot::Failed { cause, .. }) => {
                let cause = cause.clone();
                div()
                    .id("failed")
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(muted)
                    .tooltip(move |window, cx| Tooltip::new(cause.clone()).build(window, cx))
                    .child(strings::NO_THUMBNAIL)
                    .into_any_element()
            }
            Some(Slot::Loading) | None => div().size_full().into_any_element(),
        };
        let on_mouse_down = {
            let id = entry.id.clone();
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                let extend = event.modifiers.platform || event.modifiers.shift;
                this.model.update(cx, |model, cx| {
                    // Ein Bild aus einer Auswahl von mehreren könnte gezogen werden.
                    // Ob es allein gemeint war, zeigt erst der Klick.
                    if extend || !model.is_selected(&id) {
                        model.select(&id, extend, cx);
                    }
                });
            })
        };
        let on_click = {
            let id = entry.id.clone();
            cx.listener(move |this, event: &ClickEvent, _, cx| {
                let modifiers = event.modifiers();
                if !modifiers.platform && !modifiers.shift {
                    this.model
                        .update(cx, |model, cx| model.select(&id, false, cx));
                    if event.click_count() == 2 {
                        AppState::show_editor(&id, cx);
                    }
                }
            })
        };
        let grid = cx.entity();
        let start_drag = {
            let (grid, id) = (grid.clone(), entry.id.clone());
            move |dragged: &DraggedImages, _, window: &mut Window, cx: &mut App| {
                let running = Rc::downgrade(&dragged.0);
                let label = grid.update(cx, |grid, cx| grid.begin_drag(&id, running, window, cx));
                cx.new(|_| DragLabel(label))
            }
        };
        div()
            .id(SharedString::from(entry.id.clone()))
            .debug_selector(|| format!("cell-{}", entry.meta.name))
            .flex_none()
            .w(px(self.thumb_size))
            .flex()
            .flex_col()
            .items_center()
            .on_mouse_down(MouseButton::Left, on_mouse_down)
            .on_click(on_click)
            .on_drag(DraggedImages(Rc::new(())), start_drag)
            .external_drag_payload(move |_: &DraggedImages, window, cx| {
                grid.update(cx, |grid, cx| grid.drag_payload(window, cx))
            })
            .child(
                div()
                    .w_full()
                    .h(px(self.thumb_size * ASPECT))
                    .p(px(FRAME - BORDER))
                    .rounded(px(6.))
                    .border(px(BORDER))
                    .border_color(border)
                    .bg(background)
                    .child(picture),
            )
            .child(
                div()
                    .mt_1()
                    .max_w_full()
                    .px_1()
                    .rounded(px(4.))
                    .when(selected, |label| label.bg(accent).text_color(white()))
                    .text_sm()
                    .truncate()
                    .child(SharedString::from(entry.meta.name.clone())),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(strings::file_size(entry.file_size)),
            )
            .into_any_element()
    }
}

impl Render for Grid {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.update_layout(window);
        let rows = self
            .model
            .read(cx)
            .visible()
            .len()
            .div_ceil(self.layout.columns);
        let focus = self.focus.clone();
        div()
            .id("grid")
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                focus.focus(window, cx)
            })
            .on_key_down(cx.listener(Self::on_key_down))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| {
                this.model.update(cx, |model, cx| model.select_all(cx))
            }))
            .on_action(
                cx.listener(|this, _: &MoveLeft, _, cx| this.move_selection(Direction::Left, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MoveRight, _, cx| this.move_selection(Direction::Right, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MoveUp, _, cx| this.move_selection(Direction::Up, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MoveDown, _, cx| this.move_selection(Direction::Down, cx)),
            )
            .size_full()
            .relative()
            .child(
                uniform_list("rows", rows, cx.processor(Self::render_rows))
                    .track_scroll(&self.scroll)
                    .size_full(),
            )
            .vertical_scrollbar(&self.scroll)
    }
}

/// Hängt am Zeiger, solange er im eigenen Fenster ist.
struct DragLabel(SharedString);

impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(240.))
            .px_2()
            .py_1()
            .rounded(px(6.))
            .bg(rgb(SELECTED))
            .text_color(white())
            .text_sm()
            .truncate()
            .child(self.0.clone())
    }
}
