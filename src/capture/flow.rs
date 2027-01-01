//! Ablauf einer Aufnahme: Standbild holen, Auswahl zuschneiden, speichern.
//! Frei von GPUI und macOS-Aufrufen, alles läuft über `CaptureBackend`.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Local};
use image::RgbaImage;
use image::imageops;

use super::{
    CaptureBackend, CaptureError, DisplayInfo, Frozen, FrozenDisplay, Selection, WindowInfo,
};
use crate::geometry::{PointF, RectF, selection_to_pixels};
use crate::library::{CaptureMode, Entry, META_VERSION, Meta, NewEntry, Store, next_name};
use crate::settings::Settings;

/// Hält das Laufend-Flag und gibt es beim Drop wieder frei, auch bei Fehler und Panic.
struct RunGuard<'a> {
    flag: &'a AtomicBool,
    release_on_drop: bool,
}

impl<'a> RunGuard<'a> {
    /// `None`, wenn bereits eine Aufnahme läuft.
    fn acquire(flag: &'a AtomicBool) -> Option<Self> {
        flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| RunGuard {
                flag,
                release_on_drop: true,
            })
    }

    /// Ein Guard, der das Flag beim Drop frei gibt, ohne es selbst gesetzt zu haben.
    fn release_only(flag: &'a AtomicBool) -> Self {
        RunGuard {
            flag,
            release_on_drop: true,
        }
    }

    /// Das Flag bleibt gesetzt, bis `finish` es freigibt.
    fn keep(mut self) {
        self.release_on_drop = false;
    }
}

impl Drop for RunGuard<'_> {
    fn drop(&mut self) {
        if self.release_on_drop {
            self.flag.store(false, Ordering::Release);
        }
    }
}

pub struct CaptureFlow {
    backend: Arc<dyn CaptureBackend>,
    store: Store,
    running: AtomicBool,
    /// Aufnahmezeit des Standbilds aus `begin`, für Bereichsaufnahmen in `finish`.
    frozen_at: Mutex<Option<DateTime<Local>>>,
}

/// Was eine Aufnahme ergeben hat.
#[derive(Debug, Default)]
pub struct Captured {
    /// Alle sind gespeichert.
    pub entries: Vec<Entry>,
    /// Der erste Fehler, wenn einzelne Monitore gescheitert sind.
    pub failure: Option<CaptureError>,
}

struct Shot {
    image: RgbaImage,
    mode: CaptureMode,
    app_name: Option<String>,
    window_title: Option<String>,
    scale: f32,
    captured_at: DateTime<Local>,
}

impl CaptureFlow {
    pub fn new(backend: Arc<dyn CaptureBackend>, store: Store) -> CaptureFlow {
        CaptureFlow {
            backend,
            store,
            running: AtomicBool::new(false),
            frozen_at: Mutex::new(None),
        }
    }

    /// Holt das Standbild aller Monitore. `Ok(None)`, wenn schon eine Aufnahme läuft.
    /// Es ist immer ohne Mauszeiger: Der stünde sonst im Bereich dort, wo er beim
    /// Auslösen war.
    /// Bei `Ok(Some(_))` bleibt die Aufnahme "laufend", bis `finish` aufgerufen wird.
    pub fn begin(&self) -> Result<Option<Frozen>, CaptureError> {
        let Some(guard) = RunGuard::acquire(&self.running) else {
            return Ok(None);
        };
        self.require_permission()?;
        let taken_at = Local::now();
        let mut displays = Vec::new();
        for info in self.backend.displays()? {
            let image = self.backend.capture_display(info.id, false)?;
            displays.push(FrozenDisplay {
                info,
                image: Arc::new(image),
            });
        }
        let windows = self.backend.windows()?;
        *self.frozen_at.lock().expect("frozen_at poisoned") = Some(taken_at);
        guard.keep();
        Ok(Some(Frozen { displays, windows }))
    }

    /// Schließt die Aufnahme ab und gibt das Laufend-Flag immer frei.
    /// `Ok(None)` bei Abbruch oder einer Auswahl, die zu klein ist.
    pub fn finish(
        &self,
        frozen: Frozen,
        sel: Selection,
        settings: &Settings,
    ) -> Result<Option<Entry>, CaptureError> {
        let _guard = RunGuard::release_only(&self.running);
        let frozen_at = self.frozen_at.lock().expect("frozen_at poisoned").take();
        let shot = match sel {
            Selection::Cancelled => return Ok(None),
            Selection::Region { display, rect } => {
                let Some(shot) = crop_region(&frozen, display, rect, frozen_at)? else {
                    return Ok(None);
                };
                shot
            }
            Selection::Window(window) => {
                // Die Berechtigung kann seit `begin` entzogen worden sein.
                self.require_permission()?;
                let image = self.backend.capture_window(
                    window.id,
                    settings.show_cursor,
                    settings.window_shadow,
                )?;
                Shot {
                    scale: window_scale(&frozen, &window),
                    image,
                    mode: CaptureMode::Window,
                    app_name: Some(window.app_name),
                    window_title: window.title,
                    captured_at: Local::now(),
                }
            }
        };
        let mut entries = self.known_entries();
        Ok(Some(self.store_shot(shot, settings, &mut entries)?))
    }

