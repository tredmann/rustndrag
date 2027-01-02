//! Das Raster der Vorschaubilder: Zeilen, Auswahl mit Maus und Tasten. Kopieren und
//! Herausziehen teilt es sich mit dem Editor.

use std::cell::RefCell;
use std::collections::HashMap;
use std::iter;
use std::ops::Range;
use std::rc::Weak;
use std::slice;
use std::sync::Arc;

use futures::StreamExt as _;
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, DispatchPhase, Div, Entity, FocusHandle,
    Focusable, KeyBinding, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ObjectFit, Pixels, Point, RenderImage, ScrollStrategy, SharedString, Size,
    Subscription, Task, UniformListScrollHandle, WeakEntity, Window, actions, canvas, div, img,
    prelude::*, px, uniform_list, white,
};
use gpui_component::ActiveTheme as _;
use gpui_component::scroll::{ScrollableElement as _, ScrollbarHandle};
use gpui_component::tooltip::Tooltip;

use self::glide::Glide;
use super::app::AppState;
use super::debris::{Debris, Remains};
use super::flights::{self, CopyFrom, Flights, Place};
use super::handout::{self, Copied, DragLook, DragOut, DragPicture, DragSource, Start};
use super::icons;
use super::model::{Direction, Gone, LibraryEvent, LibraryModel};
use super::motion::{self, Track};
use super::preview::Target;
use super::strings;
use super::theme;
use super::thumb_cache::{Slot, Thumbs};
use crate::library::Entry;
use crate::settings::THUMB_SIZES;

mod glide;
#[cfg(test)]
pub(super) mod tests;

pub(super) const CONTEXT: &str = "LibraryGrid";

/// Freier Platz unter der letzten Zeile, damit auch sie über die Leisten scrollt.
pub(super) const BOTTOM_INSET: f32 = 68.;

const PADDING: f32 = 16.;
const GAP: f32 = 16.;
/// Höhe eines Vorschaubilds im Verhältnis zur Breite.
const ASPECT: f32 = 0.7;
/// Rand zwischen Rahmen und Bild, samt der Linie von `BORDER`.
const FRAME: f32 = 6.;
const BORDER: f32 = 2.;
/// Stärke der Linie um ein Bild ohne Rahmen.
const OUTLINE: Pixels = px(1.);
/// Platz für Name und Dateigröße unter dem Bild.
const LABEL_HEIGHT: f32 = 46.;
/// So viele Zeilen ober- und unterhalb der sichtbaren werden vorgeladen.
const MARGIN_ROWS: usize = 2;
/// Ab hier wird aus einem Druck ein Ziehen, wie bei GPUI.
const DRAG_THRESHOLD: f64 = 2.;

// Im freien Platz unten beginnt höchstens eine Zeile, `render_rows` zeichnet nur eine mehr.
const _: () = assert!(BOTTOM_INSET < row_height(*THUMB_SIZES.start()));

const fn row_height(thumb_size: f32) -> f32 {
    GAP + thumb_size * ASPECT + LABEL_HEIGHT
}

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
            row_height: row_height(thumb_size),
        }
    }

    /// Wo die Kachel an dieser Stelle im ungescrollten Raster liegt.
    fn place(&self, position: usize, thumb_size: f32) -> Point<Pixels> {
        let (row, column) = (position / self.columns, position % self.columns);
        Point::new(
            px(PADDING + column as f32 * (thumb_size + self.gap)),
            px(GAP + row as f32 * self.row_height),
        )
    }
}

fn shown_ids(model: &LibraryModel) -> impl Iterator<Item = &str> {
    let shown = model.visible().iter();
    shown.map(|&index| model.entries()[index].id.as_str())
}

/// Ein Druck auf ein Bild. Er gilt, bis eine neue Folge von Klicks beginnt.
struct Press {
    id: String,
    /// Wo die Maus gerade auf einer Leiste statt auf dem Bild gedrückt ist.
    over_bar: Option<Point<Pixels>>,
}

/// Sicht des Rollbalkens auf die Liste: nur der Teil unter `top_inset`. Der Weg vom
/// Anfang bis zum Ende bleibt gleich, deshalb fehlt der Inhaltshöhe dasselbe Stück.
#[derive(Clone)]
struct BelowInset {
    list: UniformListScrollHandle,
    top_inset: Pixels,
}

