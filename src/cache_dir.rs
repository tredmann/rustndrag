//! Aufräumen im Cache, ohne je etwas außerhalb der eigenen Unterordner anzufassen.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

/// `<cache>/<name>`, wenn es ein echter Ordner ist. Ein Link könnte aus dem
/// Cache hinausführen und gilt als Fehler.
pub(crate) fn own_dir(cache: &Path, name: &str) -> io::Result<Option<PathBuf>> {
    let dir = cache.join(name);
    match fs::symlink_metadata(&dir) {
        Ok(meta) if meta.is_dir() => Ok(Some(dir)),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            format!("{} ist kein Ordner", dir.display()),
        )),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// Lehnt Ids ab, die als Pfad aus dem Ordner hinausführen, etwa `..`.
pub(crate) fn check_id(id: &str) -> io::Result<()> {
    let mut parts = Path::new(id).components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(part)), None) if part == id => Ok(()),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("„{id}“ ist keine gültige Id"),
        )),
    }
}

/// Dass die Datei schon fehlt, ist beim Aufräumen kein Fehler.
pub(crate) fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// Wendet `clean` auf jeden Namen in `dir` an. Schlägt etwas fehl, geht es mit
/// dem Rest weiter; zurück kommt der erste Fehler.
pub(crate) fn for_each_name(
    dir: &Path,
    mut clean: impl FnMut(&str) -> io::Result<()>,
) -> io::Result<()> {
    let mut first_error = None;
    for dirent in fs::read_dir(dir)? {
        let result = dirent.and_then(|dirent| match dirent.file_name().to_str() {
            Some(name) => clean(name),
            // Eigene Namen sind immer gültiges UTF-8.
            None => Ok(()),
        });
        if let Err(err) = result {
            first_error.get_or_insert(err);
        }
    }
    first_error.map_or(Ok(()), Err)
}
