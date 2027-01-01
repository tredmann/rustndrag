//! Texteingabe auf dem Bild: Maus, Tasten und die Eingabemethode von macOS, über die
//! Tottasten, Akzentauswahl und Emoji-Palette ankommen.

use std::ops::Range;

use gpui::{
    Action, App, Bounds, ClipboardItem, Context, EntityInputHandler, KeyBinding, PaintQuad, Pixels,
    Point, UTF16Selection, Window, fill, point, px, size,
};
use gpui_component::ActiveTheme as _;

use super::canvas::View;
use super::tools::{SLACK, Tool, put};
use super::{EditorWindow, TYPING};
use crate::edit::{self, Color, Measure, Object, Shape, Target, TextEdit};
use crate::platform::draw;
use crate::ui::app::AppState;

const CARET_WIDTH: Pixels = px(2.);

/// Eine Taste, die beim Tippen dem Text gilt. Nur Zeichen kommen über die
/// Eingabemethode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Key {
    Left(bool),
    Right(bool),
    Up(bool),
    Down(bool),
    Go(Target, bool),
    Backspace,
    Delete,
    RemoveTo(Target),
    Insert(&'static str),
    SelectAll,
    Copy,
    Cut,
    Paste,
    Palette,
    /// Der Fokus bleibt beim Text.
    Nothing,
}

#[derive(Clone, PartialEq, Action)]
#[action(namespace = editor, no_json)]
pub(super) struct TextKey(pub(super) Key);

pub(super) fn bind_keys(cx: &mut App) {
    let keys = [
        ("left", Key::Left(false)),
        ("shift-left", Key::Left(true)),
        ("right", Key::Right(false)),
        ("shift-right", Key::Right(true)),
        ("up", Key::Up(false)),
        ("shift-up", Key::Up(true)),
        ("down", Key::Down(false)),
        ("shift-down", Key::Down(true)),
        ("cmd-left", Key::Go(Target::LineStart, false)),
        ("cmd-shift-left", Key::Go(Target::LineStart, true)),
        ("cmd-right", Key::Go(Target::LineEnd, false)),
        ("cmd-shift-right", Key::Go(Target::LineEnd, true)),
        ("home", Key::Go(Target::LineStart, false)),
        ("shift-home", Key::Go(Target::LineStart, true)),
        ("end", Key::Go(Target::LineEnd, false)),
        ("shift-end", Key::Go(Target::LineEnd, true)),
        ("cmd-up", Key::Go(Target::TextStart, false)),
        ("cmd-shift-up", Key::Go(Target::TextStart, true)),
        ("cmd-down", Key::Go(Target::TextEnd, false)),
        ("cmd-shift-down", Key::Go(Target::TextEnd, true)),
        ("alt-left", Key::Go(Target::WordStart, false)),
        ("alt-shift-left", Key::Go(Target::WordStart, true)),
        ("alt-right", Key::Go(Target::WordEnd, false)),
        ("alt-shift-right", Key::Go(Target::WordEnd, true)),
        ("alt-backspace", Key::RemoveTo(Target::WordStart)),
        ("alt-delete", Key::RemoveTo(Target::WordEnd)),
        ("cmd-backspace", Key::RemoveTo(Target::LineStart)),
        ("backspace", Key::Backspace),
        ("shift-backspace", Key::Backspace),
        ("delete", Key::Delete),
        ("enter", Key::Insert("\n")),
        ("shift-enter", Key::Insert("\n")),
        ("tab", Key::Insert("\t")),
        ("shift-tab", Key::Nothing),
        ("cmd-a", Key::SelectAll),
        ("cmd-c", Key::Copy),
        ("cmd-x", Key::Cut),
        ("cmd-v", Key::Paste),
        ("ctrl-cmd-space", Key::Palette),
    ];
    cx.bind_keys(keys.map(|(keys, key)| KeyBinding::new(keys, TextKey(key), Some(TYPING))));
}

/// Ein Text, der gerade getippt wird. Er steht für sich, `EditorWindow::edits` ändert
/// sich erst am Ende.
pub(super) struct Typing {
    /// Das vorhandene Objekt und wo es lag, `None` für ein neues.
    before: Option<(usize, Object)>,
    at: edit::Point,
    font: Font,
    color: Color,
    pub(super) edit: TextEdit,
    /// Die Maus ist gedrückt und markiert.
    marking: bool,
    /// Wo die Einfügemarke zuletzt im Fenster stand.
    shown_at: Option<Bounds<Pixels>>,
}

struct Font {
    /// In Punkten.
    size: f64,
    factor: f64,
}

