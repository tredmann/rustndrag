use std::io;
use std::path::PathBuf;

use chrono::{DateTime, Local};
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::edits::Stamp;
use crate::edit::Edits;

pub const ORIGINAL_FILE: &str = "original.png";
/// Steigt nur, wenn eine ältere App die Datei falsch verstehen würde. Ein bloß
/// zusätzliches Feld zählt nicht, es bleibt in `Meta::extra` erhalten.
pub const META_VERSION: u32 = 1;
pub const META_FILE: &str = "meta.json";
pub const EDITS_FILE: &str = "edits.json";
pub const EDITED_FILE: &str = "edited.png";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptureMode {
    Region,
    Window,
    Screen,
}

impl CaptureMode {
    pub const ALL: [CaptureMode; 3] = [
        CaptureMode::Region,
        CaptureMode::Window,
        CaptureMode::Screen,
    ];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub version: u32,
    pub name: String,
    pub captured_at: DateTime<Local>,
    pub mode: CaptureMode,
    pub app_name: Option<String>,
    pub window_title: Option<String>,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    /// Unbekannte Felder, die beim Umschreiben erhalten bleiben.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: String,
    pub dir: PathBuf,
    pub meta: Meta,
    /// Größe der Ausgabedatei, siehe `shown_path`.
    pub file_size: u64,
    /// `None` heißt unbearbeitet.
    pub edits: Option<Edits>,
    /// Stempel der Ausgabedatei.
    pub stamp: Stamp,
}

impl Entry {
    pub fn original_path(&self) -> PathBuf {
        self.dir.join(ORIGINAL_FILE)
    }

    /// Die Ausgabedatei. Ob sie da und aktuell ist, stellt `Store::output` sicher.
    pub fn shown_path(&self) -> PathBuf {
        match self.edits {
            Some(_) => self.dir.join(EDITED_FILE),
            None => self.original_path(),
        }
    }
}

pub struct NewEntry {
    pub image: RgbaImage,
    pub meta: Meta,
}

/// Was an einem Ordner der Library nicht stimmt.
#[derive(Debug, thiserror::Error)]
pub enum BrokenReason {
    #[error("{file} fehlt")]
    Missing { file: &'static str },
    #[error("{file} nicht lesbar: {source}")]
    Unreadable {
        file: &'static str,
        source: io::Error,
    },
    #[error("meta.json ist ungültig: {0}")]
    InvalidMeta(serde_json::Error),
    #[error("meta.json stammt von einer neueren Version")]
    NewerMeta,
    #[error("edits.json ist ungültig: {0}")]
    InvalidEdits(serde_json::Error),
    #[error("edits.json stammt von einer neueren Version")]
    NewerEdits,
    #[error("das Speichern wurde nicht beendet")]
    Unfinished,
}

/// Die Version einer JSON-Datei. Der Rest darf anders aussehen als erwartet.
pub(super) fn version_of(bytes: &[u8]) -> Result<u64, serde_json::Error> {
    #[derive(Deserialize)]
    struct Version {
        version: u64,
    }
    serde_json::from_slice(bytes).map(|Version { version }| version)
}

impl BrokenReason {
    pub(super) fn unreadable(file: &'static str) -> impl FnOnce(io::Error) -> BrokenReason {
        move |source| match source.kind() {
            io::ErrorKind::NotFound => BrokenReason::Missing { file },
            _ => BrokenReason::Unreadable { file, source },
        }
    }
}

#[derive(Debug)]
pub struct LoadResult {
    pub entries: Vec<Entry>,
    /// Ordner, die nicht gelesen werden konnten, mit dem Grund.
    pub broken: Vec<(PathBuf, BrokenReason)>,
}
