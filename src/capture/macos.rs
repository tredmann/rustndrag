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
use screencapturekit::prelude::*;
use screencapturekit::screenshot_manager::{CGImageExt, SCScreenshotManager};
use screencapturekit::shareable_content::SCShareableContentInfo;

use super::{CaptureBackend, CaptureError, DisplayInfo, WindowInfo};
use crate::geometry::{PixelRect, PointF, RectF};

/// Die CGWindowID eines eigenen GPUI-Fensters. `windows()` lässt eigene Fenster
/// weg, die Handprobe `shadow_smoke` braucht die Id trotzdem.
pub fn own_window_number(window: &gpui::Window) -> Result<u32, String> {
    use objc2_app_kit::NSView;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    // Vollqualifiziert, weil `Window::window_handle` das GPUI-Handle liefert.
    let handle = HasWindowHandle::window_handle(window).map_err(|e| e.to_string())?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return Err("kein AppKit-Fenster".into());
    };
    // SAFETY: `ns_view` zeigt laut `AppKitWindowHandle` auf die NSView des Fensters;
    // sie lebt mindestens so lange wie das geliehene `window`, und GPUI gibt
    // `&Window` nur auf dem Haupt-Thread heraus.
    let view: &NSView = unsafe { appkit.ns_view.cast::<NSView>().as_ref() };
    let native = view
        .window()
        .ok_or("die NSView gehört zu keinem NSWindow")?;
    u32::try_from(native.windowNumber()).map_err(|e| e.to_string())
}

/// Kleinste Kantenlänge eines Fensters in Punkten, damit es in der Liste erscheint.
const MIN_WINDOW_EDGE: f64 = 40.;

pub struct MacBackend {
    own_pid: i32,
}

/// Was nach einem Fehler nicht mehr da ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gone {
    Display,
    Window,
}

impl MacBackend {
    pub fn new() -> MacBackend {
        // Prozess-Ids passen auf macOS in i32.
        MacBackend {
            own_pid: std::process::id() as i32,
        }
    }

    fn content(&self) -> Result<SCShareableContent, CaptureError> {
        SCShareableContent::get().map_err(system)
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
            .map_err(system)
    }

    /// Macht aus einem Fehler den passenden `CaptureError`. ScreenCaptureKit meldet
    /// fast alles als allgemeinen Fehler, also wird nachgeprüft: erst die
    /// Berechtigung, dann ob Monitor oder Fenster noch da sind.
    fn classify(&self, target: Option<(Gone, u32)>, err: CaptureError) -> CaptureError {
        let CaptureError::System(message) = err else {
            return err;
        };
        let permission = self.has_permission();
        let gone = target.and_then(|(kind, id)| {
            // Scheitert die zweite Abfrage, bleibt es beim ursprünglichen Fehler.
            let content = SCShareableContent::get().ok()?;
            let present = match kind {
                Gone::Display => {
                    let ids: Vec<u32> = content.displays().iter().map(|d| d.display_id()).collect();
                    ids.contains(&id)
                }
                Gone::Window => {
                    let windows: Vec<(u32, bool)> = content
                        .windows()
                        .iter()
                        .map(|w| (w.window_id(), w.is_on_screen()))
                        .collect();
                    window_present(&windows, id)
                }
            };
            (!present).then_some(kind)
        });
        classify_failure(permission, gone, message)
    }

    fn capture_display_inner(&self, id: u32, show_cursor: bool) -> Result<RgbaImage, CaptureError> {
        let content = self.content()?;
        let display = content
            .displays()
            .into_iter()
            .find(|d| d.display_id() == id)
            .ok_or_else(|| CaptureError::System(format!("Monitor {id} nicht gefunden")))?;
        let filter = self.display_filter(&content, &display)?;
        take_image(
            &filter,
            SCStreamConfiguration::new().with_shows_cursor(show_cursor),
            Output::Exact,
        )
    }

    fn capture_window_inner(
        &self,
        id: u32,
        show_cursor: bool,
        shadow: bool,
    ) -> Result<RgbaImage, CaptureError> {
        let content = self.content()?;
        let window = content
            .windows()
            .into_iter()
            .find(|w| w.window_id() == id && w.is_on_screen())
            .ok_or_else(|| {
                CaptureError::System(format!("Fenster {id} nicht gefunden oder nicht sichtbar"))
            })?;
        let filter = SCContentFilter::create()
            .with_window(&window)
            .build()
            .map_err(system)?;
        let config = SCStreamConfiguration::new()
            .with_shows_cursor(show_cursor)
            .with_ignores_shadows_single_window(!shadow)
            .map_err(system)?;
        take_image(
            &filter,
            config,
            if shadow {
                Output::WithShadow
            } else {
                Output::Exact
            },
        )
    }
}

