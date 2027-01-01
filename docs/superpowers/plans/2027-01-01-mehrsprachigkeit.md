# Mehrsprachige Oberfläche Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rustndrag erscheint in der Sprache des Macs, zunächst Deutsch oder Englisch, sonst auf Englisch.

**Architecture:** `src/ui/language.rs` kennt die Sprachen und ihre Mehrzahlregel und merkt sich die gewählte. Die Texte liegen in `locales/<code>.yml` und werden von `rust-i18n` einkompiliert; `src/ui/strings.rs` bleibt der einzige Zugang. macOS gleicht die bevorzugten Sprachen ab, `main` fragt es einmal beim Start.

**Tech Stack:** Rust 1.100, gpui =0.3.0, gpui-component =1.2.0, neu direkt `rust-i18n = "=4.2.4"`, objc2-foundation =0.3.2.

**Spec:** `docs/superpowers/specs/2027-01-01-mehrsprachigkeit-design.md` (verbindlich)

## Global Constraints

- Sprachen: `en` und `de`, Rückfall immer `en`. Die deutschen Texte bleiben wortgleich.
- `rust-i18n` genau in der Version von `gpui-component` (4.2.4); `Cargo.lock` enthält sie nur einmal.
- Sichtbare Texte nur über `src/ui/strings.rs`. „Library“ und „Rustndrag“ werden nicht übersetzt. Der Namensanfang `screenshot_` bleibt.
- Rein technische `eprintln!`-Meldungen bleiben deutsch.
- Programmkennung `app.rustndrag.Rustndrag` und Zertifikat „Rustndrag Dev“ bleiben.
- Nativer Code nur in `src/capture/`, `src/platform.rs`, `src/platform/`; jeder `unsafe`-Block mit SAFETY-Kommentar. Kommentare auf Deutsch.
- Tests berühren weder `~/Pictures`, `~/Library`, Papierkorb noch Zwischenablage. Fenster und Aufnahmen vorher ankündigen.
- Befehle mit `PATH=$HOME/.cargo/bin:$PATH`. Vor jedem Commit `cargo +stable fmt`, `cargo test` und `cargo clippy --all-targets` (nur die drei bekannten Hinweise).
- Branch `multi-language`. Commit-Nachrichten englisch, am Ende `Co-Authored-By: Claude Code <noreply@anthropic.com>`. Nichts hochladen, nicht nach `main` übernehmen.

## Review Focus

1. **Aufnahme heißt wie ein Platzhalter**, etwa `%{error}`: Der Name erscheint unverändert in der Meldung. → Task 3
2. **Sprache mit Region oder Schrift**, etwa `de-CH`, `en-GB`, `zh-Hans-CN`: Deutsch, Englisch, Englisch. → Task 2
3. **Leere Liste bevorzugter Sprachen:** Englisch, kein Absturz. → Task 2
4. **Fehler vor dem ersten Fenster** (`RUSTNDRAG_LIBRARY` leer): Die Meldung hat schon die richtige Sprache. → Task 4
5. **Andere Textlängen auf Englisch:** Library, Einstellungen und Werkzeugleiste schneiden nichts ab. → Task 5, von Hand

## Dateistruktur

| Datei | Aufgabe |
|---|---|
| `src/ui/language.rs` (neu) | `Language`, Mehrzahlregel, gewählte Sprache |
| `src/platform.rs` | Abgleich mit den bevorzugten Sprachen von macOS |
| `locales/de.yml`, `locales/en.yml` (neu) | alle sichtbaren Texte |
| `src/ui/strings.rs` | Funktionen für Texte, Zuordnung von Fehlern zu Meldungen |
| `tests/languages.rs` (neu) | Sprachen in Code, YAML, `lproj` und `Info.plist` stimmen überein |
| `resources/{de,en}.lproj/InfoPlist.strings` (neu) | Begründung für die Bildschirmaufnahme |

---

### Task 1: Englische Werkzeugtasten

**Files:**
- Modify: `src/ui/editor/tools.rs:52-56`, `src/ui/editor/toolbar.rs:17-23`
- Test: `src/ui/editor/tests/tools.rs`, `cropping.rs`, `typing.rs`, `passing.rs` im selben Ordner

**Interfaces:**
- Produces: `Tool::key(self) -> &'static str` in `tools.rs` mit `"v"`, `"c"`, `"r"`, `"a"`, `"t"` für Select, Crop, Rect, Arrow, Text. Einzige Quelle für Tastenbindung und Hinweis.

- [ ] **Step 1: Test `tool_keys_are_the_same_in_every_language`** in `tests/tools.rs`

