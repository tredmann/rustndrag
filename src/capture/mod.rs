//! Bildschirmaufnahme: ein austauschbares Backend (`CaptureBackend`) und der
//! Ablauf darüber (`CaptureFlow`), der speichert. Nur `macos` ruft macOS auf.

mod flow;
pub mod macos;

use std::sync::Arc;

use image::RgbaImage;

use crate::geometry::RectF;
use crate::library::StoreError;

pub use flow::{CaptureFlow, Captured};

/// Ein Monitor. `frame` ist global (Punkte, Ursprung oben links am Hauptmonitor),
/// `id` ist die `CGDirectDisplayID`, also `u64::from(gpui::DisplayId)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayInfo {
    pub id: u32,
    pub frame: RectF,
    pub scale: f32,
}

/// Ein Fenster. `frame` ist global wie bei `DisplayInfo`.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowInfo {
    pub id: u32,
    pub frame: RectF,
    pub app_name: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FrozenDisplay {
    pub info: DisplayInfo,
    pub image: Arc<RgbaImage>,
}

pub trait CaptureBackend: Send + Sync {
    /// Prüft nur, fragt nie nach.
    fn has_permission(&self) -> bool;
    /// Löst gegebenenfalls den Systemdialog aus.
    fn request_permission(&self);
    fn displays(&self) -> Result<Vec<DisplayInfo>, CaptureError>;
    fn display_under_cursor(&self) -> Result<u32, CaptureError>;
    /// Nimmt den Monitor ohne die Fenster der eigenen App auf.
    fn capture_display(&self, id: u32, show_cursor: bool) -> Result<RgbaImage, CaptureError>;
    /// Fenster auf dem Bildschirm, vorderstes zuerst, ohne eigene Fenster.
    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError>;
    fn capture_window(
        &self,
        id: u32,
        show_cursor: bool,
        shadow: bool,
    ) -> Result<RgbaImage, CaptureError>;
}

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("Die Berechtigung „Bildschirmaufnahme“ fehlt")]
    PermissionMissing,
    #[error("Der Monitor ist nicht mehr vorhanden")]
    DisplayGone,
    #[error("Das Fenster ist nicht mehr vorhanden")]
    WindowGone,
    #[error("Aufnahme fehlgeschlagen: {0}")]
    System(String),
    #[error("Die Auswahl ließ sich nicht öffnen: {0}")]
    Overlay(String),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Ergebnis der Auswahl auf dem Standbild. `Region.rect` ist in Punkten und
/// relativ zur linken oberen Ecke des Monitors `display`.
#[derive(Debug, Clone, PartialEq)]
pub enum Selection {
    Region { display: u32, rect: RectF },
    Window(WindowInfo),
    Cancelled,
}

/// Das Standbild aller Monitore und die Fensterliste zum selben Zeitpunkt.
#[derive(Debug, Clone)]
pub struct Frozen {
    pub displays: Vec<FrozenDisplay>,
    pub windows: Vec<WindowInfo>,
}
