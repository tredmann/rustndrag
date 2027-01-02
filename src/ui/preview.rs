//! Große Vorschau des markierten Bildes. Das Fenster dazu stellt ein `Viewer`.

use std::cell::Cell;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use futures::channel::mpsc::UnboundedReceiver;
use gpui::{AppContext as _, AsyncApp, Window};

use super::app::AppState;
use super::model::{Direction, LibraryModel};
use super::strings;
use crate::library::{Entry, Output, OutputError, Store};

/// Das Vorschaufenster des Systems; pro App gibt es nur eines.
///
/// `show` und `close` nicht aus `App::update` heraus aufrufen: AppKit meldet den
/// Wechsel der Tastatur sofort an GPUI.
pub trait Viewer {
    /// Macht `window` zum Besitzer der Vorschau, einmal pro Fenster. Zurück kommen
    /// die Pfeiltasten, die sie bekommt, während sie die Tastatur hat.
    fn attach(&self, window: &Window) -> Result<UnboundedReceiver<Direction>, String>;
    fn is_open(&self) -> bool;
    /// Zeigt das Bild in der offenen Vorschau oder öffnet sie. Liest die Datei
    /// auch dann neu, wenn der Pfad derselbe bleibt.
    fn show(&self, path: &Path, title: &str) -> Result<(), String>;
    /// Tut nichts, wenn sie zu ist.
    fn close(&self);
}

/// Der Eintrag, den die Vorschau zeigen soll. Mit Name oder Stempel ändert sich
/// auch das Ziel.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Target(Entry);

impl Target {
    /// Von mehreren ausgewählten Einträgen der zuletzt angesteuerte.
    pub(super) fn of(model: &LibraryModel) -> Option<Target> {
        let cursor = model
            .cursor_position()
            .and_then(|position| model.visible_entry(position))
            .filter(|entry| model.is_selected(&entry.id));
        let entry = cursor.or_else(|| model.selected().first().copied())?;
        Some(Target(entry.clone()))
    }
}

/// Füllt das Fenster des `Viewer`. Bis ein Bild bereitliegt, vergeht Zeit; gezeigt
/// wird es nur, wenn seither nichts anderes gewünscht war.
///
/// Wie bei `Viewer` ist nichts davon aus `App::update` heraus aufzurufen.
pub(super) struct Preview {
    viewer: Rc<dyn Viewer>,
    /// Nummer des neuesten Wunsches, auch des Schließens.
    newest: Cell<u64>,
    /// Sie soll aufgehen, nur das Bild fehlt noch.
    opening: Cell<bool>,
}

impl Preview {
    pub(super) fn new(viewer: Rc<dyn Viewer>) -> Preview {
        Preview {
            viewer,
            newest: Cell::new(0),
            opening: Cell::new(false),
        }
    }

    pub(super) fn attach(&self, window: &Window) -> Result<UnboundedReceiver<Direction>, String> {
        self.viewer.attach(window)
    }

    /// Sie ist offen oder geht gerade auf.
    pub(super) fn is_wanted(&self) -> bool {
        self.opening.get() || self.viewer.is_open()
    }

    pub(super) fn close(&self) {
        // Ein Bild, das noch unterwegs ist, gilt nicht mehr, auch wenn das Fenster
        // beim Schließen noch kurz als offen zählt.
        self.newest.set(self.newest.get() + 1);
        self.opening.set(false);
        self.viewer.close();
    }

    pub(super) async fn toggle(&self, target: Option<Target>, cx: &mut AsyncApp) {
        match target {
            Some(target) if !self.is_wanted() => {
                self.opening.set(true);
                self.present(target, cx).await;
            }
            _ => self.close(),
        }
    }

    /// Zeigt `target`, sofern die Vorschau offen ist. Ohne Ziel schließt sie sich.
    pub(super) async fn follow(&self, target: Option<Target>, cx: &mut AsyncApp) {
        match target {
            _ if !self.is_wanted() => {}
            Some(target) => self.present(target, cx).await,
            None => self.close(),
        }
    }

    /// Bei einem Fehler schließt sich die Vorschau, statt das vorige Bild stehen zu
    /// lassen.
    async fn present(&self, Target(entry): Target, cx: &mut AsyncApp) {
        let number = self.newest.get() + 1;
        self.newest.set(number);
        let model = cx.update(|cx| AppState::model(cx));
        let (store, applied) = model.read_with(cx, |model, _| {
            (model.store().cloned(), model.edits_applied(&entry.id))
        });
        let Some(store) = store else {
            return;
        };
        let (entry, output, path) = cx
            .background_spawn(async move {
                let (output, path) = picture(&store, &entry).await;
                (entry, output, path)
            })
            .await;
        if let Some(output) = output {
            model.update(cx, |model, cx| {
                model.output_ready(&entry, applied, &output, cx)
            });
        }
        if self.newest.get() != number {
            return;
        }
        // Sie kann sich inzwischen selbst geschlossen haben.
        if !self.opening.replace(false) && !self.viewer.is_open() {
            return;
        }
        let name = &entry.meta.name;
        if let Err(reason) = path.and_then(|path| self.viewer.show(&path, name)) {
            self.close();
            cx.update(|cx| AppState::report(strings::preview_failed(name, &reason), cx));
        }
    }
}

/// Die Datei zum Anzeigen oder die Ursache, und was `Store::output` dazu ergab.
async fn picture(store: &Store, entry: &Entry) -> (Option<Output>, Result<PathBuf, String>) {
    let missing = || strings::preview_file_missing().to_string();
    let (path, output) = match store.output(entry).await {
        Ok(output) => (output.path.clone(), Some(output)),
        // Die Vorschau gibt nichts weiter: Bis das Speichern gelingt, zeigt sie das
        // letzte gespeicherte Bild.
        Err(OutputError::Unsaved(_)) => (entry.shown_path(), None),
        Err(OutputError::Io(err)) if err.kind() == io::ErrorKind::NotFound => {
            return (None, Err(missing()));
        }
        Err(err) => return (None, Err(strings::output_error(&err))),
    };
    let path = if path.is_file() {
        Ok(path)
    } else {
        Err(missing())
    };
    (output, path)
}
