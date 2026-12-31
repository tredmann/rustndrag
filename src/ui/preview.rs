//! Große Vorschau des markierten Bildes. Das Fenster dazu stellt ein `Viewer`.

use std::path::{Path, PathBuf};

use futures::channel::mpsc::UnboundedReceiver;
use gpui::{AsyncApp, Window};

use super::app::AppState;
use super::model::{Direction, LibraryModel};
use super::strings;

/// Das Vorschaufenster des Systems; pro App gibt es nur eines.
///
/// `show` und `close` nicht aus `App::update` heraus aufrufen: AppKit meldet den
/// Wechsel der Tastatur sofort an GPUI.
pub trait Viewer {
    /// Macht `window` zum Besitzer der Vorschau, einmal pro Fenster. Zurück kommen
    /// die Pfeiltasten, die sie bekommt, während sie die Tastatur hat.
    fn attach(&self, window: &Window) -> Result<UnboundedReceiver<Direction>, String>;
    fn is_open(&self) -> bool;
    /// Zeigt das Bild in der offenen Vorschau oder öffnet sie.
    fn show(&self, path: &Path, title: &str) -> Result<(), String>;
    /// Tut nichts, wenn sie zu ist.
    fn close(&self);
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Target {
    path: PathBuf,
    title: String,
}

impl Target {
    /// Von mehreren ausgewählten Einträgen der zuletzt angesteuerte.
    pub(super) fn of(model: &LibraryModel) -> Option<Target> {
        let cursor = model
            .cursor_position()
            .and_then(|position| model.visible_entry(position))
            .filter(|entry| model.is_selected(&entry.id));
        let entry = cursor.or_else(|| model.selected().first().copied())?;
        Some(Target {
            path: entry.original_path(),
            title: entry.meta.name.clone(),
        })
    }
}

/// Zeigt `target`. Ohne Ziel oder bei einem Fehler schließt sich die Vorschau,
/// statt das vorige Bild stehen zu lassen.
pub(super) fn present(viewer: &dyn Viewer, target: Option<Target>, cx: &mut AsyncApp) {
    let Some(target) = target else {
        return viewer.close();
    };
    let shown = if target.path.is_file() {
        viewer.show(&target.path, &target.title)
    } else {
        Err(strings::PREVIEW_FILE_MISSING.to_string())
    };
    if let Err(reason) = shown {
        viewer.close();
        cx.update(|cx| AppState::report(strings::preview_failed(&target.title, &reason), cx));
    }
}
