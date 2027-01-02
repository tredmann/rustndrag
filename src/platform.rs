//! Schmale native Aufrufe, für die GPUI keine eigene Schnittstelle hat.

pub mod draw;
pub mod quick_look;
pub mod sparkle;

use std::ffi::c_void;

use core_foundation::base::{CFType, CFTypeRef, TCFType};
use core_foundation::data::CFData;
use core_foundation::string::CFStringRef;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use gpui::Window;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, Message, class, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSScreen, NSView, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{NSArray, NSBundle, NSLocale, NSNumber, NSRect, NSString};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Die Sprachen des Nutzers, die liebste zuerst. Eine Einstellung nur für diese App
/// ist schon berücksichtigt.
pub fn preferred_languages() -> Vec<String> {
    let languages = NSLocale::preferredLanguages();
    languages.iter().map(|code| code.to_string()).collect()
}

/// Welche der Sprachen in `available` macOS für diese Vorlieben nimmt. Passt keine,
/// ist es die erste.
pub fn match_language(available: &[&str], preferred: &[String]) -> Option<String> {
    let list = |codes: &mut dyn Iterator<Item = &str>| {
        NSArray::from_retained_slice(&codes.map(NSString::from_str).collect::<Vec<_>>())
    };
    let available = list(&mut available.iter().copied());
    let preferred = list(&mut preferred.iter().map(String::as_str));
    NSBundle::preferredLocalizationsFromArray_forPreferences(&available, Some(&preferred))
        .firstObject()
        .map(|code| code.to_string())
}

/// Ein Fenster, das einen ganzen Bildschirm verdecken soll. Es hält das native
/// Fenster fest, damit `cover_screen` ohne geliehene `App` laufen kann.
pub struct CoverWindow(Retained<NSWindow>);

/// Ebene der Auswahlfenster, GPUI gibt sie allen Fenstern der Art `PopUp`.
const COVER_LEVEL: isize = 101;

/// Nimmt alle Auswahlfenster sofort vom Bildschirm. Die Auswahl endet danach selbst,
/// weil sie die Tastatur verloren hat.
fn hide_covering_windows(mtm: MainThreadMarker) {
    for window in NSApplication::sharedApplication(mtm).windows() {
        if window.level() == COVER_LEVEL && window.isVisible() {
            window.orderOut(None);
        }
    }
}

pub fn cover_window(window: &Window) -> Result<CoverWindow, String> {
    native_window(window).map(CoverWindow)
}

impl CoverWindow {
    /// Legt das Fenster genau über den Bildschirm `display`, samt Menüleiste, zeigt
    /// es und gibt ihm die Tastatur, ohne die App zu aktivieren. Gezeigt wird es
    /// auch bei einem Fehler, sonst wartete die Auswahl unsichtbar.
    ///
    /// Nicht aus `App::update` heraus aufrufen: AppKit meldet neue Lage und Größe
    /// sofort an GPUI.
    ///
    /// Zurück kommt jedes Problem als Satzteil nach „das Overlay …“.
    #[must_use]
    pub fn cover_screen(&self, display: u32) -> Vec<String> {
        let window = &self.0;
        // GPUI-Fenster haben immer eine Titelleiste, und die schiebt AppKit beim
        // Anzeigen unter die Menüleiste. Deshalb muss sie vorher weg. Der Wechsel
        // nimmt der GPUI-Ansicht die Tastatur, darum danach wieder einsetzen.
        let responder = window.firstResponder();
        window.setStyleMask(window.styleMask() & !NSWindowStyleMask::Titled);
        let keeps_keyboard = window.makeFirstResponder(responder.as_deref());
        window.setHasShadow(false);
        let screen = screen_frame(display);
        if let Some(screen) = screen {
            window.setFrame_display(screen, false);
        }
        window.makeKeyAndOrderFront(None);
        cover_problems(window.frame(), screen, keeps_keyboard)
    }
}

fn cover_problems(window: NSRect, screen: Option<NSRect>, keeps_keyboard: bool) -> Vec<String> {
    let mut problems = Vec::new();
    match screen {
        None => problems.push("findet seinen Bildschirm nicht".to_string()),
        Some(screen) if window != screen => problems.push(format!(
            "deckt den Bildschirm nicht genau ab: Es liegt bei {}, der Bildschirm bei {}",
            describe(window),
            describe(screen)
        )),
        Some(_) => {}
    }
    if !keeps_keyboard {
        problems.push("nimmt keine Tasten an, auch nicht Esc".to_string());
    }
    problems
}

