//! Bearbeitungen speichern und übernehmen, was `Store::output` meldet.

use std::cmp::Reverse;
use std::sync::{Arc, Mutex, PoisonError};

use gpui::{Context, SharedString};

use super::{LibraryEvent, LibraryModel};
use crate::edit::Edits;
use crate::library::{Entry, Output, StoreError, Ticket};
use crate::ui::jobs::{Job, JobGuard};
use crate::ui::strings;

/// Der neueste Stand, den noch kein Auftrag geholt hat. Der Auftrag holt ihn im
/// Hintergrund, damit das auch beim Beenden ohne den UI-Thread geht.
#[derive(Clone, Default)]
struct Waiting(Arc<Mutex<Option<(Edits, Ticket)>>>);

impl Waiting {
    fn replace(&self, state: Option<(Edits, Ticket)>) -> Option<(Edits, Ticket)> {
        let mut waiting = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *waiting, state)
    }
}

#[derive(Default)]
pub(super) struct EditSaves {
    waiting: Waiting,
    /// Aufträge, deren Ergebnis noch nicht übernommen ist.
    open: usize,
    /// Warum der neueste Stand nicht gespeichert ist.
    error: Option<SharedString>,
    /// Siehe `edits_asked`.
    asked: u64,
    /// Siehe `edits_applied`.
    applied: u64,
    /// Der neueste Stand kam beim Beenden und wurde nicht mehr angenommen. Ältere
    /// Ergebnisse ändern dann nichts mehr an `error`.
    refused: bool,
}

impl LibraryModel {
    /// Merkt den neuesten Stand vor und schreibt ihn im Hintergrund; Zwischenstände
    /// entfallen. Ab sofort wartet jede Ausgabe auf ihn. Am Ende kommt
    /// `EditsChanged`; der Grund eines Fehlers steht in `edits_error`.
    pub fn save_edits(&mut self, id: &str, edits: Edits, cx: &mut Context<Self>) {
        let (Some(store), Some(entry)) = (self.store.clone(), self.entry(id).cloned()) else {
            return;
        };
        self.edits_revision += 1;
        let saves = self.saves.entry(id.to_string()).or_default();
        saves.asked += 1;
        let waiting = saves.waiting.clone();
        // Das Ticket des abgelösten Standes zählt nicht mehr, sobald es ein neueres gibt.
        let state = (edits, store.announce(id));
        if waiting.replace(Some(state)).is_some() {
            return;
        }
        let Some(job) = self.jobs.start(Job::Edit) else {
            // Ohne Ticket gibt `output` diese Aufnahme nicht mehr heraus.
            waiting.replace(None);
            saves.refused = true;
            saves.error = Some(strings::EDITS_WHILE_QUITTING.into());
            cx.emit(LibraryEvent::EditsChanged(id.to_string()));
            cx.notify();
            return;
        };
        saves.open += 1;
        saves.refused = false;
        cx.notify();
        let id = entry.id.clone();
        self.on_disk(
            job,
            cx,
            move || {
                let (edits, ticket) = waiting.replace(None)?;
                Some(store.save_edits(&entry, &edits, ticket))
            },
            move |this, result, job, cx| this.edits_saved(id, result, job, cx),
        );
    }

    /// Ob ein Stand noch nicht gespeichert und übernommen ist.
    pub fn edits_pending(&self, id: &str) -> bool {
        self.saves.get(id).is_some_and(|saves| saves.open > 0)
    }

    /// Warum der letzte Stand nicht gespeichert ist. Gilt, bis ein Speichern gelingt.
    pub fn edits_error(&self, id: &str) -> Option<&SharedString> {
        self.saves.get(id)?.error.as_ref()
    }

    /// Gibt einen gescheiterten Stand auf: Überall gilt wieder der zuletzt
    /// gespeicherte. Tut nichts ohne Fehler und solange noch gespeichert wird.
    pub fn discard_edits(&mut self, id: &str, cx: &mut Context<Self>) {
        let (Some(store), Some(saves)) = (&self.store, self.saves.get_mut(id)) else {
            return;
        };
        if saves.open > 0 || saves.error.take().is_none() {
            return;
        }
        saves.refused = false;
        store.discard(id);
        self.edits_revision += 1;
        cx.emit(LibraryEvent::EditsChanged(id.to_string()));
        cx.notify();
    }

