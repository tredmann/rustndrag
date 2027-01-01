//! Alle sichtbaren Texte der Oberfläche, samt Mehrzahlformen und Fehlermeldungen.

use std::fmt::Display;
use std::io;
use std::path::Path;

use image::ImageError;

use crate::capture::CaptureError;
use crate::edit::Color;
use crate::hotkeys::{Code, HotKey, HotkeyError, Modifiers};
use crate::library::{BrokenReason, CaptureMode, OutputError, StoreError};
use crate::settings::SettingsProblem;
use crate::thumbs::ThumbError;
use crate::ui::Job;

pub const APP_NAME: &str = "Rustndrag";

pub const REGION: &str = "Bereich";
pub const WINDOW: &str = "Fenster";
pub const SCREEN: &str = "Bildschirm";
pub const MENU_CAPTURE: &str = "Aufnahme";
pub const MENU_QUIT: &str = "Rustndrag beenden";

pub const MENU_SETTINGS: &str = "Einstellungen…";

pub const SEARCH: &str = "Suche…";
pub const NAME: &str = "Name";
pub const ZOOM: &str = "Zoom";
pub const LOADING: &str = "Library wird geladen…";
pub const EMPTY: &str =
    "Noch keine Screenshots. Nimm oben einen Bereich, ein Fenster oder den Bildschirm auf.";
pub const NO_THUMBNAIL: &str = "Keine Vorschau";
pub const SHOW_IN_FINDER: &str = "Im Finder zeigen";
pub const DISMISS: &str = "Ausblenden";

pub const CUT: &str = "Ausschneiden";
pub const COPY: &str = "Kopieren";
pub const PASTE: &str = "Einsetzen";
pub const SELECT_ALL: &str = "Alles auswählen";

pub const PERMISSION_TITLE: &str = "Rustndrag darf den Bildschirm noch nicht aufnehmen.";
pub const PERMISSION_DETAIL: &str = "Erlaube Rustndrag in den Systemeinstellungen unter „Bildschirmaufnahme“ den Zugriff. Danach kann ein Neustart der App nötig sein.";
pub const OPEN_SYSTEM_SETTINGS: &str = "Systemeinstellungen öffnen";
pub const CANCEL: &str = "Abbrechen";

pub const QUITTING: &str = "Wird beendet…";
pub const QUIT_AFTER_FAILURE: &str = "Rustndrag ist noch offen, weil etwas nicht geklappt hat. Noch einmal beenden schließt die App.";

pub const WINDOW_NOT_OPENED: &str = "Das Library-Fenster konnte nicht geöffnet werden.";
pub const SETTINGS_NOT_OPENED: &str = "Die Einstellungen konnten nicht geöffnet werden.";
pub const EDITOR_NOT_OPENED: &str = "Der Editor konnte nicht geöffnet werden.";
pub const OVERLAY_NOT_OPENED: &str =
    "Aufnahme fehlgeschlagen: Die Auswahl konnte nicht geöffnet werden";

const IMAGE_UNREADABLE: &str = "Die Bilddatei lässt sich nicht lesen";
pub const PREVIEW_FILE_MISSING: &str = "Die Bilddatei fehlt";
pub const PREVIEW_NOT_OPENED: &str = "Das Fenster ließ sich nicht öffnen";

/// Eine Änderung kam, während die App schon beendet wurde.
pub const EDITS_WHILE_QUITTING: &str = "Speichern fehlgeschlagen: Rustndrag wurde gerade beendet. Die nächste Änderung wird wieder gespeichert.";

