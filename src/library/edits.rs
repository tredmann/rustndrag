//! Bearbeitung eines Eintrags: `edits.json` ist die Wahrheit, `edited.png` das
//! Ergebnis dazu und jederzeit neu erzeugbar.

use std::collections::HashMap;
use std::fs::{self, File, Metadata};
use std::io::{self, Cursor, Read};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use futures::channel::oneshot;
use futures::future::{FutureExt, Shared};
use image::{ImageFormat, RgbaImage};
use serde::{Deserialize, Serialize};

use super::entry::{BrokenReason, EDITED_FILE, EDITS_FILE, Entry, ORIGINAL_FILE};
use super::store::{Store, StoreError, io_err, replace_file};
use crate::cache_dir::ignore_missing;
use crate::edit::{Edits, Object, PixelRect};
use crate::platform::draw;

const VERSION: u64 = 1;

/// Größe und Änderungszeit einer Datei. Daran ist zu erkennen, ob sie noch dieselbe ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub len: u64,
    pub modified_ns: i64,
}

impl Stamp {
    pub(super) fn of(meta: &Metadata) -> Stamp {
        Stamp {
            len: meta.len(),
            modified_ns: meta
                .mtime()
                .saturating_mul(1_000_000_000)
                .saturating_add(meta.mtime_nsec()),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum OutputError {
    /// Der neueste Stand ließ sich nicht speichern, mit dem Grund. `None`, wenn
    /// das Speichern abgebrochen wurde.
    #[error("Die letzte Änderung ist nicht gespeichert: {0:?}")]
    Unsaved(Option<Arc<StoreError>>),
    #[error(transparent)]
    Io(#[from] io::Error),
    /// Die Bearbeitung auf der Platte ist nicht zu gebrauchen.
    #[error(transparent)]
    Broken(BrokenReason),
    #[error("{0}")]
    Render(String),
}

impl From<StoreError> for OutputError {
    fn from(err: StoreError) -> OutputError {
        match err {
            StoreError::Io { source, .. } => OutputError::Io(source),
            StoreError::Broken { reason, .. } => OutputError::Broken(reason),
            err => OutputError::Render(err.to_string()),
        }
    }
}

/// Die Datei, die für einen Eintrag herausgegeben wird.
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub path: PathBuf,
    pub stamp: Stamp,
    /// Der Stand auf der Platte, aus dem die Datei entstand.
    pub edits: Option<Edits>,
    /// Der Zuschnitt passte nicht mehr zum Original und ist jetzt entfernt.
    pub crop_dropped: bool,
}

/// Inhalt von `edits.json`.
#[derive(Serialize, Deserialize)]
struct EditsFile {
    version: u64,
    crop: Option<PixelRect>,
    objects: Vec<Object>,
    stamps: Stamps,
}

/// Aus welchem Original welches Ergebnis entstand.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Stamps {
    original: Stamp,
    result: Stamp,
}

/// Der Stand auf der Platte. `stamp` gehört zur Ausgabedatei.
pub(super) struct Saved {
    pub edits: Option<Edits>,
    pub stamp: Stamp,
}

/// Was je Eintrag angekündigt und gespeichert ist.
#[derive(Debug, Clone, Default)]
pub(super) struct Writes(Arc<Mutex<HashMap<String, Slot>>>);

#[derive(Debug, Default)]
struct Slot {
    /// Nummer des neuesten Tickets, 0 ohne eines.
    announced: u64,
    /// Nummer des neuesten gespeicherten Tickets.
    written: u64,
    newest: Newest,
    /// Gehört zu `Newest::Pending`. Fällt er weg, endet das Warten.
    waking: Option<oneshot::Sender<()>>,
    /// Ein Zuschnitt ist entfallen, und noch kein `Output` hat es gemeldet.
    crop_dropped: bool,
    /// Wer ihn hält, darf die Dateien des Eintrags schreiben.
    writer: Arc<Mutex<()>>,
}

/// Wie es um den neuesten angekündigten Stand steht.
#[derive(Debug, Clone, Default)]
enum Newest {
    #[default]
    Saved,
    Pending(Shared<oneshot::Receiver<()>>),
    Failed(Option<Arc<StoreError>>),
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // Die Daten sind nach jedem Schritt gültig, auch nach einem Absturz.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Writes {
    fn with<R>(&self, id: &str, f: impl FnOnce(&mut Slot) -> R) -> R {
        let mut slots = lock(&self.0);
        f(slots.entry(id.to_string()).or_default())
    }

    pub(super) fn writer(&self, id: &str) -> Arc<Mutex<()>> {
        self.with(id, |slot| slot.writer.clone())
    }

    fn note_dropped_crop(&self, id: &str) {
        self.with(id, |slot| slot.crop_dropped = true);
    }

    /// Nummer des neuesten Standes, sobald er gespeichert ist.
    async fn settled(&self, id: &str) -> Result<u64, OutputError> {
        loop {
            let (number, newest) = self.with(id, |slot| (slot.announced, slot.newest.clone()));
            match newest {
                Newest::Saved => return Ok(number),
                Newest::Failed(reason) => return Err(OutputError::Unsaved(reason)),
                // Gesendet wird nie, das Ende ist immer ein weggefallener Sender.
                Newest::Pending(done) => drop(done.await),
            }
        }
    }
}

/// Ein angekündigter Stand. Fallen gelassen gilt er als gescheitert.
#[derive(Debug)]
#[must_use]
pub struct Ticket {
    writes: Writes,
    id: String,
    number: u64,
    result: Result<(), Option<Arc<StoreError>>>,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let result = std::mem::replace(&mut self.result, Ok(()));
        let waking = self.writes.with(&self.id, |slot| {
            if result.is_ok() {
                slot.written = slot.written.max(self.number);
            }
            // Ein abgelöstes Ticket zählt nicht.
            if slot.announced != self.number {
                return None;
            }
            slot.newest = match result {
                Ok(()) => Newest::Saved,
                Err(reason) => Newest::Failed(reason),
            };
            slot.waking.take()
        });
        // Weckt die Wartenden, deshalb erst ohne die Sperre.
        drop(waking);
    }
}

impl Store {
    /// Kündigt einen neuen Stand an, sofort auf dem UI-Thread: Ab jetzt wartet
    /// `output` auf ihn.
    pub fn announce(&self, id: &str) -> Ticket {
        let (waking, done) = oneshot::channel();
        let (number, superseded) = self.writes.with(id, |slot| {
            slot.announced += 1;
            slot.newest = Newest::Pending(done.shared());
            (slot.announced, slot.waking.replace(waking))
        });
        // Wer auf den abgelösten Stand wartete, wartet jetzt auf diesen.
        drop(superseded);
        Ticket {
            writes: self.writes.clone(),
            id: id.to_string(),
            number,
            result: Err(None),
        }
    }

