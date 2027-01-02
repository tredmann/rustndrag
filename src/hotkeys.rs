//! Systemweite Tastenkürzel: Schreibweise, Belegung der Aufnahmemodi und die
//! Anmeldung beim System.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
pub use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

use crate::library::CaptureMode;
use crate::platform::KeyPress;
use crate::settings::Settings;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyError {
    /// Keine lesbare Kombination oder eine Taste, die sich nicht belegen lässt.
    Invalid,
    /// ⌘, ⌃ oder ⌥ fehlt. Nur F1 bis F20 gehen ohne.
    NeedsModifier,
    /// Dieser Modus hat dieselbe Kombination und behält sie.
    Duplicate(CaptureMode),
    /// Das System meldet die Kombination als vergeben.
    Taken,
    /// Eine andere Meldung des Systems, auf Englisch. Nur für die Konsole.
    System(String),
}

/// Meldet Kombinationen beim System an und ab.
pub trait Registrar {
    fn register(&mut self, hotkey: HotKey) -> Result<(), HotkeyError>;
    fn unregister(&mut self, hotkey: HotKey) -> Result<(), HotkeyError>;
}

/// Virtuelle Tastencodes von macOS (`kVK_…`) und die Taste an derselben Stelle
/// einer US-Tastatur. Nur diese Tasten lassen sich belegen.
const KEYS: &[(u16, Code)] = &[
    (0x00, Code::KeyA),
    (0x01, Code::KeyS),
    (0x02, Code::KeyD),
    (0x03, Code::KeyF),
    (0x04, Code::KeyH),
    (0x05, Code::KeyG),
    (0x06, Code::KeyZ),
    (0x07, Code::KeyX),
    (0x08, Code::KeyC),
    (0x09, Code::KeyV),
    (0x0a, Code::IntlBackslash),
    (0x0b, Code::KeyB),
    (0x0c, Code::KeyQ),
    (0x0d, Code::KeyW),
    (0x0e, Code::KeyE),
    (0x0f, Code::KeyR),
    (0x10, Code::KeyY),
    (0x11, Code::KeyT),
    (0x12, Code::Digit1),
    (0x13, Code::Digit2),
    (0x14, Code::Digit3),
    (0x15, Code::Digit4),
    (0x16, Code::Digit6),
    (0x17, Code::Digit5),
    (0x18, Code::Equal),
    (0x19, Code::Digit9),
    (0x1a, Code::Digit7),
    (0x1b, Code::Minus),
    (0x1c, Code::Digit8),
    (0x1d, Code::Digit0),
    (0x1e, Code::BracketRight),
    (0x1f, Code::KeyO),
    (0x20, Code::KeyU),
    (0x21, Code::BracketLeft),
    (0x22, Code::KeyI),
    (0x23, Code::KeyP),
    (0x24, Code::Enter),
    (0x25, Code::KeyL),
    (0x26, Code::KeyJ),
    (0x27, Code::Quote),
    (0x28, Code::KeyK),
    (0x29, Code::Semicolon),
    (0x2a, Code::Backslash),
    (0x2b, Code::Comma),
    (0x2c, Code::Slash),
    (0x2d, Code::KeyN),
    (0x2e, Code::KeyM),
    (0x2f, Code::Period),
    (0x30, Code::Tab),
    (0x31, Code::Space),
    (0x32, Code::Backquote),
    (0x33, Code::Backspace),
    (0x35, Code::Escape),
    (0x40, Code::F17),
    (0x41, Code::NumpadDecimal),
    (0x43, Code::NumpadMultiply),
    (0x45, Code::NumpadAdd),
    (0x4b, Code::NumpadDivide),
    (0x4c, Code::NumpadEnter),
    (0x4e, Code::NumpadSubtract),
    (0x4f, Code::F18),
    (0x50, Code::F19),
    (0x51, Code::NumpadEqual),
    (0x52, Code::Numpad0),
    (0x53, Code::Numpad1),
    (0x54, Code::Numpad2),
    (0x55, Code::Numpad3),
    (0x56, Code::Numpad4),
    (0x57, Code::Numpad5),
    (0x58, Code::Numpad6),
    (0x59, Code::Numpad7),
    (0x5a, Code::F20),
    (0x5b, Code::Numpad8),
    (0x5c, Code::Numpad9),
    (0x5d, Code::IntlYen),
    (0x5e, Code::IntlRo),
    (0x5f, Code::NumpadComma),
    (0x60, Code::F5),
    (0x61, Code::F6),
    (0x62, Code::F7),
    (0x63, Code::F3),
    (0x64, Code::F8),
    (0x65, Code::F9),
    (0x67, Code::F11),
    (0x69, Code::F13),
    (0x6a, Code::F16),
    (0x6b, Code::F14),
    (0x6d, Code::F10),
    (0x6f, Code::F12),
    (0x71, Code::F15),
    (0x72, Code::Insert),
    (0x73, Code::Home),
    (0x74, Code::PageUp),
    (0x75, Code::Delete),
    (0x76, Code::F4),
    (0x77, Code::End),
    (0x78, Code::F2),
    (0x79, Code::PageDown),
    (0x7a, Code::F1),
    (0x7b, Code::ArrowLeft),
    (0x7c, Code::ArrowRight),
    (0x7d, Code::ArrowDown),
    (0x7e, Code::ArrowUp),
];

