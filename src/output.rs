use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use gpui::{ClipboardItem, Image, ImageFormat};

use crate::cache_dir::{check_id, for_each_name, ignore_missing, make_own_dir, own_dir};
use crate::library::Entry;

const MAX_NAME_BYTES: usize = 200;
const FALLBACK_NAME: &str = "screenshot";
const DRAG_DIR: &str = "drag";

/// `~/Library/Caches/app.rustndrag.Rustndrag`; `None`, wenn `$HOME` fehlt.
pub fn default_cache_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|home| !home.is_empty())?;
    Some(
        PathBuf::from(home)
            .join("Library")
            .join("Caches")
            .join("app.rustndrag.Rustndrag"),
    )
}

/// Macht aus einem Anzeigenamen einen Dateinamen ohne Endung: `/` und `:`
/// werden zu `-`, Steuerzeichen zu Leerzeichen, Leerraum an den Rändern und
/// führende Punkte entfallen, die Länge ist auf 200 Bytes begrenzt.
pub fn safe_file_name(name: &str) -> String {
    let mut name: String = name
        .chars()
        .map(|c| match c {
            '/' | ':' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    loop {
        let trimmed = name.trim().trim_start_matches('.');
        if trimmed.len() == name.len() {
            break;
        }
        name = trimmed.to_string();
    }
    let mut end = name.len().min(MAX_NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name.truncate(end);
    name.truncate(name.trim_end().len());
    if name.is_empty() {
        FALLBACK_NAME.to_string()
    } else {
        name
    }
}

/// Kopiert `source`, die Datei aus `Store::output`, nach
/// `<cache>/drag/<id>/<name>.png` und lässt in diesem Ordner nur diese Datei
/// liegen. `source` wird nur gelesen.
pub fn prepare_drag_file(entry: &Entry, source: &Path, cache: &Path) -> io::Result<PathBuf> {
    check_id(&entry.id)?;
    fs::create_dir_all(cache)?;
    // Unten wird in `dir` gelöscht. Als Link könnte er in die Library führen.
    let dir = make_own_dir(&make_own_dir(cache, DRAG_DIR)?, &entry.id)?;
    let file_name = format!("{}.png", safe_file_name(&entry.meta.name));
    let target = dir.join(&file_name);
    // Kopieren würde einem Link folgen und sein Ziel überschreiben.
    ignore_missing(fs::remove_file(&target))?;
    fs::copy(source, &target)?;
    // Ein Klon auf APFS behält den alten Zeitstempel; `cleanup_drag_files`
    // würde die Datei sonst mitten im Ziehen löschen.
    File::open(&target)?.set_modified(SystemTime::now())?;

    for dirent in fs::read_dir(&dir)? {
        let dirent = dirent?;
        if dirent.file_name() == file_name.as_str() {
            continue;
        }
        let path = dirent.path();
        if dirent.file_type()?.is_dir() {
            fs::remove_dir_all(path)?;
        } else {
            fs::remove_file(path)?;
        }
    }
    // Wurde der Eintrag inzwischen gelöscht, lief das Aufräumen vielleicht schon.
    if !entry.original_path().exists() {
        remove_drag_files(&entry.id, cache)?;
        return Err(io::ErrorKind::NotFound.into());
    }
    Ok(target)
}

/// Entfernt die Ziehdatei eines gelöschten Eintrags samt ihrem Ordner.
pub fn remove_drag_files(id: &str, cache: &Path) -> io::Result<()> {
    check_id(id)?;
    let Some(drag) = own_dir(cache, DRAG_DIR)? else {
        return Ok(());
    };
    match own_dir(&drag, id)? {
        Some(dir) => ignore_missing(fs::remove_dir_all(dir)),
        None => Ok(()),
    }
}

/// Entfernt die Ziehdateien aller Einträge, die es laut `exists` nicht mehr gibt.
pub fn sweep_drag_files(cache: &Path, exists: impl Fn(&str) -> bool) -> io::Result<()> {
    let Some(drag) = own_dir(cache, DRAG_DIR)? else {
        return Ok(());
    };
    for_each_name(&drag, |id| {
        // Lose Dateien und Links sind nicht von uns.
        match fs::symlink_metadata(drag.join(id)) {
            Ok(meta) if meta.is_dir() && !exists(id) => remove_drag_files(id, cache),
            Ok(_) => Ok(()),
            Err(err) => ignore_missing(Err(err)),
        }
    })
}

/// Baut den Zwischenablage-Inhalt aus `source`, der Datei aus `Store::output`;
/// geschrieben wird er von der Oberfläche.
pub fn clipboard_item(source: &Path) -> io::Result<ClipboardItem> {
    let bytes = fs::read(source)?;
    let image = Image::from_bytes(ImageFormat::Png, bytes);
    Ok(ClipboardItem::new_image(&image))
}

/// Entfernt Dateien unter `<cache>/drag`, die vor mehr als `older_than`
/// zuletzt geändert wurden, und danach leer gewordene `<id>`-Ordner. Ein
/// fehlender Ordner ist kein Fehler, auch wenn er erst mittendrin verschwindet:
/// Beim Start räumt `sweep_drag_files` zugleich auf. Schlägt etwas fehl, wird mit dem Rest
/// weitergemacht und am Ende der erste Fehler zurückgegeben.
pub fn cleanup_drag_files(cache: &Path, older_than: Duration) -> io::Result<()> {
    let Some(drag) = own_dir(cache, DRAG_DIR)? else {
        return Ok(());
    };
    let ids = fs::read_dir(&drag)?;
    let now = SystemTime::now();
    let mut first_error = None;
    let mut note = |result: io::Result<()>| {
        if let Err(err) = result {
            eprintln!("Ziehdatei nicht aufgeräumt: {err}");
            first_error.get_or_insert(err);
        }
    };
    for id in ids {
        match id {
            Ok(id) => note(ignore_missing(cleanup_id_dir(&id.path(), now, older_than))),
            Err(err) => note(Err(err)),
        }
    }
    match first_error {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

fn cleanup_id_dir(dir: &Path, now: SystemTime, older_than: Duration) -> io::Result<()> {
    // Kein Ordner (oder ein Link darauf): nicht unser Inhalt.
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Ok(());
    }
    let mut first_error = None;
    let mut remaining = 0usize;
    for dirent in fs::read_dir(dir)? {
        let result = dirent.and_then(|dirent| {
            // Verschwundenes ist schon aufgeräumt und zählt nicht als Rest.
            let meta = dirent.metadata()?;
            let age = now.duration_since(meta.modified()?).unwrap_or_default();
            if meta.is_file() && age > older_than {
                fs::remove_file(dirent.path())
            } else {
                remaining += 1;
                Ok(())
            }
        });
        if let Err(err) = ignore_missing(result) {
            remaining += 1;
            first_error.get_or_insert(err);
        }
    }
    if remaining == 0
        && let Err(err) = ignore_missing(fs::remove_dir(dir))
    {
        first_error.get_or_insert(err);
    }
    match first_error {
        Some(err) => Err(err),
        None => Ok(()),
    }
}