    /// Gibt einen gescheiterten Stand auf. `output` gibt danach wieder den zuletzt
    /// gespeicherten heraus. Ein Stand, der noch kommt, bleibt angekündigt.
    pub fn discard(&self, id: &str) {
        self.writes.with(id, |slot| {
            if matches!(slot.newest, Newest::Failed(_)) {
                slot.newest = Newest::Saved;
            }
        });
    }

    /// Schreibt den Stand und löst das Ticket ein, im Hintergrund aufzurufen.
    /// Leere Edits entfernen beide Dateien. Ist schon ein neuerer Stand
    /// gespeichert, bleibt der und kommt zurück. Eine defekte oder neuere
    /// `edits.json` bleibt unangetastet, das Speichern scheitert dann.
    pub fn save_edits(
        &self,
        entry: &Entry,
        edits: &Edits,
        mut ticket: Ticket,
    ) -> Result<Entry, Arc<StoreError>> {
        debug_assert_eq!(ticket.id, entry.id);
        let writer = self.writes.writer(&entry.id);
        let _writing = lock(&writer);
        let overtaken = self
            .writes
            .with(&entry.id, |slot| slot.written > ticket.number);
        let result = if overtaken {
            read_saved(&entry.dir).map_err(|reason| broken(&entry.dir, reason))
        } else {
            read_edits(&entry.dir)
                .map_err(|reason| broken(&entry.dir, reason))
                .and_then(|_| self.write(entry, edits))
        }
        .map_err(Arc::new);
        ticket.result = result.as_ref().map(|_| ()).map_err(|err| Some(err.clone()));
        // Vor dem Ende der Sperre, sonst überschriebe ein älterer Stand diesen.
        drop(ticket);
        let saved = result?;
        Ok(Entry {
            file_size: saved.stamp.len,
            stamp: saved.stamp,
            edits: saved.edits,
            ..entry.clone()
        })
    }

