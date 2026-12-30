//! ScreenCaptureKit-Backend. Alle Koordinaten sind global, Punkte, Ursprung oben
//! links am Hauptmonitor (wie bei CoreGraphics).

use std::ffi::c_void;

use core_foundation::base::TCFType;
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::number::{CFNumber, CFNumberRef};
use core_graphics::access::ScreenCaptureAccess;
use core_graphics::display::CGDisplay;
use core_graphics::event::CGEvent;
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::window::{
    CGWindowID, copy_window_info, kCGNullWindowID, kCGWindowListExcludeDesktopElements,
    kCGWindowListOptionOnScreenOnly, kCGWindowNumber,
};
use image::RgbaImage;
use screencapturekit::cg::CGRect;
use screencapturekit::error::SCError;
use screencapturekit::prelude::*;
use screencapturekit::screenshot_manager::{CGImageExt, SCScreenshotManager};
use screencapturekit::shareable_content::SCShareableContentInfo;

use super::{CaptureBackend, CaptureError, DisplayInfo, WindowInfo};
use crate::geometry::{PointF, RectF};

/// Kleinste Kantenlänge eines Fensters in Punkten, damit es in der Liste erscheint.
const MIN_WINDOW_EDGE: f64 = 40.;

pub struct MacBackend {
    own_pid: i32,
}

impl MacBackend {
    pub fn new() -> MacBackend {
        // Prozess-Ids passen auf macOS in i32.
        MacBackend {
            own_pid: std::process::id() as i32,
        }
    }

    fn content(&self) -> Result<SCShareableContent, CaptureError> {
        SCShareableContent::get().map_err(map_error)
    }

    /// Filter für einen Monitor ohne alle Fenster der eigenen App.
    fn display_filter(
        &self,
        content: &SCShareableContent,
        display: &SCDisplay,
    ) -> Result<SCContentFilter, CaptureError> {
        let apps = content.applications();
        let own: Vec<&SCRunningApplication> = apps
            .iter()
            .filter(|app| app.process_id() == self.own_pid)
            .collect();
        SCContentFilter::create()
            .with_display(display)
            .with_excluding_applications(&own, &[])
            .build()
            .map_err(map_error)
    }
}

impl Default for MacBackend {
    fn default() -> Self {
        Self::new()
    }
}

fn map_error(err: SCError) -> CaptureError {
    match err {
        SCError::DisplayNotFound(_) => CaptureError::DisplayGone,
        SCError::WindowNotFound(_) => CaptureError::WindowGone,
        SCError::PermissionDenied(_) => CaptureError::PermissionMissing,
        other => CaptureError::System(other.to_string()),
    }
}

fn rect_of(frame: CGRect) -> RectF {
    RectF {
        x: frame.origin.x,
        y: frame.origin.y,
        w: frame.size.width,
        h: frame.size.height,
    }
}

fn pixel_size(filter: &SCContentFilter) -> Result<(u32, u32), CaptureError> {
    SCShareableContentInfo::for_filter(filter)
        .map(|info| info.pixel_size())
        .ok_or_else(|| CaptureError::System("Bildgröße des Inhalts unbekannt".into()))
}

fn take_image(
    filter: &SCContentFilter,
    config: SCStreamConfiguration,
) -> Result<RgbaImage, CaptureError> {
    let (w, h) = pixel_size(filter)?;
    let config = config.with_width(w).with_height(h);
    let cg = SCScreenshotManager::capture_image(filter, &config).map_err(map_error)?;
    let (width, height) = (cg.width() as u32, cg.height() as u32);
    let rgba = cg.rgba_data().map_err(map_error)?;
    RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| CaptureError::System(format!("Pixeldaten passen nicht zu {width}×{height}")))
}