impl ScrollbarHandle for BelowInset {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        let mut bounds = self.list.viewport_bounds();
        bounds.origin.y += self.top_inset;
        bounds.size.height -= self.top_inset;
        bounds
    }

    fn offset(&self) -> Point<Pixels> {
        self.list.offset()
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        self.list.set_offset(offset);
    }

    fn content_size(&self) -> Size<Pixels> {
        let mut size = self.list.content_size();
        size.height -= self.top_inset;
        size
    }
}

pub struct Grid {
    model: Entity<LibraryModel>,
    thumbs: Entity<Thumbs>,
    thumb_size: f32,
    /// So viel verdeckt die obere Zeile.
    top_inset: f32,
    layout: Layout,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    drag_out: DragOut,
    flights: Entity<Flights>,
    /// Wo die zuletzt gezeichneten Bilder liegen, auch die unter den Leisten.
    places: RefCell<HashMap<String, Place>>,
    /// Dasselbe für die ganzen Kacheln.
    tiles: RefCell<HashMap<String, Place>>,
    debris: Entity<Debris>,
    /// Die übrigen Kacheln rücken nach dem Löschen nach, der Zeitgeber beendet das.
    glide: Option<(Glide, Task<()>)>,
    press: Option<Press>,
    /// Was die Vorschau zeigt, wenn sie offen ist.
    target: Option<Target>,
    _subscriptions: [Subscription; 3],
}

impl Focusable for Grid {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl DragSource for Grid {
    fn drag_out(&mut self) -> &mut DragOut {
        &mut self.drag_out
    }

    fn copied(&mut self, copied: Copied, cx: &mut Context<Self>) {
        let id = &copied.entry.id;
        let start = self
            .shown_picture(id)
            .and_then(|place| Some((self.thumbnail(id, cx)?, CopyFrom::Tile(place))));
        self.flights
            .update(cx, |flights, cx| flights.copied(id, start, cx));
    }

