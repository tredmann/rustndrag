use std::collections::hash_map::RandomState;
use std::fs::{self, File};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};
use image::ImageFormat;

use super::entry::{Entry, LoadResult, META_FILE, Meta, NewEntry, ORIGINAL_FILE};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("Dateizugriff fehlgeschlagen ({}): {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("Bild konnte nicht als PNG geschrieben werden: {0}")]
    Image(#[from] image::ImageError),
    #[error("Metadaten konnten nicht geschrieben werden: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Der Name darf nicht leer sein")]
    EmptyName,
    #[error("Papierkorb fehlgeschlagen: {0}")]
    Trash(#[from] trash::Error),
}

fn io_err(path: &Path) -> impl FnOnce(io::Error) -> StoreError + '_ {
    move |source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Die Bibliothek im Wurzelordner. Hält nur den Pfad und ist billig zu klonen.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn open(root: PathBuf) -> Result<Store, StoreError> {
        fs::create_dir_all(&root).map_err(io_err(&root))?;
        Ok(Store { root })
    }

    pub fn load(&self) -> Result<LoadResult, StoreError> {
        let mut result = LoadResult {
            entries: Vec::new(),
            broken: Vec::new(),
        };
        for dirent in fs::read_dir(&self.root).map_err(io_err(&self.root))? {
            let dirent = dirent.map_err(io_err(&self.root))?;
            let name = dirent.file_name().to_string_lossy().into_owned();
            // Versteckte Einträge (.DS_Store, .tmp-*) und lose Dateien gehören nicht dazu.
            if name.starts_with('.') || !dirent.path().is_dir() {
                continue;
            }
            let dir = dirent.path();
            match read_entry(name, dir.clone()) {
                Ok(entry) => result.entries.push(entry),
                Err(reason) => result.broken.push((dir, reason)),
            }
        }
        Ok(result)
    }

    /// Ob es zu `id` noch einen Ordner gibt, auch einen defekten. Im Zweifel ja:
    /// Danach wird entschieden, ob Kopien gelöscht werden.
    pub fn contains(&self, id: &str) -> bool {
        let is_missing = |path: &Path| matches!(fs::symlink_metadata(path), Err(err) if err.kind() == io::ErrorKind::NotFound);
        is_missing(&self.root) || !is_missing(&self.root.join(id))
    }

    pub fn add(&self, mut new: NewEntry) -> Result<Entry, StoreError> {
        new.meta.width = new.image.width();
        new.meta.height = new.image.height();
        let id = new_id(new.meta.captured_at);
        let tmp_dir = self.root.join(format!(".tmp-{id}"));
        let dir = self.root.join(&id);

        fs::create_dir(&tmp_dir).map_err(io_err(&tmp_dir))?;
        match write_entry(&tmp_dir, &dir, &new) {
            Ok(file_size) => Ok(Entry {
                id,
                dir,
                meta: new.meta,
                file_size,
            }),
            Err(err) => {
                // Der ursprüngliche Fehler bleibt der, der zurückgegeben wird.
                if let Err(cleanup) = fs::remove_dir_all(&tmp_dir) {
                    eprintln!(
                        "Temp-Ordner {} nicht entfernt: {cleanup}",
                        tmp_dir.display()
                    );
                }
                Err(err)
            }
        }
    }

    pub fn rename(&self, entry: &mut Entry, name: &str) -> Result<(), StoreError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(StoreError::EmptyName);
        }
        let mut meta = entry.meta.clone();
        meta.name = name.to_string();

        let tmp = entry.dir.join(format!("{META_FILE}.tmp"));
        let target = entry.dir.join(META_FILE);
        write_synced(&tmp, &serde_json::to_vec_pretty(&meta)?)?;
        if let Err(err) = fs::rename(&tmp, &target) {
            if let Err(cleanup) = fs::remove_file(&tmp) {
                eprintln!("Temp-Datei {} nicht entfernt: {cleanup}", tmp.display());
            }
            return Err(io_err(&target)(err));
        }
        entry.meta = meta;
        Ok(())
    }

    /// Legt den Eintragsordner in den Papierkorb.
    pub fn delete(&self, entry: &Entry) -> Result<(), StoreError> {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        let mut ctx = trash::TrashContext::default();
        // Die Finder-Methode würde eine Automations-Rückfrage auslösen.
        ctx.set_delete_method(DeleteMethod::NsFileManager);
        ctx.delete(&entry.dir)?;
        Ok(())
    }
}

fn read_entry(id: String, dir: PathBuf) -> Result<Entry, String> {
    let meta_path = dir.join(META_FILE);
    let bytes = fs::read(&meta_path).map_err(|e| unreadable(META_FILE, &e))?;
    let meta: Meta = serde_json::from_slice(&bytes).map_err(|e| {
        let (line, column) = (e.line(), e.column());
        format!("{META_FILE} ist ungültig (Zeile {line}, Spalte {column})")
    })?;
    let original = dir.join(ORIGINAL_FILE);
    let file_size = fs::metadata(&original)
        .map_err(|e| unreadable(ORIGINAL_FILE, &e))?
        .len();
    Ok(Entry {
        id,
        dir,
        meta,
        file_size,
    })
}

/// Der Grund steht so im Library-Fenster.
fn unreadable(file: &str, err: &io::Error) -> String {
    match err.kind() {
        io::ErrorKind::NotFound => format!("{file} fehlt"),
        io::ErrorKind::PermissionDenied => format!("{file} nicht lesbar: Zugriff verweigert"),
        _ => format!("{file} nicht lesbar: {err}"),
    }
}

/// `YYYYMMDD-HHMMSS-mmm` plus vier zufällige Hex-Zeichen.
fn new_id(at: DateTime<Local>) -> String {
    let random = RandomState::new().build_hasher().finish() & 0xffff;
    format!("{}-{random:04x}", at.format("%Y%m%d-%H%M%S-%3f"))
}

/// Schreibt den Eintrag vollständig in `tmp_dir` und benennt ihn dann in `dir` um.
fn write_entry(tmp_dir: &Path, dir: &Path, new: &NewEntry) -> Result<u64, StoreError> {
    let mut png = Cursor::new(Vec::new());
    new.image.write_to(&mut png, ImageFormat::Png)?;
    let png = png.into_inner();
    write_synced(&tmp_dir.join(ORIGINAL_FILE), &png)?;
    write_synced(
        &tmp_dir.join(META_FILE),
        &serde_json::to_vec_pretty(&new.meta)?,
    )?;
    fs::rename(tmp_dir, dir).map_err(io_err(dir))?;
    Ok(png.len() as u64)
}

fn write_synced(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let mut file = File::create(path).map_err(io_err(path))?;
    file.write_all(bytes).map_err(io_err(path))?;
    file.sync_all().map_err(io_err(path))
}