pub const SELECT: &str = "Auswahl";
pub const CROP: &str = "Zuschneiden";
pub const RECT: &str = "Rechteck";
pub const ARROW: &str = "Pfeil";
pub const TEXT: &str = "Text";
pub const ORIGINAL: &str = "Original";
pub const ORIGINAL_HINT: &str = "Original: alle Objekte und den Zuschnitt entfernen";
pub const DRAG_OUT: &str = "Herausziehen";
pub const DRAG_OUT_HINT: &str = "Herausziehen: das Bild in eine andere App ziehen";
pub const DRAG_OUT_WAITS: &str = "Herausziehen: Das Bild wird noch vorbereitet";
pub const DRAG_OUT_FAILED: &str =
    "Herausziehen: Das Bild ließ sich nicht vorbereiten. Ein Klick versucht es noch einmal";
pub const DRAG_OUT_UNSAVED: &str = "Herausziehen: Die letzte Änderung ist nicht gespeichert";
pub const COLOR: &str = "Farbe";
pub const LINE: &str = "Linie";
pub const TEXT_SIZE: &str = "Schriftgröße";

pub const EDITOR_LOADING: &str = "Wird geladen …";
pub const CLOSING_AFTER_SAVE: &str = "Wird gespeichert … Danach schließt sich das Fenster.";
pub const CLOSE_DISCARDS: &str = "Noch einmal schließen verwirft die letzte Änderung.";
/// Nur die Meldung, der Stand bleibt ungespeichert.
pub const HIDE_MESSAGE: &str = "Meldung ausblenden";

pub const DRAG_TIMEOUT: &str =
    "Herausziehen fehlgeschlagen: Die Dateien waren nicht rechtzeitig bereit.";

pub const SETTINGS: &str = "Einstellungen";
pub const SETTINGS_CAPTURE: &str = "Aufnahme";
pub const SHOW_CURSOR: &str = "Mauszeiger mit aufnehmen";
pub const SHOW_CURSOR_HINT: &str = "Gilt für „Bildschirm“ und „Fenster“, nicht für „Bereich“.";
pub const WINDOW_SHADOW: &str = "Fensterschatten mit aufnehmen";
pub const WINDOW_SHADOW_HINT: &str = "Gilt für die Aufnahme einzelner Fenster.";
pub const DIM: &str = "Bildschirm bei der Auswahl abdunkeln";
pub const CROSSHAIR: &str = "Fadenkreuz bei der Auswahl zeigen";
pub const ALL_DISPLAYS: &str = "Alle Bildschirme aufnehmen";
pub const ALL_DISPLAYS_HINT: &str = "„Bildschirm“ nimmt dann jeden angeschlossenen Monitor als eigenes Bild auf, sonst nur den unter dem Mauszeiger.";
pub const AFTER_CAPTURE: &str = "Nach der Aufnahme";
pub const AFTER_CAPTURE_SHOW: &str = "Library zeigen";
pub const AFTER_CAPTURE_EDIT: &str = "Editor öffnen";
pub const AFTER_CAPTURE_STAY: &str = "Im Hintergrund bleiben";

pub const SETTINGS_NAMES: &str = "Namen neuer Aufnahmen";
pub const NAME_PREFIX: &str = "Anfang";
pub const NAME_PREFIX_EMPTY: &str =
    "Der Anfang darf nicht leer sein. Bis dahin gilt der bisherige weiter.";
pub const NAME_DIGITS: &str = "Mindestens so viele Ziffern";

pub const SETTINGS_HOTKEYS: &str = "Tastenkürzel";
pub const HOTKEYS_HINT: &str = "Sie wirken in jeder App. Solange mindestens eins aktiv ist, läuft Rustndrag auch ohne offenes Fenster weiter.";
pub const HOTKEY_NONE: &str = "Festlegen…";
pub const HOTKEY_RECORDING: &str = "Tasten drücken…";
pub const HOTKEY_CLEAR: &str = "Löschen";

pub const NO_HOME: &str = "Der Benutzerordner ist unbekannt, $HOME ist nicht gesetzt.";
pub const EMPTY_LIBRARY_VARIABLE: &str = "RUSTNDRAG_LIBRARY ist gesetzt, aber leer.";

