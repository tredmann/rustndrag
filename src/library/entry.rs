use std::io;
use std::path::PathBuf;

use chrono::{DateTime, Local};
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const ORIGINAL_FILE: &str = "original.png";
pub const META_FILE: &str = "meta.json";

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
    pub file_size: u64,
}

impl Entry {
    pub fn original_path(&self) -> PathBuf {
        self.dir.join(ORIGINAL_FILE)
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
    #[error("das Speichern wurde nicht beendet")]
    Unfinished,
}

#[derive(Debug)]
pub struct LoadResult {
    pub entries: Vec<Entry>,
    /// Ordner, die nicht gelesen werden konnten, mit dem Grund.
    pub broken: Vec<(PathBuf, BrokenReason)>,
}