    /// Die Datei zum Weitergeben. Wartet auf angekündigte Stände und erzeugt das
    /// Ergebnis neu, wenn es nicht zu `edits.json` und Original passt. Es zählt
    /// der Stand auf der Platte, `entry` darf älter sein. Zeichnet und liest
    /// selbst, gehört also in den Hintergrund.
    pub async fn output(&self, entry: &Entry) -> Result<Output, OutputError> {
        loop {
            let number = self.writes.settled(&entry.id).await?;
            let output = self.current_output(entry);
            let crop_dropped = self.writes.with(&entry.id, |slot| {
                // Gemeldet ist es erst, wenn das Ergebnis wirklich hinausgeht.
                (slot.announced == number)
                    .then(|| output.is_ok() && std::mem::take(&mut slot.crop_dropped))
            });
            // Sonst wurde inzwischen ein neuer Stand angekündigt, dieser ist veraltet.
            if let Some(crop_dropped) = crop_dropped {
                let (path, Saved { edits, stamp }) = output?;
                return Ok(Output {
                    path,
                    stamp,
                    edits,
                    crop_dropped,
                });
            }
        }
    }

    fn current_output(&self, entry: &Entry) -> Result<(PathBuf, Saved), StoreError> {
        let dir = &entry.dir;
        let writer = self.writes.writer(&entry.id);
        let _writing = lock(&writer);
        let file = read_edits(dir).map_err(|reason| broken(dir, reason))?;
        let original = stamp(&dir.join(ORIGINAL_FILE))?;
        let saved = match file {
            None => {
                let edits = None;
                let stamp = original;
                Saved { edits, stamp }
            }
            Some((edits, stamps)) => {
                let edited = dir.join(EDITED_FILE);
                let result = match fs::metadata(&edited) {
                    Ok(meta) => Some(Stamp::of(&meta)),
                    Err(err) if err.kind() == io::ErrorKind::NotFound => None,
                    Err(err) => return Err(io_err(&edited)(err)),
                };
                if original == stamps.original && result == Some(stamps.result) {
                    let edits = Some(edits);
                    let stamp = stamps.result;
                    Saved { edits, stamp }
                } else {
                    self.write(entry, &edits)?
                }
            }
        };
        let name = match saved.edits {
            Some(_) => EDITED_FILE,
            None => ORIGINAL_FILE,
        };
        Ok((dir.join(name), saved))
    }