/// Name und Taste eines Werkzeugs, „Pfeil (P)“.
pub fn tool(name: &str, key: &str) -> String {
    format!("{name} ({key})")
}

pub fn color(color: Color) -> &'static str {
    match color {
        Color::Red => "Rot",
        Color::Orange => "Orange",
        Color::Yellow => "Gelb",
        Color::Green => "Grün",
        Color::Blue => "Blau",
        Color::Violet => "Violett",
        Color::Black => "Schwarz",
        Color::White => "Weiß",
    }
}

pub fn color_hint(chosen: Color) -> String {
    format!("{COLOR}: {}", color(chosen))
}

pub fn line_hint(points: f64) -> String {
    let unit = if points == 1. { "Punkt" } else { "Punkte" };
    format!("{LINE}: {points} {unit}")
}

pub fn text_size_hint(points: f64) -> String {
    format!("{TEXT_SIZE}: {points} Punkte")
}

/// „1 Eintrag“, „2 Einträge“.
pub fn entries(count: usize) -> String {
    match count {
        1 => "1 Eintrag".to_string(),
        _ => format!("{count} Einträge"),
    }
}

pub fn selection_status(selected: usize, total: usize) -> String {
    let copies = if selected > 1 {
        ", ⌘C kopiert nur das erste Bild"
    } else {
        ""
    };
    format!("{selected} von {total} ausgewählt{copies}")
}

pub fn broken_entries(count: usize) -> String {
    let verb = if count == 1 { "konnte" } else { "konnten" };
    format!("{} {verb} nicht gelesen werden", entries(count))
}

pub fn broken_reason(dir: &Path, reason: &BrokenReason) -> String {
    let name = dir.file_name().unwrap_or(dir.as_os_str()).to_string_lossy();
    format!("{name}: {}", broken_cause(reason))
}

fn broken_cause(reason: &BrokenReason) -> String {
    match reason {
        BrokenReason::Missing { file } => format!("{file} fehlt"),
        BrokenReason::Unreadable { file, source } => {
            let cause = known_io_error(source).unwrap_or(UNKNOWN_IO_ERROR);
            format!("{file} ist nicht lesbar: {cause}")
        }
        BrokenReason::InvalidMeta(err) => {
            let (line, column) = (err.line(), err.column());
            format!("meta.json ist ungültig (Zeile {line}, Spalte {column})")
        }
        BrokenReason::NewerMeta => "Stammt aus einer neueren Version von Rustndrag".to_string(),
        BrokenReason::InvalidEdits(err) => {
            let (line, column) = (err.line(), err.column());
            format!("edits.json ist ungültig (Zeile {line}, Spalte {column})")
        }
        BrokenReason::NewerEdits => {
            "Mit einer neueren Version von Rustndrag bearbeitet".to_string()
        }
        BrokenReason::Unfinished => "Das Speichern wurde nicht beendet".to_string(),
    }
}

pub fn thumbnail_error(err: &ThumbError) -> &'static str {
    match err {
        ThumbError::Original(_) => IMAGE_UNREADABLE,
        ThumbError::Cache(_) => "Das Vorschaubild ließ sich nicht im Cache ablegen",
    }
}

pub fn no_hits(query: &str) -> String {
    format!("Keine Treffer für „{query}“.")
}

/// Dezimale Einheiten wie im Finder, mit Komma: „512 Byte“, „84 KB“, „1,8 MB“.
pub fn file_size(bytes: u64) -> String {
    const KB: f64 = 1e3;
    const MB: f64 = 1e6;
    const GB: f64 = 1e9;
    let size = bytes as f64;
    let (value, unit) = if size < KB {
        return format!("{bytes} Byte");
    } else if size < 999.5 * KB {
        return format!("{:.0} KB", size / KB);
    } else if size < 999.95 * MB {
        (size / MB, "MB")
    } else {
        (size / GB, "GB")
    };
    format!("{value:.1} {unit}").replace('.', ",")
}