const F_KEYS: &[Code] = &[
    Code::F1,
    Code::F2,
    Code::F3,
    Code::F4,
    Code::F5,
    Code::F6,
    Code::F7,
    Code::F8,
    Code::F9,
    Code::F10,
    Code::F11,
    Code::F12,
    Code::F13,
    Code::F14,
    Code::F15,
    Code::F16,
    Code::F17,
    Code::F18,
    Code::F19,
    Code::F20,
];

/// Liest die Schreibweise der Einstellungen, zum Beispiel `cmd+shift+KeyA`.
pub fn parse_hotkey(s: &str) -> Result<HotKey, HotkeyError> {
    let hotkey: HotKey = s.parse().map_err(|_| HotkeyError::Invalid)?;
    check(hotkey)
}

/// Die Kombination zu einem Tastendruck.
pub fn from_key_press(press: &KeyPress) -> Result<HotKey, HotkeyError> {
    let key = KEYS.iter().find(|(code, _)| *code == press.code);
    let &(_, key) = key.ok_or(HotkeyError::Invalid)?;
    let mut mods = Modifiers::empty();
    mods.set(Modifiers::META, press.cmd);
    mods.set(Modifiers::CONTROL, press.ctrl);
    mods.set(Modifiers::ALT, press.alt);
    mods.set(Modifiers::SHIFT, press.shift);
    check(HotKey::new(Some(mods), key))
}

fn check(hotkey: HotKey) -> Result<HotKey, HotkeyError> {
    if key_code(&hotkey).is_none() {
        return Err(HotkeyError::Invalid);
    }
    // ⇧ allein würde beim normalen Tippen auslösen.
    let enough = Modifiers::META | Modifiers::CONTROL | Modifiers::ALT;
    if !hotkey.mods.intersects(enough) && !F_KEYS.contains(&hotkey.key) {
        return Err(HotkeyError::NeedsModifier);
    }
    Ok(hotkey)
}

/// Die Schreibweise der Einstellungen, Gegenstück zu `parse_hotkey`.
pub fn notation(hotkey: &HotKey) -> String {
    let modifiers = [
        (Modifiers::META, "cmd+"),
        (Modifiers::CONTROL, "ctrl+"),
        (Modifiers::ALT, "alt+"),
        (Modifiers::SHIFT, "shift+"),
    ];
    let mut text = String::new();
    for (modifier, name) in modifiers {
        if hotkey.mods.contains(modifier) {
            text.push_str(name);
        }
    }
    text + &hotkey.key.to_string()
}

/// Der Tastencode zu einer Kombination.
pub fn key_code(hotkey: &HotKey) -> Option<u16> {
    let key = KEYS.iter().find(|(_, key)| *key == hotkey.key);
    key.map(|(code, _)| *code)
}

/// Welcher Aufnahmemodus gerade auf welche Kombination hört.
pub struct Hotkeys {
    registrar: Box<dyn Registrar>,
    /// Nur, was beim System angemeldet ist.
    active: Vec<(CaptureMode, HotKey)>,
}

impl Hotkeys {
    pub fn new(registrar: Box<dyn Registrar>) -> Hotkeys {
        Hotkeys {
            registrar,
            active: Vec::new(),
        }
    }

