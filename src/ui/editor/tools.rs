//! Werkzeuge, Auswahl und was Maus und Tasten im Editor bewirken.

use gpui::{
    Action, App, Context, KeyBinding, KeyDownEvent, ModifiersChangedEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, actions, px,
};

use super::{CONTEXT, EditorWindow};
use crate::edit::{self, Color, Handle, Object, Rect, Shape};
use crate::platform::draw;
use crate::ui::app::AppState;

/// Fensterpunkte, ab denen ein Druck mit der Maus ein Ziehen ist.
const DRAG_START: f64 = 3.;
/// Fensterpunkte, die man neben Linie oder Griff treffen darf.
const SLACK: f64 = 6.;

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

    /// Zuschneiden und Text gibt es noch nicht.
    pub(super) fn is_ready(self) -> bool {
        !matches!(self, Tool::Crop | Tool::Text)
    }
}

#[derive(Clone, PartialEq, Action)]
#[action(namespace = editor, no_json)]
pub(super) struct UseTool(pub(super) Tool);

actions!(editor, [Undo, Redo, DeleteObject, Cancel]);

pub(super) fn bind_keys(cx: &mut App) {
    let context = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("a", UseTool(Tool::Select), context),
        KeyBinding::new("z", UseTool(Tool::Crop), context),
        KeyBinding::new("r", UseTool(Tool::Rect), context),
        KeyBinding::new("p", UseTool(Tool::Arrow), context),
        KeyBinding::new("t", UseTool(Tool::Text), context),
        KeyBinding::new("cmd-z", Undo, context),
        KeyBinding::new("cmd-shift-z", Redo, context),
        KeyBinding::new("backspace", DeleteObject, context),
        KeyBinding::new("delete", DeleteObject, context),
        KeyBinding::new("escape", Cancel, context),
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
    /// Wo die Maus gedrückt wurde, in Bildpixeln. Scrollen ändert daran nichts.
    from: edit::Point,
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
    /// Das Objekt, wenn die Maus am Bildpunkt `to` steht.
    fn object_at(&self, to: edit::Point, factor: f64) -> Object {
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
            self.tool = tool;
            cx.notify();
        }
    }

    pub(super) fn selected_object(&self) -> Option<&Object> {
        self.edits.objects.get(self.selected?)
    }

    /// Das markierte Objekt, wie es gerade zu sehen ist. Während etwas Neues
    /// entsteht, ist keines zu sehen.
    pub(super) fn marked_object(&self) -> Option<&Object> {
        match &self.drag {
            Some(drag) if drag.index.is_none() => None,
            Some(drag) => Some(drag.now.as_ref().unwrap_or(&drag.object)),
            None => self.selected_object(),
        }
    }

    /// Was zu zeichnen ist, samt dem laufenden Ziehen.
    pub(super) fn shown_objects(&self) -> Vec<Object> {
        let mut objects = self.edits.objects.clone();
        if let Some(drag) = &self.drag
            && let Some(object) = &drag.now
        {
            put(&mut objects, drag.index, object.clone());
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
        let mut drag = Drag {
            index: None,
            handle: None,
            object: self.new_object(from, cx),
            from,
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
        let away = |center: edit::Point| {
            let center = self.view.to_window(center);
            (center.x - at.x).abs().max((center.y - at.y).abs())
        };
        edit::handles(&object.shape)
            .into_iter()
            .map(|(handle, center)| (away(center), handle, center))
            .filter(|(away, ..)| *away <= px(SLACK as f32))
            .min_by(|(a, ..), (b, ..)| f32::from(*a).total_cmp(&f32::from(*b)))
            .map(|(_, handle, center)| (handle, center))
    }

    fn object_at(&self, at: edit::Point) -> Option<usize> {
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
        let Some(drag) = &mut self.drag else {
            return;
        };
        if event.pressed_button.is_none() {
            // Das Loslassen ist nie angekommen.
            return self.finish_drag(cx);
        }
        drag.at = event.position;
        drag.constrain = event.modifiers.shift;
        self.follow_mouse(cx);
    }

    pub(super) fn mouse_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        if event.button != MouseButton::Left {
            return;
        }
        if let Some(drag) = &mut self.drag {
            drag.at = event.position;
            drag.constrain = event.modifiers.shift;
            self.follow_mouse(cx);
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
            self.follow_mouse(cx);
        }
    }

    /// Bringt das laufende Ziehen auf den Stand von Maus und Ansicht.
    pub(super) fn follow_mouse(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.drag else {
            return;
        };
        let to = self.view.to_image(drag.at);
        let way = (to.x - drag.from.x).hypot(to.y - drag.from.y);
        // Der Abzug fängt Rechenreste ab.
        let far = way >= self.view.image_pixels(DRAG_START) - 1e-3;
        // Ein vorhandenes Objekt folgt danach auch auf kleinem Weg.
        let following = drag.index.is_some() && drag.now.is_some();
        let object = (far || following).then(|| drag.object_at(to, self.factor));
        // Weit hineingezoomt kann ein neues Rechteck auf null Pixel runden.
        drag.now = object.filter(|object| {
            drag.index.is_some()
                || !matches!(&object.shape, Shape::Rect { rect, .. } if rect.w == 0. && rect.h == 0.)
        });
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

    pub(super) fn undo(&mut self, cx: &mut Context<Self>) {
        if self.drag.is_none() && self.history.undo() {
            self.save_step(cx);
        }
    }

    pub(super) fn redo(&mut self, cx: &mut Context<Self>) {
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

    /// Esc: bricht erst das Ziehen ab, dann das Werkzeug, dann die Markierung.
    pub(super) fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_none() {
            if self.tool == Tool::Select {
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
        self.change_selected(|object| object.color = color, cx);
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
        self.change_selected(change, cx);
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

/// Setzt das Objekt an seine Stelle, ohne eine solche kommt es nach oben. Zurück
/// kommt, wo es jetzt liegt.
fn put(objects: &mut Vec<Object>, index: Option<usize>, object: Object) -> usize {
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