```rust
assert_eq!(Tool::ALL.map(Tool::key), ["v", "c", "r", "a", "t"]);
```

Dazu drückt er im `bench` nacheinander jede Taste und prüft das gewählte Werkzeug, nach dem Muster des vorhandenen Tests um Zeile 719. „z“ und „p“ ändern das Werkzeug nicht.

- [ ] **Step 2:** `cargo test --lib editor` schlägt fehl, `Tool::key` fehlt.
- [ ] **Step 3:** `Tool::key` schreiben, `bind_keys` und `toolbar` damit füllen (im Hinweis als Großbuchstabe).
- [ ] **Step 4: Vorhandene Tests umstellen.** Nur Tasten, die ein Werkzeug wählen: a→v, z→c, p→a. Getippter Text bleibt, etwa `"r p t space a z enter"` in `typing.rs:114`. Jede Stelle einzeln ansehen, kein blindes Ersetzen. `cmd-z` bleibt.
- [ ] **Step 5:** `cargo test --lib editor` läuft durch.
- [ ] **Step 6: Commit** `feat: use English tool shortcuts`, zusammen mit Spec und Plan.

### Task 2: Sprache erkennen

**Files:**
- Create: `src/ui/language.rs`
- Modify: `src/ui/mod.rs` (`pub mod language;`), `src/platform.rs`, `Cargo.toml`

**Interfaces:**
- Produces in `language.rs`:
  - `pub enum Language { English, German }` (`Clone, Copy, Debug, PartialEq, Eq`), `pub const ALL: [Language; 2]`, Englisch zuerst
  - `pub fn code(self) -> &'static str`: `"en"`, `"de"`
  - `pub fn plural(self, count: usize) -> Plural`, `pub enum Plural { One, Other }`; beide Sprachen: nur 1 ist `One`
  - `pub fn from_system() -> Language`
  - `pub fn set_language(language: Language)`: ruft `rust_i18n::set_locale`
  - `pub(crate) fn current() -> Language`: aus `rust_i18n::locale()`, Unbekanntes ist Englisch
  - nur `#[cfg(test)]`: `pub(crate) fn with_language<R>(language: Language, run: impl FnOnce() -> R) -> R`. Gilt nur im eigenen Thread und endet auch bei einem Panic. Ohne sie liefert `current()` in Unit-Tests Deutsch.
- Produces in `platform.rs`:
  - `pub fn preferred_languages() -> Vec<String>` über `NSLocale::preferredLanguages`
  - `pub fn match_language(available: &[&str], preferred: &[String]) -> Option<String>` über `NSBundle::preferredLocalizationsFromArray_forPreferences`

- [ ] **Step 1: Test `macos_picks_the_first_supported_language`** in `language.rs`. Er prüft eine private Funktion `pick(preferred: &[String]) -> Language`, die `from_system` benutzt:

| Bevorzugt | Ergebnis |
|---|---|
| `de-DE` | German |
| `de-CH`, `en-US` | German |
| `fr-FR`, `de-DE` | German |
| `en-GB`, `de` | English |
| `fr-FR` | English |
| `zh-Hans-CN` | English |
| leer | English |

- [ ] **Step 2: Test `test_language_ends_with_its_scope`:** `current()` ist German, in `with_language(English, …)` English, danach wieder German, auch nach einem mit `catch_unwind` gefangenen Panic.
- [ ] **Step 3:** `cargo test --lib language` schlägt fehl.
- [ ] **Step 4:** `rust-i18n = "=4.2.4"` eintragen und beide Dateien umsetzen.
- [ ] **Step 5:** `cargo test --lib language` läuft durch, `grep -c 'name = "rust-i18n"$' Cargo.lock` ergibt 1.
- [ ] **Step 6: Commit** `feat: detect the preferred language`

### Task 3: Texte in Sprachdateien

**Files:**
- Create: `locales/de.yml`, `locales/en.yml`
- Modify: `src/lib.rs` (`rust_i18n::i18n!("locales", fallback = "en");`), `src/ui/strings.rs`, alle Stellen mit `strings::` in `src/` (Compiler nennt sie), `tests/library_window.rs`, `tests/library_model.rs`, `tests/store.rs`

**Interfaces:**
- Consumes: `language::{Language, Plural, current, set_language, with_language}`
- Produces:
  - Aus jeder öffentlichen Text-Konstante wird eine gleichnamige Funktion in Kleinschreibung: `strings::REGION` → `strings::region() -> SharedString`. Ausnahme: `APP_NAME` bleibt Konstante.
  - Namenskonflikte: `COLOR` → `color_label()`, `TEXT` → `text_tool()`. `color(Color)` und `mode(CaptureMode)` liefern jetzt `SharedString`, `thumbnail_error` auch.
  - Alle übrigen Funktionen behalten Namen, Parameter und Rückgabetyp.