    /// Gleicht die Anmeldungen mit den Einstellungen ab. Ein Modus im Ergebnis
    /// hat keinen Hotkey.
    pub fn apply(&mut self, settings: &Settings) -> Vec<(CaptureMode, HotkeyError)> {
        let mut wanted: Vec<(CaptureMode, HotKey)> = Vec::new();
        let mut errors = Vec::new();
        for mode in CaptureMode::ALL {
            let Some(text) = settings.hotkey(mode) else {
                continue;
            };
            match parse_hotkey(text) {
                Err(err) => errors.push((mode, err)),
                Ok(hotkey) => match wanted.iter().find(|(_, other)| *other == hotkey) {
                    Some((first, _)) => errors.push((mode, HotkeyError::Duplicate(*first))),
                    None => wanted.push((mode, hotkey)),
                },
            }
        }
        // Erst freigeben: Das macht Platz für einen Tausch zwischen zwei Modi.
        let (kept, dropped): (Vec<_>, Vec<_>) = std::mem::take(&mut self.active)
            .into_iter()
            .partition(|(_, hotkey)| wanted.iter().any(|(_, other)| other == hotkey));
        for (_, hotkey) in dropped {
            self.release(hotkey);
        }
        for (mode, hotkey) in wanted {
            let registered = if kept.iter().any(|(_, other)| *other == hotkey) {
                Ok(())
            } else {
                self.registrar.register(hotkey)
            };
            match registered {
                Ok(()) => self.active.push((mode, hotkey)),
                Err(err) => {
                    if let HotkeyError::System(cause) = &err {
                        eprintln!("{} wurde nicht angemeldet: {cause}", notation(&hotkey));
                    }
                    errors.push((mode, err));
                }
            }
        }
        errors
    }

    /// Meldet alles ab, bis zum nächsten `apply`.
    pub fn release_all(&mut self) {
        for (_, hotkey) in std::mem::take(&mut self.active) {
            self.release(hotkey);
        }
    }

    fn release(&mut self, hotkey: HotKey) {
        // `mode_for` kennt sie nicht mehr, sie löst also auch dann nichts aus.
        if let Err(err) = self.registrar.unregister(hotkey) {
            eprintln!("{} wurde nicht freigegeben: {err:?}", notation(&hotkey));
        }
    }

    pub fn any_active(&self) -> bool {
        !self.active.is_empty()
    }

    /// Der Modus zur Nummer aus `presses`.
    pub fn mode_for(&self, event_id: u32) -> Option<CaptureMode> {
        let found = self.active.iter().find(|(_, key)| key.id() == event_id);
        found.map(|(mode, _)| *mode)
    }
}

/// Meldet Kombinationen bei macOS an. Ließ sich der Manager nicht anlegen,
/// scheitert jede Anmeldung mit diesem Grund.
pub struct SystemRegistrar(Result<GlobalHotKeyManager, String>);

impl SystemRegistrar {
    /// Nur auf dem Hauptthread aufrufen.
    pub fn new() -> SystemRegistrar {
        SystemRegistrar(GlobalHotKeyManager::new().map_err(|err| err.to_string()))
    }

    fn manager(&self) -> Result<&GlobalHotKeyManager, HotkeyError> {
        let manager = self.0.as_ref();
        manager.map_err(|err| HotkeyError::System(err.clone()))
    }
}

impl Default for SystemRegistrar {
    fn default() -> Self {
        SystemRegistrar::new()
    }
}

impl Registrar for SystemRegistrar {
    fn register(&mut self, hotkey: HotKey) -> Result<(), HotkeyError> {
        let registered = self.manager()?.register(hotkey);
        registered.map_err(|err| match err {
            global_hotkey::Error::AlreadyRegistered(_) => HotkeyError::Taken,
            err => HotkeyError::System(err.to_string()),
        })
    }

    fn unregister(&mut self, hotkey: HotKey) -> Result<(), HotkeyError> {
        let released = self.manager()?.unregister(hotkey);
        released.map_err(|err| HotkeyError::System(err.to_string()))
    }
}

/// Die Nummern der gedrückten Kombinationen. Nur der erste Aufruf im Programm
/// bekommt welche. Solange `muted` gilt, verfallen sie.
pub fn presses(muted: Arc<AtomicBool>) -> UnboundedReceiver<u32> {
    let (forwarder, receiver) = forwarder(muted);
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.state() == HotKeyState::Pressed {
            forwarder.pressed(event.id());
        }
    }));
    receiver
}

/// Entscheidet schon beim Drücken. Der Empfänger läuft als Aufgabe von GPUI, und die
/// ruhen während eines modalen Hinweises: Er sähe `muted` erst, wenn es vorbei ist.
struct Forwarder {
    sender: UnboundedSender<u32>,
    muted: Arc<AtomicBool>,
}

fn forwarder(muted: Arc<AtomicBool>) -> (Forwarder, UnboundedReceiver<u32>) {
    let (sender, receiver) = unbounded();
    (Forwarder { sender, muted }, receiver)
}

