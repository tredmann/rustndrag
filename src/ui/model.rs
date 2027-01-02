//! Einträge, Suche und Auswahl der Library, unabhängig von Fenstern.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Weak;
use std::sync::Arc;
use std::time::Duration;

use futures::channel::oneshot;
use gpui::{AppContext as _, Context, EventEmitter, SharedString, Task};

use self::edits::EditSaves;
use super::handout::Preparations;
use super::jobs::{Job, JobGuard, Jobs};
use super::strings;
use crate::library::{
    BrokenReason, Entry, LoadResult, SearchText, Store, StoreError, filter_sorted_with,
};
use crate::{output, thumbs};

mod edits;

type DeleteEntry = Arc<dyn Fn(&Entry) -> Result<(), StoreError> + Send + Sync>;

/// So oft wird nachgesehen, ob ein Ziehen vorbei ist.
const DRAG_POLL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// Eine gelöschte Aufnahme, die in der Anzeige war.
#[derive(Debug, Clone, PartialEq)]
pub struct Gone {
    pub entry: Entry,
    /// Ihre Stelle in der Anzeige vor dem Löschen.
    pub position: usize,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LibraryEvent {
    /// Der zuletzt ausgewählte Eintrag soll sichtbar sein.
    Reveal,
    /// Die Anzeige beginnt wieder oben.
    QueryChanged,
    /// Ein Name wurde nicht geschrieben, es gilt weiter der alte.
    RenameFailed,
    /// Die Bearbeitung des Eintrags mit dieser Id ist gespeichert, gescheitert oder
    /// verworfen.
    EditsChanged(String),
    /// Der Zuschnitt des Eintrags mit dieser Id passte nicht mehr zum Original. Steht
    /// auch in `errors`.
    CropDropped(String),
    /// Diese Aufnahmen sind gelöscht, aufsteigend nach ihrer Stelle. Kommt an, bevor
    /// Beobachter vom neuen Stand erfahren.
    Deleted(Vec<Gone>),
}

pub struct LibraryModel {
    /// `None`, wenn sich die Library nicht öffnen ließ. Dann gibt es keine Einträge.
    store: Option<Store>,
    delete: Option<DeleteEntry>,
    /// Wo Kopien gelöschter Einträge aufzuräumen sind.
    cache: Option<PathBuf>,
    /// Ids des letzten Ziehens. Es läuft, solange sein Wert noch existiert.
    dragged: (Weak<()>, HashSet<String>),
    /// Ids, deren Ziehdatei seit dem Start an eine andere App ging. Die liest sie
    /// vielleicht noch, deshalb bleibt sie bis zum nächsten Start liegen.
    handed_out: HashSet<String>,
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
    broken: Vec<(PathBuf, BrokenReason)>,
    errors: Vec<SharedString>,
    loading: bool,
    /// Einträge, deren Löschen noch läuft.
    deleting: HashSet<String>,
    /// Während des Ladens gelöscht. Das Ergebnis des Ladens kann sie noch enthalten.
    deleted_while_loading: HashSet<String>,
    /// Speichern der Bearbeitung je Eintrag, seit dem Start.
    saves: HashMap<String, EditSaves>,
    /// Siehe `edits_revision`.
    edits_revision: u64,
    permission_missing: bool,
    /// Nummer des letzten Kopierens, egal aus welchem Fenster.
    copies: u64,
    preparations: Arc<Preparations>,
    jobs: Jobs,
    /// Ende des letzten Schreibvorgangs. Jeder weitere wartet darauf, damit sich
    /// zwei Änderungen am selben Eintrag nicht überholen.
    written: Option<oneshot::Receiver<()>>,
    /// Übernimmt das Ergebnis des letzten Schreibvorgangs, ebenfalls der Reihe nach.
    applying: Task<()>,
}

impl EventEmitter<LibraryEvent> for LibraryModel {}

impl LibraryModel {
    /// Leer und im Zustand „lädt“, bis `loaded` oder `load_failed` folgt.
    pub fn new(store: Option<Store>) -> LibraryModel {
        let trash = store.clone();
        LibraryModel {
            delete: trash.map(|store| Arc::new(move |entry: &Entry| store.delete(entry)) as _),
            store,
            cache: None,
            dragged: Default::default(),
            handed_out: HashSet::new(),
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
            saves: HashMap::new(),
            edits_revision: 0,
            permission_missing: false,
            copies: 0,
            preparations: Arc::default(),
            jobs: Jobs::default(),
            written: None,
            applying: Task::ready(()),
        }
    }

    /// Ersetzt das Verschieben in den Papierkorb, für Tests.
    pub fn set_delete(
        &mut self,
        delete: impl Fn(&Entry) -> Result<(), StoreError> + Send + Sync + 'static,
    ) {
        self.delete = Some(Arc::new(delete));
    }

