use std::collections::HashSet;
use std::collections::hash_map::RandomState;
use std::fs::{self, File};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chrono::{DateTime, Local};
use image::ImageFormat;

use super::edits::{Saved, Stamp, Writes, read_saved};
use super::entry::{
    BrokenReason, Entry, LoadResult, META_FILE, META_VERSION, Meta, NewEntry, ORIGINAL_FILE,
    version_of,
};
use crate::cache_dir::ignore_missing;

/// Beginn des Ordnernamens, solange ein Eintrag noch geschrieben wird.
const TMP_PREFIX: &str = ".tmp-";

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
    #[error("Bearbeitetes Bild konnte nicht erzeugt werden: {0}")]
    Render(String),
    #[error("Metadaten konnten nicht geschrieben werden: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Bearbeitung konnte nicht geschrieben werden: {0}")]
    Edits(serde_json::Error),
    #[error("Eintrag {} ist defekt: {reason}", dir.display())]
    Broken { dir: PathBuf, reason: BrokenReason },
    #[error("Der Name darf nicht leer sein")]
    EmptyName,
    #[error("Papierkorb fehlgeschlagen: {0}")]
    Trash(#[from] trash::Error),
}

pub(super) fn io_err(path: &Path) -> impl FnOnce(io::Error) -> StoreError + '_ {
    move |source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Die Bibliothek im Wurzelordner. Billig zu klonen; Klone wissen voneinander,
/// was gerade gespeichert wird.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
    saving: Saving,
    pub(super) writes: Writes,
}

/// Temp-Ordner, in die gerade geschrieben wird.
#[derive(Debug, Clone, Default)]
struct Saving(Arc<Mutex<HashSet<PathBuf>>>);

impl Saving {
    fn dirs(&self) -> MutexGuard<'_, HashSet<PathBuf>> {
        // Die Menge ist nach jedem Schritt gültig, auch nach einem Absturz.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Gilt, bis der Rückgabewert verworfen wird.
    fn start(&self, dir: &Path) -> SavingDir<'_> {
        self.dirs().insert(dir.to_path_buf());
        SavingDir {
            saving: self,
            dir: dir.to_path_buf(),
        }
    }

    /// Ob `dir` von einem Speichern übrig ist, das niemand mehr beendet. Die
    /// Reihenfolge zählt: Endet das Speichern vor der ersten Frage, ist der Ordner
    /// bei der zweiten schon umbenannt oder entfernt.
    fn is_abandoned(&self, dir: &Path) -> bool {
        let running = self.dirs().contains(dir);
        !running && dir.is_dir()
    }
}

struct SavingDir<'a> {
    saving: &'a Saving,
    dir: PathBuf,
}

impl Drop for SavingDir<'_> {
    fn drop(&mut self) {
        self.saving.dirs().remove(&self.dir);
    }
}

impl Store {
    pub fn open(root: PathBuf) -> Result<Store, StoreError> {
        fs::create_dir_all(&root).map_err(io_err(&root))?;
        Ok(Store {
            root,
            saving: Saving::default(),
            writes: Writes::default(),
        })
    }

