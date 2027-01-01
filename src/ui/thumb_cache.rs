//! Vorschaubilder für das Raster: im Hintergrund geladen, im Speicher begrenzt.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{AppContext as _, Context, Entity, RenderImage, SharedString};
use image::{Frame, RgbaImage};

use super::model::LibraryModel;
use super::strings;
use crate::library::{Entry, Output, OutputError, Stamp, Store};
use crate::thumbs;

/// Gleichzeitig erzeugte oder gelesene Vorschaubilder.
const MAX_JOBS: usize = 4;
/// Obergrenze der Bilddaten im Speicher. Sichtbare Bilder bleiben darüber hinaus.
const MAX_BYTES: usize = 96 * 1024 * 1024;
/// So viele Aufrufe von `want` lang gilt ein Bild als sichtbar. Pro gezeichnetem
/// Bild ruft `uniform_list` mehrmals auf, auch nur zum Messen der ersten Zeile.
const FRESH: u64 = 8;

pub(super) enum Slot {
    Loading,
    /// Bleibt stehen, bis das Bild zu einem neuen Stempel da ist.
    Ready {
        image: Arc<RenderImage>,
        /// Der des Eintrags beim Bestellen. So lädt jeder Stempel höchstens einmal.
        stamp: Stamp,
        last_wanted: u64,
    },
    /// Mit Ursache. Erst bei einem neuen Stempel gibt es einen weiteren Versuch,
    /// oder wenn das Fenster wieder aufgeht.
    Failed {
        cause: SharedString,
        stamp: Stamp,
    },
}

/// Lädt Vorschaubilder im Hintergrund und hält nur die zuletzt gebrauchten.
pub(super) struct Thumbs {
    model: Entity<LibraryModel>,
    cache: PathBuf,
    slots: HashMap<String, Slot>,
    /// Noch nicht begonnen, mit dem Aufruf, der das Bild zuletzt wollte.
    waiting: Vec<(Entry, u64)>,
    /// Ids mit laufendem Auftrag, höchstens einem je Id: Beide schrieben sonst
    /// dieselbe Datei im Cache.
    running: HashSet<String>,
    calls: u64,
}

impl Thumbs {
    pub fn new(model: Entity<LibraryModel>, cache: PathBuf) -> Thumbs {
        Thumbs {
            model,
            cache,
            slots: HashMap::new(),
            waiting: Vec::new(),
            running: HashSet::new(),
            calls: 0,
        }
    }

    pub fn slot(&self, id: &str) -> Option<&Slot> {
        self.slots.get(id)
    }

    #[cfg(test)]
    pub fn running(&self) -> usize {
        self.running.len()
    }

    /// Meldet die Einträge, deren Bilder jetzt gebraucht werden.
    pub fn want(&mut self, entries: Vec<Entry>, cx: &mut Context<Self>) {
        self.calls += 1;
        for entry in entries {
            let current = match self.slots.get_mut(&entry.id) {
                Some(Slot::Ready {
                    stamp, last_wanted, ..
                }) => {
                    *last_wanted = self.calls;
                    *stamp == entry.stamp
                }
                Some(Slot::Failed { stamp, .. }) => *stamp == entry.stamp,
                Some(Slot::Loading) | None => false,
            };
            self.waiting.retain(|(waiting, _)| waiting.id != entry.id);
            // Nach einem laufenden Auftrag wird neu gezeichnet und wieder gefragt.
            if !current && !self.running.contains(&entry.id) {
                self.waiting.push((entry, self.calls));
            }
        }
        // Schon wieder weggescrollt.
        self.waiting
            .retain(|(_, wanted)| wanted + FRESH > self.calls);
        self.start_jobs(cx);
    }