    /// Nimmt ganze Monitore auf (den unter dem Mauszeiger oder alle), ein Eintrag pro Monitor.
    /// Scheitert einer, kommen die anderen trotzdem an die Reihe. Keine Einträge,
    /// wenn schon eine Aufnahme läuft.
    pub fn capture_screens(&self, settings: &Settings) -> Result<Captured, CaptureError> {
        let Some(_guard) = RunGuard::acquire(&self.running) else {
            return Ok(Captured::default());
        };
        self.require_permission()?;
        let all = self.backend.displays()?;
        let targets: Vec<DisplayInfo> = if settings.all_displays {
            all
        } else {
            let id = self.backend.display_under_cursor()?;
            vec![
                all.into_iter()
                    .find(|d| d.id == id)
                    .ok_or(CaptureError::DisplayGone)?,
            ]
        };
        let mut known = self.known_entries();
        let mut captured = Captured::default();
        for info in targets {
            match self.capture_screen(info, settings, &mut known) {
                Ok(entry) => captured.entries.push(entry),
                Err(err) if captured.failure.is_none() => captured.failure = Some(err),
                Err(err) => eprintln!("Monitor {} nicht aufgenommen: {err}", info.id),
            }
        }
        Ok(captured)
    }

    fn capture_screen(
        &self,
        info: DisplayInfo,
        settings: &Settings,
        known: &mut Vec<Entry>,
    ) -> Result<Entry, CaptureError> {
        let image = self
            .backend
            .capture_display(info.id, settings.show_cursor)?;
        let shot = Shot {
            scale: image.width() as f32 / info.frame.w as f32,
            image,
            mode: CaptureMode::Screen,
            app_name: None,
            window_title: None,
            captured_at: Local::now(),
        };
        self.store_shot(shot, settings, known)
    }

    fn require_permission(&self) -> Result<(), CaptureError> {
        if self.backend.has_permission() {
            Ok(())
        } else {
            Err(CaptureError::PermissionMissing)
        }
    }

    /// Die vorhandenen Einträge, nur für den nächsten Namen. Lassen sie sich nicht
    /// lesen, beginnt die Zählung von vorn: Ein doppelter Name ist besser als eine
    /// verlorene Aufnahme.
    fn known_entries(&self) -> Vec<Entry> {
        match self.store.load() {
            Ok(loaded) => loaded.entries,
            Err(err) => {
                eprintln!("Vorhandene Namen unbekannt, die Zählung beginnt neu: {err}");
                Vec::new()
            }
        }
    }

    /// Speichert und hängt den neuen Eintrag an `entries`, damit der nächste Name fortläuft.
    fn store_shot(
        &self,
        shot: Shot,
        settings: &Settings,
        entries: &mut Vec<Entry>,
    ) -> Result<Entry, CaptureError> {
        let name = next_name(entries, &settings.name_prefix, settings.name_digits);
        let entry = self.store.add(NewEntry {
            meta: Meta {
                version: META_VERSION,
                name,
                captured_at: shot.captured_at,
                mode: shot.mode,
                app_name: shot.app_name,
                window_title: shot.window_title,
                width: shot.image.width(),
                height: shot.image.height(),
                scale: shot.scale,
                extra: Default::default(),
            },
            image: shot.image,
        })?;
        entries.push(entry.clone());
        Ok(entry)
    }
}

/// Schneidet die Auswahl aus dem Standbild. `None`, wenn sie zu klein ist.
fn crop_region(
    frozen: &Frozen,
    display: u32,
    rect: RectF,
    frozen_at: Option<DateTime<Local>>,
) -> Result<Option<Shot>, CaptureError> {
    let shown = frozen
        .displays
        .iter()
        .find(|d| d.info.id == display)
        .ok_or(CaptureError::DisplayGone)?;
    let frame = shown.info.frame;
    let image = &shown.image;
    let Some(px) = selection_to_pixels(rect, (frame.w, frame.h), (image.width(), image.height()))
    else {
        return Ok(None);
    };
    let cropped = imageops::crop_imm(image.as_ref(), px.x, px.y, px.w, px.h).to_image();
    // Wie beim Zuschneiden zählt nur der Teil der Auswahl, der auf dem Monitor liegt.
    let on_display = rect
        .intersect(&RectF {
            x: 0.,
            y: 0.,
            w: frame.w,
            h: frame.h,
        })
        .unwrap_or(rect);
    let centre = PointF {
        x: frame.x + on_display.x + on_display.w / 2.,
        y: frame.y + on_display.y + on_display.h / 2.,
    };
    let app_name = frozen
        .windows
        .iter()
        .find(|w| w.frame.contains(centre))
        .map(|w: &WindowInfo| w.app_name.clone());
    Ok(Some(Shot {
        scale: image.width() as f32 / frame.w as f32,
        image: cropped,
        mode: CaptureMode::Region,
        app_name,
        window_title: None,
        captured_at: frozen_at.unwrap_or_else(Local::now),
    }))
}

/// Skala des Monitors, auf dem das Fenster am meisten Fläche hat. Liegt es auf
/// keinem, gilt der erste Monitor, und ohne Monitor 1.0.
fn window_scale(frozen: &Frozen, window: &WindowInfo) -> f32 {
    let overlap = |d: &FrozenDisplay| {
        window
            .frame
            .intersect(&d.info.frame)
            .map_or(0., |r| r.w * r.h)
    };
    frozen
        .displays
        .iter()
        .filter(|d| overlap(d) > 0.)
        .max_by(|a, b| overlap(a).total_cmp(&overlap(b)))
        .or_else(|| frozen.displays.first())
        .map_or(1.0, |d| d.info.scale)
}