pub fn capture_failed(err: &CaptureError) -> String {
    match err {
        CaptureError::Store(err) => format!(
            "Die Aufnahme konnte nicht gespeichert werden: {}",
            store_error(err)
        ),
        CaptureError::PermissionMissing => PERMISSION_TITLE.to_string(),
        CaptureError::DisplayGone => {
            "Aufnahme fehlgeschlagen: Der Monitor ist nicht mehr vorhanden".to_string()
        }
        CaptureError::WindowGone => {
            "Aufnahme fehlgeschlagen: Das Fenster ist nicht mehr vorhanden".to_string()
        }
        CaptureError::System(cause) => logged(
            "Aufnahme fehlgeschlagen: macOS hat kein Bild geliefert",
            cause,
        ),
        CaptureError::Overlay(cause) => logged(OVERLAY_NOT_OPENED, cause),
    }
}

pub fn open_failed(err: &StoreError) -> String {
    format!(
        "Die Library konnte nicht geöffnet werden: {}",
        store_error(err)
    )
}

pub fn load_failed(err: &StoreError) -> String {
    format!(
        "Die Library konnte nicht gelesen werden: {}",
        store_error(err)
    )
}

pub fn rename_failed(err: &StoreError) -> String {
    format!("Umbenennen fehlgeschlagen: {}", store_error(err))
}

pub fn delete_failed(name: &str, err: &StoreError) -> String {
    format!(
        "„{name}“ konnte nicht gelöscht werden: {}",
        store_error(err)
    )
}

pub fn delete_rejected(err: &StoreError) -> String {
    format!("Löschen fehlgeschlagen: {}", store_error(err))
}

pub fn copy_failed(err: &OutputError) -> String {
    format!("Kopieren fehlgeschlagen: {}", output_error(err))
}

pub fn edits_failed(err: &StoreError) -> String {
    format!("Speichern fehlgeschlagen: {}", store_error(err))
}

/// Der Editor kann das Original nicht zeigen.
pub fn editor_failed(err: &ImageError) -> String {
    match err {
        ImageError::IoError(err) => format!("{IMAGE_UNREADABLE}: {}", io_error(err)),
        err => logged(IMAGE_UNREADABLE, err),
    }
}

pub fn crop_dropped(name: &str) -> String {
    format!("Der Zuschnitt von „{name}“ passte nicht mehr zum Original und wurde entfernt.")
}

pub fn preview_failed(name: &str, reason: &str) -> String {
    format!("Vorschau von „{name}“ fehlgeschlagen: {reason}")
}

pub fn drag_failed(name: &str, err: &OutputError) -> String {
    format!(
        "Herausziehen von „{name}“ fehlgeschlagen: {}",
        output_error(err)
    )
}

pub fn drag_cleanup_failed(err: &io::Error) -> String {
    format!(
        "Alte Dateien vom Herausziehen konnten nicht entfernt werden: {}",
        io_error(err)
    )
}

pub fn settings_problem(problem: &SettingsProblem) -> String {
    let (what, path, source) = match problem {
        SettingsProblem::Reset(backup) => {
            return format!(
                "Die Einstellungen waren defekt und wurden zurückgesetzt. Die alte Datei liegt unter {}.",
                backup.display()
            );
        }
        SettingsProblem::Unreadable { path, source } => {
            ("konnten nicht gelesen werden", path, source)
        }
        SettingsProblem::NotBackedUp { path, source } => (
            "sind defekt und konnten nicht gesichert werden",
            path,
            source,
        ),
    };
    format!(
        "Die Einstellungen {what}: {}. Bis zum Beenden gelten die Vorgaben und deine Änderungen, gespeichert wird nichts. Die Datei {} bleibt, wie sie ist.",
        io_error(source),
        path.display()
    )
}