impl Measure for Font {
    fn caret(&self, text: &str, index: usize) -> (edit::Point, f64) {
        draw::caret(text, self.size, self.factor, index)
    }

    fn index_at(&self, text: &str, at: edit::Point) -> usize {
        draw::index_at(text, self.size, self.factor, at)
    }
}

impl Typing {
    pub(super) fn object(&self) -> Object {
        Object {
            shape: Shape::Text {
                at: self.at,
                text: self.edit.text().to_string(),
                size: self.font.size,
            },
            color: self.color,
        }
    }

    /// Wo das vorhandene Objekt jetzt liegt. Die Liste kann sich geändert haben.
    fn index_in(&self, objects: &[Object]) -> Option<usize> {
        let (index, before) = self.before.as_ref()?;
        if objects.get(*index) == Some(before) {
            return Some(*index);
        }
        objects.iter().position(|object| object == before)
    }

    fn is_unchanged(&self) -> bool {
        let before = self.before.as_ref();
        before.is_some_and(|(_, before)| *before == self.object())
    }

    /// Setzt den Text an seine Stelle. Zurück kommt, wo er jetzt liegt.
    pub(super) fn put_into(&self, objects: &mut Vec<Object>) -> usize {
        let index = self.index_in(objects);
        put(objects, index, self.object())
    }

    fn index_at(&self, at: edit::Point) -> usize {
        let at = edit::Point {
            x: at.x - self.at.x,
            y: at.y - self.at.y,
        };
        self.font.index_at(self.edit.text(), at)
    }

    fn is_hit(&self, at: edit::Point, slack: f64) -> bool {
        let (w, h) = draw::text_size(self.edit.text(), self.font.size, self.font.factor);
        let (x, y) = (at.x - self.at.x, at.y - self.at.y);
        (-slack..=w + slack).contains(&x) && (-slack..=h + slack).contains(&y)
    }

    /// Ein Stück der Zeile, in der `from` liegt, im Fenster.
    fn in_window(&self, from: usize, right: f64, view: &View) -> Bounds<Pixels> {
        let (start, height) = self.font.caret(self.edit.text(), from);
        let corner = |x: f64, y: f64| {
            view.to_window(edit::Point {
                x: self.at.x + x,
                y: self.at.y + y,
            })
        };
        let (left, right) = (start.x.min(right), start.x.max(right));
        Bounds::from_corners(corner(left, start.y), corner(right, start.y + height))
    }

    /// Die Einfügemarke vor diesem Byte, ohne Breite.
    fn caret_at(&self, index: usize, view: &View) -> Bounds<Pixels> {
        let (at, _) = self.font.caret(self.edit.text(), index);
        self.in_window(index, at.x, view)
    }

    /// Der Bereich, Zeile für Zeile. Ein Zeilenwechsel darin ist ein schmales Stück.
    fn lines(&self, range: Range<usize>, view: &View) -> Vec<Bounds<Pixels>> {
        let mut lines = Vec::new();
        let mut start = 0;
        for line in self.edit.text().split('\n') {
            let end = start + line.len();
            let (from, to) = (range.start.max(start), range.end.min(end));
            if from <= to {
                let (right, height) = self.font.caret(self.edit.text(), to);
                let line_break = if range.end > end { height / 4. } else { 0. };
                let bounds = self.in_window(from, right.x + line_break, view);
                if bounds.size.width > px(0.) {
                    lines.push(bounds);
                }
            }
            start = end + 1;
        }
        lines
    }

    /// Auswahl, Strich unter vorläufigen Zeichen und Einfügemarke.
    pub(super) fn marks(&self, view: &View, cx: &App) -> Vec<PaintQuad> {
        let accent = cx.theme().blue;
        let selection = self.edit.selection();
        let mut marks: Vec<_> = self
            .lines(selection.clone(), view)
            .into_iter()
            .map(|line| fill(line, accent.opacity(0.3)))
            .collect();
        for line in self.lines(self.edit.marked().unwrap_or_default(), view) {
            let under = point(line.left(), line.bottom() - CARET_WIDTH);
            let under = Bounds::new(under, size(line.size.width, CARET_WIDTH));
            marks.push(fill(under, accent));
        }
        if selection.is_empty() {
            let caret = self.caret_at(selection.start, view);
            let caret = Bounds::centered_at(caret.center(), size(CARET_WIDTH, caret.size.height));
            marks.push(fill(caret, accent));
        }
        marks
    }
}