    fn show_message(&mut self, message: SharedString, cx: &mut Context<Self>) {
        AppState::report(message, cx);
        // Ohne Beenden hat das keine Wirkung.
        AppState::jobs(cx).fail();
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
                LibraryEvent::RenameFailed
                | LibraryEvent::EditsChanged(_)
                | LibraryEvent::CropDropped(_) => {}
                LibraryEvent::Deleted(gone) => {
                    this.fall_apart(gone, cx);
                    this.close_gap(gone, cx);
                }
            }),
        ];
        let target = Target::of(model.read(cx));
        let grid = Grid {
            model,
            thumbs,
            thumb_size,
            top_inset: 0.,
            layout: Layout::new(window.viewport_size().width, thumb_size),
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle().tab_stop(true),
            drag_out: DragOut::default(),
            flights: cx.new(Flights::new),
            places: RefCell::default(),
            tiles: RefCell::default(),
            debris: cx.new(Debris::new),
            glide: None,
            press: None,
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

    /// Schließt die Vorschau. Ist keine offen, hebt es die Auswahl auf.
    fn cancel(&self, cx: &mut Context<Self>) {
        match AppState::preview(cx).filter(|preview| preview.is_wanted()) {
            Some(preview) => cx.spawn(async move |_, _| preview.close()).detach(),
            None => self.deselect(cx),
        }
    }

    fn deselect(&self, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| model.clear_selection(cx));
    }

    /// Ein Druck, den keine Leiste und kein Rollbalken behalten hat. Neben den Bildern
    /// hebt er die Auswahl auf, außer es soll gerade eine erweitert werden.
    fn press_background(&self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let over_tile = self
            .tiles
            .borrow()
            .values()
            .filter_map(|place| place.get())
            .any(|tile| tile.contains(&event.position));
        if !over_tile && !event.modifiers.platform && !event.modifiers.shift {
            self.deselect(cx);
        }
    }

    pub fn set_thumb_size(&mut self, thumb_size: f32, window: &Window, cx: &mut Context<Self>) {
        self.thumb_size = thumb_size;
        self.update_layout(window);
        cx.notify();
    }

    /// Die Scrollposition zählt ab dem Innenabstand, das oberste Bild bleibt deshalb
    /// das oberste.
    pub fn set_top_inset(&mut self, inset: f32, cx: &mut Context<Self>) {
        if self.top_inset != inset {
            self.top_inset = inset;
            cx.notify();
        }
    }

    #[cfg(test)]
    pub(super) fn is_gliding(&self) -> bool {
        self.glide.is_some()
    }

    /// Was von den gelöschten Aufnahmen zu sehen war, zerfällt an seinem Platz.
    fn fall_apart(&self, gone: &[Gone], cx: &mut Context<Self>) {
        let visible = self.below_inset().viewport_bounds();
        let remains = gone.iter().filter_map(|gone| {
            let Gone {
                entry, selected, ..
            } = gone;
            let tile = self.tiles.borrow().get(&entry.id)?.get()?;
            visible.intersects(&tile).then(|| Remains {
                tile,
                name: entry.meta.name.clone().into(),
                size: strings::file_size(entry.file_size).into(),
                look: self.tile_look(&entry.id, *selected, cx),
                picture: self
                    .thumbnail(&entry.id, cx)
                    .zip(self.shown_picture(&entry.id)),
            })
        });
        let remains = remains.collect();
        self.debris.update(cx, |debris, cx| debris.add(remains, cx));
    }

    /// Die übrigen Kacheln gleiten von dort los, wo sie gerade zu sehen sind.
    fn close_gap(&mut self, gone: &[Gone], cx: &mut Context<Self>) {
        if cx.reduce_motion() {
            return;
        }
        let now = cx.background_executor().now();
        let carried = self.glide.take().map(|(glide, _)| {
            glide.offsets(|position| self.layout.place(position, self.thumb_size), now)
        });
        let glide = Glide::new(
            gone.iter().map(|gone| gone.position).collect(),
            carried.unwrap_or_default(),
            shown_ids(self.model.read(cx)).map(String::from).collect(),
            self.scroll.offset().y,
            now,
        );
        let timer = cx.background_executor().timer(motion::GLIDE);
        let end = cx.spawn(async move |this, cx| {
            timer.await;
            // Scheitert nur, wenn das Fenster inzwischen geschlossen ist.
            this.update(cx, |this, cx| {
                this.glide = None;
                cx.notify();
            })
            .ok();
        });
        self.glide = Some((glide, end));
        cx.notify();
    }

    /// Jede andere Änderung der Anzeige beendet das Gleiten.
    fn continue_gliding(&mut self, window: &Window, cx: &App) {
        let Some((glide, _)) = &mut self.glide else {
            return;
        };
        if glide.is_for(shown_ids(self.model.read(cx))) {
            glide.begin_frame();
            window.request_animation_frame();
        } else {
            self.glide = None;
        }
    }

    fn offset(&self, id: &str, position: usize, cx: &App) -> Point<Pixels> {
        let Some((glide, _)) = &self.glide else {
            return Point::default();
        };
        let place = |position| self.layout.place(position, self.thumb_size);
        glide.offset(id, position, place, cx.background_executor().now())
    }

    pub(super) fn debris(&self) -> &Entity<Debris> {
        &self.debris
    }

    pub(super) fn flights(&self) -> &Entity<Flights> {
        &self.flights
    }

    fn thumbnail(&self, id: &str, cx: &App) -> Option<Arc<RenderImage>> {
        match self.thumbs.read(cx).slot(id)? {
            Slot::Ready { image, .. } => Some(image.clone()),
            Slot::Loading | Slot::Failed { .. } => None,
        }
    }

    /// Wo das Bild dieser Aufnahme liegt, wenn wenigstens ein Teil davon zu sehen ist.
    fn shown_picture(&self, id: &str) -> Option<Bounds<Pixels>> {
        let place = self.places.borrow().get(id)?.get()?;
        let visible = self.below_inset().viewport_bounds();
        visible.intersects(&place).then_some(place)
    }

    fn below_inset(&self) -> BelowInset {
        BelowInset {
            list: self.scroll.clone(),
            top_inset: px(self.top_inset),
        }
    }

    fn reveal_cursor(&self, window: &Window, cx: &App) {
        if let Some(position) = self.model.read(cx).cursor_position() {
            let layout = Layout::new(window.viewport_size().width, self.thumb_size);
            // Vor dem ersten Zeichnen ist der Platz noch unbekannt.
            let drawn = self.scroll.0.borrow().last_item_size;
            let too_tall = drawn.is_some_and(|size| px(layout.row_height) > size.item.height);
            // `Nearest` spränge bei einer Zeile, die nie ganz zu sehen ist, zwischen
            // ihrem Anfang und ihrem Ende hin und her.
            let strategy = if too_tall {
                ScrollStrategy::Top
            } else {
                ScrollStrategy::Nearest
            };
            self.scroll
                .scroll_to_item(position / layout.columns, strategy);
        }
    }

    /// Ändern sich Spalten oder Zeilenhöhe, bleibt das oberste sichtbare Bild oben.
    fn update_layout(&mut self, window: &Window) {
        let layout = Layout::new(window.viewport_size().width, self.thumb_size);
        if layout == self.layout {
            return;
        }
        let old = std::mem::replace(&mut self.layout, layout);
        self.glide = None;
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
            "escape" => self.cancel(cx),
            _ => {}
        }
    }

    fn press_picture(&mut self, id: &str, modifiers: Modifiers, cx: &mut Context<Self>) {
        self.press = Some(Press {
            id: id.to_string(),
            over_bar: None,
        });
        let extend = modifiers.platform || modifiers.shift;
        self.model.update(cx, |model, cx| {
            // Ein Bild aus einer Auswahl von mehreren könnte gezogen werden.
            // Ob es allein gemeint war, zeigt erst der Klick.
            if extend || !model.is_selected(id) {
                model.select(id, extend, cx);
            }
        });
    }

    fn click_picture(
        &mut self,
        id: &str,
        modifiers: Modifiers,
        click_count: usize,
        cx: &mut Context<Self>,
    ) {
        if !modifiers.platform && !modifiers.shift {
            self.model
                .update(cx, |model, cx| model.select(id, false, cx));
            if click_count == 2 {
                AppState::show_editor(id, cx);
            }
        }
    }

    /// Der erste Klick auf ein Bild kann eine Leiste unter die Maus holen. Die
    /// weiteren Klicks derselben Folge gehören trotzdem dem Bild. `false`, wenn der
    /// Druck der Leiste gilt.
    pub(super) fn press_over_bar(
        &mut self,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        if event.button != MouseButton::Left || event.click_count < 2 {
            return false;
        }
        let Some(Press { id, .. }) = self.press.take() else {
            return false;
        };
        self.press_picture(&id, event.modifiers, cx);
        self.press = Some(Press {
            id,
            over_bar: Some(event.position),
        });
        true
    }

    /// Jeder Druck im Fenster, bevor ihn ein Element bekommt.
    fn any_mouse_down(&mut self, event: &MouseDownEvent) {
        if event.button != MouseButton::Left || event.click_count < 2 {
            self.press = None;
        }
    }

    fn any_mouse_move(&mut self, event: &MouseMoveEvent) {
        if let Some(press) = &mut self.press
            && let Some(start) = press.over_bar
            && (event.position - start).magnitude() > DRAG_THRESHOLD
        {
            press.over_bar = None;
        }
    }

    fn any_mouse_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        if event.button == MouseButton::Left {
            self.send_home(event.position, cx);
        }
        if event.button == MouseButton::Left
            && let Some(press) = &mut self.press
            && press.over_bar.take().is_some()
        {
            let id = press.id.clone();
            self.click_picture(&id, event.modifiers, event.click_count, cx);
        }
    }

    fn delete_selected(&mut self, cx: &mut Context<Self>) {
        let accepted = self.model.update(cx, |model, cx| model.delete_selected(cx));
        if let Err(err) = accepted {
            AppState::report(strings::delete_rejected(&err), cx);
        }
    }

    fn copy(&mut self, _: &CopyImage, _: &mut Window, cx: &mut Context<Self>) {
        self.copy_first(cx);
    }

    /// Kopiert das erste ausgewählte Bild in Anzeigereihenfolge.
    pub(super) fn copy_first(&mut self, cx: &mut Context<Self>) {
        let first = self.model.read(cx).selected().first().map(|e| e.id.clone());
        if let Some(id) = first {
            AppState::finish_input_of(slice::from_ref(&id), cx);
            handout::copy(cx.weak_entity(), &id, cx);
        }
    }

    /// Bereitet beim Beginn des Ziehens die Dateien im Hintergrund vor. Ein nicht
    /// ausgewähltes Bild wird vorher allein ausgewählt.
    fn begin_drag(
        &mut self,
        id: &str,
        running: Weak<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> DragLook {
        self.model.update(cx, |model, cx| {
            if !model.is_selected(id) {
                model.select(id, false, cx);
            }
        });
        let selected = self.model.read(cx).selected();
        let ids: Vec<String> = selected.iter().map(|entry| entry.id.clone()).collect();
        AppState::finish_input_of(&ids, cx);
        let selected = self.model.read(cx).selected();
        let entries: Vec<Entry> = selected.into_iter().cloned().collect();
        let label = match &entries[..] {
            [entry] => entry.meta.name.clone(),
            entries => strings::entries(entries.len()),
        };
        let pictures = self.stack(id, &entries, cx);
        handout::begin_drag(self, entries, running, window, cx);
        DragLook {
            label: label.into(),
            pictures,
        }
    }

    /// Das gezogene Bild und dahinter die nächsten ausgewählten.
    fn stack(&self, dragged: &str, entries: &[Entry], cx: &App) -> Vec<DragPicture> {
        let ids = entries.iter().map(|entry| entry.id.as_str());
        let others = ids.filter(|id| *id != dragged);
        let pictures = iter::once(dragged).chain(others).filter_map(|id| {
            Some(DragPicture {
                id: id.to_string(),
                image: self.thumbnail(id, cx)?,
                start: self.shown_picture(id).map_or(Start::Pointer, Start::Place),
            })
        });
        pictures.take(motion::STACK).collect()
    }

    /// Im Fenster losgelassen: Die Bilder fliegen an ihre Plätze, soweit man sie sieht.
    fn send_home(&self, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        let pictures = self.drag_out.at_pointer(pointer, cx).into_iter();
        let sheets: Vec<_> = pictures
            .filter_map(|(id, image, from)| {
                Some((image, Track::home(from, self.shown_picture(&id)?)))
            })
            // Das oberste zuletzt, es bleibt oben.
            .rev()
            .collect();
        self.flights
            .update(cx, |flights, cx| flights.send_home(sheets, cx));
    }

    fn render_rows(
        &mut self,
        rows: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let columns = self.layout.columns;
        let height = self.below_inset().viewport_bounds().size.height;
        if let Some((glide, _)) = &mut self.glide {
            let scrolled = self.scroll.offset().y;
            let (layout, thumb_size) = (self.layout, self.thumb_size);
            // Es zählt, wo die Mitte des Bilds liegt.
            let is_visible = |place: Point<Pixels>| {
                let middle = place.y + scrolled + px(thumb_size * ASPECT / 2.);
                middle > px(0.) && middle < height
            };
            let drawn = rows.start * columns..(rows.end + 1) * columns;
            let place = |position| layout.place(position, thumb_size);
            glide.scrolled(scrolled, columns, drawn, place, is_visible);
        }
        let model = self.model.read(cx);
        let count = model.visible().len();
        let wanted = rows.start.saturating_sub(MARGIN_ROWS) * columns
            ..((rows.end + MARGIN_ROWS) * columns).min(count);
        let wanted: Vec<Entry> = wanted
            .filter_map(|position| model.visible_entry(position))
            .cloned()
            .collect();
        // `uniform_list` lässt Zeilen weg, die erst im unteren Innenabstand beginnen.
        // Dort hat höchstens eine Platz, sie hängt an der letzten.
        let shown: Vec<Vec<(usize, Entry, bool)>> = (rows.start..rows.end + 1)
            .map(|row| {
                (row * columns..((row + 1) * columns).min(count))
                    .filter_map(|position| Some((position, model.visible_entry(position)?)))
                    .map(|(position, entry)| {
                        (position, entry.clone(), model.is_selected(&entry.id))
                    })
                    .collect()
            })
            .collect();
        self.thumbs.update(cx, |thumbs, cx| thumbs.want(wanted, cx));
        let mut shown: Vec<Div> = shown
            .into_iter()
            .map(|row| {
                let cells = row
                    .iter()
                    .map(|(position, entry, selected)| {
                        let offset = self.offset(&entry.id, *position, cx);
                        self.cell(entry, *selected, offset, cx)
                    })
                    .collect::<Vec<_>>();
                div()
                    .h(px(self.layout.row_height))
                    .px(px(PADDING))
                    .pt(px(GAP))
                    .flex()
                    .gap(px(self.layout.gap))
                    .children(cells)
            })
            .collect();
        let below = shown.pop();
        if let (Some(last), Some(below)) = (shown.pop(), below) {
            let below = below.absolute().top_full().left_0().right_0();
            shown.push(last.relative().child(below));
        }
        shown.into_iter().map(Div::into_any_element).collect()
    }

    fn cell(
        &self,
        entry: &Entry,
        selected: bool,
        offset: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let picture = match self.thumbs.read(cx).slot(&entry.id) {
            // Das Seitenverhältnis ist das des Rahmens. Ohne Angabe nimmt `img` das
            // des Bildes, und hohe Bilder ragen dann über den Rahmen.
            Some(Slot::Ready { image, .. }) => img(image.clone())
                .size_full()
                .aspect_ratio(
                    (self.thumb_size - 2. * FRAME) / (self.thumb_size * ASPECT - 2. * FRAME),
                )
                .object_fit(ObjectFit::Contain)
                .when(self.drag_out.is_dragging(&entry.id), |picture| {
                    picture
                        .debug_selector(|| format!("pale-{}", entry.meta.name))
                        .opacity(motion::DRAGGED_OPACITY)
                })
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
                    .child(strings::no_thumbnail())
                    .into_any_element()
            }
            Some(Slot::Loading) | None => div().size_full().into_any_element(),
        };
        let look = self.tile_look(&entry.id, selected, cx);
        let outline = (look == TileLook::Bare)
            .then(|| self.outline(entry, cx))
            .flatten();
        let on_mouse_down = {
            let id = entry.id.clone();
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                this.press_picture(&id, event.modifiers, cx);
            })
        };
        let on_click = {
            let id = entry.id.clone();
            cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.click_picture(&id, event.modifiers(), event.click_count(), cx);
            })
        };
        let begin = {
            let id = entry.id.clone();
            move |grid: &mut Grid, running, window: &mut Window, cx: &mut Context<Grid>| {
                grid.begin_drag(&id, running, window, cx)
            }
        };
        let tile_place = Place::default();
        self.tiles
            .borrow_mut()
            .insert(entry.id.clone(), tile_place.clone());
        let cell = div()
            .id(SharedString::from(entry.id.clone()))
            .debug_selector(|| format!("cell-{}", entry.meta.name))
            .relative()
            .left(offset.x)
            .top(offset.y)
            .flex_none()
            .w(px(self.thumb_size))
            .flex()
            .flex_col()
            .items_center()
            .on_mouse_down(MouseButton::Left, on_mouse_down)
            .on_click(on_click);
        handout::draggable(cell, cx.weak_entity(), begin)
            .child(
                tile_frame(self.thumb_size, look, cx)
                    // Unter dem Bild, damit sie nichts davon verdeckt.
                    .children(outline)
                    .child(picture)
                    .children(self.mark_place(entry, cx))
                    .children(self.reduced_check(&entry.id, cx)),
            )
            .children(tile_labels(
                entry.meta.name.clone().into(),
                strings::file_size(entry.file_size).into(),
                selected,
                cx,
            ))
            .child(flights::record(&tile_place))
            .into_any_element()
    }
}

