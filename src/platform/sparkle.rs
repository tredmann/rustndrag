//! Sparkle sucht Updates und spielt sie ein.
//!
//! Das Framework liegt nur in Releases und wird erst zur Laufzeit geladen, deshalb
//! kommt der Build ohne es aus. Zum Neustart schickt Sparkle der App dieselbe Bitte
//! wie „Beenden“ im Dock; sie läuft über `quit_requests`.

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{MainThreadMarker, msg_send};
use objc2_foundation::{NSBundle, NSError, NSNumber, NSString};

use crate::ui::Updater;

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

pub struct Sparkle {
    /// Hält `updater` am Leben und stellt dessen Fenster.
    _controller: Retained<AnyObject>,
    updater: Retained<AnyObject>,
}

impl Sparkle {
    /// Lädt das Framework und beginnt mit der täglichen Suche.
    pub fn start() -> Result<Sparkle, String> {
        MainThreadMarker::new().ok_or("not on the main thread")?;
        load()?;
        let class = AnyClass::get(c"SPUStandardUpdaterController")
            .ok_or_else(|| format!("{FRAMEWORK}: SPUStandardUpdaterController"))?;
        let nothing = None::<&AnyObject>;
        // SAFETY: Klasse und Signaturen stammen aus `SPUStandardUpdaterController.h`
        // der festgelegten Version, und dies ist der Hauptthread. Beide Delegates
        // dürfen fehlen.
        let (controller, updater) = unsafe {
            let controller: Allocated<AnyObject> = msg_send![class, alloc];
            let controller: Retained<AnyObject> = msg_send![
                controller,
                initWithStartingUpdater: false,
                updaterDelegate: nothing,
                userDriverDelegate: nothing,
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
        unsafe { msg_send![&*self.updater, checkForUpdates] }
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