    /// Räumt ab jetzt nach dem Löschen auch die Kopien in `cache` weg.
    pub(super) fn set_cache(&mut self, cache: PathBuf) {
        self.cache = Some(cache);
    }

    /// Merkt sich, was gezogen wird. `drag` lebt so lange wie das Ziehen.
    pub(super) fn set_dragged(&mut self, drag: Weak<()>, ids: HashSet<String>) {
        self.dragged = (drag, ids);
    }

    /// Die Dateien des laufenden Ziehens gehen an eine andere App.
    pub(super) fn dragged_out(&mut self) {
        self.handed_out.extend(self.dragged.1.iter().cloned());
    }

    /// Ob eine andere App die Ziehdatei dieses Eintrags vielleicht noch liest oder
    /// gleich bekommt.
    pub(super) fn is_out(&self, id: &str) -> bool {
        self.handed_out.contains(id) || self.is_dragged(id)
    }

    fn is_dragged(&self, id: &str) -> bool {
        let (drag, ids) = &self.dragged;
        drag.strong_count() > 0 && ids.contains(id)
    }

    /// Beginnt ein Kopieren und löst damit jedes frühere ab.
    pub(super) fn next_copy(&mut self) -> u64 {
        self.copies += 1;
        self.copies
    }

    pub(super) fn is_newest_copy(&self, number: u64) -> bool {
        self.copies == number
    }

    pub(super) fn preparations(&self) -> &Arc<Preparations> {
        &self.preparations
    }

    /// Die offenen Aufträge der ganzen App.
    pub fn jobs(&self) -> &Jobs {
        &self.jobs
    }

