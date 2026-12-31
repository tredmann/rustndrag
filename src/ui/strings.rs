//! Alle sichtbaren Texte der Oberfläche, samt Mehrzahlformen und Fehlermeldungen.

use std::io;
use std::path::Path;

use crate::capture::CaptureError;
use crate::hotkeys::{Code, HotKey, HotkeyError, Modifiers};
use crate::library::{CaptureMode, StoreError};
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

pub const OVERLAY_NOT_OPENED: &str =
    "Aufnahme fehlgeschlagen: Die Auswahl konnte nicht geöffnet werden";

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

/// „1 Eintrag“, „2 Einträge“.
pub fn entries(count: usize) -> String {
    match count {
        1 => "1 Eintrag".to_string(),
        _ => format!("{count} Einträge"),
    }
}

pub fn selection_status(selected: usize, total: usize) -> String {
    format!("{selected} von {total} ausgewählt")
}

pub fn broken_entries(count: usize) -> String {
    let verb = if count == 1 { "konnte" } else { "konnten" };
    format!("{} {verb} nicht gelesen werden", entries(count))
}

pub fn broken_reason(dir: &Path, reason: &str) -> String {
    let name = dir.file_name().unwrap_or(dir.as_os_str());
    format!("{}: {reason}", name.to_string_lossy())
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
        CaptureError::System(cause) => format!("Aufnahme fehlgeschlagen: {cause}"),
        CaptureError::Overlay(_) => OVERLAY_NOT_OPENED.to_string(),
        err => format!("Aufnahme fehlgeschlagen: {err}"),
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

pub fn copy_failed(err: &io::Error) -> String {
    format!("Kopieren fehlgeschlagen: {}", io_error(err))
}

pub fn drag_failed(name: &str, err: &io::Error) -> String {
    format!(
        "Herausziehen von „{name}“ fehlgeschlagen: {}",
        io_error(err)
    )
}

pub fn drag_cleanup_failed(err: &io::Error) -> String {
    format!(
        "Alte Dateien vom Herausziehen konnten nicht entfernt werden: {}",
        io_error(err)
    )
}

pub fn settings_reset(backup: &Path) -> String {
    format!(
        "Die Einstellungen waren defekt und wurden zurückgesetzt. Die alte Datei liegt unter {}.",
        backup.display()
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

fn job_name(job: Job) -> &'static str {
    match job {
        Job::Capture => "Aufnahme speichern",
        Job::Rename => "Umbenennen",
        Job::Delete => "Löschen",
        Job::Copy => "Kopieren",
        Job::Settings => "Einstellungen speichern",
    }
}

pub fn window_not_opened(cause: &str) -> String {
    format!("Das Library-Fenster konnte nicht geöffnet werden: {cause}")
}

pub fn settings_not_opened(cause: &str) -> String {
    format!("Die Einstellungen konnten nicht geöffnet werden: {cause}")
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
        err => err.to_string(),
    }
}

/// Häufige Ursachen auf Deutsch. Seltene behalten den Text des Systems.
fn io_error(err: &io::Error) -> String {
    let text = match err.kind() {
        io::ErrorKind::NotFound => "Datei oder Ordner nicht gefunden",
        io::ErrorKind::PermissionDenied => "Zugriff verweigert",
        io::ErrorKind::StorageFull => "Kein Speicherplatz mehr frei",
        io::ErrorKind::ReadOnlyFilesystem => "Das Volume ist schreibgeschützt",
        _ => return err.to_string(),
    };
    text.to_string()
}

fn trash_error(err: &trash::Error) -> String {
    match err {
        trash::Error::CouldNotAccess { target } => format!("Kein Zugriff auf {target}"),
        trash::Error::CanonicalizePath { original } => {
            format!("Ordner nicht gefunden ({})", original.display())
        }
        trash::Error::Unknown { description } | trash::Error::Os { description, .. } => {
            description.clone()
        }
        err => err.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
