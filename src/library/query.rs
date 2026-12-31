use unicode_normalization::UnicodeNormalization;

use super::entry::Entry;

/// Kleinschreibung und NFC, damit zerlegte und zusammengesetzte Umlaute gleich suchen.
fn normalize(text: &str) -> String {
    text.to_lowercase().nfc().collect()
}

/// Die durchsuchbaren Felder eines Eintrags, schon normalisiert. Das ist der
/// teure Teil der Suche und bleibt gleich, solange sich der Eintrag nicht ändert.
pub struct SearchText(Vec<String>);

impl SearchText {
    pub fn new(entry: &Entry) -> SearchText {
        let fields = [
            Some(entry.meta.name.as_str()),
            entry.meta.app_name.as_deref(),
            entry.meta.window_title.as_deref(),
        ];
        SearchText(fields.into_iter().flatten().map(normalize).collect())
    }

    fn contains(&self, word: &str) -> bool {
        self.0.iter().any(|field| field.contains(word))
    }
}

/// Indizes der passenden Einträge, neueste zuerst; bei gleicher Aufnahmezeit
/// entscheidet die Id absteigend. Jedes Wort der Suche muss in Name,
/// App-Name oder Fenstertitel vorkommen (verschiedene Wörter dürfen in
/// verschiedenen Feldern stehen). Eine leere Suche liefert alle Einträge.
pub fn filter_sorted(entries: &[Entry], query: &str) -> Vec<usize> {
    let texts: Vec<SearchText> = entries.iter().map(SearchText::new).collect();
    filter_sorted_with(entries, &texts, query)
}

/// Wie `filter_sorted`, mit vorbereitetem Suchtext: `texts[i]` gehört zu `entries[i]`.
pub fn filter_sorted_with(entries: &[Entry], texts: &[SearchText], query: &str) -> Vec<usize> {
    debug_assert_eq!(entries.len(), texts.len());
    let query = normalize(query);
    let words: Vec<&str> = query.split_whitespace().collect();

    let mut hits: Vec<usize> = texts
        .iter()
        .enumerate()
        .filter(|(_, text)| words.iter().all(|word| text.contains(word)))
        .map(|(index, _)| index)
        .collect();

    hits.sort_by(|&a, &b| {
        let (a, b) = (&entries[a], &entries[b]);
        b.meta
            .captured_at
            .cmp(&a.meta.captured_at)
            .then_with(|| b.id.cmp(&a.id))
    });
    hits
}

