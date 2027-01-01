//! Werkzeuge, Auswahl und was Maus und Tasten im Editor bewirken.

use gpui::{
    Action, App, Context, KeyBinding, KeyDownEvent, ModifiersChangedEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, actions, point, px,
};

use super::canvas::View;
use super::{CONTEXT, EditorWindow, NOT_TYPING};
use crate::edit::{self, Color, Handle, Object, Rect, Shape};
use crate::platform::draw;
use crate::ui::app::AppState;

/// Fensterpunkte, ab denen ein Druck mit der Maus ein Ziehen ist.
const DRAG_START: f64 = 3.;
/// Fensterpunkte, die man neben Linie oder Griff treffen darf.
pub(super) const SLACK: f64 = 6.;
/// Kürzere Seiten haben keinen Griff in der Mitte, in Fensterpunkten.
const ROOM_FOR_MIDDLE: f64 = 36.;
/// Sind alle Seiten kürzer, rücken die Griffe nach außen, in Fensterpunkten. Sonst
/// wäre von der Linie nichts mehr zum Verschieben frei.
const ROOM_FOR_ENDS: f64 = 32.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tool {
    Select,
    Crop,
    Rect,
    Arrow,
    Text,
}

impl Tool {
    pub(super) const ALL: [Tool; 5] = [
        Tool::Select,
        Tool::Crop,
        Tool::Rect,
        Tool::Arrow,
        Tool::Text,
    ];

    /// Zuschneiden gibt es noch nicht.
    pub(super) fn is_ready(self) -> bool {
        self != Tool::Crop
    }
}

#[derive(Clone, PartialEq, Action)]
#[action(namespace = editor, no_json)]
pub(super) struct UseTool(pub(super) Tool);

actions!(editor, [Undo, Redo, DeleteObject, Cancel]);

pub(super) fn bind_keys(cx: &mut App) {
    let (context, always) = (Some(NOT_TYPING), Some(CONTEXT));
    cx.bind_keys([
        KeyBinding::new("a", UseTool(Tool::Select), context),
        KeyBinding::new("z", UseTool(Tool::Crop), context),
        KeyBinding::new("r", UseTool(Tool::Rect), context),
        KeyBinding::new("p", UseTool(Tool::Arrow), context),
        KeyBinding::new("t", UseTool(Tool::Text), context),
        KeyBinding::new("cmd-z", Undo, always),
        KeyBinding::new("cmd-shift-z", Redo, always),
        KeyBinding::new("backspace", DeleteObject, context),
        KeyBinding::new("delete", DeleteObject, context),
        KeyBinding::new("escape", Cancel, always),
    ]);
}

/// Ein laufendes Ziehen. Es steht für sich, `EditorWindow::edits` ändert sich erst
/// am Ende.
pub(super) struct Drag {
    /// `None` für ein neues Objekt.
    index: Option<usize>,
    /// Ohne Griff wird verschoben.
    handle: Option<Handle>,
    /// Das Objekt vor dem Ziehen.
    object: Object,
    /// Wo die Maus gedrückt wurde, in Bildpixeln.
    from: edit::Point,
    /// Wohin sie seither gezogen hat. Nur die Maus selbst, Scrollen und Zoomen
    /// zählen. Verschiebt sich die Fläche unter ihr, ist das kein Ziehen.
    to: edit::Point,
    /// Derselbe Weg in Fensterpunkten.
    way: edit::Point,
    /// Vom Mauszeiger zur Mitte des Griffs, in Bildpixeln.
    grip: edit::Point,
    /// Wo die Maus zuletzt war, im Fenster.
    at: Point<Pixels>,
    /// Mit ⇧.
    constrain: bool,
    /// Das Ergebnis, `None` solange es noch ein Klick ist.
    now: Option<Object>,
}

impl Drag {
    /// Ein Stück Weg, `points_per_pixel` Fensterpunkte je Bildpixel.
    fn advance(&mut self, x: f64, y: f64, points_per_pixel: f64) {
        self.way.x += x;
        self.way.y += y;
        self.to.x += x / points_per_pixel;
        self.to.y += y / points_per_pixel;
    }