/// Häkchen auf dem kopierten Bild, wenn kein Abzug fliegt.
const BADGE: f32 = 26.;

impl Grid {
    fn tile_look(&self, id: &str, selected: bool, cx: &App) -> TileLook {
        match self.thumbs.read(cx).slot(id) {
            _ if selected => TileLook::Selected,
            Some(Slot::Failed { .. }) => TileLook::Framed,
            _ => TileLook::Bare,
        }
    }

    /// Dünne Linie außen um das Bild. Ohne sie verschwimmen dunkle Bilder mit dem
    /// dunklen und weiße mit dem hellen Hintergrund.
    fn outline(&self, entry: &Entry, cx: &App) -> Option<Div> {
        let bounds = self.picture_bounds(&entry.id, cx)?;
        let name = entry.meta.name.clone();
        Some(
            div()
                .debug_selector(move || format!("outline-{name}"))
                .absolute()
                .left(bounds.origin.x - OUTLINE)
                .top(bounds.origin.y - OUTLINE)
                .w(bounds.size.width + 2. * OUTLINE)
                .h(bounds.size.height + 2. * OUTLINE)
                .border(OUTLINE)
                .border_color(cx.theme().input)
                .when(self.drag_out.is_dragging(&entry.id), |line| {
                    line.opacity(motion::DRAGGED_OPACITY)
                }),
        )
    }