fn describe(rect: NSRect) -> String {
    let (origin, size) = (rect.origin, rect.size);
    format!(
        "{}/{} mit {} × {}",
        origin.x, origin.y, size.width, size.height
    )
}

/// `None` auch dann, wenn der Aufruf nicht vom Hauptthread kommt.
fn screen_frame(display: u32) -> Option<NSRect> {
    let key = NSString::from_str("NSScreenNumber");
    NSScreen::screens(MainThreadMarker::new()?)
        .iter()
        .find(|screen| {
            screen
                .deviceDescription()
                .objectForKey(&key)
                .and_then(|number| number.downcast::<NSNumber>().ok())
                .is_some_and(|number| number.unsignedIntValue() == display)
        })
        .map(|screen| screen.frame())
}

/// Wo ein Fenster wirklich liegt, in Koordinaten von AppKit (Ursprung unten links).
/// Nur für die Handprobe `overlay_smoke`.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowPlacement {
    pub window: NSRect,
    /// Der Bildschirm, auf dem es liegt.
    pub screen: NSRect,
    /// Ob es die Tastatur hat.
    pub key: bool,
    /// Ob Tasten darin bei GPUI ankommen, also auch Esc.
    pub keys_reach_gpui: bool,
}

/// Nur für die Handprobe `overlay_smoke`.
#[doc(hidden)]
pub fn window_placement(window: &Window) -> Result<WindowPlacement, String> {
    let view = native_view(window)?;
    let native = native_window(window)?;
    let screen = native
        .screen()
        .ok_or("das Fenster liegt auf keinem Bildschirm")?;
    Ok(WindowPlacement {
        window: native.frame(),
        screen: screen.frame(),
        key: native.isKeyWindow(),
        keys_reach_gpui: native
            .firstResponder()
            .is_some_and(|responder| std::ptr::eq(&*responder, &**view)),
    })
}

/// Ein offener Hinweis (`Window::prompt`) an einem Fenster.
pub struct Sheet(Retained<NSWindow>);

pub fn open_sheet(window: &Window) -> Result<Option<Sheet>, String> {
    Ok(native_window(window)?.attachedSheet().map(Sheet))
}

impl Sheet {
    /// Schließt den Hinweis, als wäre der Knopf Nummer `answer` gedrückt worden.
    /// Nicht aus `App::update` heraus aufrufen: AppKit meldet den Fensterwechsel
    /// womöglich sofort an GPUI.
    ///
    /// Vor dem Beenden nötig, denn solange er offen ist, lehnt AppKit `terminate:`
    /// ab. `preventsApplicationTerminationWhenModal` hilft nicht: Dann endet der
    /// Hinweis mit einer negativen Antwort, und daran stürzt GPUI ab.
    pub fn answer(self, answer: usize) {
        if let Some(parent) = self.0.sheetParent() {
            parent.endSheet_returnCode(&self.0, answer as isize);
        }
    }
}

fn native_window(window: &Window) -> Result<Retained<NSWindow>, String> {
    native_view(window)?
        .window()
        .ok_or_else(|| "die NSView gehört zu keinem NSWindow".to_string())
}

/// Die Ansicht, über die GPUI alle Eingaben bekommt.
fn native_view(window: &Window) -> Result<Retained<NSView>, String> {
    // Vollqualifiziert, weil `Window::window_handle` das GPUI-Handle liefert.
    let handle = HasWindowHandle::window_handle(window).map_err(|e| e.to_string())?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return Err("kein AppKit-Fenster".into());
    };
    // SAFETY: `ns_view` zeigt laut `AppKitWindowHandle` auf die NSView des
    // Fensters. Sie lebt mindestens so lange wie `window`, das hier geliehen ist,
    // und GPUI gibt `&Window` nur auf dem Haupt-Thread heraus.
    let view: &NSView = unsafe { appkit.ns_view.cast::<NSView>().as_ref() };
    Ok(view.retain())
}