impl Default for MacBackend {
    fn default() -> Self {
        Self::new()
    }
}

fn system(err: impl std::fmt::Display) -> CaptureError {
    CaptureError::System(err.to_string())
}

/// Entscheidet nach einem Fehler: entzogene Berechtigung vor allem anderen, dann
/// ein verschwundenes Ziel, sonst bleibt die ursprüngliche Meldung.
fn classify_failure(permission: bool, gone: Option<Gone>, message: String) -> CaptureError {
    match (permission, gone) {
        (false, _) => CaptureError::PermissionMissing,
        (true, Some(Gone::Display)) => CaptureError::DisplayGone,
        (true, Some(Gone::Window)) => CaptureError::WindowGone,
        (true, None) => CaptureError::System(message),
    }
}

/// Ein Fenster zählt nur, wenn es noch existiert und auf dem Bildschirm ist;
/// Apps halten geschlossene Fenster mitunter am Leben.
fn window_present(windows: &[(u32, bool)], id: u32) -> bool {
    windows
        .iter()
        .any(|&(window, on_screen)| window == id && on_screen)
}

/// `rgba_data()` liefert vormultiplizierte Farben, PNG und `RgbaImage` erwarten
/// gerades Alpha. Alpha 0 und 255 bleiben unverändert.
fn unpremultiply_in_place(pixels: &mut [u8]) {
    for px in pixels.chunks_exact_mut(4) {
        let alpha = u32::from(px[3]);
        if alpha == 0 || alpha == 255 {
            continue;
        }
        for c in &mut px[..3] {
            *c = ((u32::from(*c) * 255 + alpha / 2) / alpha).min(255) as u8;
        }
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

/// Wie weit der Schatten eines Fensters höchstens über den Rahmen hinausreicht,
/// großzügig geschätzt (gemessen: rund 25 Punkte links, 30 oben, 30 unten).
const SHADOW_MARGIN_POINTS: f32 = 120.;

/// Wie die Ausgabe zu behandeln ist.
enum Output {
    /// Genau die Größe des Inhalts (Monitore, Fenster ohne Schatten).
    Exact,
    /// Fenster mit Schatten. `pixel_size()` kennt den Schatten nicht und würde
    /// Fenster samt Schatten in die Fenstergröße quetschen. Gemessen: Ist die
    /// Ausgabe größer und `scales_to_fit` aus, liegt der Inhalt unskaliert in der
    /// linken oberen Ecke, Fenster samt Schatten. Der Rest ist transparent und
    /// wird abgeschnitten.
    WithShadow,
}

fn take_image(
    filter: &SCContentFilter,
    config: SCStreamConfiguration,
    output: Output,
) -> Result<RgbaImage, CaptureError> {
    let info = SCShareableContentInfo::for_filter(filter)
        .ok_or_else(|| CaptureError::System("Bildgröße des Inhalts unbekannt".into()))?;
    let (w, h) = info.pixel_size();
    let config = match output {
        Output::Exact => config.with_width(w).with_height(h),
        Output::WithShadow => {
            let margin = (SHADOW_MARGIN_POINTS * info.point_pixel_scale()).ceil() as u32;
            config
                .with_width(w + 2 * margin)
                .with_height(h + 2 * margin)
                .with_scales_to_fit(false)
        }
    };
    let cg = SCScreenshotManager::capture_image(filter, &config).map_err(system)?;
    let (width, height) = (cg.width() as u32, cg.height() as u32);
    let mut rgba = cg.rgba_data().map_err(system)?;
    unpremultiply_in_place(&mut rgba);
    let image = RgbaImage::from_raw(width, height, rgba).ok_or_else(|| {
        CaptureError::System(format!("Pixeldaten passen nicht zu {width}×{height}"))
    })?;
    match output {
        Output::Exact => Ok(image),
        Output::WithShadow => {
            let crop = visible_bounds(image.as_raw(), width, height)
                .ok_or_else(|| CaptureError::System("Das Fensterbild ist leer".into()))?;
            Ok(image::imageops::crop_imm(&image, crop.x, crop.y, crop.w, crop.h).to_image())
        }
    }
}

/// Kleinstes Rechteck, das alle Pixel mit Alpha über 0 enthält. `None`, wenn das
/// Bild vollständig transparent ist.
fn visible_bounds(rgba: &[u8], width: u32, height: u32) -> Option<PixelRect> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    let mut any = false;
    for (index, px) in rgba.chunks_exact(4).enumerate() {
        if px[3] == 0 {
            continue;
        }
        let (x, y) = (index as u32 % width, index as u32 / width);
        any = true;
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    debug_assert!(y1 < height || !any);
    any.then(|| PixelRect {
        x: x0,
        y: y0,
        w: x1 - x0 + 1,
        h: y1 - y0 + 1,
    })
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
        let result: Result<Vec<DisplayInfo>, CaptureError> = (|| {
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
        })();
        result.map_err(|e| self.classify(None, e))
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
        self.capture_display_inner(id, show_cursor)
            .map_err(|e| self.classify(Some((Gone::Display, id)), e))
    }

    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
        let result: Result<Vec<WindowInfo>, CaptureError> = (|| {
            let order = window_order()?;
            let content = SCShareableContent::create()
                .with_on_screen_windows_only(true)
                .with_exclude_desktop_windows(true)
                .get()
                .map_err(system)?;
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
        })();
        result.map_err(|e| self.classify(None, e))
    }

    fn capture_window(
        &self,
        id: u32,
        show_cursor: bool,
        shadow: bool,
    ) -> Result<RgbaImage, CaptureError> {
        self.capture_window_inner(id, show_cursor, shadow)
            .map_err(|e| self.classify(Some((Gone::Window, id)), e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpremultiply_restores_straight_alpha() {
        // Halbtransparentes Weiß, wie premultipliedLast es liefert.
        let mut px = [
            128, 128, 128, 128, 10, 20, 30, 0, 1, 2, 3, 255, 200, 0, 0, 100,
        ];
        unpremultiply_in_place(&mut px);
        assert_eq!(&px[0..4], &[255, 255, 255, 128]);
        // Alpha 0 und 255 bleiben unverändert.
        assert_eq!(&px[4..8], &[10, 20, 30, 0]);
        assert_eq!(&px[8..12], &[1, 2, 3, 255]);
        // Ungültige Werte (Farbe größer als Alpha) werden begrenzt.
        assert_eq!(&px[12..16], &[255, 0, 0, 100]);
    }

    fn rgba(width: u32, height: u32, opaque: &[(u32, u32)]) -> Vec<u8> {
        let mut px = vec![0u8; (width * height * 4) as usize];
        for &(x, y) in opaque {
            let i = ((y * width + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[9, 9, 9, 1]);
        }
        px
    }

    #[test]
    fn visible_bounds_surround_all_non_transparent_pixels() {
        let px = rgba(10, 8, &[(3, 2), (6, 5), (4, 4)]);
        assert_eq!(
            visible_bounds(&px, 10, 8),
            Some(PixelRect {
                x: 3,
                y: 2,
                w: 4,
                h: 4
            })
        );
    }

    #[test]
    fn visible_bounds_of_a_single_pixel_and_the_full_image() {
        let px = rgba(5, 5, &[(0, 4)]);
        assert_eq!(
            visible_bounds(&px, 5, 5),
            Some(PixelRect {
                x: 0,
                y: 4,
                w: 1,
                h: 1
            })
        );
        let all: Vec<(u32, u32)> = (0..3).flat_map(|y| (0..4).map(move |x| (x, y))).collect();
        assert_eq!(
            visible_bounds(&rgba(4, 3, &all), 4, 3),
            Some(PixelRect {
                x: 0,
                y: 0,
                w: 4,
                h: 3
            })
        );
    }

    #[test]
    fn visible_bounds_of_a_transparent_image_is_none() {
        assert_eq!(visible_bounds(&rgba(6, 6, &[]), 6, 6), None);
    }

    #[test]
    fn permission_loss_wins_over_everything() {
        let err = classify_failure(false, Some(Gone::Window), "x".into());
        assert!(matches!(err, CaptureError::PermissionMissing));
    }

    #[test]
    fn missing_target_is_reported_as_gone() {
        assert!(matches!(
            classify_failure(true, Some(Gone::Window), "x".into()),
            CaptureError::WindowGone
        ));
        assert!(matches!(
            classify_failure(true, Some(Gone::Display), "x".into()),
            CaptureError::DisplayGone
        ));
    }

    #[test]
    fn other_failures_keep_the_original_message() {
        match classify_failure(true, None, "Original".into()) {
            CaptureError::System(message) => assert_eq!(message, "Original"),
            other => panic!("unerwartet: {other:?}"),
        }
    }

    #[test]
    fn window_must_exist_and_be_on_screen() {
        let windows = [(1, true), (2, false)];
        assert!(window_present(&windows, 1));
        assert!(!window_present(&windows, 2));
        assert!(!window_present(&windows, 3));
    }
}
