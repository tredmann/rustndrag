//! Vorschaubilder für das Raster: im Hintergrund geladen, im Speicher begrenzt.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Context as _;
use gpui::{AppContext as _, Context, RenderImage, SharedString};
use image::Frame;

use crate::library::Entry;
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
    Ready {
        image: Arc<RenderImage>,
        last_wanted: u64,
    },
    /// Mit Ursache. Wird nicht noch einmal versucht, solange das Fenster offen ist.
    Failed(SharedString),
}

/// Lädt Vorschaubilder im Hintergrund und hält nur die zuletzt gebrauchten.
pub(super) struct Thumbs {
    cache: PathBuf,
    slots: HashMap<String, Slot>,
    /// Noch nicht begonnen, mit dem Aufruf, der das Bild zuletzt wollte.
    waiting: Vec<(Entry, u64)>,
    running: usize,
    calls: u64,
}

impl Thumbs {
    pub fn new(cache: PathBuf) -> Thumbs {
        Thumbs {
            cache,
            slots: HashMap::new(),
            waiting: Vec::new(),
            running: 0,
            calls: 0,
        }
    }

    pub fn slot(&self, id: &str) -> Option<&Slot> {
        self.slots.get(id)
    }

    /// Meldet die Einträge, deren Bilder jetzt gebraucht werden.
    pub fn want(&mut self, entries: Vec<Entry>, cx: &mut Context<Self>) {
        self.calls += 1;
        for entry in entries {
            match self.slots.get_mut(&entry.id) {
                Some(Slot::Ready { last_wanted, .. }) => *last_wanted = self.calls,
                Some(Slot::Loading | Slot::Failed(_)) => {}
                None => {
                    self.waiting.retain(|(waiting, _)| waiting.id != entry.id);
                    self.waiting.push((entry, self.calls));
                }
            }
        }
        // Schon wieder weggescrollt.
        self.waiting
            .retain(|(_, wanted)| wanted + FRESH > self.calls);
        self.start_jobs(cx);
    }

    fn start_jobs(&mut self, cx: &mut Context<Self>) {
        while self.running < MAX_JOBS && !self.waiting.is_empty() {
            let (entry, wanted) = self.waiting.remove(0);
            self.running += 1;
            self.slots.insert(entry.id.clone(), Slot::Loading);
            let cache = self.cache.clone();
            cx.spawn(async move |this, cx| {
                let id = entry.id.clone();
                let loaded = cx
                    .background_spawn(async move { load_thumbnail(&entry, &cache) })
                    .await;
                // Scheitert nur, wenn das Fenster inzwischen geschlossen ist.
                this.update(cx, |this, cx| this.job_ended(id, wanted, loaded, cx))
                    .ok();
            })
            .detach();
        }
    }

    fn job_ended(
        &mut self,
        id: String,
        last_wanted: u64,
        loaded: anyhow::Result<Arc<RenderImage>>,
        cx: &mut Context<Self>,
    ) {
        self.running -= 1;
        let slot = match loaded {
            Ok(image) => Slot::Ready { image, last_wanted },
            Err(err) => {
                eprintln!("Kein Vorschaubild für {id}: {err:#}");
                Slot::Failed(format!("{err:#}").into())
            }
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
            if let Slot::Ready { image, last_wanted } = slot {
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

fn load_thumbnail(entry: &Entry, cache: &Path) -> anyhow::Result<Arc<RenderImage>> {
    let path = thumbs::thumbnail(entry, cache)?;
    let image = image::open(&path).with_context(|| format!("{} lesen", path.display()))?;
    let mut image = image.into_rgba8();
    // GPUI erwartet BGRA.
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Ok(Arc::new(RenderImage::new(vec![Frame::new(image)])))
}
