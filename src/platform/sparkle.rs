//! Sparkle sucht Updates und spielt sie ein.
//!
//! Das Framework liegt nur in Releases und wird erst zur Laufzeit geladen, deshalb
//! kommt der Build ohne es aus. Zum Neustart schickt Sparkle der App dieselbe Bitte
//! wie „Beenden“ im Dock; sie läuft über `quit_requests`.

use std::rc::Rc;

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSBundle, NSError, NSNumber, NSString};

use crate::ui::{UpdateGate, Updater};

const FRAMEWORK: &str = "Sparkle.framework";

/// Ein Text aus der `Info.plist` dieses Programms.
pub fn info_string(key: &str) -> Option<String> {
    let value = info(key)?.downcast::<NSString>().ok()?;
    Some(value.to_string())
}

/// Ein Schalter aus der `Info.plist`, aus, wenn er fehlt.
pub fn info_flag(key: &str) -> bool {
    info(key)
        .and_then(|value| value.downcast::<NSNumber>().ok())
        .is_some_and(|value| value.as_bool())
}

fn info(key: &str) -> Option<Retained<AnyObject>> {
    NSBundle::mainBundle().objectForInfoDictionaryKey(&NSString::from_str(key))
}

define_class!(
    // SAFETY: `NSObject` stellt keine Bedingungen an Unterklassen, und
    // `DriverDelegate` implementiert `Drop` nicht.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RustndragUpdateDelegate"]
    #[ivars = Rc<UpdateGate>]
    struct DriverDelegate;

    // SAFETY: Die Signaturen sind die aus `SPUStandardUserDriverDelegate.h`. Sparkle
    // ruft sie auf dem Hauptthread auf.
    impl DriverDelegate {
        /// Nur dann fragt Sparkle vor einem Fenster, das niemand verlangt hat.
        #[unsafe(method(supportsGentleScheduledUpdateReminders))]
        fn supports_reminders(&self) -> bool {
            true
        }

        #[unsafe(method(standardUserDriverShouldHandleShowingScheduledUpdate:andInImmediateFocus:))]
        fn should_show(&self, _update: &AnyObject, _focus: Bool) -> bool {
            self.ivars().may_show()
        }

        #[unsafe(method(standardUserDriverWillHandleShowingUpdate:forUpdate:state:))]
        fn update_is_shown(&self, _handled: Bool, _update: &AnyObject, _state: &AnyObject) {
            self.ivars().search_ended();
        }

        /// Auch ein Download kann mitten in einer Aufnahme scheitern. Der Hinweis läge
        /// dann unsichtbar unter der Auswahl, und die bekäme keine Tasten mehr.
        #[unsafe(method(standardUserDriverWillShowModalAlert))]
        fn alert_opens(&self) {
            self.ivars().set_alert_open(true);
            super::hide_covering_windows(self.mtm());
        }

        #[unsafe(method(standardUserDriverDidShowModalAlert))]
        fn alert_closed(&self) {
            self.ivars().set_alert_open(false);
        }

        #[unsafe(method(standardUserDriverWillFinishUpdateSession))]
        fn session_ends(&self) {
            self.ivars().search_ended();
        }
    }
);

pub struct Sparkle {
    /// Sparkle hält ihn nicht fest.
    delegate: Retained<DriverDelegate>,
    /// Hält `updater` am Leben und stellt dessen Fenster.
    _controller: Retained<AnyObject>,
    updater: Retained<AnyObject>,
}

impl Sparkle {
    /// Lädt das Framework und beginnt mit der täglichen Suche.
    pub fn start(gate: Rc<UpdateGate>) -> Result<Sparkle, String> {
        let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
        load()?;
        let class = AnyClass::get(c"SPUStandardUpdaterController")
            .ok_or_else(|| format!("{FRAMEWORK}: SPUStandardUpdaterController"))?;
        let delegate = DriverDelegate::alloc(mtm).set_ivars(gate);
        // SAFETY: `init` von `NSObject` hat diese Signatur, die Ivars sind gesetzt.
        let delegate: Retained<DriverDelegate> = unsafe { msg_send![super(delegate), init] };
        // SAFETY: Klasse und Signaturen stammen aus `SPUStandardUpdaterController.h`
        // der festgelegten Version, und dies ist der Hauptthread. Der erste Delegate
        // darf fehlen, der zweite lebt so lange wie `Sparkle`.
        let (controller, updater) = unsafe {
            let controller: Allocated<AnyObject> = msg_send![class, alloc];
            let controller: Retained<AnyObject> = msg_send![
                controller,
                initWithStartingUpdater: false,
                updaterDelegate: None::<&AnyObject>,
                userDriverDelegate: &*delegate,
            ];
            let updater: Retained<AnyObject> = msg_send![&*controller, updater];
            (controller, updater)
        };
        // SAFETY: Signatur aus `SPUUpdater.h`, der Fehler kommt über den letzten
        // Parameter.
        let started: Result<(), Retained<NSError>> =
            unsafe { msg_send![&*updater, startUpdater: _] };
        started.map_err(|err| err.localizedDescription().to_string())?;
        Ok(Sparkle {
            delegate,
            _controller: controller,
            updater,
        })
    }
}

fn load() -> Result<(), String> {
    let frameworks = NSBundle::mainBundle()
        .privateFrameworksPath()
        .ok_or_else(|| format!("{FRAMEWORK} is missing"))?;
    let path = format!("{frameworks}/{FRAMEWORK}");
    let bundle = NSBundle::bundleWithPath(&NSString::from_str(&path))
        .ok_or_else(|| format!("{FRAMEWORK} is missing"))?;
    // SAFETY: Das Framework kommt aus dem eigenen, signierten Paket. macOS lädt dort
    // nur, was dieselbe Signatur trägt.
    unsafe { bundle.loadAndReturnError() }.map_err(|err| err.localizedDescription().to_string())
}

impl Updater for Sparkle {
    fn check(&self) {
        // SAFETY: wie alle Aufrufe hier Signatur aus `SPUUpdater.h`. `Sparkle` ist
        // nicht `Send` und bleibt auf dem Hauptthread, auf dem `start` lief.
        unsafe {
            let busy: Bool = msg_send![&*self.updater, sessionInProgress];
            // Sonst beginnt keine neue Suche, und niemand meldete ihr Ende.
            if !busy.as_bool() {
                self.delegate.ivars().search_started();
            }
            msg_send![&*self.updater, checkForUpdates]
        }
    }

    fn checks_automatically(&self) -> bool {
        // SAFETY: siehe `check`.
        let on: Bool = unsafe { msg_send![&*self.updater, automaticallyChecksForUpdates] };
        on.as_bool()
    }

    fn set_checks_automatically(&self, on: bool) {
        // SAFETY: siehe `check`.
        unsafe { msg_send![&*self.updater, setAutomaticallyChecksForUpdates: on] }
    }

    fn installs_automatically(&self) -> bool {
        // SAFETY: siehe `check`.
        let on: Bool = unsafe { msg_send![&*self.updater, automaticallyDownloadsUpdates] };
        on.as_bool()
    }

    fn set_installs_automatically(&self, on: bool) {
        // SAFETY: siehe `check`.
        unsafe { msg_send![&*self.updater, setAutomaticallyDownloadsUpdates: on] }
    }
}
