//! Updates aus Sicht der Oberfläche. Wer sie sucht und einspielt, weiß nur
//! `platform::sparkle`.

use std::cell::Cell;

use super::jobs::{Job, Jobs};

/// Die Werte der beiden Schalter speichert der Updater selbst.
pub trait Updater {
    /// Sucht und zeigt jedes Ergebnis. Läuft schon ein Update, kommt dessen Fenster
    /// nach vorn.
    ///
    /// Nicht aus `App::update` heraus aufrufen: Dabei können Fenster aufgehen, und
    /// AppKit meldet das sofort an GPUI.
    fn check(&self);
    fn checks_automatically(&self) -> bool;
    fn set_checks_automatically(&self, on: bool);
    fn installs_automatically(&self) -> bool;
    fn set_installs_automatically(&self, on: bool);
}

/// Trennt Aufnahmen und Update-Fenster, damit keines das andere stört.
pub struct UpdateGate {
    jobs: Jobs,
    postponed: Cell<bool>,
    alert_open: Cell<bool>,
}

impl UpdateGate {
    pub(super) fn new(jobs: Jobs) -> UpdateGate {
        UpdateGate {
            jobs,
            postponed: Cell::new(false),
            alert_open: Cell::new(false),
        }
    }

    /// Ob jetzt ein Update-Fenster aufgehen darf. Während einer Aufnahme nicht, dann
    /// ist es für danach vorgemerkt.
    pub fn may_show(&self) -> bool {
        let capturing = self.jobs.pending().contains(&Job::Capture);
        if capturing {
            self.postponed.set(true);
        }
        !capturing
    }

    /// Ob etwas vorgemerkt war. Das gilt nur einmal.
    pub(super) fn take_postponed(&self) -> bool {
        self.postponed.take()
    }

    /// Meldet einen modalen Hinweis von Sparkle. Solange er offen ist, bekäme eine
    /// Auswahl über dem Bildschirm weder Maus noch Tasten, auch kein Esc.
    pub fn set_alert_open(&self, open: bool) {
        self.alert_open.set(open);
    }

    pub(super) fn is_alert_open(&self) -> bool {
        self.alert_open.get()
    }
}

/// Ob dieses Programm Updates sucht. Ein Entwicklungs-Build hat keine Adresse
/// (`feed`) und ersetzte sich sonst durch das Release. Mit eigener Library läuft die
/// App nur zum Ausprobieren; `trial` erlaubt es dem Versuchsbau trotzdem.
pub(super) fn is_wanted(feed: Option<&str>, own_library: bool, trial: bool) -> bool {
    feed.is_some_and(|feed| !feed.is_empty()) && (!own_library || trial)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_waits_for_the_capture_and_comes_once() {
        let jobs = Jobs::default();
        let gate = UpdateGate::new(jobs.clone());
        assert!(gate.may_show());
        assert!(!gate.take_postponed());
        let capture = jobs.start(Job::Capture).unwrap();
        assert!(!gate.may_show());
        drop(capture);
        assert!(gate.take_postponed());
        assert!(!gate.take_postponed());
    }

    #[test]
    fn other_work_does_not_hold_back_an_update() {
        let jobs = Jobs::default();
        let _rename = jobs.start(Job::Rename).unwrap();
        assert!(UpdateGate::new(jobs).may_show());
    }

    #[test]
    fn runs_only_in_releases_with_the_usual_library() {
        let feed = Some("https://example.com/appcast.xml");
        assert!(is_wanted(feed, false, false));
        assert!(!is_wanted(feed, true, false));
        assert!(is_wanted(feed, true, true));
        assert!(!is_wanted(None, false, false));
        assert!(!is_wanted(None, true, true));
        assert!(!is_wanted(Some(""), false, false));
    }
}