impl Forwarder {
    fn pressed(&self, id: u32) {
        if !self.muted.load(Ordering::Relaxed) {
            // Scheitert nur, wenn die App schon endet.
            self.sender.unbounded_send(id).ok();
        }
    }
}

/// Für Tests ohne Hotkeys.
#[cfg(test)]
pub(crate) struct NoRegistrar;

#[cfg(test)]
impl Registrar for NoRegistrar {
    fn register(&mut self, hotkey: HotKey) -> Result<(), HotkeyError> {
        panic!("{hotkey} angemeldet")
    }
    fn unregister(&mut self, hotkey: HotKey) -> Result<(), HotkeyError> {
        panic!("{hotkey} abgemeldet")
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// Die Aufgaben von GPUI ruhen, solange ein modaler Hinweis offen ist. Was dann
    /// gedrückt wird, darf nicht danach noch eine Aufnahme starten.
    #[test]
    fn press_during_a_modal_alert_is_dropped_for_good() {
        let muted = Arc::new(AtomicBool::new(true));
        let (forwarder, mut presses) = forwarder(muted.clone());
        forwarder.pressed(1);
        muted.store(false, Ordering::Relaxed);
        forwarder.pressed(2);
        drop(forwarder);
        assert_eq!(presses.try_recv().unwrap(), 2);
        assert!(presses.try_recv().is_err());
    }

    /// Führt Buch, statt beim System etwas anzumelden.
    #[derive(Default)]
    struct Log {
        calls: Vec<String>,
        taken: Vec<String>,
    }

    struct Fake(Rc<RefCell<Log>>);

    impl Registrar for Fake {
        fn register(&mut self, hotkey: HotKey) -> Result<(), HotkeyError> {
            let mut log = self.0.borrow_mut();
            let name = notation(&hotkey);
            log.calls.push(format!("+{name}"));
            if log.taken.contains(&name) {
                return Err(HotkeyError::Taken);
            }
            Ok(())
        }
        fn unregister(&mut self, hotkey: HotKey) -> Result<(), HotkeyError> {
            let name = notation(&hotkey);
            self.0.borrow_mut().calls.push(format!("-{name}"));
            Ok(())
        }
    }

    fn hotkeys() -> (Hotkeys, Rc<RefCell<Log>>) {
        let log = Rc::new(RefCell::new(Log::default()));
        (Hotkeys::new(Box::new(Fake(log.clone()))), log)
    }

    fn settings(region: &str, window: &str) -> Settings {
        let set = |s: &str| (!s.is_empty()).then(|| s.to_string());
        Settings {
            hotkey_region: set(region),
            hotkey_window: set(window),
            ..Settings::default()
        }
    }

    fn mode(hotkeys: &Hotkeys, s: &str) -> Option<CaptureMode> {
        hotkeys.mode_for(parse_hotkey(s).unwrap().id())
    }

    fn calls(log: &Rc<RefCell<Log>>) -> Vec<String> {
        std::mem::take(&mut log.borrow_mut().calls)
    }

    #[test]
    fn parses_modifiers_and_key() {
        let hotkey = parse_hotkey("cmd+shift+KeyA").unwrap();
        assert_eq!(hotkey.mods, Modifiers::META | Modifiers::SHIFT);
        assert_eq!(hotkey.key, Code::KeyA);
        assert_eq!(notation(&hotkey), "cmd+shift+KeyA");
    }

    #[test]
    fn rejects_key_without_modifier() {
        assert_eq!(parse_hotkey("KeyA"), Err(HotkeyError::NeedsModifier));
    }

    #[test]
    fn rejects_garbage() {
        for garbage in ["cmd+", "", "cmd", "cmd+Quatsch", "cmd+KeyA+KeyB"] {
            assert_eq!(
                parse_hotkey(garbage),
                Err(HotkeyError::Invalid),
                "{garbage}"
            );
        }
        // Medientasten würden eine weitere Berechtigung verlangen.
        assert_eq!(
            parse_hotkey("cmd+MediaPlayPause"),
            Err(HotkeyError::Invalid)
        );
    }

    #[test]
    fn reports_duplicates() {
        let (mut hotkeys, log) = hotkeys();
        let errors = hotkeys.apply(&settings("cmd+shift+KeyA", "shift+cmd+KeyA"));
        let duplicate = HotkeyError::Duplicate(CaptureMode::Region);
        assert_eq!(errors, [(CaptureMode::Window, duplicate)]);
        assert_eq!(mode(&hotkeys, "cmd+shift+KeyA"), Some(CaptureMode::Region));
        assert_eq!(calls(&log), ["+cmd+shift+KeyA"]);
    }

    #[test]
    fn shift_alone_is_not_enough() {
        assert_eq!(parse_hotkey("shift+KeyA"), Err(HotkeyError::NeedsModifier));
        for modifier in ["cmd", "ctrl", "alt"] {
            assert!(parse_hotkey(&format!("{modifier}+KeyA")).is_ok());
        }
    }

    #[test]
    fn function_keys_need_no_modifier() {
        for n in 1..=20 {
            let name = format!("F{n}");
            assert_eq!(notation(&parse_hotkey(&name).unwrap()), name);
        }
        assert!(parse_hotkey("shift+F5").is_ok());
        assert_eq!(parse_hotkey("F21"), Err(HotkeyError::Invalid));
    }

    /// Jede Taste lässt sich aufnehmen, speichern und wieder lesen, auch die auf
    /// deutschen Tastaturen vertauschten und die Umlaute.
    #[test]
    fn every_recordable_key_round_trips() {
        for (code, key) in KEYS {
            let press = KeyPress {
                code: *code,
                repeat: false,
                cmd: true,
                ctrl: true,
                alt: true,
                shift: true,
            };
            let hotkey = from_key_press(&press).unwrap();
            assert_eq!(hotkey.key, *key);
            let text = notation(&hotkey);
            assert_eq!(text, format!("cmd+ctrl+alt+shift+{key}"));
            assert_eq!(parse_hotkey(&text), Ok(hotkey), "{text}");
            assert_eq!(key_code(&hotkey), Some(*code));
        }
        let german = [
            ("Y", 0x06, "cmd+KeyZ"),
            ("Z", 0x10, "cmd+KeyY"),
            ("Ä", 0x27, "cmd+Quote"),
            ("Ö", 0x29, "cmd+Semicolon"),
            ("Ü", 0x21, "cmd+BracketLeft"),
            ("ß", 0x1b, "cmd+Minus"),
        ];
        for (label, code, text) in german {
            let press = KeyPress {
                code,
                cmd: true,
                ..KeyPress::default()
            };
            assert_eq!(notation(&from_key_press(&press).unwrap()), text, "{label}");
        }
    }

    #[test]
    fn swapping_two_combinations_works() {
        let (mut hotkeys, _) = hotkeys();
        assert_eq!(hotkeys.apply(&settings("cmd+KeyA", "cmd+KeyB")), []);
        assert_eq!(hotkeys.apply(&settings("cmd+KeyB", "cmd+KeyA")), []);
        assert_eq!(mode(&hotkeys, "cmd+KeyB"), Some(CaptureMode::Region));
        assert_eq!(mode(&hotkeys, "cmd+KeyA"), Some(CaptureMode::Window));
    }

    #[test]
    fn unchanged_combination_is_not_registered_again() {
        let (mut hotkeys, log) = hotkeys();
        hotkeys.apply(&settings("cmd+KeyA", "cmd+KeyB"));
        calls(&log);
        assert_eq!(hotkeys.apply(&settings("cmd+KeyA", "cmd+KeyC")), []);
        // Erst freigeben, dann anmelden; `cmd+KeyA` bleibt unberührt.
        assert_eq!(calls(&log), ["-cmd+KeyB", "+cmd+KeyC"]);
        assert_eq!(mode(&hotkeys, "cmd+KeyA"), Some(CaptureMode::Region));
    }

    #[test]
    fn failed_combination_leaves_the_mode_without_one() {
        let (mut hotkeys, log) = hotkeys();
        hotkeys.apply(&settings("cmd+KeyA", ""));
        log.borrow_mut().taken.push("cmd+KeyB".into());
        let errors = hotkeys.apply(&settings("cmd+KeyB", ""));
        assert_eq!(errors, [(CaptureMode::Region, HotkeyError::Taken)]);
        assert_eq!(mode(&hotkeys, "cmd+KeyA"), None);
        assert_eq!(mode(&hotkeys, "cmd+KeyB"), None);
        assert!(!hotkeys.any_active());
    }

    #[test]
    fn released_combinations_come_back_with_apply() {
        let (mut hotkeys, log) = hotkeys();
        let settings = settings("cmd+KeyA", "");
        hotkeys.apply(&settings);
        hotkeys.release_all();
        assert_eq!(mode(&hotkeys, "cmd+KeyA"), None);
        assert_eq!(hotkeys.apply(&settings), []);
        assert_eq!(mode(&hotkeys, "cmd+KeyA"), Some(CaptureMode::Region));
        assert_eq!(calls(&log), ["+cmd+KeyA", "-cmd+KeyA", "+cmd+KeyA"]);
    }
}