**Aufbau der YAML-Dateien:** flache Schlüssel in snake_case, gleich dem Funktionsnamen; Varianten mit Punkt als Ebene (`entries.one`, `entries.other`, `color.red`, `job.capture`, `io_error.not_found`). Platzhalter heißen `%{name}`, `%{count}`, `%{cause}`, `%{path}`. `decimal_separator` ist `","` oder `"."`. Alle Werte stehen in Anführungszeichen.

**Zugriff:** Ein privates Makro in `strings.rs` reicht an `rust_i18n::t!` weiter und setzt immer `locale = current().code()`. Schlüssel sind Literale, damit Step 2 sie findet.

**Ganze Sätze statt Satzteile:** `broken_entries.{one,other}`, `selection_status.{plain,copies_first}`, `settings_problem.{reset,unreadable,not_backed_up}`, `quit_unsaved.{alone,one,other}`, `line_hint.{one,other}`. Die Ursache eines Fehlers bleibt ein eingesetzter Platzhalter.

**Englische Wortwahl:** Begriffe wie in macOS. Capture (Aufnahme), Region, Window, Screen, Settings…, Quit Rustndrag, Show in Finder, Select All, Trash, Screen Recording, System Settings, Crop, Rectangle, Arrow, Drag Out, keyboard shortcut. Titel von Menüs und Knöpfen in Title Case, Sätze normal; Anführungszeichen “ ”, Apostroph ’. Meldungen nach dem Muster „Copy failed: …“ und „… couldn’t be saved: …“.

- [ ] **Step 1: Englische Tests in `strings.rs`**, jeweils in `with_language(Language::English, …)`:

| Aufruf | Ergebnis |
|---|---|
| `tool(&arrow(), "A")` | `Arrow (A)` |
| `line_hint(1.)`, `line_hint(12.)` | `Line: 1 point`, `Line: 12 points` |
| `entries(0)`, `entries(1)`, `entries(2)` | `0 entries`, `1 entry`, `2 entries` |
| `broken_entries(1)`, `broken_entries(2)` | `1 entry couldn’t be read`, `2 entries couldn’t be read` |
| `selection_status(3, 7)` | `3 of 7 selected, ⌘C copies only the first image` |
| `file_size(512)`, `file_size(1_800_000)` | `512 bytes`, `1.8 MB` |
| `no_hits("x")` | `No results for “x”.` |
| `copy_failed(&OutputError::Unsaved(None))` | `Copy failed: The last change isn’t saved (Saving was cancelled)` |
| `quit_unsaved("a", 1, "Save failed: Access denied")` | enthält `“a” and one other capture` |

Dazu `names_are_inserted_literally`: `crop_dropped("%{error}")` und `quit_unsaved("%{error}", 0, "x")` enthalten in beiden Sprachen `%{error}`.

- [ ] **Step 2: Vollständigkeitstests in `strings.rs`** über `crate::_rust_i18n_backend().messages_for_locale(code)`:
  - `languages_have_the_same_texts`: gleiche Schlüsselmenge wie `en`, pro Schlüssel dieselbe Menge an `%{…}`, kein Wert leer. Die Meldung nennt Sprache und Schlüssel.
  - `used_texts_exist`: Jeder Schlüssel, der in `include_str!("strings.rs")` als Literal im Makro steht, ist in `en` vorhanden, und jeder Schlüssel aus `en` wird benutzt.
- [ ] **Step 3:** `cargo test --lib strings` schlägt fehl.
- [ ] **Step 4:** Deutsche Texte wortgleich nach `de.yml` übertragen, `en.yml` übersetzen, `strings.rs` und Aufrufer umstellen. `logged` schreibt weiter den angezeigten Text samt Ursache ins Terminal.
- [ ] **Step 5: Vorhandene Tests.** Die Erwartungen in den Unit-Tests von `strings.rs` bleiben zeichengenau gleich, nur Aufrufe ändern sich, und `tool(ARROW, "P")` wird `tool(&arrow(), "A")`. Die Tests in `tests/` übersetzen die Bibliothek ohne `cfg(test)`. Ihre gemeinsamen Start-Hilfen rufen deshalb `language::set_language(Language::German)` auf; in `store.rs` der Test um Zeile 121.
- [ ] **Step 6:** `cargo test` läuft ganz durch. `grep -nE '"[^"]*[äöüß„]' src/ui/strings.rs` findet nur noch Testcode.
- [ ] **Step 7: Commit** `feat: move the texts to German and English locale files`