    /// Fehlt nur, wenn es auch keine Einträge gibt.
    pub(super) fn store(&self) -> Option<&Store> {
        self.store.as_ref()
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// Ob das Löschen dieses Eintrags noch läuft.
    pub(super) fn is_deleting(&self, id: &str) -> bool {
        self.deleting.contains(id)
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

    pub fn broken(&self) -> &[(PathBuf, BrokenReason)] {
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
        for (dir, reason) in &loaded.broken {
            eprintln!("Defekter Eintrag {}: {reason}", dir.display());
        }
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

    /// Leert die Auswahl. Die Pfeiltasten gehen trotzdem vom zuletzt angesteuerten
    /// Eintrag weiter.
    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        if !self.selected.is_empty() {
            self.selected.clear();
            cx.notify();
        }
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
        // Ein laufendes Laden kann sie schon gefunden haben.
        match self.entries.iter_mut().find(|known| known.id == id) {
            Some(known) => *known = entry,
            None => self.entries.push(entry),
        }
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
    /// auf der Platte steht. Während die App beendet wird, passiert nichts.
    pub(super) fn rename(
        &mut self,
        id: &str,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), StoreError> {
        if name.trim().is_empty() {
            return Err(StoreError::EmptyName);
        }
        let (Some(store), Some(entry)) = (self.store.clone(), self.entry(id)) else {
            return Ok(());
        };
        let mut entry = entry.clone();
        let name = name.to_string();
        let Some(job) = self.jobs.start(Job::Rename) else {
            return Ok(());
        };
        self.on_disk(
            job,
            cx,
            move || store.rename(&mut entry, &name).map(|()| entry),
            |this, result, job, cx| match result {
                Ok(renamed) => {
                    if let Some(entry) = this.entries.iter_mut().find(|e| e.id == renamed.id) {
                        // Die Bearbeitung kann inzwischen eine andere sein.
                        entry.meta = renamed.meta;
                    }
                    this.entries_changed(cx);
                }
                Err(err) => {
                    job.fail();
                    this.report(strings::rename_failed(&err), cx);
                    cx.emit(LibraryEvent::RenameFailed);
                }
            },
        );
        Ok(())
    }

    /// Legt die ausgewählten Einträge im Hintergrund in den Papierkorb. Das
    /// Ergebnis `Ok` heißt nur, dass der Auftrag angenommen ist: Was sich nicht
    /// löschen lässt, bleibt sichtbar und steht mit Ursache in `errors`. Während
    /// die App beendet wird, passiert nichts.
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
        let Some(job) = self.jobs.start(Job::Delete) else {
            return Ok(());
        };
        self.deleting.extend(targets.iter().map(|e| e.id.clone()));
        self.on_disk(
            job,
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
        job: JobGuard,
        cx: &mut Context<Self>,
    ) {
        let mut gone = HashSet::new();
        for (entry, result) in results {
            self.deleting.remove(&entry.id);
            match result {
                Ok(()) => {
                    gone.insert(entry.id);
                }
                Err(err) => {
                    job.fail();
                    self.report(strings::delete_failed(&entry.meta.name, &err), cx);
                }
            }
        }
        self.remove_copies(&gone, job, cx);
        if self.loading {
            self.deleted_while_loading.extend(gone.iter().cloned());
        }
        let shown = self.visible.iter().enumerate();
        let reported: Vec<Gone> = shown
            .map(|(position, &index)| (position, &self.entries[index]))
            .filter(|(_, entry)| gone.contains(&entry.id))
            .map(|(position, entry)| Gone {
                entry: entry.clone(),
                position,
                selected: self.selected.contains(&entry.id),
            })
            .collect();
        let first_gone = reported.first().map(|gone| gone.position);
        let selection_affected = self.selected.iter().any(|id| gone.contains(id));
        self.entries.retain(|entry| !gone.contains(&entry.id));
        self.saves.retain(|id, _| !gone.contains(id));
        if !reported.is_empty() {
            cx.emit(LibraryEvent::Deleted(reported));
        }
        self.entries_changed(cx);
        // Ist sonst nichts mehr ausgewählt, rückt der Nachbar an die Stelle des
        // ersten gelöschten Eintrags.
        if selection_affected
            && self.selected.is_empty()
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

    /// Führt `work` im Hintergrund aus, nach allen früheren Aufträgen, und danach
    /// `done`. Die Reihe läuft ohne den UI-Thread weiter, auch beim Beenden.
    fn on_disk<R: Send + 'static>(
        &mut self,
        job: JobGuard,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> R + Send + 'static,
        done: impl FnOnce(&mut Self, R, JobGuard, &mut Context<Self>) + 'static,
    ) {
        let (ended, written) = oneshot::channel::<()>();
        let previous = self.written.replace(written);
        let work = cx.background_spawn(async move {
            if let Some(previous) = previous {
                // Ein Fehler hieße nur, dass der Vorgänger abgestürzt ist.
                previous.await.ok();
            }
            let result = work();
            drop(ended);
            result
        });
        let previous = std::mem::replace(&mut self.applying, Task::ready(()));
        self.applying = cx.spawn(async move |this, cx| {
            let result = work.await;
            previous.await;
            // Scheitert nur, wenn das Model nicht mehr existiert.
            this.update(cx, |this, cx| done(this, result, job, cx)).ok();
        });
    }

    /// Entfernt die Kopien gelöschter Einträge: Vorschaubilder sofort, Ziehdateien
    /// nur, wenn keine andere App sie bekommen hat. Bei einem laufenden Ziehen
    /// steht das erst an seinem Ende fest; darauf wartet `job` nicht.
    fn remove_copies(&self, ids: &HashSet<String>, job: JobGuard, cx: &mut Context<Self>) {
        let Some(cache) = self.cache.clone() else {
            return;
        };
        let thumbs: Vec<String> = ids.iter().cloned().collect();
        let (dragged, free): (Vec<String>, Vec<String>) = ids
            .iter()
            .filter(|id| !self.handed_out.contains(*id))
            .cloned()
            .partition(|id| self.is_dragged(id));
        let now = cx.background_spawn({
            let cache = cache.clone();
            async move {
                remove_each(&thumbs, &cache, thumbs::remove_thumbnail);
                remove_each(&free, &cache, output::remove_drag_files);
            }
        });
        cx.spawn(async move |_, _| {
            now.await;
            drop(job);
        })
        .detach();
        if dragged.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            while this
                .read_with(cx, |this, _| dragged.iter().any(|id| this.is_dragged(id)))
                .unwrap_or(false)
            {
                cx.background_executor().timer(DRAG_POLL).await;
            }
            let left = this.read_with(cx, |this, _| {
                let kept = |id: &String| this.handed_out.contains(id);
                dragged.into_iter().filter(|id| !kept(id)).collect()
            });
            // Ohne Model endet die App, dann räumt der nächste Start auf.
            let Ok(left): Result<Vec<String>, _> = left else {
                return;
            };
            cx.background_spawn(async move {
                remove_each(&left, &cache, output::remove_drag_files);
            })
            .await;
        })
        .detach();
    }
}

/// Der Eintrag ist schon gelöscht, deshalb landet ein Fehler nur im Protokoll.
/// Beim nächsten Start wird es noch einmal versucht.
fn remove_each(ids: &[String], cache: &Path, remove: fn(&str, &Path) -> io::Result<()>) {
    for id in ids {
        if let Err(err) = remove(id, cache) {
            eprintln!("Kopie von {id} nicht aus dem Cache entfernt: {err}");
        }
    }
}
