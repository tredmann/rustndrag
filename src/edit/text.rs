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

/// Ein Ziel, das mehrere Zeichen entfernt sein kann.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Der Anfang dieses oder des vorigen Wortes.
    WordStart,
    /// Das Ende dieses oder des nächsten Wortes.
    WordEnd,
    LineStart,
    LineEnd,
    TextStart,
    TextEnd,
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

    /// Bewegt die Einfügemarke zum Ziel. Eine Auswahl verlässt sie ohne `extend` an
    /// der Seite, die ihm näher ist.
    pub fn go(&mut self, target: Target, extend: bool) {
        let from = match target {
            _ if extend => self.caret(),
            Target::WordStart | Target::LineStart | Target::TextStart => self.selection.start,
            Target::WordEnd | Target::LineEnd | Target::TextEnd => self.selection.end,
        };
        self.place(self.find(target, from), extend);
    }

    /// Löscht die Auswahl, ohne eine solche alles bis zum Ziel.
    pub fn remove_to(&mut self, target: Target) {
        if self.selection.is_empty() {
            self.go(target, true);
        }
        self.remove_selection();
    }

    fn find(&self, target: Target, from: usize) -> usize {
        let text = &self.text;
        let words = words(text).filter(|(_, word)| is_word(word));
        match target {
            Target::WordStart => {
                let before = words.take_while(|(start, _)| *start < from).last();
                before.map_or(0, |(start, _)| start)
            }
            Target::WordEnd => words
                .map(|(start, word)| start + word.len())
                .find(|end| *end > from)
                .unwrap_or(text.len()),
            Target::LineStart => text[..from].rfind('\n').map_or(0, |at| at + 1),
            Target::LineEnd => text[from..].find('\n').map_or(text.len(), |at| from + at),
            Target::TextStart => 0,
            Target::TextEnd => text.len(),
        }
    }

    /// Markiert das Wort an dieser Stelle, sonst Leerraum oder Satzzeichen, aber nie
    /// über die Zeile hinaus.
    pub fn select_word(&mut self, index: usize) {
        self.place(index, false);
        let at = self.caret();
        let line = self.find(Target::LineStart, at)..self.find(Target::LineEnd, at);
        let touching = words(&self.text[line.clone()])
            .map(|(start, word)| (line.start + start, word))
            .filter(|(start, word)| (*start..=start + word.len()).contains(&at));
        // Die rechte Hälfte des letzten Buchstabens zählt schon als Stelle dahinter.
        if let Some((start, word)) = touching.max_by_key(|(_, word)| is_word(word)) {
            self.select(start..start + word.len());
        }
    }

    /// ↑ und ↓ setzen neu an, etwa weil die Schrift eine andere Größe hat.
    pub fn forget_column(&mut self) {
        self.column = None;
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

/// Der Text, an allen Wortgrenzen zerlegt, samt dem, was zwischen Wörtern steht.
fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.split_word_bound_indices()
}

