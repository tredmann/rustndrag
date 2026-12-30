//! Schmale native Aufrufe, für die GPUI keine eigene Schnittstelle hat.

use gpui::Window;
use objc2_app_kit::NSView;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Macht das Fenster zum Tastaturempfänger, ohne die App zu aktivieren. Für
/// `WindowKind::PopUp` nötig, damit Esc ohne vorherigen Klick ankommt.
pub fn make_key_window(window: &Window) -> Result<(), String> {
    // Vollqualifiziert, weil `Window::window_handle` das GPUI-Handle liefert.
    let handle = HasWindowHandle::window_handle(window).map_err(|e| e.to_string())?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return Err("kein AppKit-Fenster".into());
    };
    // SAFETY: `ns_view` zeigt laut `AppKitWindowHandle` auf die NSView des
    // Fensters. Sie lebt mindestens so lange wie `window`, das hier geliehen ist,
    // und GPUI gibt `&Window` nur auf dem Haupt-Thread heraus.
    let view: &NSView = unsafe { appkit.ns_view.cast::<NSView>().as_ref() };
    let native = view
        .window()
        .ok_or("die NSView gehört zu keinem NSWindow")?;
    native.makeKeyWindow();
    Ok(())
}