pub fn settings_not_saved(err: &io::Error) -> String {
    format!(
        "Die Einstellungen konnten nicht gespeichert werden: {}",
        io_error(err)
    )
}

pub fn quit_timeout(pending: &[Job]) -> String {
    let pending: Vec<&str> = pending.iter().map(|job| job_name(*job)).collect();
    format!(
        "Rustndrag ist noch offen, nach 10 Sekunden läuft noch: {}. Noch einmal beenden bricht das ab.",
        pending.join(", ")
    )
}

/// `error` ist der ganze Satz aus `edits_failed` oder `EDITS_WHILE_QUITTING`.
pub fn quit_unsaved(name: &str, others: usize, error: &str) -> String {
    let others = match others {
        0 => String::new(),
        1 => " und einer weiteren Aufnahme".to_string(),
        _ => format!(" und {others} weiteren Aufnahmen"),
    };
    format!(
        "Rustndrag ist noch offen, weil Änderungen an „{name}“{others} nicht gespeichert sind. {}. Noch einmal beenden verwirft sie und schließt die App.",
        error.trim_end_matches('.')
    )
}

fn job_name(job: Job) -> &'static str {
    match job {
        Job::Capture => "Aufnahme speichern",
        Job::Rename => "Umbenennen",
        Job::Delete => "Löschen",
        Job::Edit => "Bearbeitung speichern",
        Job::Copy => "Kopieren",
        Job::Drag => "Herausziehen",
        Job::Settings => "Einstellungen speichern",
    }
}

pub fn name_example(name: &str) -> String {
    format!("Beispiel: {name}")
}

pub fn mode(mode: CaptureMode) -> &'static str {
    match mode {
        CaptureMode::Region => REGION,
        CaptureMode::Window => WINDOW,
        CaptureMode::Screen => SCREEN,
    }
}

pub fn hotkey_failed(failed: CaptureMode, err: &HotkeyError) -> String {
    format!(
        "Das Tastenkürzel für „{}“ gilt nicht: {}. In den Einstellungen lässt es sich ändern.",
        mode(failed),
        hotkey_error(err)
    )
}

pub fn hotkey_error(err: &HotkeyError) -> String {
    match err {
        HotkeyError::Invalid => "Diese Kombination lässt sich nicht verwenden".to_string(),
        HotkeyError::NeedsModifier => "Nur zusammen mit ⌘, ⌃ oder ⌥ möglich".to_string(),
        HotkeyError::Duplicate(other) => format!("Schon für „{}“ vergeben", mode(*other)),
        HotkeyError::Taken => "Schon von einer anderen App belegt".to_string(),
        HotkeyError::System(_) => "Das System hat diese Kombination nicht angenommen".to_string(),
    }
}

/// Eine Kombination wie in den Menüs von macOS, zum Beispiel „⇧⌘A“. `label` ist
/// das Zeichen, das die Taste in der aktuellen Belegung schreibt.
pub fn hotkey(hotkey: &HotKey, label: Option<String>) -> String {
    let modifiers = [
        (Modifiers::CONTROL, '⌃'),
        (Modifiers::ALT, '⌥'),
        (Modifiers::SHIFT, '⇧'),
        (Modifiers::META, '⌘'),
    ];
    let mut text: String = modifiers
        .into_iter()
        .filter(|(modifier, _)| hotkey.mods.contains(*modifier))
        .map(|(_, symbol)| symbol)
        .collect();
    let code = hotkey.key.to_string();
    let key = match (special_key(hotkey.key), label) {
        (Some(name), _) => name.to_string(),
        // Der Ziffernblock schreibt dieselben Zeichen wie andere Tasten.
        (None, Some(label)) if code.starts_with("Numpad") => format!("Ziffernblock {label}"),
        (None, Some(label)) => label,
        // Ohne Belegung zählt der Aufdruck einer US-Tastatur.
        (None, None) => code
            .trim_start_matches("Key")
            .trim_start_matches("Digit")
            .to_string(),
    };
    text.push_str(&key);
    text
}

