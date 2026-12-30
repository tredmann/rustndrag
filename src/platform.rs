//! Schmale native Aufrufe, für die GPUI keine eigene Schnittstelle hat.

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use gpui::Window;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{AnyThread, DefinedClass, class, define_class, msg_send, sel};
use objc2_app_kit::{NSView, NSWindow};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Macht das Fenster zum Tastaturempfänger, ohne die App zu aktivieren. Für
/// `WindowKind::PopUp` nötig, damit Esc ohne vorherigen Klick ankommt.
pub fn make_key_window(window: &Window) -> Result<(), String> {
    native_window(window)?.makeKeyWindow();
    Ok(())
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
    // Vollqualifiziert, weil `Window::window_handle` das GPUI-Handle liefert.
    let handle = HasWindowHandle::window_handle(window).map_err(|e| e.to_string())?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return Err("kein AppKit-Fenster".into());
    };
    // SAFETY: `ns_view` zeigt laut `AppKitWindowHandle` auf die NSView des
    // Fensters. Sie lebt mindestens so lange wie `window`, das hier geliehen ist,
    // und GPUI gibt `&Window` nur auf dem Haupt-Thread heraus.
    let view: &NSView = unsafe { appkit.ns_view.cast::<NSView>().as_ref() };
    view.window()
        .ok_or_else(|| "die NSView gehört zu keinem NSWindow".to_string())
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