/// Fenster-Ids der Fenster auf dem Bildschirm, vorderstes zuerst.
fn window_order() -> Result<Vec<u32>, CaptureError> {
    let list = copy_window_info(
        kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
        kCGNullWindowID,
    )
    .ok_or_else(|| CaptureError::System("Fensterliste nicht lesbar".into()))?;
    let mut ids = Vec::new();
    for item in list.iter() {
        let dict_ref = *item as CFDictionaryRef;
        // SAFETY: Die Elemente von CGWindowListCopyWindowInfo sind CFDictionaries; die Liste
        // `list` hält sie während dieser Schleife am Leben (Get-Regel, kein Besitz).
        let dict =
            unsafe { CFDictionary::<*const c_void, *const c_void>::wrap_under_get_rule(dict_ref) };
        // SAFETY: `kCGWindowNumber` ist eine immutable CFString-Konstante von CoreGraphics.
        let key = unsafe { kCGWindowNumber } as *const c_void;
        let Some(number) = dict.find(key) else {
            continue;
        };
        // SAFETY: Der Wert zu `kCGWindowNumber` ist laut Dokumentation eine CFNumber und
        // lebt, solange `dict` lebt.
        let number = unsafe { CFNumber::wrap_under_get_rule(*number as CFNumberRef) };
        if let Some(id) = number.to_i32() {
            ids.push(id as CGWindowID);
        }
    }
    Ok(ids)
}

impl CaptureBackend for MacBackend {
    fn has_permission(&self) -> bool {
        ScreenCaptureAccess.preflight()
    }

    fn request_permission(&self) {
        ScreenCaptureAccess.request();
    }

    fn displays(&self) -> Result<Vec<DisplayInfo>, CaptureError> {
        let content = self.content()?;
        content
            .displays()
            .iter()
            .map(|display| {
                let filter = self.display_filter(&content, display)?;
                let scale = SCShareableContentInfo::for_filter(&filter)
                    .ok_or_else(|| CaptureError::System("Skalierung unbekannt".into()))?
                    .point_pixel_scale();
                Ok(DisplayInfo {
                    id: display.display_id(),
                    frame: rect_of(display.frame()),
                    scale,
                })
            })
            .collect()
    }

    fn display_under_cursor(&self) -> Result<u32, CaptureError> {
        let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
            .map_err(|()| CaptureError::System("Mausposition nicht lesbar (Quelle)".into()))?;
        let event = CGEvent::new(source)
            .map_err(|()| CaptureError::System("Mausposition nicht lesbar (Ereignis)".into()))?;
        let at = event.location();
        let at = PointF { x: at.x, y: at.y };
        let displays = self.displays()?;
        let hit = displays.iter().find(|d| d.frame.contains(at));
        Ok(match hit {
            Some(display) => display.id,
            // Zeiger genau auf einer Kante oder außerhalb: der Hauptmonitor.
            None => CGDisplay::main().id,
        })
    }

    fn capture_display(&self, id: u32, show_cursor: bool) -> Result<RgbaImage, CaptureError> {
        let content = self.content()?;
        let display = content
            .displays()
            .into_iter()
            .find(|d| d.display_id() == id)
            .ok_or(CaptureError::DisplayGone)?;
        let filter = self.display_filter(&content, &display)?;
        take_image(
            &filter,
            SCStreamConfiguration::new().with_shows_cursor(show_cursor),
        )
    }

    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
        let order = window_order()?;
        let content = SCShareableContent::create()
            .with_on_screen_windows_only(true)
            .with_exclude_desktop_windows(true)
            .get()
            .map_err(map_error)?;
        let known = content.windows();
        let mut result = Vec::new();
        for id in order {
            let Some(window) = known.iter().find(|w| w.window_id() == id) else {
                continue;
            };
            let Some(app) = window.owning_application() else {
                continue;
            };
            let frame = rect_of(window.frame());
            if window.window_layer() != 0
                || app.process_id() == self.own_pid
                || frame.w < MIN_WINDOW_EDGE
                || frame.h < MIN_WINDOW_EDGE
            {
                continue;
            }
            result.push(WindowInfo {
                id,
                frame,
                app_name: app.application_name(),
                title: window.title().filter(|t| !t.is_empty()),
            });
        }
        Ok(result)
    }

    fn capture_window(
        &self,
        id: u32,
        show_cursor: bool,
        shadow: bool,
    ) -> Result<RgbaImage, CaptureError> {
        let content = self.content()?;
        let window = content
            .windows()
            .into_iter()
            .find(|w| w.window_id() == id)
            .ok_or(CaptureError::WindowGone)?;
        let filter = SCContentFilter::create()
            .with_window(&window)
            .build()
            .map_err(map_error)?;
        let config = SCStreamConfiguration::new()
            .with_shows_cursor(show_cursor)
            .with_ignores_shadows_single_window(!shadow)
            .map_err(map_error)?;
        take_image(&filter, config)
    }
}