    /// Schreibt den Stand. Entfällt dabei der Zuschnitt, meldet es das nächste
    /// `Output`.
    fn write(&self, entry: &Entry, edits: &Edits) -> Result<Saved, StoreError> {
        let crop_dropped = || self.writes.note_dropped_crop(&entry.id);
        write(&entry.dir, edits, entry.meta.scale.into(), crop_dropped)
    }
}

/// Für `load`: Ein fehlendes `edited.png` ist kein Mangel, dann gilt der Stempel
/// aus `edits.json`.
pub(super) fn read_saved(dir: &Path) -> Result<Saved, BrokenReason> {
    let original =
        fs::metadata(dir.join(ORIGINAL_FILE)).map_err(BrokenReason::unreadable(ORIGINAL_FILE))?;
    let Some((edits, stamps)) = read_edits(dir)? else {
        return Ok(Saved {
            edits: None,
            stamp: Stamp::of(&original),
        });
    };
    let stamp = match fs::metadata(dir.join(EDITED_FILE)) {
        Ok(meta) => Stamp::of(&meta),
        Err(err) if err.kind() == io::ErrorKind::NotFound => stamps.result,
        Err(err) => return Err(BrokenReason::unreadable(EDITED_FILE)(err)),
    };
    Ok(Saved {
        edits: Some(edits),
        stamp,
    })
}

/// `None` heißt unbearbeitet.
fn read_edits(dir: &Path) -> Result<Option<(Edits, Stamps)>, BrokenReason> {
    #[derive(Deserialize)]
    struct Version {
        version: u64,
    }
    let bytes = match fs::read(dir.join(EDITS_FILE)) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(BrokenReason::unreadable(EDITS_FILE)(err)),
    };
    // Zuerst nur die Version: Der Rest darf später anders aussehen.
    let Version { version } = serde_json::from_slice(&bytes).map_err(BrokenReason::InvalidEdits)?;
    if version > VERSION {
        return Err(BrokenReason::NewerEdits);
    }
    let file: EditsFile = serde_json::from_slice(&bytes).map_err(BrokenReason::InvalidEdits)?;
    let edits = Edits {
        crop: file.crop,
        objects: file.objects,
    };
    Ok((!edits.is_empty()).then_some((edits, file.stamps)))
}

fn broken(dir: &Path, reason: BrokenReason) -> StoreError {
    let source = match reason {
        BrokenReason::Unreadable { source, .. } => source,
        BrokenReason::Missing { .. } => io::ErrorKind::NotFound.into(),
        reason => {
            let dir = dir.to_path_buf();
            return StoreError::Broken { dir, reason };
        }
    };
    io_err(dir)(source)
}

/// Zeichnet `edits` auf das jetzige Original und schreibt beide Dateien.
/// Entfällt dabei der Zuschnitt, läuft `crop_dropped`, sobald es auf der Platte
/// steht, auch wenn danach noch etwas scheitert.
///
/// `edits.json` kommt zuletzt: Nach einem Absturz dazwischen passt der Stempel
/// nicht, und das Ergebnis wird aus dem alten Stand neu erzeugt.
fn write(
    dir: &Path,
    edits: &Edits,
    factor: f64,
    crop_dropped: impl FnOnce(),
) -> Result<Saved, StoreError> {
    if edits.is_empty() {
        return remove(dir, || ());
    }
    // JSON kennt weder NaN noch unendlich, der Eintrag wäre danach unlesbar.
    serde_json::to_vec(edits)
        .and_then(|json| serde_json::from_slice::<Edits>(&json))
        .map_err(StoreError::Edits)?;

    let (image, original) = read_original(dir)?;
    let mut edits = edits.clone();
    let fits = edits.clamp_crop(image.width(), image.height());
    if edits.is_empty() {
        return remove(dir, crop_dropped);
    }
    let image = draw::compose(&image, &edits, factor)
        .map_err(|err| StoreError::Render(format!("{err:#}")))?;
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png)?;
    let result = replace_file(&dir.join(EDITED_FILE), &png.into_inner())?;
    let file = EditsFile {
        version: VERSION,
        crop: edits.crop,
        objects: edits.objects.clone(),
        stamps: Stamps { original, result },
    };
    let json = serde_json::to_vec_pretty(&file).map_err(StoreError::Edits)?;
    replace_file(&dir.join(EDITS_FILE), &json)?;
    if !fits {
        crop_dropped();
    }
    Ok(Saved {
        edits: Some(edits),
        stamp: result,
    })
}

/// `edits.json` geht zuerst: Ein übriges `edited.png` allein bedeutet nichts.
/// Danach läuft `edits_gone`.
fn remove(dir: &Path, edits_gone: impl FnOnce()) -> Result<Saved, StoreError> {
    let remove_file = |name| {
        let path = dir.join(name);
        ignore_missing(fs::remove_file(&path)).map_err(io_err(&path))
    };
    remove_file(EDITS_FILE)?;
    edits_gone();
    remove_file(EDITED_FILE)?;
    Ok(Saved {
        edits: None,
        stamp: stamp(&dir.join(ORIGINAL_FILE))?,
    })
}