    /// Wo das Bild in seinem Rahmen liegt.
    fn picture_bounds(&self, id: &str, cx: &App) -> Option<Bounds<Pixels>> {
        let image = self.thumbnail(id, cx)?;
        let inner = Bounds {
            origin: Point::new(px(FRAME - BORDER), px(FRAME - BORDER)),
            size: Size::new(
                px(self.thumb_size - 2. * FRAME),
                px(self.thumb_size * ASPECT - 2. * FRAME),
            ),
        };
        Some(ObjectFit::Contain.get_bounds(inner, image.size(0)))
    }

    /// Merkt sich, wo das Bild in seinem Rahmen liegt. Zu sehen ist davon nichts.
    fn mark_place(&self, entry: &Entry, cx: &App) -> Option<Div> {
        let bounds = self.picture_bounds(&entry.id, cx)?;
        let place = Place::default();
        self.places
            .borrow_mut()
            .insert(entry.id.clone(), place.clone());
        let name = entry.meta.name.clone();
        Some(
            div()
                .debug_selector(move || format!("picture-{name}"))
                .absolute()
                .left(bounds.origin.x)
                .top(bounds.origin.y)
                .w(bounds.size.width)
                .h(bounds.size.height)
                .child(flights::record(&place)),
        )
    }

    fn reduced_check(&self, id: &str, cx: &App) -> Option<Div> {
        let mark = self.flights.read(cx).mark()?;
        if mark.id != id || !cx.reduce_motion() {
            return None;
        }
        let colors = theme::bar(cx);
        Some(
            div()
                .debug_selector(|| "tile-check".to_string())
                .absolute()
                .right(px(FRAME))
                .bottom(px(FRAME))
                .size(px(BADGE))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(colors.border)
                .bg(colors.fill)
                .shadow(theme::floating_shadow())
                .opacity(mark.opacity(cx))
                .child(icons::check().size_4()),
        )
    }
}

