//! Die Sprachen der Oberfläche und welche davon gilt.

use crate::platform;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    German,
}

/// Die Form eines Textes mit einer Anzahl.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plural {
    One,
    Other,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::English, Language::German];

    /// So heißen die Datei in `locales/` und der Ordner `.lproj` im Paket.
    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en",
            Language::German => "de",
        }
    }

    pub fn plural(self, count: usize) -> Plural {
        match self {
            Language::English | Language::German => match count {
                1 => Plural::One,
                _ => Plural::Other,
            },
        }
    }

    fn from_code(code: &str) -> Language {
        Language::ALL
            .into_iter()
            .find(|language| language.code() == code)
            .unwrap_or(Language::English)
    }
}

/// Die erste bevorzugte Sprache des Macs, die es hier gibt, sonst Englisch.
pub fn from_system() -> Language {
    pick(&platform::preferred_languages())
}

fn pick(preferred: &[String]) -> Language {
    let available = Language::ALL.map(Language::code);
    platform::match_language(&available, preferred)
        .map_or(Language::English, |code| Language::from_code(&code))
}

/// Gilt für die ganze App, auch für `gpui-component`.
pub fn set_language(language: Language) {
    rust_i18n::set_locale(language.code());
}

#[cfg(not(test))]
pub(crate) fn current() -> Language {
    Language::from_code(&rust_i18n::locale())
}

#[cfg(test)]
pub(crate) use for_tests::{current, with_language};

/// Tests laufen nebeneinander, deshalb hat dort jeder Thread seine eigene Sprache.
#[cfg(test)]
mod for_tests {
    use std::cell::Cell;

    use super::Language;

    thread_local! {
        static LANGUAGE: Cell<Language> = const { Cell::new(Language::German) };
    }

    pub(crate) fn current() -> Language {
        LANGUAGE.get()
    }

    pub(crate) fn with_language<R>(language: Language, run: impl FnOnce() -> R) -> R {
        struct Restore(Language);
        impl Drop for Restore {
            fn drop(&mut self) {
                LANGUAGE.set(self.0);
            }
        }
        let _restore = Restore(LANGUAGE.replace(language));
        run()
    }
}

#[cfg(test)]
mod tests {
    use std::panic::catch_unwind;

    use super::*;

    #[test]
    fn macos_picks_the_first_supported_language() {
        for (preferred, expected) in [
            (&["de-DE"][..], Language::German),
            (&["de-CH", "en-US"], Language::German),
            (&["fr-FR", "de-DE"], Language::German),
            (&["en-GB", "de"], Language::English),
            (&["fr-FR"], Language::English),
            (&["zh-Hans-CN"], Language::English),
            (&[], Language::English),
        ] {
            let list: Vec<String> = preferred.iter().map(|code| code.to_string()).collect();
            assert_eq!(pick(&list), expected, "{preferred:?}");
        }
    }

    #[test]
    fn every_language_has_its_plural_rule() {
        for language in Language::ALL {
            // Für 0, 1 und 2.
            let expected = match language {
                Language::English | Language::German => [Plural::Other, Plural::One, Plural::Other],
            };
            let forms = [0, 1, 2].map(|count| language.plural(count));
            assert_eq!(forms, expected, "{language:?}");
        }
    }

    #[test]
    fn test_language_ends_with_its_scope() {
        assert_eq!(current(), Language::German);
        with_language(Language::English, || {
            assert_eq!(current(), Language::English);
        });
        assert_eq!(current(), Language::German);
        let failed = catch_unwind(|| with_language(Language::English, || panic!("gewollt")));
        assert!(failed.is_err());
        assert_eq!(current(), Language::German);
    }
}