/// Ein Tastendruck, wie ihn das System meldet. GPUI kennt nur das Zeichen und
/// unterschlägt bei manchen Tasten ⇧.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyPress {
    /// Virtueller Tastencode (`kVK_…`), unabhängig von der Tastaturbelegung.
    pub code: u16,
    /// Wiederholung einer gehaltenen Taste.
    pub repeat: bool,
    pub cmd: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl KeyPress {
    /// Esc ohne Zusatztaste.
    pub const ESCAPE: KeyPress = KeyPress {
        code: 0x35,
        repeat: false,
        cmd: false,
        ctrl: false,
        alt: false,
        shift: false,
    };
}

/// Der Tastendruck, den AppKit gerade verteilt. `None` außerhalb davon.
pub fn current_key_press() -> Option<KeyPress> {
    let event = NSApplication::sharedApplication(MainThreadMarker::new()?).currentEvent()?;
    if event.r#type() != NSEventType::KeyDown {
        return None;
    }
    let flags = event.modifierFlags();
    Some(KeyPress {
        code: event.keyCode(),
        repeat: event.isARepeat(),
        cmd: flags.contains(NSEventModifierFlags::Command),
        ctrl: flags.contains(NSEventModifierFlags::Control),
        alt: flags.contains(NSEventModifierFlags::Option),
        shift: flags.contains(NSEventModifierFlags::Shift),
    })
}

/// Ob die linke Maustaste in diesem Moment gedrückt ist, auch wenn das Loslassen noch
/// nicht als Ereignis angekommen ist.
pub fn is_left_mouse_pressed() -> bool {
    NSEvent::pressedMouseButtons() & 1 != 0
}

/// `kUCKeyActionDisplay` und `kUCKeyTranslateNoDeadKeysMask`: das Zeichen für die
/// Beschriftung einer Taste, auch bei Akzenttasten.
const KEY_ACTION_DISPLAY: u16 = 3;
const NO_DEAD_KEYS: u32 = 1;

// SAFETY: Die Signaturen entsprechen `TextInputSources.h`, `UnicodeUtilities.h`
// und `LowMem.h` aus Carbon. `OSStatus` ist `i32`, `UniCharCount` ist `usize`.
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: CFStringRef;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> CFTypeRef;
    fn TISGetInputSourceProperty(source: CFTypeRef, key: CFStringRef) -> CFTypeRef;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const c_void,
        key_code: u16,
        action: u16,
        modifiers: u32,
        keyboard_type: u32,
        options: u32,
        dead_key_state: *mut u32,
        max_length: usize,
        length: *mut usize,
        text: *mut u16,
    ) -> i32;
}

/// Was die Taste mit diesem Code in der aktuellen Tastaturbelegung schreibt, in
/// Großbuchstaben. `None`, wenn sie nichts Sichtbares schreibt.
pub fn key_label(key_code: u16) -> Option<String> {
    // Die Text Input Sources dürfen nur auf dem Hauptthread benutzt werden.
    MainThreadMarker::new()?;
    // SAFETY: Hauptthread, siehe oben. Das Ergebnis gehört uns („Copy“) und wird
    // von `CFType` freigegeben.
    let source = unsafe {
        let source = TISCopyCurrentKeyboardLayoutInputSource();
        if source.is_null() {
            return None;
        }
        CFType::wrap_under_create_rule(source)
    };
    // SAFETY: `source` ist eine gültige Eingabequelle, die Eigenschaft ist laut
    // Header ein `CFData`. Es gehört uns nicht („Get“) und wird hier festgehalten.
    let layout = unsafe {
        let data =
            TISGetInputSourceProperty(source.as_CFTypeRef(), kTISPropertyUnicodeKeyLayoutData);
        if data.is_null() {
            return None;
        }
        CFData::wrap_under_get_rule(data.cast())
    };
    let mut text = [0u16; 4];
    let (mut dead_keys, mut length) = (0, 0);
    // SAFETY: `layout` lebt bis nach dem Aufruf und enthält ein `UCKeyboardLayout`.
    // Alle Zeiger zeigen auf eigene Variablen, `text` ist so lang wie angegeben.
    let status = unsafe {
        UCKeyTranslate(
            layout.bytes().as_ptr().cast(),
            key_code,
            KEY_ACTION_DISPLAY,
            0,
            u32::from(LMGetKbdType()),
            NO_DEAD_KEYS,
            &mut dead_keys,
            text.len(),
            &mut length,
            text.as_mut_ptr(),
        )
    };
    if status != 0 {
        return None;
    }
    let text = String::from_utf16(text.get(..length)?).ok()?;
    if text.trim().is_empty() || text.chars().any(char::is_control) {
        return None;
    }
    // „ß“ bliebe als „SS“ nicht wiederzuerkennen.
    let upper = text.to_uppercase();
    let same_length = upper.chars().count() == text.chars().count();
    Some(if same_length { upper } else { text })
}