/// Tasten, die nichts Sichtbares schreiben.
fn special_key(key: Code) -> Option<&'static str> {
    Some(match key {
        Code::Space => "Leertaste",
        Code::Enter => "↩",
        Code::NumpadEnter => "⌤",
        Code::Tab => "⇥",
        Code::Backspace => "⌫",
        Code::Delete => "⌦",
        Code::Insert => "Einfg",
        Code::Escape => "⎋",
        Code::Home => "↖",
        Code::End => "↘",
        Code::PageUp => "⇞",
        Code::PageDown => "⇟",
        Code::ArrowLeft => "←",
        Code::ArrowRight => "→",
        Code::ArrowUp => "↑",
        Code::ArrowDown => "↓",
        _ => return None,
    })
}

fn store_error(err: &StoreError) -> String {
    match err {
        StoreError::Io { path, source } => {
            format!("{} ({})", io_error(source), path.display())
        }
        StoreError::Trash(err) => trash_error(err),
        StoreError::Image(err) => logged("Das Bild ließ sich nicht als PNG schreiben", err),
        StoreError::Render(err) => logged(NOT_RENDERED, err),
        StoreError::Json(err) => logged("Die Metadaten ließen sich nicht schreiben", err),
        StoreError::Edits(err) => logged("Die Bearbeitung ließ sich nicht schreiben", err),
        StoreError::Broken { reason, .. } => broken_cause(reason),
        StoreError::EmptyName => "Der Name darf nicht leer sein".to_string(),
    }
}

const NOT_RENDERED: &str = "Das bearbeitete Bild ließ sich nicht erzeugen";

pub fn output_error(err: &OutputError) -> String {
    let unsaved = match err {
        OutputError::Unsaved(Some(cause)) => match &**cause {
            // Der Pfad wäre eine Klammer in der Klammer.
            StoreError::Io { source, .. } => io_error(source),
            cause => store_error(cause),
        },
        OutputError::Unsaved(None) => "Das Speichern wurde abgebrochen".to_string(),
        OutputError::Io(err) => return io_error(err),
        OutputError::Broken(reason) => return broken_cause(reason),
        OutputError::Render(err) => return logged(NOT_RENDERED, err),
    };
    format!("Die letzte Änderung ist nicht gespeichert ({unsaved})")
}

const UNKNOWN_IO_ERROR: &str = "Unerwarteter Fehler beim Dateizugriff";

/// Häufige Ursachen auf Deutsch, `None` bei seltenen.
fn known_io_error(err: &io::Error) -> Option<&'static str> {
    Some(match err.kind() {
        io::ErrorKind::NotFound => "Datei oder Ordner nicht gefunden",
        io::ErrorKind::PermissionDenied => "Zugriff verweigert",
        io::ErrorKind::StorageFull => "Kein Speicherplatz mehr frei",
        io::ErrorKind::ReadOnlyFilesystem => "Das Volume ist schreibgeschützt",
        io::ErrorKind::IsADirectory => "Statt einer Datei liegt dort ein Ordner",
        io::ErrorKind::NotADirectory => "Statt eines Ordners liegt dort etwas anderes",
        _ => return None,
    })
}

fn io_error(err: &io::Error) -> String {
    match known_io_error(err) {
        Some(text) => text.to_string(),
        None => logged(UNKNOWN_IO_ERROR, err),
    }
}

/// `text` für das Fenster. Die technische Ursache, oft englisch, steht nur im
/// Protokoll. Deshalb nicht beim Zeichnen aufrufen.
fn logged(text: &str, cause: impl Display) -> String {
    eprintln!("{text}: {cause}");
    text.to_string()
}