impl EditorWindow {
    /// Ein Druck mit der Maus. `false`, wenn er nicht dem Text gilt.
    pub(super) fn text_mouse_down(
        &mut self,
        at: edit::Point,
        clicks: usize,
        extend: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        // Beim Textwerkzeug hat der erste Klick schon etwas Neues begonnen.
        let untouched = self
            .typing
            .as_ref()
            .is_none_or(|typing| typing.before.is_none() && typing.edit.text().is_empty());
        if clicks == 2
            && untouched
            && let Some(index) = self.object_at(at)
            && self.change_text(index, at)
        {
            cx.notify();
            return true;
        }
        let slack = self.view.image_pixels(SLACK);
        if let Some(typing) = &mut self.typing {
            if typing.is_hit(at, slack) {
                let index = typing.index_at(at);
                // Nach einem Doppelklick soll ein Zittern der Maus das Wort nicht kürzen.
                typing.marking = clicks != 2 || extend;
                if typing.marking {
                    typing.edit.place(index, extend);
                } else {
                    typing.edit.select_word(index);
                }
                cx.notify();
                return true;
            }
            self.finish_typing(cx);
            if self.tool != Tool::Text {
                return true;
            }
        }
        if self.tool != Tool::Text {
            return false;
        }
        if self.view.shows(at) {
            let settings = AppState::settings(cx);
            let (size, color) = (settings.edit_text_size, settings.edit_color);
            let factor = self.factor;
            let font = Font { size, factor };
            // Die Zeile liegt mittig auf der Maus.
            let (_, height) = font.caret("", 0);
            self.typing = Some(Typing {
                before: None,
                at: edit::Point {
                    x: at.x,
                    y: at.y - height / 2.,
                },
                font,
                color,
                edit: TextEdit::new(""),
                marking: false,
                shown_at: None,
            });
            cx.notify();
        }
        true
    }

    /// Öffnet einen vorhandenen Text mit der Einfügemarke bei `at`. `false`, wenn das
    /// Objekt keiner ist.
    fn change_text(&mut self, index: usize, at: edit::Point) -> bool {
        let before = self.edits.objects[index].clone();
        let Shape::Text {
            at: corner,
            text,
            size,
        } = &before.shape
        else {
            return false;
        };
        let mut typing = Typing {
            at: *corner,
            font: Font {
                size: *size,
                factor: self.factor,
            },
            color: before.color,
            edit: TextEdit::new(text),
            marking: true,
            shown_at: None,
            before: Some((index, before)),
        };
        typing.edit.place(typing.index_at(at), false);
        self.typing = Some(typing);
        self.selected = None;
        self.tool = Tool::Text;
        true
    }

    /// Markiert bis zur Maus, solange sie gedrückt ist.
    pub(super) fn text_mouse_moved(
        &mut self,
        at: Point<Pixels>,
        pressed: bool,
        cx: &mut Context<Self>,
    ) {
        let at = self.view.to_image(at);
        if let Some(typing) = self.typing.as_mut().filter(|typing| typing.marking) {
            typing.marking = pressed;
            if pressed {
                let index = typing.index_at(at);
                typing.edit.place(index, true);
                cx.notify();
            }
        }
    }

    pub(super) fn text_mouse_up(&mut self) {
        if let Some(typing) = &mut self.typing {
            typing.marking = false;
        }
    }

    /// Übernimmt die Eingabe als einen Schritt. `false`, wenn sich nichts geändert hat.
    /// Ohne neuen Text bleibt das Werkzeug.
    pub(super) fn finish_typing(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(typing) = self.typing.take() else {
            return false;
        };
        cx.notify();
        let is_blank = typing.edit.text().trim().is_empty();
        if is_blank && typing.before.is_none() {
            return false;
        }
        let mut edits = self.edits.clone();
        let index = typing.index_in(&edits.objects);
        // Inzwischen von außen gelöscht, und nichts getippt: Dann bleibt es weg.
        let is_gone = index.is_none() && typing.is_unchanged();
        let selected = if is_blank || is_gone {
            if let Some(index) = index {
                edits.objects.remove(index);
            }
            None
        } else {
            Some(typing.put_into(&mut edits.objects))
        };
        let changed = self.apply(edits, cx);
        self.selected = selected;
        self.tool = Tool::Select;
        changed
    }

    /// Ändert Farbe oder Schriftgröße des offenen Textes. `false` ohne einen.
    pub(super) fn restyle_typing(
        &mut self,
        color: Option<Color>,
        size: Option<f64>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(typing) = &mut self.typing else {
            return false;
        };
        typing.color = color.unwrap_or(typing.color);
        if let Some(size) = size {
            typing.font.size = size;
            typing.edit.forget_column();
        }
        cx.notify();
        true
    }