    fn mouse_at(&mut self, at: Point<Pixels>, constrain: bool, view: &View) {
        let by = |to: Pixels, from: Pixels| f64::from(to) - f64::from(from);
        let (x, y) = (by(at.x, self.at.x), by(at.y, self.at.y));
        self.advance(x, y, 1. / view.image_pixels(1.));
        self.at = at;
        self.constrain = constrain;
    }

    fn result(&self, factor: f64) -> Object {
        let to = self.to;
        let shape = edit::sharpened(&self.object.shape, factor);
        let shape = match (self.handle, &shape) {
            (None, Shape::Rect { .. }) => {
                let (dx, dy) = (to.x - self.from.x, to.y - self.from.y);
                edit::moved(&shape, dx.round(), dy.round())
            }
            (None, _) => edit::moved(&shape, to.x - self.from.x, to.y - self.from.y),
            (Some(handle), _) => {
                let mut to = edit::Point {
                    x: to.x + self.grip.x,
                    y: to.y + self.grip.y,
                };
                if let Shape::Rect { line, .. } = &shape {
                    // Vor dem Ziehen gerundet, dann bleibt ein Quadrat eines.
                    to.x = edit::sharp(to.x, line * factor);
                    to.y = edit::sharp(to.y, line * factor);
                }
                edit::dragged(&shape, handle, to, self.constrain)
            }
        };
        Object {
            shape,
            color: self.object.color,
        }
    }
}