    fn start_jobs(&mut self, cx: &mut Context<Self>) {
        let Some(store) = self.model.read(cx).store().cloned() else {
            return;
        };
        while self.running.len() < MAX_JOBS && !self.waiting.is_empty() {
            let (entry, wanted) = self.waiting.remove(0);
            let started = self.running.insert(entry.id.clone());
            debug_assert!(started, "zwei Aufträge für {}", entry.id);
            self.slots.entry(entry.id.clone()).or_insert(Slot::Loading);
            let (store, cache) = (store.clone(), self.cache.clone());
            let model = self.model.clone();
            let applied = model.read(cx).edits_applied(&entry.id);
            cx.spawn(async move |this, cx| {
                let (entry, output, loaded) = cx
                    .background_spawn(async move {
                        let (output, loaded) = load(&store, &entry, &cache).await;
                        (entry, output, loaded)
                    })
                    .await;
                if let Some(output) = output {
                    model.update(cx, |model, cx| {
                        model.output_ready(&entry, applied, &output, cx)
                    });
                }
                // Scheitert nur, wenn das Fenster inzwischen geschlossen ist.
                this.update(cx, |this, cx| this.job_ended(entry, wanted, loaded, cx))
                    .ok();
            })
            .detach();
        }
    }

    fn job_ended(
        &mut self,
        entry: Entry,
        mut last_wanted: u64,
        loaded: Result<Arc<RenderImage>, SharedString>,
        cx: &mut Context<Self>,
    ) {
        let Entry { id, stamp, .. } = entry;
        self.running.remove(&id);
        if let Some(Slot::Ready {
            image,
            last_wanted: wanted,
            ..
        }) = self.slots.remove(&id)
        {
            last_wanted = last_wanted.max(wanted);
            cx.drop_image(image, None);
        }
        let slot = match loaded {
            Ok(image) => Slot::Ready {
                image,
                stamp,
                last_wanted,
            },
            Err(cause) => Slot::Failed { cause, stamp },
        };
        self.slots.insert(id, slot);
        self.evict(cx);
        self.start_jobs(cx);
        cx.notify();
    }

    /// Verwirft die am längsten nicht gebrauchten Bilder über `MAX_BYTES`.
    fn evict(&mut self, cx: &mut Context<Self>) {
        let mut total = 0;
        let mut old = Vec::new();
        for (id, slot) in &self.slots {
            if let Slot::Ready {
                image, last_wanted, ..
            } = slot
            {
                let bytes = image.as_bytes(0).map_or(0, <[u8]>::len);
                total += bytes;
                if last_wanted + FRESH <= self.calls {
                    old.push((*last_wanted, id.clone(), bytes));
                }
            }
        }
        old.sort();
        for (_, id, bytes) in old {
            if total <= MAX_BYTES {
                break;
            }
            total -= bytes;
            if let Some(Slot::Ready { image, .. }) = self.slots.remove(&id) {
                // Auch die Texturen, sonst wüchse der Grafikspeicher weiter.
                cx.drop_image(image, None);
            }
        }
    }
}

/// Das Vorschaubild oder die Ursache, und was `Store::output` dazu ergab.
async fn load(
    store: &Store,
    entry: &Entry,
    cache: &Path,
) -> (Option<Output>, Result<Arc<RenderImage>, SharedString>) {
    let id = &entry.id;
    let (path, output) = match store.output(entry).await {
        Ok(output) => (output.path.clone(), Some(output)),
        // Das Raster zeigt nur an: Bis das Speichern gelingt, gilt das letzte
        // gespeicherte Bild.
        Err(OutputError::Unsaved(_)) => (entry.shown_path(), None),
        Err(err) => {
            eprintln!("Kein Vorschaubild für {id}: {err}");
            return (None, Err(strings::output_error(&err).into()));
        }
    };
    let image = thumbs::load_thumbnail(id, &path, cache).map_err(|err| {
        eprintln!("Kein Vorschaubild für {id}: {err}");
        strings::thumbnail_error(&err).into()
    });
    (output, image.map(to_render))
}

/// GPUI erwartet BGRA.
pub(super) fn to_render(mut image: RgbaImage) -> Arc<RenderImage> {
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(image)]))
}