/// Was von einer Kachel um das Bild herum zu sehen ist.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum TileLook {
    /// Nur das Bild.
    Bare,
    /// Graue Fläche, für den Hinweis statt eines Bilds.
    Framed,
    Selected,
}

/// Der Platz einer Kachel, darin liegt das Bild. Er ist immer gleich groß.
pub(super) fn tile_frame(thumb_size: f32, look: TileLook, cx: &App) -> Div {
    let border = match look {
        TileLook::Bare => None,
        TileLook::Framed => Some(cx.theme().border),
        TileLook::Selected => Some(theme::selected(cx)),
    };
    div()
        .w_full()
        .h(px(thumb_size * ASPECT))
        .p(px(FRAME - BORDER))
        .rounded(px(6.))
        .border(px(BORDER))
        .relative()
        .when_some(border, |frame, border| {
            frame.border_color(border).bg(cx.theme().muted)
        })
}

/// Name und Dateigröße unter dem Rahmen.
pub(super) fn tile_labels(
    name: SharedString,
    size: SharedString,
    selected: bool,
    cx: &App,
) -> [Div; 2] {
    [
        div()
            .mt_1()
            .max_w_full()
            .px_1()
            .rounded(px(4.))
            .when(selected, |label| {
                label.bg(theme::selected(cx)).text_color(white())
            })
            .text_sm()
            .truncate()
            .child(name),
        div()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(size),
    ]
}