impl EditorWindow {
    pub(super) fn use_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        if tool.is_ready() && self.drag.is_none() {
            self.finish_typing(cx);
            if tool != Tool::Select {
                // Sonst träfe eine neue Farbe noch das vorige Objekt.
                self.selected = None;
            }
            self.tool = tool;
            cx.notify();
        }
    }

    pub(super) fn selected_object(&self) -> Option<&Object> {
        self.edits.objects.get(self.selected?)
    }

    /// Das markierte Objekt, wie es gerade zu sehen ist. Während etwas Neues
    /// entsteht, ist keines zu sehen. Ein Text zählt schon, während er getippt wird.
    pub(super) fn marked_object(&self) -> Option<Object> {
        if let Some(typing) = &self.typing {
            return Some(typing.object());
        }
        let object = match &self.drag {
            Some(drag) if drag.index.is_none() => None,
            Some(drag) => Some(drag.now.as_ref().unwrap_or(&drag.object)),
            None => self.selected_object(),
        };
        object.cloned()
    }

    /// Was zu zeichnen ist, samt dem laufenden Ziehen oder Tippen.
    pub(super) fn shown_objects(&self) -> Vec<Object> {
        let mut objects = self.edits.objects.clone();
        if let Some(drag) = &self.drag
            && let Some(object) = &drag.now
        {
            put(&mut objects, drag.index, object.clone());
        }
        if let Some(typing) = &self.typing {
            typing.put_into(&mut objects);
        }
        objects
    }

    /// Das Objekt, das gerade verschoben wird.
    pub(super) fn moving(&self) -> Option<usize> {
        let drag = self.drag.as_ref()?;
        drag.index.filter(|_| drag.handle.is_none())
    }

    pub(super) fn mouse_down(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        // Das Loslassen davor ist nie angekommen.
        self.finish_drag(cx);
        self.nudging = false;
        let from = self.view.to_image(event.position);
        if self.text_mouse_down(from, event.click_count, event.modifiers.shift, cx) {
            return;
        }
        let mut drag = Drag {
            index: None,
            handle: None,
            object: self.new_object(from, cx),
            from,
            to: from,
            way: edit::Point { x: 0., y: 0. },
            grip: edit::Point { x: 0., y: 0. },
            at: event.position,
            constrain: event.modifiers.shift,
            now: None,
        };
        match self.tool {
            Tool::Rect => drag.handle = Some(Handle::BottomRight),
            Tool::Arrow => drag.handle = Some(Handle::To),
            Tool::Select => {
                let grabbed = self.handle_at(event.position);
                if let Some((handle, center)) = grabbed {
                    drag.handle = Some(handle);
                    drag.grip = edit::Point {
                        x: center.x - from.x,
                        y: center.y - from.y,
                    };
                } else {
                    self.selected = self.object_at(from);
                }
                cx.notify();
                let Some(object) = self.selected_object() else {
                    return;
                };
                drag.object = object.clone();
                drag.index = self.selected;
            }
            Tool::Crop | Tool::Text => return,
        }
        self.drag = Some(drag);
    }

    /// Ein Objekt des gewählten Werkzeugs, noch ohne Größe.
    fn new_object(&self, at: edit::Point, cx: &App) -> Object {
        let settings = AppState::settings(cx);
        let line = settings.edit_line;
        let shape = if self.tool == Tool::Arrow {
            Shape::Arrow {
                from: at,
                to: at,
                line,
            }
        } else {
            let rect = Rect {
                x: at.x,
                y: at.y,
                w: 0.,
                h: 0.,
            };
            Shape::Rect { rect, line }
        };
        Object {
            shape,
            color: settings.edit_color,
        }
    }

    /// Der nächste Griff des markierten Objekts unter der Maus, mit seiner Mitte.
    fn handle_at(&self, at: Point<Pixels>) -> Option<(Handle, edit::Point)> {
        let object = self.selected_object()?;
        let away = |shown: Point<Pixels>| {
            let (x, y) = (shown.x - at.x, shown.y - at.y);
            f64::from(x.abs().max(y.abs()))
        };
        grips(&object.shape, self.factor, &self.view)
            .into_iter()
            .map(|grip| (away(grip.shown), grip))
            .filter(|(away, _)| *away <= SLACK)
            .min_by(|(a, _), (b, _)| a.total_cmp(b))
            .map(|(_, grip)| (grip.handle, grip.center))
    }

    pub(super) fn object_at(&self, at: edit::Point) -> Option<usize> {
        edit::hit(
            &self.edits.objects,
            at,
            self.view.image_pixels(SLACK),
            // `hit` hat den Retina-Faktor schon eingerechnet.
            &|text, size| draw::text_size(text, size, 1.),
            self.factor,
        )
    }

    pub(super) fn mouse_moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        self.text_mouse_moved(event.position, event.pressed_button.is_some(), cx);
        let Some(drag) = &mut self.drag else {
            return;
        };
        if event.pressed_button.is_none() {
            // Das Loslassen ist nie angekommen.
            return self.finish_drag(cx);
        }
        drag.mouse_at(event.position, event.modifiers.shift, &self.view);
        self.update_drag(cx);
    }

    pub(super) fn mouse_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        if event.button != MouseButton::Left {
            return;
        }
        self.text_mouse_up();
        if let Some(drag) = &mut self.drag {
            drag.mouse_at(event.position, event.modifiers.shift, &self.view);
            self.update_drag(cx);
            self.finish_drag(cx);
        }
    }

    pub(super) fn modifiers_changed(
        &mut self,
        event: &ModifiersChangedEvent,
        cx: &mut Context<Self>,
    ) {
        if let Some(drag) = &mut self.drag {
            drag.constrain = event.modifiers.shift;
            self.update_drag(cx);
        }
    }

    /// Scrollen und Zoomen ziehen mit, wenn die Maus dabei gedrückt ist.
    pub(super) fn change_view(&mut self, change: impl FnOnce(&mut View), cx: &mut Context<Self>) {
        if self.original().is_none() {
            return;
        }
        let under_mouse = |this: &Self| Some(this.view.to_image(this.drag.as_ref()?.at));
        let before = under_mouse(self);
        change(&mut self.view);
        let after = under_mouse(self);
        if let (Some(drag), Some(before), Some(after)) = (&mut self.drag, before, after) {
            let scale = 1. / self.view.image_pixels(1.);
            let (x, y) = (after.x - before.x, after.y - before.y);
            drag.advance(x * scale, y * scale, scale);
            self.update_drag(cx);
        }
        cx.notify();
    }

    /// Bringt das gezogene Objekt auf den Stand der Maus.
    fn update_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.drag else {
            return;
        };
        // Der Abzug fängt Rechenreste ab.
        let far = drag.way.x.hypot(drag.way.y) >= DRAG_START - 1e-3;
        let is_new = drag.index.is_none();
        // Ein vorhandenes Objekt folgt danach auch auf kleinem Weg.
        if far || (!is_new && drag.now.is_some()) {
            let object = drag.result(self.factor);
            if !is_invisible(&object.shape, is_new) {
                drag.now = Some(object);
            } else if is_new {
                drag.now = None;
            }
        } else {
            drag.now = None;
        }
        cx.notify();
    }

    /// Übernimmt das laufende Ziehen als einen Schritt.
    pub(super) fn finish_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        cx.notify();
        let Some(object) = drag.now else {
            return;
        };
        let mut edits = self.edits.clone();
        let index = put(&mut edits.objects, drag.index, object);
        self.apply(edits, cx);
        self.selected = Some(index);
        self.tool = Tool::Select;
    }

    /// Eine offene Eingabe ist dabei der letzte Schritt. Steht in ihr nichts Neues,
    /// endet sie nur.
    pub(super) fn undo(&mut self, cx: &mut Context<Self>) {
        if self.typing.is_some() && !self.finish_typing(cx) {
            return;
        }
        if self.drag.is_none() && self.history.undo() {
            self.save_step(cx);
        }
    }

    pub(super) fn redo(&mut self, cx: &mut Context<Self>) {
        if self.typing.is_some() {
            self.finish_typing(cx);
            return;
        }
        if self.drag.is_none() && self.history.redo() {
            self.save_step(cx);
        }
    }

    pub(super) fn delete_object(&mut self, cx: &mut Context<Self>) {
        if self.drag.is_some() || self.selected_object().is_none() {
            return;
        }
        if let Some(index) = self.selected.take() {
            let mut edits = self.edits.clone();
            edits.objects.remove(index);
            self.apply(edits, cx);
        }
    }

    /// Esc: bricht erst das Ziehen ab, dann das Werkzeug, dann die Markierung. Ein
    /// offener Text bleibt dabei und ist danach markiert.
    pub(super) fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_none() {
            if self.typing.is_some() {
                self.finish_typing(cx);
            } else if self.tool == Tool::Select {
                self.selected = None;
            }
            self.tool = Tool::Select;
        }
        cx.notify();
    }

    /// Pfeiltasten verschieben das markierte Objekt. Kein Tastenbefehl, weil der
    /// nicht weiß, ob die Taste gehalten wird.
    pub(super) fn key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        if modifiers.platform || modifiers.control || modifiers.alt || self.drag.is_some() {
            return;
        }
        let step = if modifiers.shift { 10. } else { 1. };
        let (dx, dy) = match event.keystroke.key.as_str() {
            "left" => (-step, 0.),
            "right" => (step, 0.),
            "up" => (0., -step),
            "down" => (0., step),
            _ => return,
        };
        let mut edits = self.edits.clone();
        let Some(object) = self.selected.and_then(|at| edits.objects.get_mut(at)) else {
            return;
        };
        object.shape = edit::moved(&object.shape, dx, dy);
        if event.is_held && self.nudging {
            self.history.replace(edits);
            self.save_step(cx);
        } else {
            self.apply(edits, cx);
        }
        self.nudging = true;
        cx.stop_propagation();
    }

    pub(super) fn set_color(&mut self, color: Color, cx: &mut Context<Self>) {
        if !self.restyle_typing(Some(color), None, cx) {
            self.change_selected(|object| object.color = color, cx);
        }
        AppState::change_settings(Default::default(), |s| s.edit_color = color, cx);
    }

    pub(super) fn set_line(&mut self, points: f64, cx: &mut Context<Self>) {
        let factor = self.factor;
        let change = |object: &mut Object| {
            if let Shape::Rect { line, .. } | Shape::Arrow { line, .. } = &mut object.shape {
                *line = points;
            }
            object.shape = edit::sharpened(&object.shape, factor);
        };
        self.change_selected(change, cx);
        AppState::change_settings(Default::default(), |s| s.edit_line = points, cx);
    }

    pub(super) fn set_text_size(&mut self, points: f64, cx: &mut Context<Self>) {
        let change = |object: &mut Object| {
            if let Shape::Text { size, .. } = &mut object.shape {
                *size = points;
            }
        };
        if !self.restyle_typing(None, Some(points), cx) {
            self.change_selected(change, cx);
        }
        AppState::change_settings(Default::default(), |s| s.edit_text_size = points, cx);
    }

    fn change_selected(&mut self, change: impl FnOnce(&mut Object), cx: &mut Context<Self>) {
        // Mit der Tastatur ist ein Knopf auch während eines Ziehens zu erreichen.
        if self.drag.is_some() {
            return;
        }
        let mut edits = self.edits.clone();
        if let Some(object) = self.selected.and_then(|at| edits.objects.get_mut(at)) {
            change(object);
            self.apply(edits, cx);
        }
    }
}