### Task 4: Start und App-Paket

**Files:**
- Modify: `src/main.rs`, `resources/Info.plist`, `scripts/bundle.sh`
- Create: `resources/de.lproj/InfoPlist.strings`, `resources/en.lproj/InfoPlist.strings`, `tests/languages.rs`

**Interfaces:**
- Consumes: `language::{Language, from_system, set_language}`

- [ ] **Step 1: Test `bundle_and_code_name_the_same_languages`** in `tests/languages.rs`. Die Codes aus `Language::ALL` sind gleich den Dateinamen `locales/*.yml`, den Ordnern `resources/*.lproj` und `CFBundleLocalizations` in `Info.plist` (lesen mit `/usr/bin/plutil -extract CFBundleLocalizations json -o -`). `CFBundleDevelopmentRegion` ist `en`. Jede `InfoPlist.strings` besteht `plutil -lint` und enthält `NSScreenCaptureUsageDescription`.
- [ ] **Step 2:** `cargo test --test languages` schlägt fehl.
- [ ] **Step 3:** Dateien anlegen und `Info.plist` ändern. Texte: `Rustndrag nimmt damit deine Screenshots auf.` und `Rustndrag uses this to take your screenshots.` Der englische steht auch in `Info.plist`.
- [ ] **Step 4:** `main` ruft als erste Zeile `set_language(from_system())` auf, noch vor `Paths::from_env()`.
- [ ] **Step 5:** `bundle.sh` prüft vor dem Bauen jede `InfoPlist.strings` mit `plutil -lint` und kopiert vor dem Signieren alle `resources/*.lproj` nach `Contents/Resources/`.
- [ ] **Step 6: Sprache früher Meldungen prüfen.** Das öffnet kein Fenster, weil `main` vorher endet:

```sh
RUSTNDRAG_LIBRARY= target/debug/rustndrag -AppleLanguages '(fr)'   # RUSTNDRAG_LIBRARY is set but empty.
RUSTNDRAG_LIBRARY= target/debug/rustndrag -AppleLanguages '(de)'   # RUSTNDRAG_LIBRARY ist gesetzt, aber leer.
```

- [ ] **Step 7:** `cargo test` läuft durch. `scripts/bundle.sh` endet mit „Fertig“, und `dist/Rustndrag.app/Contents/Resources` enthält `de.lproj` und `en.lproj`.
- [ ] **Step 8: Commit** `feat: follow the language of the Mac`

### Task 5: Dokumentation und Prüfung von Hand

**Files:**
- Modify: `README.md`, `CLAUDE.md`, die neue Spec, `2026-12-30-rustndrag-design.md:45`, `2026-12-31-editor-design.md` (Zeile 202 und Tabelle „Werkzeuge“), `2027-01-01-veroeffentlichung-design.md` („Übersetzung von … Oberfläche“)

- [ ] **Step 1: README:** Tasten „V, C, R, A, T“, ein Satz zur Sprache, Abschnitt „Eine Sprache ergänzen“ mit den drei Schritten der Spec.
- [ ] **Step 2: CLAUDE.md:** Statuszeile, Architektur (`locales/`, `language.rs`), Regel „sichtbare Texte in `locales/*.yml`, Zugriff nur über `strings.rs`“, Fehler erreichen den Nutzer in der Sprache der App statt „in German“, UI-Texte nicht mehr nur deutsch.
- [ ] **Step 3: Alte Specs:** an den genannten Stellen ein Verweis auf die neue Spec, alter Text bleibt.
- [ ] **Step 4: Von Hand, vorher ankündigen.** Mit leerer Test-Library im Scratchpad:

```sh
open -n --env RUSTNDRAG_LIBRARY=<Testordner> dist/Rustndrag.app --args -AppleLanguages '(en)'
```

Dasselbe mit `(de)` und `(fr)`. Ansehen: Menüs, Library, Einstellungen, Editor mit Werkzeugleiste; nichts ist abgeschnitten. Eine Aufnahme zeigt, ob die Berechtigung noch gilt. Die Spracheinstellung pro App in den Systemeinstellungen stellt der Nutzer selbst um.

- [ ] **Step 5:** Ergebnis und neue Entscheidungen in die Spec, Status „umgesetzt“. Was ungeprüft blieb, kommt in `CLAUDE.md` unter „Known gaps“.
- [ ] **Step 6: Commit** `docs: describe the supported languages`