    pub fn load(&self) -> Result<LoadResult, StoreError> {
        let mut result = LoadResult {
            entries: Vec::new(),
            broken: Vec::new(),
        };
        for dirent in fs::read_dir(&self.root).map_err(io_err(&self.root))? {
            let dirent = dirent.map_err(io_err(&self.root))?;
            let name = dirent.file_name().to_string_lossy().into_owned();
            let dir = dirent.path();
            if name.starts_with(TMP_PREFIX) {
                if self.saving.is_abandoned(&dir) {
                    result.broken.push((dir, BrokenReason::Unfinished));
                }
                continue;
            }
            // Andere versteckte Einträge (.DS_Store) und lose Dateien gehören nicht dazu.
            if name.starts_with('.') || !dir.is_dir() {
                continue;
            }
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
        let tmp_dir = self.root.join(format!("{TMP_PREFIX}{id}"));
        let dir = self.root.join(&id);

        // Vor dem Anlegen, damit `load` den Ordner nie ohne diese Angabe sieht.
        let _saving = self.saving.start(&tmp_dir);
        fs::create_dir(&tmp_dir).map_err(io_err(&tmp_dir))?;
        match write_entry(&tmp_dir, &dir, &new) {
            Ok(stamp) => Ok(Entry {
                id,
                dir,
                meta: new.meta,
                file_size: stamp.len,
                edits: None,
                stamp,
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

        let bytes = serde_json::to_vec_pretty(&meta)?;
        replace_file(&entry.dir.join(META_FILE), &bytes)?;
        entry.meta = meta;
        Ok(())
    }

    /// Legt den Eintragsordner in den Papierkorb. Wartet auf ein laufendes
    /// Speichern, damit keine halbe Datei mitgeht.
    pub fn delete(&self, entry: &Entry) -> Result<(), StoreError> {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        let mut ctx = trash::TrashContext::default();
        // Die Finder-Methode würde eine Automations-Rückfrage auslösen.
        ctx.set_delete_method(DeleteMethod::NsFileManager);
        let writer = self.writes.writer(&entry.id);
        let _writing = writer.lock().unwrap_or_else(PoisonError::into_inner);
        ctx.delete(&entry.dir)?;
        Ok(())
    }
}

fn read_entry(id: String, dir: PathBuf) -> Result<Entry, BrokenReason> {
    let meta_path = dir.join(META_FILE);
    let bytes = fs::read(&meta_path).map_err(BrokenReason::unreadable(META_FILE))?;
    if version_of(&bytes).map_err(BrokenReason::InvalidMeta)? > u64::from(META_VERSION) {
        return Err(BrokenReason::NewerMeta);
    }
    let meta: Meta = serde_json::from_slice(&bytes).map_err(BrokenReason::InvalidMeta)?;
    let Saved { edits, stamp } = read_saved(&dir)?;
    Ok(Entry {
        id,
        dir,
        meta,
        file_size: stamp.len,
        edits,
        stamp,
    })
}

/// `YYYYMMDD-HHMMSS-mmm` plus vier zufällige Hex-Zeichen.
fn new_id(at: DateTime<Local>) -> String {
    let random = RandomState::new().build_hasher().finish() & 0xffff;
    format!("{}-{random:04x}", at.format("%Y%m%d-%H%M%S-%3f"))
}

/// Schreibt den Eintrag vollständig in `tmp_dir` und benennt ihn dann in `dir` um.
/// Zurück kommt der Stempel des Originals.
fn write_entry(tmp_dir: &Path, dir: &Path, new: &NewEntry) -> Result<Stamp, StoreError> {
    let mut png = Cursor::new(Vec::new());
    new.image.write_to(&mut png, ImageFormat::Png)?;
    let stamp = write_synced(&tmp_dir.join(ORIGINAL_FILE), &png.into_inner())?;
    write_synced(
        &tmp_dir.join(META_FILE),
        &serde_json::to_vec_pretty(&new.meta)?,
    )?;
    fs::rename(tmp_dir, dir).map_err(io_err(dir))?;
    Ok(stamp)
}

/// Ersetzt `target` über eine Temp-Datei daneben. Der Ordner muss da sein.
pub(super) fn replace_file(target: &Path, bytes: &[u8]) -> Result<Stamp, StoreError> {
    let mut tmp = target.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let written = write_synced(&tmp, bytes).and_then(|stamp| {
        fs::rename(&tmp, target)
            .map_err(io_err(target))
            .map(|()| stamp)
    });
    if written.is_err()
        && let Err(cleanup) = ignore_missing(fs::remove_file(&tmp))
    {
        eprintln!("Temp-Datei {} nicht entfernt: {cleanup}", tmp.display());
    }
    written
}

fn write_synced(path: &Path, bytes: &[u8]) -> Result<Stamp, StoreError> {
    let mut file = File::create(path).map_err(io_err(path))?;
    file.write_all(bytes).map_err(io_err(path))?;
    file.sync_all().map_err(io_err(path))?;
    let meta = file.metadata().map_err(io_err(path))?;
    Ok(Stamp::of(&meta))
}
