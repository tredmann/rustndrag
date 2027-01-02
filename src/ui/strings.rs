//! Alle sichtbaren Texte der Oberfläche: der einzige Zugang zu den Sprachdateien in
//! `locales/` und welche Meldung zu welchem Fehler gehört.

use std::fmt::Display;
use std::io;
use std::path::Path;

use gpui::SharedString;
use image::ImageError;

use super::language::{Plural, current};
use crate::capture::CaptureError;
use crate::edit::Color;
use crate::hotkeys::{Code, HotKey, HotkeyError, Modifiers};
use crate::library::{BrokenReason, CaptureMode, OutputError, StoreError};
use crate::settings::SettingsProblem;
use crate::thumbs::ThumbError;
use crate::ui::Job;

pub const APP_NAME: &str = "Rustndrag";

/// Ein Text in der Sprache der App. Der Schlüssel steht immer als Literal da, damit
/// ein Test findet, was in den Sprachdateien fehlt.
macro_rules! text {
    ($key:tt $(, $name:ident = $value:expr)* $(,)?) => {
        rust_i18n::t!($key, locale = current().code() $(, $name = $value)*).into_owned()
    };
}

/// Texte ohne Platzhalter, jeder als Funktion mit dem Namen seines Schlüssels.
macro_rules! plain_texts {
    ($($(#[$doc:meta])* $name:ident,)*) => {
        $($(#[$doc])* pub fn $name() -> SharedString {
            crate::_rust_i18n_translate(current().code(), stringify!($name))
                .into_owned()
                .into()
        })*

        #[cfg(test)]
        const PLAIN: &[&str] = &[$(stringify!($name)),*];
    };
}

plain_texts! {
    region,
    window,
    screen,
    menu_capture,
    menu_check_updates,
    menu_quit,
    menu_settings,
    search,
    name,
    zoom,
    loading,
    empty,
    no_thumbnail,
    show_in_finder,
    dismiss,
    cut,
    copy,
    edit,
    paste,
    select_all,
    permission_title,
    permission_detail,
    open_system_settings,
    cancel,
    quitting,
    quit_after_failure,
    window_not_opened,
    settings_not_opened,
    editor_not_opened,
    overlay_not_opened,
    image_unreadable,
    thumbnail_not_cached,
    preview_file_missing,
    preview_not_opened,
    /// Eine Änderung kam, während die App schon beendet wurde.
    edits_while_quitting,
    select,
    crop,
    rect,
    arrow,
    text_tool,
    original,
    original_hint,
    drag_out,
    drag_out_hint,
    drag_out_waits,
    drag_out_failed,
    drag_out_unsaved,
    color_label,
    line,
    text_size,
    editor_loading,
    closing_after_save,
    close_discards,
    /// Nur die Meldung, der Stand bleibt ungespeichert.
    hide_message,
    drag_timeout,
    settings,
    settings_capture,
    show_cursor,
    show_cursor_hint,
    window_shadow,
    window_shadow_hint,
    dim,
    crosshair,
    all_displays,
    all_displays_hint,
    after_capture,
    after_capture_show,
    after_capture_edit,
    after_capture_stay,
    settings_names,
    name_prefix,
    name_prefix_empty,
    name_digits,
    settings_hotkeys,
    settings_updates,
    check_updates,
    check_updates_hint,
    install_updates,
    install_updates_hint,
    hotkeys_hint,
    hotkey_none,
    hotkey_recording,
    hotkey_clear,
    no_home,
    empty_library_variable,
}

/// Name und Taste eines Werkzeugs, „Pfeil (A)“.
pub fn tool(name: &str, key: &str) -> String {
    format!("{name} ({key})")
}

pub fn color(color: Color) -> SharedString {
    match color {
        Color::Red => text!("color.red"),
        Color::Orange => text!("color.orange"),
        Color::Yellow => text!("color.yellow"),
        Color::Green => text!("color.green"),
        Color::Blue => text!("color.blue"),
        Color::Violet => text!("color.violet"),
        Color::Black => text!("color.black"),
        Color::White => text!("color.white"),
    }
    .into()
}

pub fn color_hint(chosen: Color) -> String {
    text!("color_hint", color = color(chosen))
}

pub fn line_hint(points: f64) -> String {
    if points == 1. {
        text!("line_hint.one", points = points)
    } else {
        text!("line_hint.other", points = points)
    }
}

pub fn text_size_hint(points: f64) -> String {
    text!("text_size_hint", points = points)
}

/// „1 Eintrag“, „2 Einträge“.
pub fn entries(count: usize) -> String {
    match current().plural(count) {
        Plural::One => text!("entries.one", count = count),
        Plural::Other => text!("entries.other", count = count),
    }
}

/// „6 Treffer“, „1 result“.
pub fn hits(count: usize) -> String {
    match current().plural(count) {
        Plural::One => text!("hits.one", count = count),
        Plural::Other => text!("hits.other", count = count),
    }
}

/// „3 von 16“, die Zahl der gewählten Bilder.
pub fn selection_count(selected: usize, total: usize) -> String {
    text!("selection_count", selected = selected, total = total)
}

/// Hinweis bei mehreren gewählten Bildern: ⌘C nimmt nur das erste.
pub fn selection_status(selected: usize, total: usize) -> String {
    text!("selection_status", selected = selected, total = total)
}

pub fn broken_entries(count: usize) -> String {
    match current().plural(count) {
        Plural::One => text!("broken_entries.one", count = count),
        Plural::Other => text!("broken_entries.other", count = count),
    }
}

pub fn broken_reason(dir: &Path, reason: &BrokenReason) -> String {
    let name = dir.file_name().unwrap_or(dir.as_os_str()).to_string_lossy();
    format!("{name}: {}", broken_cause(reason))
}

fn broken_cause(reason: &BrokenReason) -> String {
    let invalid = |file: &str, err: &serde_json::Error| {
        text!(
            "broken.invalid",
            file = file,
            line = err.line(),
            column = err.column()
        )
    };
    match reason {
        BrokenReason::Missing { file } => text!("broken.missing", file = file),
        BrokenReason::Unreadable { file, source } => {
            let cause = known_io_error(source).unwrap_or_else(unknown_io_error);
            text!("broken.unreadable", file = file, cause = cause)
        }
        BrokenReason::InvalidMeta(err) => invalid("meta.json", err),
        BrokenReason::NewerMeta => text!("broken.newer_meta"),
        BrokenReason::InvalidEdits(err) => invalid("edits.json", err),
        BrokenReason::NewerEdits => text!("broken.newer_edits"),
        BrokenReason::Unfinished => text!("broken.unfinished"),
    }
}

pub fn thumbnail_error(err: &ThumbError) -> SharedString {
    match err {
        ThumbError::Original(_) => image_unreadable(),
        ThumbError::Cache(_) => thumbnail_not_cached(),
    }
}

pub fn no_hits(query: &str) -> String {
    text!("no_hits", query = query)
}

/// Dezimale Einheiten wie im Finder: „512 Byte“, „84 KB“, „1,8 MB“.
pub fn file_size(bytes: u64) -> String {
    const KB: f64 = 1e3;
    const MB: f64 = 1e6;
    const GB: f64 = 1e9;
    let size = bytes as f64;
    let decimal = |value: f64| format!("{value:.1}").replace('.', &text!("decimal_separator"));
    if size < KB {
        match current().plural(bytes as usize) {
            Plural::One => text!("file_size.byte.one", size = bytes),
            Plural::Other => text!("file_size.byte.other", size = bytes),
        }
    } else if size < 999.5 * KB {
        text!("file_size.kb", size = format!("{:.0}", size / KB))
    } else if size < 999.95 * MB {
        text!("file_size.mb", size = decimal(size / MB))
    } else {
        text!("file_size.gb", size = decimal(size / GB))
    }
}

pub fn capture_failed(err: &CaptureError) -> String {
    match err {
        CaptureError::Store(err) => text!("capture_failed.store", cause = store_error(err)),
        CaptureError::PermissionMissing => permission_title().to_string(),
        CaptureError::DisplayGone => text!("capture_failed.display_gone"),
        CaptureError::WindowGone => text!("capture_failed.window_gone"),
        CaptureError::System(cause) => logged(text!("capture_failed.system"), cause),
        CaptureError::Overlay(cause) => logged(overlay_not_opened().to_string(), cause),
    }
}

pub fn open_failed(err: &StoreError) -> String {
    text!("open_failed", cause = store_error(err))
}

pub fn load_failed(err: &StoreError) -> String {
    text!("load_failed", cause = store_error(err))
}

pub fn rename_failed(err: &StoreError) -> String {
    text!("rename_failed", cause = store_error(err))
}

pub fn delete_failed(name: &str, err: &StoreError) -> String {
    text!("delete_failed", name = name, cause = store_error(err))
}

pub fn delete_rejected(err: &StoreError) -> String {
    text!("delete_rejected", cause = store_error(err))
}

pub fn copy_failed(err: &OutputError) -> String {
    text!("copy_failed", cause = output_error(err))
}

pub fn edits_failed(err: &StoreError) -> String {
    text!("edits_failed", cause = store_error(err))
}

/// Der Editor kann das Original nicht zeigen.
pub fn editor_failed(err: &ImageError) -> String {
    match err {
        ImageError::IoError(err) => text!("editor_failed", cause = io_error(err)),
        err => logged(image_unreadable().to_string(), err),
    }
}

pub fn crop_dropped(name: &str) -> String {
    text!("crop_dropped", name = name)
}

pub fn preview_failed(name: &str, reason: &str) -> String {
    text!("preview_failed", name = name, cause = reason)
}

pub fn drag_failed(name: &str, err: &OutputError) -> String {
    text!("drag_failed", name = name, cause = output_error(err))
}

pub fn drag_cleanup_failed(err: &io::Error) -> String {
    text!("drag_cleanup_failed", cause = io_error(err))
}

pub fn settings_problem(problem: &SettingsProblem) -> String {
    match problem {
        SettingsProblem::Reset(backup) => {
            text!("settings_problem.reset", path = backup.display())
        }
        SettingsProblem::Unreadable { path, source } => text!(
            "settings_problem.unreadable",
            cause = io_error(source),
            path = path.display()
        ),
        SettingsProblem::NotBackedUp { path, source } => text!(
            "settings_problem.not_backed_up",
            cause = io_error(source),
            path = path.display()
        ),
    }
}

pub fn settings_not_saved(err: &io::Error) -> String {
    text!("settings_not_saved", cause = io_error(err))
}

pub fn updater_failed(cause: &str) -> String {
    text!("updater_failed", cause = cause)
}

pub fn quit_timeout(pending: &[Job]) -> String {
    let pending: Vec<String> = pending.iter().map(|job| job_name(*job)).collect();
    text!("quit_timeout", jobs = pending.join(", "))
}

/// `error` ist der ganze Satz aus `edits_failed` oder `edits_while_quitting`.
pub fn quit_unsaved(name: &str, others: usize, error: &str) -> String {
    let error = error.trim_end_matches('.');
    if others == 0 {
        return text!("quit_unsaved.alone", name = name, error = error);
    }
    match current().plural(others) {
        Plural::One => text!(
            "quit_unsaved.one",
            name = name,
            count = others,
            error = error
        ),
        Plural::Other => text!(
            "quit_unsaved.other",
            name = name,
            count = others,
            error = error
        ),
    }
}

fn job_name(job: Job) -> String {
    match job {
        Job::Capture => text!("job.capture"),
        Job::Rename => text!("job.rename"),
        Job::Delete => text!("job.delete"),
        Job::Edit => text!("job.edit"),
        Job::Copy => text!("job.copy"),
        Job::Drag => text!("job.drag"),
        Job::Settings => text!("job.settings"),
    }
}

pub fn name_example(name: &str) -> String {
    text!("name_example", name = name)
}

pub fn mode(mode: CaptureMode) -> SharedString {
    match mode {
        CaptureMode::Region => region(),
        CaptureMode::Window => window(),
        CaptureMode::Screen => screen(),
    }
}

pub fn hotkey_failed(failed: CaptureMode, err: &HotkeyError) -> String {
    text!(
        "hotkey_failed",
        mode = mode(failed),
        cause = hotkey_error(err)
    )
}

pub fn hotkey_error(err: &HotkeyError) -> String {
    match err {
        HotkeyError::Invalid => text!("hotkey_error.invalid"),
        HotkeyError::NeedsModifier => text!("hotkey_error.needs_modifier"),
        HotkeyError::Duplicate(other) => text!("hotkey_error.duplicate", mode = mode(*other)),
        HotkeyError::Taken => text!("hotkey_error.taken"),
        HotkeyError::System(_) => text!("hotkey_error.system"),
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
        (Some(name), _) => name,
        // Der Ziffernblock schreibt dieselben Zeichen wie andere Tasten.
        (None, Some(label)) if code.starts_with("Numpad") => text!("key.numpad", key = label),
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
fn special_key(key: Code) -> Option<String> {
    let symbol = match key {
        Code::Space => return Some(text!("key.space")),
        Code::Enter => "↩",
        Code::NumpadEnter => "⌤",
        Code::Tab => "⇥",
        Code::Backspace => "⌫",
        Code::Delete => "⌦",
        Code::Insert => return Some(text!("key.insert")),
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
    };
    Some(symbol.to_string())
}

fn store_error(err: &StoreError) -> String {
    match err {
        StoreError::Io { path, source } => {
            format!("{} ({})", io_error(source), path.display())
        }
        StoreError::Trash(err) => trash_error(err),
        StoreError::Image(err) => logged(text!("store_error.image"), err),
        StoreError::Render(err) => logged(text!("store_error.render"), err),
        StoreError::Json(err) => logged(text!("store_error.meta"), err),
        StoreError::Edits(err) => logged(text!("store_error.edits"), err),
        StoreError::Broken { reason, .. } => broken_cause(reason),
        StoreError::EmptyName => text!("store_error.empty_name"),
    }
}

pub fn output_error(err: &OutputError) -> String {
    let unsaved = match err {
        OutputError::Unsaved(Some(cause)) => match &**cause {
            // Der Pfad wäre eine Klammer in der Klammer.
            StoreError::Io { source, .. } => io_error(source),
            cause => store_error(cause),
        },
        OutputError::Unsaved(None) => text!("save_cancelled"),
        OutputError::Io(err) => return io_error(err),
        OutputError::Broken(reason) => return broken_cause(reason),
        OutputError::Render(err) => return logged(text!("store_error.render"), err),
    };
    text!("unsaved", cause = unsaved)
}

fn unknown_io_error() -> String {
    text!("io_error.unknown")
}

/// Häufige Ursachen übersetzt, `None` bei seltenen.
fn known_io_error(err: &io::Error) -> Option<String> {
    Some(match err.kind() {
        io::ErrorKind::NotFound => text!("io_error.not_found"),
        io::ErrorKind::PermissionDenied => text!("io_error.permission_denied"),
        io::ErrorKind::StorageFull => text!("io_error.storage_full"),
        io::ErrorKind::ReadOnlyFilesystem => text!("io_error.read_only"),
        io::ErrorKind::IsADirectory => text!("io_error.is_a_directory"),
        io::ErrorKind::NotADirectory => text!("io_error.not_a_directory"),
        _ => return None,
    })
}

fn io_error(err: &io::Error) -> String {
    known_io_error(err).unwrap_or_else(|| logged(unknown_io_error(), err))
}

/// `text` für das Fenster. Die technische Ursache, oft englisch, steht nur im
/// Protokoll. Deshalb nicht beim Zeichnen aufrufen.
fn logged(text: String, cause: impl Display) -> String {
    eprintln!("{text}: {cause}");
    text
}

fn trash_error(err: &trash::Error) -> String {
    match err {
        trash::Error::CouldNotAccess { target } => text!("trash_error.no_access", path = target),
        trash::Error::CanonicalizePath { original } => {
            text!("trash_error.not_found", path = original.display())
        }
        err => logged(text!("trash_error.rejected"), err),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::Arc;

    use super::*;
    use crate::ui::language::{Language, with_language};

    #[test]
    fn editor_hints_name_value_and_key() {
        assert_eq!(tool(&arrow(), "A"), "Pfeil (A)");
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
        assert_eq!(edit(), "Bearbeiten");
        assert_eq!(hits(1), "1 Treffer");
        assert_eq!(hits(6), "6 Treffer");
        assert_eq!(selection_count(1, 16), "1 von 16");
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
                "Aufnahme fehlgeschlagen: Die Auswahl konnte nicht geöffnet werden",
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
        let refused = quit_unsaved("a", 0, &edits_while_quitting());
        assert!(!refused.contains(".."), "{refused}");
    }

    #[test]
    fn copying_several_says_that_only_the_first_is_taken() {
        assert_eq!(
            selection_status(3, 7),
            "3 von 7 ausgewählt, ⌘C kopiert nur das erste Bild"
        );
    }

    #[test]
    fn english_texts() {
        with_language(Language::English, || {
            assert_eq!(tool(&arrow(), "A"), "Arrow (A)");
            assert_eq!(line_hint(1.), "Line: 1 point");
            assert_eq!(line_hint(12.), "Line: 12 points");
            assert_eq!(entries(0), "0 entries");
            assert_eq!(entries(1), "1 entry");
            assert_eq!(entries(2), "2 entries");
            assert_eq!(broken_entries(1), "1 entry couldn’t be read");
            assert_eq!(broken_entries(2), "2 entries couldn’t be read");
            assert_eq!(
                selection_status(3, 7),
                "3 of 7 selected, ⌘C copies only the first image"
            );
            assert_eq!(edit(), "Edit");
            assert_eq!(hits(1), "1 result");
            assert_eq!(hits(6), "6 results");
            assert_eq!(selection_count(3, 16), "3 of 16");
            assert_eq!(file_size(512), "512 bytes");
            assert_eq!(file_size(1_800_000), "1.8 MB");
            assert_eq!(no_hits("x"), "No results for “x”.");
            assert_eq!(
                copy_failed(&OutputError::Unsaved(None)),
                "Copy failed: The last change isn’t saved (Saving was cancelled)"
            );
            let unsaved = quit_unsaved("a", 1, "Save failed: Access denied");
            assert!(unsaved.contains("“a” and one other capture"), "{unsaved}");
        });
    }

    #[test]
    fn names_are_inserted_literally() {
        for language in Language::ALL {
            with_language(language, || {
                for text in [crop_dropped("%{error}"), quit_unsaved("%{error}", 0, "x")] {
                    assert!(text.contains("%{error}"), "{text}");
                }
            });
        }
    }

    fn texts_of(language: Language) -> BTreeMap<String, String> {
        crate::_rust_i18n_backend()
            .messages_for_locale(language.code())
            .expect("keine Texte")
            .into_iter()
            .map(|(key, text)| (key.into_owned(), text.into_owned()))
            .collect()
    }

    fn placeholders(text: &str) -> BTreeSet<&str> {
        text.split("%{")
            .skip(1)
            .map(|rest| rest.split_once('}').expect("Platzhalter ohne Ende").0)
            .collect()
    }

    #[test]
    fn languages_have_the_same_texts() {
        let english = texts_of(Language::English);
        for language in Language::ALL {
            let texts = texts_of(language);
            let code = language.code();
            let missing: Vec<_> = english.keys().filter(|k| !texts.contains_key(*k)).collect();
            let extra: Vec<_> = texts.keys().filter(|k| !english.contains_key(*k)).collect();
            assert!(
                missing.is_empty() && extra.is_empty(),
                "{code}: es fehlen {missing:?}, zu viel sind {extra:?}"
            );
            for (key, text) in &texts {
                assert!(!text.trim().is_empty(), "{code}: {key} ist leer");
                assert_eq!(
                    placeholders(text),
                    placeholders(&english[key]),
                    "{code}: {key}"
                );
            }
        }
    }

    /// Im Französischen gehört auch 0 zur Einzahl, die Zahl darf also nicht fest sein.
    #[test]
    fn singular_texts_name_the_count() {
        for language in Language::ALL {
            let texts = texts_of(language);
            for key in ["entries.one", "hits.one", "broken_entries.one"] {
                assert!(placeholders(&texts[key]).contains("count"), "{key}");
            }
        }
    }

    #[test]
    fn used_texts_exist() {
        let source = include_str!("strings.rs");
        let code = source.split("#[cfg(test)]\nmod tests").next().unwrap();
        let used: BTreeSet<String> = code
            .split("text!(")
            .skip(1)
            .filter_map(|rest| rest.trim_start().strip_prefix('"')?.split('"').next())
            .chain(PLAIN.iter().copied())
            .map(str::to_string)
            .collect();
        let existing: BTreeSet<String> = texts_of(Language::English).into_keys().collect();
        assert_eq!(used, existing);
    }
}