/// Buchstaben, Ziffern und Emoji, nicht aber Leerraum und Satzzeichen.
fn is_word(part: &str) -> bool {
    // Symbole beginnen hinter der allgemeinen Zeichensetzung, danach kommt noch die
    // ostasiatische.
    let is_symbol = |c| c >= '\u{2100}' && !('\u{3000}'..='\u{303f}').contains(&c);
    part.chars().any(|c| c.is_alphanumeric() || is_symbol(c))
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

    /// Wohin wiederholte Schritte führen, bis sich nichts mehr bewegt.
    fn stops(text: &str, from: usize, target: Target) -> Vec<usize> {
        let mut edit = with(text, from..from);
        let mut stops = Vec::new();
        loop {
            let before = edit.caret();
            edit.go(target, false);
            if edit.caret() == before {
                return stops;
            }
            stops.push(edit.caret());
        }
    }

    #[test]
    fn words_end_at_spaces_punctuation_and_lines() {
        use Target::{WordEnd, WordStart};
        let cases: [(&str, &[usize], &[usize]); 6] = [
            ("Über größe Maß", &[5, 13, 18], &[14, 6, 0]),
            ("ja, (nein)!  ", &[2, 9, 13], &[5, 0]),
            ("eins\n\nzwei drei", &[4, 10, 15], &[11, 6, 0]),
            ("a 👍🏽👩‍👩‍👧 b", &[1, 10, 28, 30], &[29, 10, 2, 0]),
            ("e\u{301}a 🇩🇪", &[4, 13], &[5, 0]),
            ("… --", &[6], &[0]),
        ];
        for (text, ends, starts) in cases {
            assert_eq!(stops(text, 0, WordEnd), ends, "{text:?}");
            assert_eq!(stops(text, text.len(), WordStart), starts, "{text:?}");
        }
    }

    #[test]
    fn lines_and_text_have_a_start_and_an_end() {
        let text = "äb\ncde\n";
        let cases = [
            (Target::LineStart, 5, 4),
            (Target::LineEnd, 5, 7),
            (Target::LineStart, 4, 4),
            (Target::LineEnd, 3, 3),
            (Target::LineStart, 8, 8),
            (Target::TextStart, 5, 0),
            (Target::TextEnd, 5, 8),
        ];
        for (target, from, to) in cases {
            let mut edit = with(text, from..from);
            edit.go(target, false);
            assert_eq!(edit.selection(), to..to, "{target:?} ab {from}");
            let mut edit = with(text, from..from);
            edit.go(target, true);
            assert_eq!(edit.selection(), from.min(to)..from.max(to));
            assert_eq!(edit.caret(), to);
        }
    }

    #[test]
    fn far_moves_start_at_the_side_of_the_selection_they_go_to() {
        let text = "eins zwei drei vier";
        let mut edit = with(text, 7..12);
        edit.go(Target::WordStart, false);
        assert_eq!(edit.caret(), 5);
        let mut edit = with(text, 7..12);
        edit.go(Target::WordEnd, false);
        assert_eq!(edit.caret(), 14);
        // Mit ⇧ bewegt sich nur das eine Ende.
        edit.select(7..12);
        edit.go(Target::WordStart, true);
        assert_eq!(edit.selection(), 7..10);
    }

    #[test]
    fn deleting_to_a_target_takes_only_the_selection_if_there_is_one() {
        let cases = [
            (Target::WordStart, "schöne 👍", "schöne ", "schne 👍"),
            (Target::WordStart, "rot, ", "", "rt, "),
            (Target::LineStart, "a\nb c", "a\n", "ab c"),
            (Target::LineStart, "a\n", "a\n", "a"),
        ];
        for (target, text, expected, without_selection) in cases {
            let mut edit = TextEdit::new(text);
            edit.remove_to(target);
            assert_eq!(edit.text(), expected, "{text:?}");
            assert_eq!(edit.caret(), expected.len());
            // Das zweite Zeichen, bei „schöne“ das vierte.
            let at = text.find('ö').unwrap_or(1);
            let len = text[at..].chars().next().unwrap().len_utf8();
            let mut edit = with(text, at..at + len);
            edit.remove_to(target);
            assert_eq!(edit.text(), without_selection);
        }
        let mut edit = with("rot, blau", 1..1);
        edit.remove_to(Target::WordEnd);
        edit.remove_to(Target::WordEnd);
        assert_eq!((edit.text(), edit.caret()), ("r", 1));
    }

    #[test]
    fn a_word_is_selected_from_anywhere_in_it() {
        let text = "Grüße, 👩‍👩‍👧!\n\nEnde  x";
        let word = |index| {
            let mut edit = TextEdit::new(text);
            edit.select_word(index);
            edit.selected_text().to_string()
        };
        for index in 0..=7 {
            assert_eq!(word(index), "Grüße", "{index}");
        }
        assert_eq!(word(9), FAMILY);
        let end = text.find('!').unwrap();
        assert_eq!(word(end), FAMILY);
        assert_eq!(word(end + 1), "!", "nie der Zeilenwechsel");
        assert_eq!(word(end + 2), "", "leere Zeile");
        assert_eq!(word(end + 3), "Ende");
        assert_eq!(word(end + 8), "  ");
        assert_eq!(word(text.len()), "x");
        let mut empty = TextEdit::new("");
        empty.select_word(0);
        assert_eq!(empty.selection(), 0..0);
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
