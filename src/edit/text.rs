//! Ein Text beim Tippen: Einfügemarke, Auswahl und vorläufige Zeichen. Gezählt
//! wird in Bytes, macOS zählt in UTF-16.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation as _;

use super::Point;

/// Wo Zeichen stehen, relativ zur linken oberen Ecke des Textes.
pub trait Measure {
    /// Obere Kante der Einfügemarke vor Byte `index`, und ihre Höhe.
    fn caret(&self, text: &str, index: usize) -> (Point, f64);
    fn index_at(&self, text: &str, at: Point) -> usize;
}

#[derive(Debug, Clone)]
pub struct TextEdit {
    text: String,
    /// Leer ist es die Einfügemarke.
    selection: Range<usize>,
    /// Die Einfügemarke steht am Anfang der Auswahl statt am Ende.
    reversed: bool,
    /// Vorläufige Zeichen, etwa ein Akzent, der noch auf seinen Buchstaben wartet.
    marked: Option<Range<usize>>,
    /// Wohin ↑ und ↓ waagerecht zielen, auch über kürzere Zeilen hinweg.
    column: Option<f64>,
}

impl TextEdit {
    /// Die Einfügemarke steht am Ende.
    pub fn new(text: &str) -> TextEdit {
        TextEdit {
            text: text.to_string(),
            selection: text.len()..text.len(),
            reversed: false,
            marked: None,
            column: None,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }

    pub fn is_reversed(&self) -> bool {
        self.reversed
    }

    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    pub fn selected_text(&self) -> &str {
        &self.text[self.selection()]
    }

    /// Das Ende der Auswahl, das sich bewegt.
    pub fn caret(&self) -> usize {
        if self.reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    fn anchor(&self) -> usize {
        if self.reversed {
            self.selection.end
        } else {
            self.selection.start
        }
    }

    /// Ersetzt die vorläufigen Zeichen, sonst die Auswahl.
    pub fn insert(&mut self, text: &str) {
        self.replace(None, text);
    }

    /// Wie `insert`, mit `range` stattdessen diesen Bereich.
    pub fn replace(&mut self, range: Option<Range<usize>>, text: &str) {
        let end = self.exchange(range, text).end;
        // Mit dem Text dahinter kann daraus ein einziges Zeichen geworden sein.
        let end = self.boundaries().find(|at| *at >= end);
        self.place(end.unwrap_or(self.text.len()), false);
    }

    /// Setzt vorläufige Zeichen. `selected` ist die Auswahl darin, in UTF-16.
    pub fn mark(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
    ) {
        let new = self.exchange(range, text);
        let within = match selected {
            Some(selected) => bytes(&self.text[new.clone()], &selected),
            None => new.len()..new.len(),
        };
        self.select(new.start + within.start..new.start + within.end);
        self.marked = (!new.is_empty()).then_some(new);
    }

    /// Tauscht den Text aus und gibt zurück, wo der neue steht.
    fn exchange(&mut self, range: Option<Range<usize>>, text: &str) -> Range<usize> {
        let range = range
            .or(self.marked.take())
            .unwrap_or_else(|| self.selection());
        let text = normalized(text);
        self.text.replace_range(range.clone(), &text);
        range.start..range.start + text.len()
    }

    /// Aus vorläufigen Zeichen werden gewöhnliche.
    pub fn unmark(&mut self) {
        self.marked = None;
    }

    pub fn backspace(&mut self) {
        if self.selection.is_empty() {
            self.selection.start = self.before(self.selection.end);
        }
        self.remove_selection();
    }

    pub fn delete(&mut self) {
        if self.selection.is_empty() {
            self.selection.end = self.after(self.selection.start);
        }
        self.remove_selection();
    }

    fn remove_selection(&mut self) {
        self.unmark();
        self.insert("");
    }

    pub fn move_left(&mut self, extend: bool) {
        let to = if extend || self.selection.is_empty() {
            self.before(self.caret())
        } else {
            self.selection.start
        };
        self.place(to, extend);
    }

    pub fn move_right(&mut self, extend: bool) {
        let to = if extend || self.selection.is_empty() {
            self.after(self.caret())
        } else {
            self.selection.end
        };
        self.place(to, extend);
    }

    /// In der ersten Zeile geht es an den Anfang.
    pub fn move_up(&mut self, extend: bool, measure: &dyn Measure) {
        let from = if extend {
            self.caret()
        } else {
            self.selection.start
        };
        let is_first = !self.text[..from].contains('\n');
        self.change_row(from, -0.5, is_first.then_some(0), extend, measure);
    }

    /// In der letzten Zeile geht es ans Ende.
    pub fn move_down(&mut self, extend: bool, measure: &dyn Measure) {
        let from = if extend {
            self.caret()
        } else {
            self.selection.end
        };
        let is_last = !self.text[from..].contains('\n');
        let end = is_last.then_some(self.text.len());
        self.change_row(from, 1.5, end, extend, measure);
    }

    /// `rows` zählt ab der Oberkante der Zeile, in der `from` liegt.
    fn change_row(
        &mut self,
        from: usize,
        rows: f64,
        end: Option<usize>,
        extend: bool,
        measure: &dyn Measure,
    ) {
        let (at, height) = measure.caret(&self.text, from);
        let x = self.column.unwrap_or(at.x);
        let y = at.y + rows * height;
        let to = end.unwrap_or_else(|| measure.index_at(&self.text, Point { x, y }));
        self.place(to, extend);
        self.column = Some(x);
    }

    /// Setzt die Einfügemarke. Mit `extend` wächst die Auswahl bis dorthin.
    pub fn place(&mut self, index: usize, extend: bool) {
        let to = self.boundaries().take_while(|at| *at <= index).last();
        let to = to.unwrap_or(0);
        let anchor = if extend { self.anchor() } else { to };
        self.select(anchor.min(to)..anchor.max(to));
        self.reversed = to < anchor;
    }

    pub fn select(&mut self, range: Range<usize>) {
        self.unmark();
        self.selection = range;
        self.reversed = false;
        self.column = None;
    }

    pub fn select_all(&mut self) {
        self.select(0..self.text.len());
    }

    /// Die Grenzen ganzer Zeichen, einschließlich Anfang und Ende.
    fn boundaries(&self) -> impl Iterator<Item = usize> {
        let starts = self.text.grapheme_indices(true).map(|(at, _)| at);
        starts.chain([self.text.len()])
    }

    fn before(&self, index: usize) -> usize {
        let before = self.boundaries().take_while(|at| *at < index);
        before.last().unwrap_or(0)
    }

    fn after(&self, index: usize) -> usize {
        let after = self.boundaries().find(|at| *at > index);
        after.unwrap_or(self.text.len())
    }

    pub fn to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        let units = |index: usize| self.text[..index].encode_utf16().count();
        units(range.start)..units(range.end)
    }

    /// Zu große Werte enden am Textende, halbe Zeichen zählen ganz.
    pub fn from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        bytes(&self.text, range)
    }
}