    /// Aufnahmen, deren neuester Stand gescheitert ist, mit dem Grund; die neueste
    /// Aufnahme zuerst.
    pub(in crate::ui) fn unsaved(&self) -> Vec<(&Entry, &SharedString)> {
        let mut unsaved = Vec::new();
        for entry in &self.entries {
            if let Some(saves) = self.saves.get(&entry.id)
                && let Some(error) = &saves.error
                // Sonst entscheidet erst der Stand, der noch gespeichert wird.
                && (saves.open == 0 || saves.refused)
            {
                unsaved.push((entry, error));
            }
        }
        unsaved.sort_by_key(|(entry, _)| Reverse(entry.meta.captured_at));
        unsaved
    }

    /// Wie oft für diese Aufnahme gespeichert werden sollte, auch vergeblich.
    pub(in crate::ui) fn edits_asked(&self, id: &str) -> u64 {
        self.saves.get(id).map_or(0, |saves| saves.asked)
    }

    /// Wie oft `Entry::edits` seit dem Start ersetzt wurde. Vor `Store::output` zu
    /// lesen und an `output_ready` zu geben.
    pub(in crate::ui) fn edits_applied(&self, id: &str) -> u64 {
        self.saves.get(id).map_or(0, |saves| saves.applied)
    }

    /// Ändert sich mit jeder Bearbeitung, jedem Ergebnis eines Speicherns und jedem
    /// Verwerfen.
    pub(in crate::ui) fn edits_revision(&self) -> u64 {
        self.edits_revision
    }

    fn edits_saved(
        &mut self,
        id: String,
        result: Option<Result<Entry, Arc<StoreError>>>,
        job: JobGuard,
        cx: &mut Context<Self>,
    ) {
        // Ohne Eintrag ist die Aufnahme inzwischen gelöscht.
        let Some(saves) = self.saves.get_mut(&id) else {
            return;
        };
        self.edits_revision += 1;
        saves.open -= 1;
        let Some(result) = result else {
            return;
        };
        match result {
            Ok(saved) => {
                if !saves.refused {
                    saves.error = None;
                }
                if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
                    // Nicht `meta`, der Name kann inzwischen ein anderer sein.
                    entry.edits = saved.edits;
                    entry.stamp = saved.stamp;
                    entry.file_size = saved.file_size;
                    saves.applied += 1;
                }
            }
            // Ein neuerer Stand folgt noch, nur der zählt.
            Err(err) if saves.open > 0 => {
                eprintln!("Zwischenstand von {id} nicht gespeichert: {err}");
                return;
            }
            Err(err) => {
                job.fail();
                if !saves.refused {
                    saves.error = Some(strings::edits_failed(&err).into());
                }
            }
        }
        cx.emit(LibraryEvent::EditsChanged(id));
        cx.notify();
    }

    /// Nach jedem gelungenen `Store::output` für `asked` aufzurufen, auch wenn das
    /// Bild nicht mehr gebraucht wird: Ein entfallener Zuschnitt kommt nur einmal.
    /// `applied` ist `edits_applied` von vor der Anfrage.
    pub(in crate::ui) fn output_ready(
        &mut self,
        asked: &Entry,
        applied: u64,
        output: &Output,
        cx: &mut Context<Self>,
    ) {
        // Der Stempel taugt dafür nicht: Ohne Bearbeitung ist es wieder der des
        // Originals.
        let current = !self.edits_pending(&asked.id) && self.edits_applied(&asked.id) == applied;
        let entry = self.entries.iter_mut().find(|entry| entry.id == asked.id);
        let name = entry.as_ref().map_or(&asked.meta.name, |e| &e.meta.name);
        let dropped = output.crop_dropped.then(|| strings::crop_dropped(name));
        if let Some(entry) = entry
            // Sonst gilt schon ein neuerer Stand, oder er kommt gleich.
            && current
            && entry.stamp != output.stamp
        {
            // Eine andere App hat eine der Dateien verändert.
            entry.stamp = output.stamp;
            entry.file_size = output.stamp.len;
            entry.edits = output.edits.clone();
            self.saves.entry(asked.id.clone()).or_default().applied += 1;
            cx.notify();
        }
        if let Some(message) = dropped {
            self.report(message, cx);
            cx.emit(LibraryEvent::CropDropped(asked.id.clone()));
        }
    }
}