fn stamp(path: &Path) -> Result<Stamp, StoreError> {
    let meta = fs::metadata(path).map_err(io_err(path))?;
    Ok(Stamp::of(&meta))
}

/// Das Original mit seinem Stempel, beides aus derselben Datei, auch wenn sie
/// gerade ersetzt wird.
fn read_original(dir: &Path) -> Result<(RgbaImage, Stamp), StoreError> {
    let path = dir.join(ORIGINAL_FILE);
    let mut file = File::open(&path).map_err(io_err(&path))?;
    let stamp = Stamp::of(&file.metadata().map_err(io_err(&path))?);
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(io_err(&path))?;
    let image = image::load_from_memory_with_format(&bytes, ImageFormat::Png)
        .map_err(|err| StoreError::Render(format!("{ORIGINAL_FILE} nicht lesbar: {err}")))?;
    Ok((image.into_rgba8(), stamp))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use chrono::Local;
    use futures::executor::block_on;
    use serde_json::Map;

    use super::*;
    use crate::library::{CaptureMode, Meta, NewEntry};

    fn library() -> (tempfile::TempDir, Store, Entry) {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open(tmp.path().to_path_buf()).unwrap();
        let meta = Meta {
            version: 1,
            name: "Bild".to_string(),
            captured_at: Local::now(),
            mode: CaptureMode::Region,
            app_name: None,
            window_title: None,
            width: 0,
            height: 0,
            scale: 1.0,
            extra: Map::new(),
        };
        let image = RgbaImage::new(30, 30);
        let entry = store.add(NewEntry { image, meta }).unwrap();
        (tmp, store, entry)
    }

    /// Der Durchlauf in `output` hat den Zuschnitt entfernt, aber ein neuer Stand
    /// kam dazwischen und scheiterte, oder niemand wartete mehr.
    #[test]
    fn crop_dropped_by_an_abandoned_output_is_still_reported() {
        let (_tmp, store, entry) = library();
        let (x, y, w, h) = (20, 20, 10, 10);
        let edits = Edits {
            crop: Some(PixelRect { x, y, w, h }),
            objects: vec![],
        };
        let ticket = store.announce(&entry.id);
        store.save_edits(&entry, &edits, ticket).unwrap();
        let smaller = RgbaImage::new(15, 15);
        smaller.save(entry.original_path()).unwrap();

        store.current_output(&entry).unwrap();
        drop(store.announce(&entry.id));
        let failed = block_on(store.output(&entry));
        assert!(matches!(failed, Err(OutputError::Unsaved(_))), "{failed:?}");

        let ticket = store.announce(&entry.id);
        store.save_edits(&entry, &Edits::default(), ticket).unwrap();
        assert!(block_on(store.output(&entry)).unwrap().crop_dropped);
        assert!(!block_on(store.output(&entry)).unwrap().crop_dropped);
    }

    /// Der neue Stand kommt, während `output` schon beim Lesen des alten ist.
    #[test]
    fn state_announced_during_the_output_still_counts() {
        let (_tmp, store, entry) = library();
        let (x, y, w, h) = (0, 0, 12, 12);
        let edits = Edits {
            crop: Some(PixelRect { x, y, w, h }),
            objects: vec![],
        };
        let writer = store.writes.writer(&entry.id);
        std::thread::scope(|scope| {
            let writing = lock(&writer);
            let output = scope.spawn(|| block_on(store.output(&entry)));
            // Reicht die Zeit nicht, wartet `output` gleich auf das Ticket.
            std::thread::sleep(Duration::from_millis(100));
            let ticket = store.announce(&entry.id);
            drop(writing);
            std::thread::sleep(Duration::from_millis(100));
            let saved = store.save_edits(&entry, &edits, ticket).unwrap();
            let output = output.join().unwrap().unwrap();
            assert_eq!(
                (output.path, output.stamp),
                (saved.shown_path(), saved.stamp)
            );
        });
    }
}