    pub(super) fn text_key(
        &mut self,
        TextKey(key): &TextKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Typing { edit, font, .. }) = &mut self.typing else {
            return;
        };
        // Sonst ersetzte Eingefügtes nur die vorläufigen Zeichen.
        edit.unmark();
        match *key {
            Key::Left(extend) => edit.move_left(extend),
            Key::Right(extend) => edit.move_right(extend),
            Key::Up(extend) => edit.move_up(extend, font),
            Key::Down(extend) => edit.move_down(extend, font),
            Key::Go(target, extend) => edit.go(target, extend),
            Key::RemoveTo(target) => edit.remove_to(target),
            Key::Backspace => edit.backspace(),
            Key::Delete => edit.delete(),
            Key::Insert(text) => edit.insert(text),
            Key::SelectAll => edit.select_all(),
            Key::Copy | Key::Cut => {
                if !edit.selection().is_empty() {
                    let text = edit.selected_text().to_string();
                    // Ein Bild, das noch auf das Speichern wartet, käme sonst danach.
                    self.model.update(cx, |model, _| model.next_copy());
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    if *key == Key::Cut {
                        edit.delete();
                    }
                }
            }
            Key::Paste => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    edit.insert(&text);
                }
            }
            Key::Palette => window.show_character_palette(),
            Key::Nothing => {}
        }
        if !matches!(
            key,
            Key::SelectAll | Key::Copy | Key::Palette | Key::Nothing
        ) {
            self.reveal_caret();
        }
        cx.notify();
    }

    /// Schiebt die Ansicht, bis die Einfügemarke zu sehen ist. Nur nach einer Eingabe,
    /// damit absichtliches Scrollen gilt.
    fn reveal_caret(&mut self) {
        if let Some(typing) = &self.typing {
            let caret = typing.caret_at(typing.edit.caret(), &self.view);
            self.view.reveal(caret);
        }
    }

    /// Nach Scrollen, Zoomen oder Tippen steht die Einfügemarke woanders, und eine
    /// offene Akzentauswahl soll ihr folgen.
    pub(super) fn follow_caret(&mut self, window: &mut Window) {
        if let Some(typing) = &mut self.typing {
            let caret = typing.caret_at(typing.edit.caret(), &self.view);
            if typing.shown_at.replace(caret) != Some(caret) {
                window.invalidate_character_coordinates();
            }
        }
    }
}

/// Bereiche zählen in UTF-16 vom Anfang des Textes. Ohne offene Eingabe gibt es
/// nichts zu antworten, macOS fragt manchmal noch nach ihrem Ende.
impl EntityInputHandler for EditorWindow {
    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        self.typing.is_some()
    }

    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let edit = &self.typing.as_ref()?.edit;
        let range = edit.from_utf16(&range);
        *adjusted = Some(edit.to_utf16(&range));
        Some(edit.text()[range].to_string())
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let edit = &self.typing.as_ref()?.edit;
        Some(edit.to_utf16(&(0..edit.text().len())).end)
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let edit = &self.typing.as_ref()?.edit;
        Some(UTF16Selection {
            range: edit.to_utf16(&edit.selection()),
            reversed: edit.is_reversed(),
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Typing { edit, .. }) = &mut self.typing {
            edit.select(edit.from_utf16(&range));
            self.reveal_caret();
            cx.notify();
        }
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let edit = &self.typing.as_ref()?.edit;
        Some(edit.to_utf16(&edit.marked()?))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(Typing { edit, .. }) = &mut self.typing {
            edit.unmark();
            cx.notify();
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Typing { edit, .. }) = &mut self.typing {
            edit.replace(range.map(|range| edit.from_utf16(&range)), text);
            self.reveal_caret();
            cx.notify();
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Typing { edit, .. }) = &mut self.typing {
            edit.mark(range.map(|range| edit.from_utf16(&range)), text, selected);
            self.reveal_caret();
            cx.notify();
        }
    }

    /// Daneben erscheinen Akzentauswahl und Emoji-Palette.
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let typing = self.typing.as_ref()?;
        let range = typing.edit.from_utf16(&range);
        let first = typing.lines(range.clone(), &self.view).into_iter().next();
        Some(first.unwrap_or_else(|| {
            let caret = typing.caret_at(range.start, &self.view);
            Bounds::new(caret.origin, size(px(1.), caret.size.height))
        }))
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        let Some(typing) = &self.typing else {
            return Vec::new();
        };
        typing.lines(typing.edit.from_utf16(&range), &self.view)
    }

    fn character_index_for_point(
        &mut self,
        at: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let typing = self.typing.as_ref()?;
        let index = typing.index_at(self.view.to_image(at));
        Some(typing.edit.to_utf16(&(index..index)).start)
    }
}