/// Der nächste freie Name `<prefix><Nummer>`. Berücksichtigt nur Namen, die
/// genau aus dem Präfix und ASCII-Ziffern bestehen. `digits` ist die Mindestbreite.
pub fn next_name(entries: &[Entry], prefix: &str, digits: usize) -> String {
    let highest = entries
        .iter()
        .filter_map(|entry| entry.meta.name.strip_prefix(prefix))
        .filter(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
        // Zu große Zahlen passen nicht in u64 und werden übergangen.
        .filter_map(|rest| rest.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    let next = highest.saturating_add(1);
    format!("{prefix}{next:0digits$}")
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use chrono::{DateTime, Local, TimeZone};
    use serde_json::Map;

    use super::*;
    use crate::library::{CaptureMode, Meta, Stamp};

    fn at(secs: i64) -> DateTime<Local> {
        Local.timestamp_opt(1_700_000_000 + secs, 0).unwrap()
    }

    fn entry(id: &str, name: &str, app: Option<&str>, title: Option<&str>, secs: i64) -> Entry {
        Entry {
            id: id.to_string(),
            dir: PathBuf::from(id),
            meta: Meta {
                version: 1,
                name: name.to_string(),
                captured_at: at(secs),
                mode: CaptureMode::Region,
                app_name: app.map(str::to_string),
                window_title: title.map(str::to_string),
                width: 10,
                height: 10,
                scale: 2.0,
                extra: Map::new(),
            },
            file_size: 1,
            edits: None,
            stamp: Stamp {
                len: 1,
                modified_ns: 0,
            },
        }
    }

    fn named(name: &str) -> Entry {
        entry(name, name, None, None, 0)
    }

    #[test]
    fn search_matches_name_app_and_title() {
        let entries = vec![
            entry("a", "eins", Some("Google Chrome"), None, 1),
            entry("b", "zwei", Some("Preview"), Some("Rechnungen"), 2),
            entry("c", "drei", Some("Notes"), None, 3),
        ];
        assert_eq!(filter_sorted(&entries, "chrome"), vec![0]);
        assert_eq!(filter_sorted(&entries, "CHROME"), vec![0]);
        assert_eq!(filter_sorted(&entries, "rechn"), vec![1]);
        assert_eq!(filter_sorted(&entries, "drei"), vec![2]);
    }

    #[test]
    fn all_words_must_match() {
        let entries = vec![
            entry("a", "x", Some("Google Chrome"), Some("Rechnungen"), 1),
            entry("b", "y", Some("Google Chrome"), Some("Karte"), 2),
            entry("c", "z", Some("Preview"), Some("Rechnungen"), 3),
        ];
        assert_eq!(filter_sorted(&entries, "chrome rechn"), vec![0]);
        assert_eq!(filter_sorted(&entries, "  chrome   rechn "), vec![0]);
    }

    #[test]
    fn umlauts_match_decomposed_text() {
        let entries = vec![entry("a", "x", None, Some("U\u{308}bersicht"), 1)];
        assert_eq!(filter_sorted(&entries, "übersicht"), vec![0]);
        // Auch umgekehrt: zerlegte Suche, zusammengesetzter Titel.
        let entries = vec![entry("a", "x", None, Some("Übersicht"), 1)];
        assert_eq!(filter_sorted(&entries, "u\u{308}bersicht"), vec![0]);
    }

    #[test]
    fn empty_query_returns_all_newest_first() {
        let entries = vec![
            entry("a", "a", None, None, 10),
            entry("b", "b", None, None, 30),
            entry("c", "c", None, None, 20),
        ];
        assert_eq!(filter_sorted(&entries, ""), vec![1, 2, 0]);
        assert_eq!(filter_sorted(&entries, "  \t "), vec![1, 2, 0]);

        // Bei gleicher Aufnahmezeit entscheidet die Id absteigend.
        let tied = vec![
            entry("a", "a", None, None, 5),
            entry("c", "c", None, None, 5),
            entry("b", "b", None, None, 5),
        ];
        assert_eq!(filter_sorted(&tied, ""), vec![1, 2, 0]);
    }

    #[test]
    fn prepared_text_finds_the_same_entries() {
        let entries = vec![
            entry("a", "Übersicht", Some("Google Chrome"), None, 1),
            entry("b", "zwei", None, Some("U\u{308}bersicht"), 3),
            entry("c", "drei", Some("Vorschau"), Some("Chrome"), 2),
        ];
        let texts: Vec<SearchText> = entries.iter().map(SearchText::new).collect();
        let expected = [
            ("", vec![1, 2, 0]),
            ("übersicht", vec![1, 0]),
            ("CHROME", vec![2, 0]),
        ];
        for (query, hits) in expected {
            assert_eq!(filter_sorted_with(&entries, &texts, query), hits);
            assert_eq!(filter_sorted(&entries, query), hits);
        }
    }

    #[test]
    fn next_name_continues_highest() {
        let entries = vec![
            named("screenshot_2"),
            named("screenshot_9"),
            named("Rechnung"),
        ];
        assert_eq!(next_name(&entries, "screenshot_", 1), "screenshot_10");
        assert_eq!(next_name(&[], "screenshot_", 1), "screenshot_1");
        assert_eq!(next_name(&[], "screenshot_", 3), "screenshot_001");
    }

    #[test]
    fn next_name_survives_oversized_number() {
        let entries = vec![
            named("screenshot_99999999999999999999999999"),
            named("screenshot_4"),
        ];
        assert_eq!(next_name(&entries, "screenshot_", 1), "screenshot_5");
    }
}
