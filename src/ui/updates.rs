//! Updates aus Sicht der Oberfläche. Wer sie sucht und einspielt, weiß nur
//! `platform::sparkle`.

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