/// `kCoreEventClass` und `kAEQuitApplication`.
const CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
const QUIT_EVENT: u32 = u32::from_be_bytes(*b"quit");

define_class!(
    // SAFETY: `NSObject` stellt keine Bedingungen an Unterklassen, und
    // `QuitHandler` implementiert `Drop` nicht.
    #[unsafe(super(NSObject))]
    #[name = "RustndragQuitHandler"]
    #[ivars = UnboundedSender<()>]
    struct QuitHandler;

    impl QuitHandler {
        // SAFETY: Die Signatur ist die, die `NSAppleEventManager` verlangt: zwei
        // Objekte (Ereignis und Antwort), kein Rückgabewert.
        #[unsafe(method(handleQuit:withReply:))]
        fn handle_quit(&self, _event: &AnyObject, _reply: &AnyObject) {
            // Scheitert nur, wenn die App schon endet.
            self.ivars().unbounded_send(()).ok();
        }
    }
);

/// Fängt die Bitte des Systems ab, die App zu beenden: „Beenden“ im Dock,
/// Abmelden, Neustart und Ausschalten. AppKit würde sie sofort beenden. Die App
/// entscheidet jetzt selbst und muss auf jede Meldung hin `App::quit` erreichen.
///
/// Erst nach dem Start der App aufrufen, vorher ersetzt AppKit den Empfänger wieder.
pub fn quit_requests() -> UnboundedReceiver<()> {
    let (sender, receiver) = unbounded();
    let handler = QuitHandler::alloc().set_ivars(sender);
    // SAFETY: `init` von `NSObject` hat diese Signatur, die Ivars sind gesetzt.
    let handler: Retained<QuitHandler> = unsafe { msg_send![super(handler), init] };
    // SAFETY: `sharedAppleEventManager` liefert immer das eine Objekt. Der Selektor
    // gehört zur Klasse von `handler`, die Codes sind `FourCharCode` (`u32`).
    // Der Manager hält `handler` nicht fest, deshalb wird er nie freigegeben.
    unsafe {
        let manager: Retained<AnyObject> =
            msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
        let _: () = msg_send![
            &*manager,
            setEventHandler: Retained::into_raw(handler),
            andSelector: sel!(handleQuit:withReply:),
            forEventClass: CORE_EVENT_CLASS,
            andEventID: QUIT_EVENT,
        ];
    }
    receiver
}

#[cfg(test)]
mod tests {
    use objc2_foundation::{NSPoint, NSSize};

    use super::*;

    fn rect(x: f64, y: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(1728., 1117.))
    }

    #[test]
    fn exact_cover_is_accepted_on_any_origin() {
        for at in [rect(0., 0.), rect(-1728., 80.)] {
            assert_eq!(cover_problems(at, Some(at), true), [""; 0]);
        }
    }

    #[test]
    fn shifted_window_is_reported_with_both_frames() {
        assert_eq!(
            cover_problems(rect(0., -33.), Some(rect(0., 0.)), true),
            [
                "deckt den Bildschirm nicht genau ab: Es liegt bei 0/-33 mit 1728 × 1117, der Bildschirm bei 0/0 mit 1728 × 1117"
            ]
        );
    }

    #[test]
    fn lost_keyboard_is_reported_besides_a_wrong_frame() {
        let (shifted, screen) = (rect(0., -33.), rect(0., 0.));
        let keyboard = "nimmt keine Tasten an, auch nicht Esc";
        assert_eq!(cover_problems(screen, Some(screen), false), [keyboard]);
        for (screen, first) in [
            (Some(screen), "deckt den Bildschirm nicht genau ab"),
            (None, "findet seinen Bildschirm nicht"),
        ] {
            let problems = cover_problems(shifted, screen, false);
            assert_eq!(problems.len(), 2, "{problems:?}");
            assert!(problems[0].starts_with(first), "{problems:?}");
            assert_eq!(problems[1], keyboard);
        }
    }
}