fn trash_error(err: &trash::Error) -> String {
    match err {
        trash::Error::CouldNotAccess { target } => format!("Kein Zugriff auf {target}"),
        trash::Error::CanonicalizePath { original } => {
            format!("Ordner nicht gefunden ({})", original.display())
        }
        err => logged("Der Papierkorb hat die Aufnahme nicht angenommen", err),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn editor_hints_name_value_and_key() {
        assert_eq!(tool(ARROW, "P"), "Pfeil (P)");
        assert_eq!(color_hint(Color::Green), "Farbe: Grün");
        assert_eq!(line_hint(1.), "Linie: 1 Punkt");
        assert_eq!(line_hint(12.), "Linie: 12 Punkte");
        assert_eq!(text_size_hint(20.), "Schriftgröße: 20 Punkte");
    }

    #[test]
    fn plural_forms() {
        assert_eq!(entries(0), "0 Einträge");
        assert_eq!(entries(1), "1 Eintrag");
        assert_eq!(entries(2), "2 Einträge");
        assert_eq!(broken_entries(1), "1 Eintrag konnte nicht gelesen werden");
        assert_eq!(broken_entries(2), "2 Einträge konnten nicht gelesen werden");
        assert_eq!(selection_status(1, 7), "1 von 7 ausgewählt");
    }

    #[test]
    fn file_sizes_use_decimal_units_and_a_comma() {
        assert_eq!(file_size(512), "512 Byte");
        assert_eq!(file_size(84_400), "84 KB");
        assert_eq!(file_size(999_600), "1,0 MB");
        assert_eq!(file_size(1_800_000), "1,8 MB");
        assert_eq!(file_size(2_300_000_000), "2,3 GB");
    }

    #[test]
    fn system_causes_of_hotkeys_stay_out_of_the_window() {
        let err = HotkeyError::System("Unable to register hotkey".into());
        assert_eq!(
            hotkey_error(&err),
            "Das System hat diese Kombination nicht angenommen"
        );
    }

    #[test]
    fn hotkeys_look_like_in_macos_menus() {
        let show = |text: &str, label: Option<&str>| {
            let parsed = crate::hotkeys::parse_hotkey(text).unwrap();
            hotkey(&parsed, label.map(str::to_string))
        };
        assert_eq!(show("cmd+shift+alt+ctrl+KeyA", Some("A")), "⌃⌥⇧⌘A");
        // Auf einer deutschen Tastatur liegt „Z“ dort, wo „KeyY“ ist.
        assert_eq!(show("cmd+KeyY", Some("Z")), "⌘Z");
        assert_eq!(show("cmd+Semicolon", Some("Ö")), "⌘Ö");
        assert_eq!(show("cmd+Digit4", None), "⌘4");
        assert_eq!(show("F5", None), "F5");
        assert_eq!(show("ctrl+Space", None), "⌃Leertaste");
        assert_eq!(show("ctrl+Numpad1", Some("1")), "⌃Ziffernblock 1");
    }

    #[test]
    fn io_causes_are_german() {
        let err = CaptureError::Store(StoreError::Io {
            path: "/x".into(),
            source: io::ErrorKind::StorageFull.into(),
        });
        assert_eq!(
            capture_failed(&err),
            "Die Aufnahme konnte nicht gespeichert werden: Kein Speicherplatz mehr frei (/x)"
        );
    }

    /// Meldungen von macOS und den Bibliotheken sind englisch.
    #[test]
    fn technical_causes_stay_out_of_the_window() {
        let raw = || io::Error::other("Input/output error");
        let image = || image::ImageError::IoError(raw());
        let json = || serde_json::from_str::<u8>("x").unwrap_err();
        let trash = || trash::Error::Unknown {
            description: "The file couldn’t be moved".into(),
        };
        let store = |source| StoreError::Io {
            path: "/x".into(),
            source,
        };
        let unsaved = |cause: Option<StoreError>| OutputError::Unsaved(cause.map(Arc::new));
        let no_dir = io::Error::new(io::ErrorKind::NotADirectory, "/x ist kein Ordner");
        for (text, expected) in [
            (
                capture_failed(&CaptureError::System("The user declined".into())),
                "Aufnahme fehlgeschlagen: macOS hat kein Bild geliefert",
            ),
            (
                capture_failed(&CaptureError::Overlay("window not found".into())),
                OVERLAY_NOT_OPENED,
            ),
            (
                capture_failed(&CaptureError::Store(image().into())),
                "Die Aufnahme konnte nicht gespeichert werden: Das Bild ließ sich nicht als PNG schreiben",
            ),
            (
                rename_failed(&json().into()),
                "Umbenennen fehlgeschlagen: Die Metadaten ließen sich nicht schreiben",
            ),
            (
                load_failed(&store(raw())),
                "Die Library konnte nicht gelesen werden: Unerwarteter Fehler beim Dateizugriff (/x)",
            ),
            (
                delete_failed("a", &trash().into()),
                "„a“ konnte nicht gelöscht werden: Der Papierkorb hat die Aufnahme nicht angenommen",
            ),
            (
                copy_failed(&raw().into()),
                "Kopieren fehlgeschlagen: Unerwarteter Fehler beim Dateizugriff",
            ),
            (
                drag_failed("a", &no_dir.into()),
                "Herausziehen von „a“ fehlgeschlagen: Statt eines Ordners liegt dort etwas anderes",
            ),
            (
                edits_failed(&StoreError::Edits(json())),
                "Speichern fehlgeschlagen: Die Bearbeitung ließ sich nicht schreiben",
            ),
            (
                copy_failed(&unsaved(Some(store(io::ErrorKind::StorageFull.into())))),
                "Kopieren fehlgeschlagen: Die letzte Änderung ist nicht gespeichert (Kein Speicherplatz mehr frei)",
            ),
            (
                copy_failed(&unsaved(None)),
                "Kopieren fehlgeschlagen: Die letzte Änderung ist nicht gespeichert (Das Speichern wurde abgebrochen)",
            ),
            (
                drag_failed(
                    "a",
                    &unsaved(Some(StoreError::Render("bad context".into()))),
                ),
                "Herausziehen von „a“ fehlgeschlagen: Die letzte Änderung ist nicht gespeichert (Das bearbeitete Bild ließ sich nicht erzeugen)",
            ),
            (
                copy_failed(&OutputError::Broken(BrokenReason::NewerEdits)),
                "Kopieren fehlgeschlagen: Mit einer neueren Version von Rustndrag bearbeitet",
            ),
            (
                broken_reason(
                    Path::new("/x/b"),
                    &BrokenReason::Unreadable {
                        file: "meta.json",
                        source: raw(),
                    },
                ),
                "b: meta.json ist nicht lesbar: Unerwarteter Fehler beim Dateizugriff",
            ),
        ] {
            assert_eq!(text, expected);
        }
    }

    #[test]
    fn unsaved_captures_are_named_and_counted() {
        let text =
            |others| quit_unsaved("a", others, "Speichern fehlgeschlagen: Zugriff verweigert");
        assert!(text(0).contains("Änderungen an „a“ nicht"), "{}", text(0));
        assert!(text(1).contains("an „a“ und einer weiteren Aufnahme nicht"));
        assert!(text(2).contains("an „a“ und 2 weiteren Aufnahmen nicht"));
        // Manche Gründe enden schon mit einem Punkt.
        let refused = quit_unsaved("a", 0, EDITS_WHILE_QUITTING);
        assert!(!refused.contains(".."), "{refused}");
    }

    #[test]
    fn copying_several_says_that_only_the_first_is_taken() {
        assert_eq!(selection_status(0, 7), "0 von 7 ausgewählt");
        assert_eq!(
            selection_status(3, 7),
            "3 von 7 ausgewählt, ⌘C kopiert nur das erste Bild"
        );
    }
}