/// Meldet dem Raster die Maus aus dem ganzen Fenster, auch wenn sie über einer
/// Leiste ist.
fn watch_mouse(grid: WeakEntity<Grid>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            // Die Aufrufe scheitern nur, wenn die Ansicht schon weg ist.
            let (down, moved, up) = (grid.clone(), grid.clone(), grid);
            window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    down.update(cx, |grid, _| grid.any_mouse_down(event)).ok();
                }
            });
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    moved.update(cx, |grid, _| grid.any_mouse_move(event)).ok();
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    up.update(cx, |grid, cx| grid.any_mouse_up(event, cx)).ok();
                }
            });
        },
    )
    .absolute()
    .size_0()
}

impl Render for Grid {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.update_layout(window);
        self.continue_gliding(window, cx);
        self.places.borrow_mut().clear();
        self.tiles.borrow_mut().clear();
        let rows = self
            .model
            .read(cx)
            .visible()
            .len()
            .div_ceil(self.layout.columns);
        div()
            .id("grid")
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event, window, cx| {
                    this.focus.focus(window, cx);
                    this.press_background(event, cx);
                }),
            )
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
            .child(watch_mouse(cx.weak_entity()))
            .child(
                uniform_list("rows", rows, cx.processor(Self::render_rows))
                    .track_scroll(&self.scroll)
                    .size_full()
                    .pt(px(self.top_inset))
                    .pb(px(BOTTOM_INSET)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(self.top_inset))
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .vertical_scrollbar(&self.below_inset()),
            )
    }
}
