//! Einträge, Suche und Auswahl der Library, unabhängig von Fenstern.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{AppContext as _, Context, EventEmitter, SharedString, Task};

use super::strings;
use crate::library::{Entry, LoadResult, SearchText, Store, StoreError, filter_sorted_with};

type DeleteEntry = Arc<dyn Fn(&Entry) -> Result<(), StoreError> + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryEvent {
    /// Der zuletzt ausgewählte Eintrag soll sichtbar sein.
    Reveal,
    /// Die Anzeige beginnt wieder oben.
    QueryChanged,
    /// Ein Name wurde nicht geschrieben, es gilt weiter der alte.
    RenameFailed,
}

pub struct LibraryModel {
    /// `None`, wenn sich die Library nicht öffnen ließ. Dann gibt es keine Einträge.
    store: Option<Store>,
    delete: Option<DeleteEntry>,
    entries: Vec<Entry>,
    /// Suchtext zu jedem Eintrag, damit Tippen auch bei 5.000 Einträgen flüssig ist.
    texts: Vec<SearchText>,
    query: String,
    /// Indizes in `entries`, gefiltert und in Anzeigereihenfolge.
    visible: Vec<usize>,
    /// Ids; enthält nur sichtbare Einträge.
    selected: HashSet<String>,
    /// Zuletzt ausgewählter Eintrag, Ausgangspunkt der Pfeiltasten.
    cursor: Option<String>,
    broken: Vec<(PathBuf, String)>,
    errors: Vec<SharedString>,
    loading: bool,
    /// Einträge, deren Löschen noch läuft.
    deleting: HashSet<String>,
    /// Während des Ladens gelöscht. Das Ergebnis des Ladens kann sie noch enthalten.
    deleted_while_loading: HashSet<String>,
    permission_missing: bool,
    /// Letzter Schreibvorgang. Jeder weitere wartet auf ihn, damit sich zwei
    /// Änderungen am selben Eintrag nicht überholen.
    disk: Task<()>,
}

impl EventEmitter<LibraryEvent> for LibraryModel {}

impl LibraryModel {
    /// Leer und im Zustand „lädt“, bis `loaded` oder `load_failed` folgt.
    pub fn new(store: Option<Store>) -> LibraryModel {
        let trash = store.clone();
        LibraryModel {
            delete: trash.map(|store| Arc::new(move |entry: &Entry| store.delete(entry)) as _),
            store,
            entries: Vec::new(),
            texts: Vec::new(),
            query: String::new(),
            visible: Vec::new(),
            selected: HashSet::new(),
            cursor: None,
            broken: Vec::new(),
            errors: Vec::new(),
            loading: true,
            deleting: HashSet::new(),
            deleted_while_loading: HashSet::new(),
            permission_missing: false,
            disk: Task::ready(()),
        }
    }