/// Ein Griff, wie er im Fenster erscheint.
pub(super) struct Grip {
    pub(super) handle: Handle,
    /// Die Ecke oder Spitze, die er bewegt.
    center: edit::Point,
    /// Seine Mitte im Fenster.
    pub(super) shown: Point<Pixels>,
}

/// Die Griffe eines Objekts. Von seiner Linie bleibt immer etwas frei, an dem es
/// sich verschieben lässt.
pub(super) fn grips(shape: &Shape, factor: f64, view: &View) -> Vec<Grip> {
    let points = 1. / view.image_pixels(1.);
    let grip = |(handle, center): (Handle, edit::Point), (x, y): (f64, f64)| {
        let at = view.to_window(center);
        Grip {
            handle,
            center,
            shown: point(at.x + px(x as f32), at.y + px(y as f32)),
        }
    };
    let handles = edit::handles(shape).into_iter();
    match shape {
        Shape::Rect { rect, line } => {
            let (w, h) = (rect.w * points, rect.h * points);
            let outwards = if w.max(h) < ROOM_FOR_ENDS {
                line * factor * points / 2. + SLACK + 1.
            } else {
                0.
            };
            let place = |handle| match handle {
                Handle::TopLeft => Some((-outwards, -outwards)),
                Handle::TopRight => Some((outwards, -outwards)),
                Handle::BottomRight => Some((outwards, outwards)),
                Handle::BottomLeft => Some((-outwards, outwards)),
                Handle::Top | Handle::Bottom => (w >= ROOM_FOR_MIDDLE).then_some((0., 0.)),
                Handle::Left | Handle::Right => (h >= ROOM_FOR_MIDDLE).then_some((0., 0.)),
                Handle::From | Handle::To => None,
            };
            handles
                .filter_map(|handle| Some(grip(handle, place(handle.0)?)))
                .collect()
        }
        Shape::Arrow { from, to, .. } => {
            let (x, y) = (to.x - from.x, to.y - from.y);
            let length = x.hypot(y);
            let (x, y) = if length > 0. {
                (x / length, y / length)
            } else {
                (1., 0.)
            };
            // Der Spielraum ist ein Quadrat, schräg reicht es am weitesten.
            let outwards = if length * points < ROOM_FOR_ENDS {
                SLACK * std::f64::consts::SQRT_2 + 1.
            } else {
                0.
            };
            handles
                .map(|handle| {
                    let way = if handle.0 == Handle::From {
                        -outwards
                    } else {
                        outwards
                    };
                    grip(handle, (x * way, y * way))
                })
                .collect()
        }
        Shape::Text { .. } => Vec::new(),
    }
}

/// Ob davon nichts zu sehen wäre. Ein vorhandenes Rechteck darf auf einen Punkt
/// schrumpfen, seine Linie bleibt sichtbar.
fn is_invisible(shape: &Shape, is_new: bool) -> bool {
    match shape {
        Shape::Rect { rect, .. } => is_new && rect.w == 0. && rect.h == 0.,
        Shape::Arrow { from, to, .. } => (to.x - from.x).hypot(to.y - from.y) < 1.,
        Shape::Text { .. } => false,
    }
}

/// Setzt das Objekt an seine Stelle, ohne eine solche kommt es nach oben. Zurück
/// kommt, wo es jetzt liegt.
pub(super) fn put(objects: &mut Vec<Object>, index: Option<usize>, object: Object) -> usize {
    match index {
        Some(index) if index < objects.len() => {
            objects[index] = object;
            index
        }
        _ => {
            objects.push(object);
            objects.len() - 1
        }
    }
}