fn bytes(text: &str, utf16: &Range<usize>) -> Range<usize> {
    let (from, to) = (utf16.start.min(utf16.end), utf16.start.max(utf16.end));
    let (mut start, mut end) = (None, None);
    let mut units = 0;
    for (at, c) in text.char_indices() {
        if start.is_none() && units + c.len_utf16() > from {
            start = Some(at);
        }
        if units >= to {
            end = Some(at);
            break;
        }
        units += c.len_utf16();
    }
    let start = start.unwrap_or(text.len());
    // Ohne Länge bleibt es eine Stelle, auch mitten in einem Zeichen.
    let end = if from == to {
        start
    } else {
        end.unwrap_or(text.len())
    };
    start..end
}

/// Jeder Zeilenwechsel wird `\n`, andere Steuerzeichen außer dem Tabulator entfallen.
fn normalized(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .map(|c| match c {
            '\r' | '\u{85}' | '\u{2028}' | '\u{2029}' => '\n',
            c => c,
        })
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAMILY: &str = "👩‍👩‍👧";

    /// Ein „i“ ist 1 breit, alles andere 2, jede Zeile 10 hoch.
    struct Fixed;

    impl Fixed {
        fn width(text: &str) -> f64 {
            text.graphemes(true)
                .map(|g| if g == "i" { 1. } else { 2. })
                .sum()
        }
    }

    impl Measure for Fixed {
        fn caret(&self, text: &str, index: usize) -> (Point, f64) {
            let start = text[..index].rfind('\n').map_or(0, |at| at + 1);
            let row = text[..index].matches('\n').count();
            let (x, y) = (Fixed::width(&text[start..index]), row as f64 * 10.);
            (Point { x, y }, 10.)
        }

        fn index_at(&self, text: &str, at: Point) -> usize {
            let row = (at.y / 10.) as usize;
            let start: usize = text.split('\n').take(row).map(|line| line.len() + 1).sum();
            let line = text[start..].split('\n').next().unwrap();
            let ends = line.grapheme_indices(true).map(|(at, g)| at + g.len());
            let near = |end: &usize| (Fixed::width(&line[..*end]) - at.x).abs();
            let nearest = std::iter::once(0).chain(ends);
            start + nearest.min_by(|a, b| near(a).total_cmp(&near(b))).unwrap()
        }
    }

    fn with(text: &str, selection: Range<usize>) -> TextEdit {
        let mut edit = TextEdit::new(text);
        edit.select(selection);
        edit
    }

    #[test]
    fn typing_goes_to_the_caret_and_replaces_the_selection() {
        let mut edit = TextEdit::new("");
        for c in ["S", "ä", "g", "e"] {
            edit.insert(c);
        }
        assert_eq!((edit.text(), edit.caret()), ("Säge", 5));
        edit.select(1..3);
        assert_eq!(edit.selected_text(), "ä");
        edit.insert("ie");
        assert_eq!((edit.text(), edit.selection()), ("Siege", 3..3));
        edit.replace(Some(0..1), "L");
        assert_eq!((edit.text(), edit.selection()), ("Liege", 1..1));
    }

    #[test]
    fn whole_characters_are_passed_and_deleted() {
        let accent = "e\u{301}";
        for whole in ["ä", accent, FAMILY, "🇩🇪", "👍🏽", "\n", "\t"] {
            let text = format!("a{whole}b");
            let (from, to) = (1, 1 + whole.len());
            let mut edit = with(&text, 1..1);
            edit.move_right(false);
            assert_eq!(edit.selection(), to..to, "{whole:?}");
            edit.move_left(false);
            assert_eq!(edit.selection(), from..from, "{whole:?}");
            edit.move_right(true);
            assert_eq!(edit.selected_text(), whole);
            edit.place(to, false);
            edit.backspace();
            assert_eq!((edit.text(), edit.selection()), ("ab", 1..1), "{whole:?}");
            let mut edit = with(&text, 1..1);
            edit.delete();
            assert_eq!((edit.text(), edit.selection()), ("ab", 1..1), "{whole:?}");
        }
    }

    #[test]
    fn deleting_takes_the_selection_and_stops_at_both_ends() {
        for delete in [TextEdit::backspace, TextEdit::delete] {
            let mut edit = with("Käse", 1..3);
            delete(&mut edit);
            assert_eq!((edit.text(), edit.selection()), ("Kse", 1..1));
        }
        let mut edit = with("ab", 0..0);
        edit.backspace();
        edit.move_left(false);
        assert_eq!((edit.text(), edit.caret()), ("ab", 0));
        edit.place(99, false);
        edit.delete();
        edit.move_right(false);
        assert_eq!((edit.text(), edit.caret()), ("ab", 2));
    }

    #[test]
    fn arrow_keys_collapse_or_grow_the_selection() {
        let mut edit = with("abcd", 1..3);
        edit.move_left(false);
        assert_eq!(edit.selection(), 1..1);
        let mut edit = with("abcd", 1..3);
        edit.move_right(false);
        assert_eq!(edit.selection(), 3..3);

        edit.move_left(true);
        edit.move_left(true);
        assert_eq!((edit.selection(), edit.is_reversed()), (1..3, true));
        assert_eq!(edit.caret(), 1);
        for _ in 0..3 {
            edit.move_right(true);
        }
        assert_eq!((edit.selection(), edit.is_reversed()), (3..4, false));
        edit.select_all();
        assert_eq!(edit.selected_text(), "abcd");
    }

    #[test]
    fn up_and_down_keep_their_place_across_shorter_lines() {
        // Die zweite Zeile ist schmaler, die dritte aus schmalen Zeichen.
        let text = "abcd\nä\niiiiiiii";
        let mut edit = with(text, 3..3);
        edit.move_down(false, &Fixed);
        assert_eq!(edit.caret(), 7, "Ende der kurzen Zeile");
        edit.move_down(false, &Fixed);
        assert_eq!(edit.caret(), 8 + 6);
        edit.move_up(false, &Fixed);
        edit.move_up(false, &Fixed);
        assert_eq!(edit.caret(), 3);
        // Jede andere Bewegung setzt neu an.
        edit.move_down(false, &Fixed);
        edit.move_left(false);
        edit.move_up(false, &Fixed);
        assert_eq!(edit.caret(), 0);

        edit.place(2, false);
        edit.move_up(false, &Fixed);
        assert_eq!(edit.caret(), 0, "darüber ist nichts");
        edit.place(10, false);
        edit.move_down(true, &Fixed);
        assert_eq!(edit.selection(), 10..text.len());
        edit.move_up(true, &Fixed);
        assert_eq!((edit.caret(), edit.is_reversed()), (7, true));
    }

    #[test]
    fn up_and_down_leave_a_selection_at_its_side() {
        let mut edit = with("ab\ncd\nef", 4..5);
        edit.move_up(false, &Fixed);
        assert_eq!(edit.selection(), 1..1);
        let mut edit = with("ab\ncd\nef", 3..4);
        edit.move_down(false, &Fixed);
        assert_eq!(edit.selection(), 7..7);
    }

    #[test]
    fn dead_key_shows_the_accent_until_the_letter_comes() {
        let mut edit = with("Caf!", 3..3);
        edit.mark(None, "´", Some(1..1));
        assert_eq!((edit.text(), edit.marked()), ("Caf´!", Some(3..5)));
        assert_eq!(edit.selection(), 5..5);
        edit.insert("é");
        assert_eq!((edit.text(), edit.marked()), ("Café!", None));
        assert_eq!(edit.selection(), 5..5);
    }

    #[test]
    fn marked_text_can_change_end_and_be_cancelled() {
        let mut edit = with("ab", 0..1);
        edit.mark(None, "に", None);
        edit.mark(None, "👍日本", Some(2..3));
        assert_eq!((edit.text(), edit.marked()), ("👍日本b", Some(0..10)));
        assert_eq!(edit.selected_text(), "日", "in UTF-16 gezählt");
        edit.unmark();
        assert_eq!((edit.text(), edit.marked()), ("👍日本b", None));

        let mut edit = with("ab", 1..1);
        edit.mark(None, "´", None);
        edit.mark(None, "", None);
        assert_eq!((edit.text(), edit.marked()), ("ab", None));
        assert_eq!(edit.selection(), 1..1);

        // Eigene Bewegungen beenden sie, der Text bleibt.
        edit.mark(None, "´", None);
        edit.move_left(false);
        edit.insert("x");
        assert_eq!(edit.text(), "ax´b");
    }

    /// Gehaltenes „e“: macOS nennt den Bereich, den das gewählte Zeichen ersetzt.
    #[test]
    fn accent_popup_replaces_the_letter_before_the_caret() {
        let mut edit = TextEdit::new("👍 Cafe");
        let range = edit.from_utf16(&(6..7));
        edit.replace(Some(range), "é");
        assert_eq!(edit.text(), "👍 Café");
        assert_eq!(edit.caret(), edit.text().len());
    }

    #[test]
    fn utf16_ranges_convert_both_ways() {
        let text = format!("ä👍\n{FAMILY}e\u{301}");
        let edit = TextEdit::new(&text);
        for (index, _) in text.char_indices().chain([(text.len(), ' ')]) {
            let units = text[..index].encode_utf16().count();
            assert_eq!(edit.to_utf16(&(0..index)), 0..units);
            assert_eq!(edit.from_utf16(&(units..units)), index..index);
        }
        assert_eq!(edit.from_utf16(&(2..3)), 2..6, "halbes Emoji");
        assert_eq!(edit.from_utf16(&(2..2)), 2..2);
        let end = text.len();
        assert_eq!(edit.from_utf16(&(500..usize::MAX)), end..end);
        #[expect(clippy::reversed_empty_ranges)]
        let reversed = 3..1;
        assert_eq!(edit.from_utf16(&reversed), 2..6);
    }

    #[test]
    fn inserted_text_has_one_kind_of_line_break_and_no_control_characters() {
        let mut edit = TextEdit::new("");
        edit.insert("a\r\nb\rc\u{2028}d\u{2029}e\u{85}f\n\ng\th\u{0}\u{b}\u{1b}\u{7f}i");
        assert_eq!(edit.text(), "a\nb\nc\nd\ne\nf\n\ng\thi");
        assert_eq!(edit.caret(), edit.text().len());
        edit.mark(None, "x\r\ny\u{7}", None);
        assert!(edit.text().ends_with("ix\ny"));
        assert_eq!(edit.selection(), edit.text().len()..edit.text().len());
    }

    /// Die Marke steht nie mitten in einem Zeichen.
    #[test]
    fn caret_never_lands_inside_a_character() {
        let text = format!("{FAMILY}b");
        let mut edit = TextEdit::new(&text);
        for index in 0..FAMILY.len() {
            edit.place(index, false);
            assert_eq!(edit.caret(), 0);
        }
        // Zusammen mit dem Rest dahinter wird daraus ein Zeichen.
        let mut edit = with("\u{200d}👧", 0..0);
        edit.insert("👩");
        assert_eq!(edit.caret(), edit.text().len());
    }
}