    /// Ersetzt das Verschieben in den Papierkorb, für Tests.
    pub fn set_delete(
        &mut self,
        delete: impl Fn(&Entry) -> Result<(), StoreError> + Send + Sync + 'static,
    ) {
        self.delete = Some(Arc::new(delete));
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn visible(&self) -> &[usize] {
        &self.visible
    }

    /// Der Eintrag an Position `position` der Anzeige.
    pub fn visible_entry(&self, position: usize) -> Option<&Entry> {
        self.visible
            .get(position)
            .map(|&index| &self.entries[index])
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn broken(&self) -> &[(PathBuf, String)] {
        &self.broken
    }

    pub fn errors(&self) -> &[SharedString] {
        &self.errors
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    /// Die ausgewählten Einträge in Anzeigereihenfolge.
    pub fn selected(&self) -> Vec<&Entry> {
        self.visible
            .iter()
            .map(|&index| &self.entries[index])
            .filter(|entry| self.selected.contains(&entry.id))
            .collect()
    }

    pub fn is_selected(&self, id: &str) -> bool {
        self.selected.contains(id)
    }

    /// Position des zuletzt ausgewählten Eintrags in der Anzeige.
    pub fn cursor_position(&self) -> Option<usize> {
        let id = self.cursor.as_ref()?;
        self.visible
            .iter()
            .position(|&index| self.entries[index].id == *id)
    }

    pub fn begin_loading(&mut self, cx: &mut Context<Self>) {
        self.loading = true;
        cx.notify();
    }

    /// Übernimmt den Stand der Platte. Bekannte Einträge gewinnen, denn sie können
    /// seit dem Lesen dazugekommen oder umbenannt worden sein.
    pub fn loaded(&mut self, loaded: LoadResult, cx: &mut Context<Self>) {
        self.loading = false;
        let deleted = std::mem::take(&mut self.deleted_while_loading);
        let known: HashSet<String> = self.entries.iter().map(|e| e.id.clone()).collect();
        self.entries.extend(
            loaded
                .entries
                .into_iter()
                .filter(|entry| !known.contains(&entry.id) && !deleted.contains(&entry.id)),
        );
        self.broken = loaded.broken;
        self.entries_changed(cx);
    }

    pub fn load_failed(&mut self, err: &StoreError, cx: &mut Context<Self>) {
        self.loading = false;
        self.deleted_while_loading.clear();
        self.report(strings::load_failed(err), cx);
    }

    pub fn set_query(&mut self, query: String, cx: &mut Context<Self>) {
        if self.query != query {
            self.query = query;
            self.refresh(cx);
            cx.emit(LibraryEvent::QueryChanged);
        }
    }

    /// Wählt nur `id` aus. Mit `extend` kommt der Eintrag zur Auswahl hinzu oder
    /// fällt aus ihr heraus.
    pub fn select(&mut self, id: &str, extend: bool, cx: &mut Context<Self>) {
        let shown = self.visible.iter().any(|&i| self.entries[i].id == id);
        if !shown {
            return;
        }
        if extend && self.selected.remove(id) {
            cx.notify();
            return;
        }
        if !extend {
            self.selected.clear();
        }
        self.selected.insert(id.to_string());
        self.cursor = Some(id.to_string());
        cx.notify();
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.selected = self
            .visible
            .iter()
            .map(|&index| self.entries[index].id.clone())
            .collect();
        cx.notify();
    }

    /// Bewegt die Auswahl im Raster mit `columns` Spalten. Ohne Ausgangspunkt
    /// wird der erste Eintrag ausgewählt.
    pub fn move_selection(&mut self, direction: Direction, columns: usize, cx: &mut Context<Self>) {
        let Some(last) = self.visible.len().checked_sub(1) else {
            return;
        };
        let columns = columns.max(1);
        let target = match self.cursor_position() {
            None => 0,
            Some(at) => match direction {
                Direction::Left => at.saturating_sub(1),
                Direction::Right => (at + 1).min(last),
                Direction::Up => at.checked_sub(columns).unwrap_or(at),
                // Ist die letzte Zeile kürzer, endet der Schritt auf ihrem letzten Bild.
                Direction::Down if at / columns < last / columns => (at + columns).min(last),
                Direction::Down => at,
            },
        };
        self.select_position(target, cx);
    }

    /// Nimmt eine neue Aufnahme auf: allein ausgewählt und sichtbar, notfalls
    /// wird dafür die Suche geleert.
    pub fn added(&mut self, entry: Entry, cx: &mut Context<Self>) {
        let id = entry.id.clone();
        self.entries.push(entry);
        self.entries_changed(cx);
        if !self.visible.iter().any(|&i| self.entries[i].id == id) {
            self.set_query(String::new(), cx);
        }
        self.select(&id, false, cx);
        cx.emit(LibraryEvent::Reveal);
    }

    /// Benennt den einen ausgewählten Eintrag um; bei keinem oder mehreren
    /// passiert nichts. Zum Ergebnis siehe `rename`.
    pub fn rename_selected(
        &mut self,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), StoreError> {
        let id = match self.selected()[..] {
            [entry] => entry.id.clone(),
            _ => return Ok(()),
        };
        self.rename(&id, name, cx)
    }

    /// Ein ungültiger Name ergibt sofort `Err`. Geschrieben wird im Hintergrund;
    /// ein Fehler dabei erscheint in `errors`. Der neue Name gilt erst, wenn er
    /// auf der Platte steht.
    pub(super) fn rename(
        &mut self,
        id: &str,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), StoreError> {
        if name.trim().is_empty() {
            return Err(StoreError::EmptyName);
        }
        let entry = self.entries.iter().find(|entry| entry.id == id);
        let (Some(store), Some(entry)) = (self.store.clone(), entry) else {
            return Ok(());
        };
        let mut entry = entry.clone();
        let name = name.to_string();
        self.on_disk(
            cx,
            move || store.rename(&mut entry, &name).map(|()| entry),
            |this, result, cx| match result {
                Ok(renamed) => {
                    if let Some(entry) = this.entries.iter_mut().find(|e| e.id == renamed.id) {
                        *entry = renamed;
                    }
                    this.entries_changed(cx);
                }
                Err(err) => {
                    this.report(strings::rename_failed(&err), cx);
                    cx.emit(LibraryEvent::RenameFailed);
                }
            },
        );
        Ok(())
    }

    /// Legt die ausgewählten Einträge im Hintergrund in den Papierkorb. Das
    /// Ergebnis `Ok` heißt nur, dass der Auftrag angenommen ist: Was sich nicht
    /// löschen lässt, bleibt sichtbar und steht mit Ursache in `errors`.
    pub fn delete_selected(&mut self, cx: &mut Context<Self>) -> Result<(), StoreError> {
        let Some(delete) = self.delete.clone() else {
            return Ok(());
        };
        let targets: Vec<Entry> = self
            .selected()
            .into_iter()
            .filter(|entry| !self.deleting.contains(&entry.id))
            .cloned()
            .collect();
        if targets.is_empty() {
            return Ok(());
        }
        self.deleting.extend(targets.iter().map(|e| e.id.clone()));
        self.on_disk(
            cx,
            move || {
                let delete = |entry: Entry| {
                    let result = delete(&entry);
                    (entry, result)
                };
                targets.into_iter().map(delete).collect::<Vec<_>>()
            },
            Self::deletion_ended,
        );
        Ok(())
    }

    fn deletion_ended(
        &mut self,
        results: Vec<(Entry, Result<(), StoreError>)>,
        cx: &mut Context<Self>,
    ) {
        let mut gone = HashSet::new();
        for (entry, result) in results {
            self.deleting.remove(&entry.id);
            match result {
                Ok(()) => {
                    gone.insert(entry.id);
                }
                Err(err) => self.report(strings::delete_failed(&entry.meta.name, &err), cx),
            }
        }
        if self.loading {
            self.deleted_while_loading.extend(gone.iter().cloned());
        }
        let first_gone = self
            .visible
            .iter()
            .position(|&index| gone.contains(&self.entries[index].id));
        let selection_affected = self.selected.iter().any(|id| gone.contains(id));
        self.entries.retain(|entry| !gone.contains(&entry.id));
        self.entries_changed(cx);
        // Der Nachbar rückt an die Stelle des ersten gelöschten Eintrags.
        if selection_affected
            && let Some(position) = first_gone
            && let Some(last) = self.visible.len().checked_sub(1)
        {
            self.select_position(position.min(last), cx);
        }
    }

    pub fn report(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.errors.push(message.into());
        cx.notify();
    }

    pub fn clear_errors(&mut self, cx: &mut Context<Self>) {
        self.errors.clear();
        cx.notify();
    }

    pub(super) fn report_missing_permission(&mut self, cx: &mut Context<Self>) {
        self.permission_missing = true;
        cx.notify();
    }

    /// Ob der Hinweis auf die fehlende Berechtigung noch zu zeigen ist.
    pub(super) fn take_missing_permission(&mut self) -> bool {
        std::mem::take(&mut self.permission_missing)
    }

    fn select_position(&mut self, position: usize, cx: &mut Context<Self>) {
        if let Some(entry) = self.visible_entry(position) {
            let id = entry.id.clone();
            self.select(&id, false, cx);
            cx.emit(LibraryEvent::Reveal);
        }
    }

    /// Nach jeder Änderung an `entries` aufzurufen.
    fn entries_changed(&mut self, cx: &mut Context<Self>) {
        self.texts = self.entries.iter().map(SearchText::new).collect();
        self.refresh(cx);
    }

    /// Filtert neu und verwirft die Auswahl ausgeblendeter Einträge.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.visible = filter_sorted_with(&self.entries, &self.texts, &self.query);
        let shown: HashSet<&str> = self
            .visible
            .iter()
            .map(|&index| self.entries[index].id.as_str())
            .collect();
        self.selected.retain(|id| shown.contains(id.as_str()));
        self.cursor.take_if(|id| !shown.contains(id.as_str()));
        cx.notify();
    }

    fn on_disk<R: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> R + Send + 'static,
        done: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static,
    ) {
        let previous = std::mem::replace(&mut self.disk, Task::ready(()));
        self.disk = cx.spawn(async move |this, cx| {
            previous.await;
            let result = cx.background_spawn(async move { work() }).await;
            // Scheitert nur, wenn das Model nicht mehr existiert.
            this.update(cx, |this, cx| done(this, result, cx)).ok();
        });
    }
}
