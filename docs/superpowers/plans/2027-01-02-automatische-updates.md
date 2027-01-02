# Automatische Updates Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rustndrag findet neue Versionen in den GitHub-Releases und installiert sie mit einem Klick oder auf Wunsch von allein.

**Architecture:** Sparkle 2 liegt nur in Release-Paketen und wird beim Start zur Laufzeit geladen; `src/platform/sparkle.rs` spricht es über `objc2` an. Die App kennt nur den Trait `Updater`. Der Neustart braucht keinen eigenen Weg: Sparkle schickt der App ein Quit-Ereignis, das schon heute über `platform::quit_requests` bei `AppState::quit` landet.

**Tech Stack:** Rust 1.100, gpui =0.3.0, objc2 =0.6.5, Sparkle 2.11.2, Bash.

**Spec:** `docs/superpowers/specs/2027-01-02-automatische-updates-design.md` (verbindlich)

## Global Constraints

- Sparkle genau 2.11.2, `Sparkle-2.11.2.tar.xz`, SHA-256 `5bf1bedbee125ed4de7fa2499969976ba5bd8e2a5bd0c2e3a6ad8757178ac528`. Nie im Repo.
- `cargo build` und `cargo test` brauchen Sparkle nicht.
- Entwicklungs-Builds enthalten weder Sparkle noch `SUFeedURL` und zeigen weder Menüpunkt noch Abschnitt.
- Mit gesetztem `RUSTNDRAG_LIBRARY` bleibt der Updater aus, außer im Versuchsbau.
- Adresse: `https://github.com/tredmann/rustndrag/releases/latest/download/appcast.xml`. Suche alle 86400 Sekunden, ab Werk an; automatische Installation ab Werk aus; Systemdaten aus.
- Sichtbare Texte nur in `locales/*.yml` über `src/ui/strings.rs`, deutsch und englisch. Ausnahme: die Fenster von Sparkle.
- Nativer Code nur in `src/platform.rs` und `src/platform/`, jeder `unsafe`-Block mit SAFETY-Kommentar. Kommentare deutsch.
- Aufrufe, die Sparkle-Fenster zeigen können, laufen in `cx.spawn` und nie, während GPUI den App-Zustand ausleiht.
- Weder Name noch Team-ID, privater Schlüssel oder private Pfade in Dateien oder Commits.
- **Vorher fragen:** Schlüsselbund ändern, Upload zu Apple, Push, Release. Fenster, Aufnahmen und Berechtigungsabfragen vorher ankündigen.
- `/Applications/Rustndrag.app`, echte Library und echte Einstellungen bleiben unberührt.
- Vor jedem Commit mit `PATH=$HOME/.cargo/bin:$PATH`: `cargo +stable fmt`, `cargo test`, `cargo clippy --all-targets` (nur die drei bekannten Hinweise). Branch `feature/auto-update`, Nachrichten englisch mit `Co-Authored-By: Claude Code <noreply@anthropic.com>`.

## Review Focus

1. **Update-Fund mitten in einer Aufnahme:** Es erscheint nichts, das Fenster kommt danach genau einmal. → Task 4
2. **Aufnahme per Hotkey, während ein Hinweis von Sparkle offen ist** (etwa „neueste Version“): Die Auswahl muss bedienbar sein. → Task 3, von Hand
3. **Häkchen im Update-Fenster geändert, Einstellungen sind offen:** Der Schalter zeigt beim Zurückkehren den neuen Wert. → Task 5
4. **Sparkle fehlt oder startet im Release nicht:** Die App startet und meldet es; kein toter Menüpunkt. → Task 2
5. **Falscher Schlüssel beim Veröffentlichen:** `release.sh` bricht ab, statt ein Update zu bauen, das alle Macs ablehnen. → Task 6

## Dateistruktur

| Datei | Aufgabe |
|---|---|
| `scripts/sparkle.sh` (neu) | lädt und prüft Sparkle, gibt den Ordner aus |
| `scripts/bundle.sh` | legt Sparkle und Update-Angaben ins Paket, signiert von innen nach außen |
| `scripts/update-trial.sh` (neu) | zwei Versuchsversionen und ein lokaler Appcast |
| `scripts/release.sh` | verlangt Neuerungen, erzeugt und prüft `appcast.xml` |
| `resources/updates.plist` (neu) | Update-Angaben, nur für Releases |
| `src/ui/updates.rs` (neu) | Trait `Updater`, `UpdateGate`, wann der Updater läuft |
| `src/platform/sparkle.rs` (neu) | Anbindung an Sparkle |
| `src/ui/app/updates.rs` (neu) | Updater im `AppState`: Start, Suche, nach der Aufnahme |
| `src/ui/app/menus.rs`, `src/ui/settings_window.rs` | Menüpunkt, Abschnitt |

---

### Task 1: Sparkle ins Paket

**Files:** Create `scripts/sparkle.sh`, `resources/updates.plist`; Modify `scripts/bundle.sh`

**Interfaces:**
- Produces: `scripts/sparkle.sh` gibt als einzige Zeile auf stdout den Ordner mit `Sparkle.framework`, `bin/` und `LICENSE` aus. `RUSTNDRAG_UPDATES=1 scripts/bundle.sh` baut mit Updater, ohne die Variable wie bisher.

- [ ] **Step 1:** `scripts/sparkle.sh`: lädt nach `target/sparkle/2.11.2/`, vergleicht die Prüfsumme vor dem Entpacken, entpackt in einen Temp-Ordner daneben und benennt ihn um. Ein vorhandener Ordner wird ohne Netz benutzt. Meldungen nach stderr, Fehler über `fail`.
- [ ] **Step 2:** Prüfen: zweimal `scripts/sparkle.sh`, beide Male dieselbe Zeile, beim zweiten Mal ohne Download. Mit vorübergehend falscher Prüfsumme: Abbruch, kein Ordner.
- [ ] **Step 3:** `resources/updates.plist` mit `SUFeedURL` (Adresse oben), `SUPublicEDKey` (leer bis Task 6), `SUEnableAutomaticChecks` true, `SUAutomaticallyUpdate` false, `SUScheduledCheckInterval` 86400, `SUEnableSystemProfiling` false.
- [ ] **Step 4:** `bundle.sh` bei `RUSTNDRAG_UPDATES=1`, sonst unverändert:
  - `Sparkle.framework` mit `ditto` nach `Contents/Frameworks/`. Entfernen: `XPCServices`, `Headers`, `PrivateHeaders`, `Modules`, je in `Versions/B` und der Link oben; in `Resources` alle `*.lproj` außer `Base.lproj` und `de.lproj`.
  - `updates.plist` mit `PlistBuddy -c "Merge …"` in die kopierte `Info.plist`.
  - Vor der App mit denselben Optionen und derselben Identität signieren, in dieser Reihenfolge: `Versions/B/Autoupdate`, `Versions/B/Updater.app`, `Sparkle.framework`. Kein `--deep`.
  - Nachprüfen mit `codesign --verify --strict --deep`. Nur beim Prüfen ist `--deep` erlaubt.
- [ ] **Step 5:** Prüfen: `scripts/bundle.sh` ergibt ein Paket ohne `Contents/Frameworks` und ohne `SUFeedURL`. Mit `RUSTNDRAG_UPDATES=1` ist beides da und die Signatur gültig.
- [ ] **Step 6:** Commit `build: bundle Sparkle for releases`

### Task 2: Anbindung, Start und Menüpunkt

**Files:** Create `src/ui/updates.rs`, `src/platform/sparkle.rs`, `src/ui/app/updates.rs`; Modify `src/ui/mod.rs`, `src/platform.rs`, `src/ui/app.rs`, `src/ui/app/menus.rs`, `src/ui/strings.rs`, `locales/de.yml`, `locales/en.yml`; Test in `src/ui/updates.rs`, `src/ui/app/preferences_tests.rs`

**Interfaces:**
- Produces:

```rust
// src/ui/updates.rs
pub trait Updater {
    /// Sucht sichtbar; läuft schon ein Update, kommt dessen Fenster nach vorn.
    fn check(&self);
    fn checks_automatically(&self) -> bool;
    fn set_checks_automatically(&self, on: bool);
    fn installs_automatically(&self) -> bool;
    fn set_installs_automatically(&self, on: bool);
}
/// `feed`: `SUFeedURL` aus dem Paket, `trial`: `RustndragUpdateTrial` daraus.
pub(super) fn is_wanted(feed: Option<&str>, own_library: bool, trial: bool) -> bool;

// src/platform/sparkle.rs
pub struct Sparkle { /* Controller und Delegate, beide festgehalten */ }
impl Sparkle { pub fn start() -> Result<Sparkle, String>; }
pub fn info_string(key: &str) -> Option<String>;  // aus Info.plist des Pakets
pub fn info_flag(key: &str) -> bool;

// src/ui/app/updates.rs, impl AppState
pub fn set_updater(updater: Rc<dyn Updater>, cx: &mut App); // erneuert auch das Menü
pub(in crate::ui) fn updater(cx: &App) -> Option<Rc<dyn Updater>>;
pub(super) fn check_for_updates(cx: &mut App);
pub(super) fn start_updater(cx: &mut App); // nur aus `launch`

// src/ui/app/menus.rs
pub(super) fn set_menus(cx: &mut App);
fn app_menu(has_updater: bool) -> Menu;
```

- [ ] **Step 1: Tests schreiben.**

```rust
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
```

  In `preferences_tests.rs` ein `FakeUpdater` (Zellen für beide Schalter, Zähler für `check`) und:
  - `menu_offers_updates_only_with_an_updater`: Die Namen in `app_menu(false).items` sind Einstellungen und Beenden; in `app_menu(true).items` steht `strings::menu_check_updates()` davor.
  - `checking_from_the_menu_asks_the_updater`: nach `set_updater` und der Aktion `CheckForUpdates` ist der Zähler 1. Ohne Updater passiert nichts.
- [ ] **Step 2:** `cargo test --lib updat` scheitert, weil die Namen fehlen.
- [ ] **Step 3:** Texte anlegen:

| Schlüssel | Deutsch | Englisch |
|---|---|---|
| `menu_check_updates` | Nach Updates suchen… | Check for Updates… |
| `updater_failed` | Die Suche nach Updates ist nicht verfügbar: %{cause} | Checking for updates is not available: %{cause} |

- [ ] **Step 4:** Trait, `is_wanted`, Menü und `AppState`-Teil umsetzen. Neues Feld `updater: Option<Rc<dyn Updater>>`. `check_for_updates` ruft `check` in `cx.spawn` auf.
- [ ] **Step 5:** `Sparkle::start`: `Contents/Frameworks/Sparkle.framework` als `NSBundle` mit `loadAndReturnError:` laden, `SPUStandardUpdaterController` über `AnyClass::get` holen, `initWithStartingUpdater:updaterDelegate:userDriverDelegate:` mit `NO`, `nil` und eigenem Delegate (`define_class!`), dann `startUpdater:` am `updater`. Jeder Fehler wird zum `Err` mit dem Text von macOS. Der Trait nutzt `checkForUpdates`, `automaticallyChecksForUpdates`, `automaticallyDownloadsUpdates`. Sparkle hält den Delegate nur schwach.
- [ ] **Step 6:** `start_updater` am Ende von `launch`, nach `show_library`: nur wenn `is_wanted`; `Err` wird mit `strings::updater_failed` gemeldet und kein Updater gesetzt.
- [ ] **Step 7:** Tests, fmt und clippy laufen sauber. Commit `feat: load Sparkle and check for updates from the menu`

### Task 3: Versuch mit zwei Versionen (Entscheidungspunkt)

**Files:** Create `scripts/update-trial.sh`; Modify Spec (Ergebnisse)

**Interfaces:**
- Consumes: `RUSTNDRAG_UPDATES=1 scripts/bundle.sh`, `info_flag("RustndragUpdateTrial")`
- Produces: `RUSTNDRAG_SIGN_IDENTITY=… scripts/update-trial.sh <leerer Ordner>` legt dort `app/Rustndrag.app` (Version 0.0.1) und `feed/` (Zip der Version 0.0.2, `appcast.xml`) ab.

- [ ] **Step 1:** Skript schreiben. Es verlangt eine Developer ID wie `release.sh`, lädt nichts zu Apple hoch und braucht keinen Schlüsselbund-Eintrag: Der Versuchsschlüssel ist ein Zufallswert (32 Byte, Base64) in einer Datei im Zielordner, benutzt mit `--ed-key-file`; der öffentliche Teil kommt aus `openssl`. Beide Kopien bekommen die Kennung `app.rustndrag.Rustndrag.UpdateTrial`, `RustndragUpdateTrial` true, den öffentlichen Versuchsschlüssel als `SUPublicEDKey`, `SUFeedURL` `http://localhost:8765/appcast.xml`, `NSAppTransportSecurity`/`NSAllowsLocalNetworking` true und werden danach außen neu signiert. Die eigene Kennung hält den Versuch von Berechtigung und Vorgaben der echten App fern.
- [ ] **Step 2:** Dem Nutzer ankündigen: Fenster, eine Abfrage zur Bildschirmaufnahme für die Versuchs-App, ein lokaler Server auf Port 8765. Auf sein OK warten.
- [ ] **Step 3:** Server mit `python3 -m http.server 8765 --bind 127.0.0.1` in `feed/` starten, App mit `open --env RUSTNDRAG_LIBRARY=<Testordner>` öffnen. Gemeinsam prüfen und notieren:

| Prüfung | Erwartet |
|---|---|
| Menüpunkt | Update-Fenster mit 0.0.2 auf Deutsch, GPUI bleibt bedienbar |
| Text im Editor offen, dann „Installieren und neu starten“ | Text ist gespeichert, 0.0.2 läuft |
| `edits.json` nicht schreibbar, dann installieren | App bleibt offen und sagt warum, kein zweiter Versuch von allein |
| Aufnahme nach dem Update | ohne neue Freigabe |
| Hotkey-Aufnahme, während „neueste Version“ offen ist | Auswahl reagiert, Esc bricht ab |
| ein Byte im Zip geändert | abgelehnt, 0.0.1 läuft weiter |
| Sprache der App Englisch, dann Französisch | Sparkle beide Male Englisch |

- [ ] **Step 4:** Entscheiden. Scheitert Laden, Neustart oder Berechtigung: anhalten und mit dem Nutzer neu entscheiden. Reagiert nur die Auswahl neben einem Hinweis nicht: `standardUserDriverWillShowModalAlert`/`DidShowModalAlert` merken und `start_capture` so lange nichts tun lassen, mit Test, und in die Spec eintragen.
- [ ] **Step 5:** Eigenen Server beenden. Den Nutzer fragen, ob die Versuchs-App, ihre Vorgaben und ihr Eintrag bei der Bildschirmaufnahme entfernt werden sollen.
- [ ] **Step 6:** Ergebnisse in die Spec unter „Zuerst ausprobieren“. Commit `build: add a local update trial`

### Task 4: Nicht während einer Aufnahme

**Files:** Modify `src/ui/updates.rs`, `src/platform/sparkle.rs`, `src/ui/app/updates.rs`, `src/ui/app.rs` (`capture_ended`); Test in `src/ui/updates.rs`, `src/ui/app/preferences_tests.rs`

**Interfaces:**
- Produces:

```rust
/// Hält Update-Fenster zurück, solange aufgenommen wird.
pub struct UpdateGate { /* Jobs, postponed: Cell<bool> */ }
impl UpdateGate {
    pub(super) fn new(jobs: Jobs) -> UpdateGate;
    /// `false` während einer Aufnahme; merkt sich dann, dass etwas wartet.
    pub fn may_show(&self) -> bool;
    pub(super) fn take_postponed(&self) -> bool;
}
// geändert: Sparkle::start(gate: Rc<UpdateGate>) -> Result<Sparkle, String>
// neu: AppState::show_postponed_update(cx: &mut App)
```

- [ ] **Step 1: Tests schreiben.**

```rust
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
```

  Dazu `postponed_update_is_shown_after_the_last_capture`: mit `FakeUpdater` und zurückgehaltenem Fund ist der Zähler nach `capture_ended` 1; solange eine zweite Aufnahme läuft oder die App beendet wird, bleibt er 0.
- [ ] **Step 2:** Tests scheitern lassen, dann umsetzen. `AppState` hält das `Rc<UpdateGate>`. `check_for_updates` fragt zuerst `may_show`.
- [ ] **Step 3:** Im Delegate: `supportsGentleScheduledUpdateReminders` gibt `YES`, `standardUserDriverShouldHandleShowingScheduledUpdate:andInImmediateFocus:` gibt `may_show()` zurück. Nach der letzten Aufnahme holt `check` das wartende Fenster nach vorn.
- [ ] **Step 4:** Tests, fmt, clippy. Commit `feat: hold back update windows during a capture`

### Task 5: Abschnitt in den Einstellungen

**Files:** Modify `design/rustndrag.figcraft`, `src/ui/settings_window.rs`, `src/ui/strings.rs`, `locales/*.yml`; Test in `src/ui/app/preferences_tests.rs`

**Interfaces:** Consumes `AppState::updater(cx)` und den Trait `Updater`.

- [ ] **Step 1:** Abschnitt in FigCraft nach den Regeln in `CLAUDE.md` aus den vorhandenen Komponenten anlegen, als letzter im Fenster. Bild davon dem Nutzer zeigen und auf sein OK warten.
- [ ] **Step 2: Tests schreiben:**
  - `updates_section_needs_an_updater`: ohne Updater fehlt `debug_bounds("check-updates")`, mit ist es da.
  - `update_switches_set_the_updater`: Klick auf `check-updates` und `install-updates` ändert je den Wert im `FakeUpdater`; `settings.json` bleibt gleich.
  - `installing_needs_checking`: Ist die Suche aus, ändert ein Klick auf `install-updates` nichts.
  - `returning_to_the_window_shows_the_current_value`: Wert im `FakeUpdater` von außen ändern, Fenster aktivieren, ein Klick schaltet vom neuen Wert aus um.
- [ ] **Step 3:** Texte anlegen:

| Schlüssel | Deutsch | Englisch |
|---|---|---|
| `settings_updates` | Updates | Updates |
| `check_updates` | Automatisch nach Updates suchen | Check for updates automatically |
| `check_updates_hint` | Fragt einmal am Tag bei GitHub nach. Über dich und deine Bilder wird nichts übertragen. | Asks GitHub once a day. Nothing about you or your images is sent. |
| `install_updates` | Updates automatisch installieren | Install updates automatically |
| `install_updates_hint` | Lädt neue Versionen im Hintergrund und installiert sie beim Beenden. | Downloads new versions in the background and installs them when you quit. |

- [ ] **Step 4:** `update_section(&self, quitting: bool, cx: &App) -> Option<AnyElement>` umsetzen. Werte bei jedem Zeichnen vom Updater lesen; die Beobachtung der Fensteraktivierung ruft immer `cx.notify()`.
- [ ] **Step 5:** Tests, fmt, clippy. Commit `feat: add update settings`

### Task 6: Schlüssel, Appcast und Lizenz

**Files:** Modify `scripts/release.sh`, `scripts/licenses.sh`, `resources/updates.plist`, `THIRD-PARTY-LICENSES`

**Interfaces:** Produces `dist/appcast.xml` neben `dist/Rustndrag-<Version>.zip`. Neue Pflichtangabe `RUSTNDRAG_NOTES` (Markdown-Datei). Schlüsselkonto: `rustndrag`.

- [ ] **Step 1:** Nutzer um Zustimmung bitten, dann `bin/generate_keys --account rustndrag`. Öffentlichen Teil in `updates.plist`. Der Nutzer sichert den privaten Teil selbst mit `generate_keys --account rustndrag -x <Datei>` außerhalb des Repos; der Agent liest ihn nie.
- [ ] **Step 2:** `release.sh`, vor dem Bauen: `RUSTNDRAG_NOTES` ist eine nicht leere Datei, und `generate_keys --account rustndrag -p` gleicht `SUPublicEDKey`. Sonst `fail`. Gebaut wird mit `RUSTNDRAG_UPDATES=1`.
- [ ] **Step 3:** Nach dem endgültigen Zip: Zip und Neuerungen gleichnamig (`.zip`, `.md`) in einen Ordner unter `$work`, dann `generate_appcast --account rustndrag --embed-release-notes --maximum-deltas 0 --download-url-prefix https://github.com/tredmann/rustndrag/releases/download/v<Version>/`.
- [ ] **Step 4:** Eigene Funktion `check_appcast <appcast> <zip> <version>` in `release.sh`: genau ein `item`, `sparkle:version` und Adresse stimmen, `sparkle:minimumSystemVersion` ist 14.0, `sign_update --account rustndrag --verify` nimmt die Signatur an. Zip und Appcast erst danach nach `dist/` verschieben.
- [ ] **Step 5:** Ohne Apple prüfen: fehlende Neuerungen und ein geänderter öffentlicher Schlüssel brechen vor dem Bauen ab; Schritt 3 und 4 mit dem Zip eines lokalen Updater-Builds gelingen; mit einem geänderten Byte im Zip scheitert `check_appcast`.
- [ ] **Step 6:** `licenses.sh` hängt die `LICENSE` aus `scripts/sparkle.sh` an (sie nennt auch die Fremdteile). Neu erzeugen; die Änderung enthält nur Sparkle. Commit `build: create a signed appcast for releases`

### Task 7: Dokumente

**Files:** Modify `README.md`, `DEVELOPMENT.md`, `CLAUDE.md`, `docs/superpowers/specs/2026-12-30-rustndrag-design.md`, Spec

- [ ] **Step 1:** `README.md`: „Private“ nennt die einzige Ausnahme, Update-Suche bei GitHub, abschaltbar, keine Daten über Nutzer oder Bilder. Satz „It doesn’t update itself“ ersetzen. Unter „Where your files are“ die Update-Vorgaben in `~/Library/Preferences/app.rustndrag.Rustndrag.plist`.
- [ ] **Step 2:** `DEVELOPMENT.md`: `sparkle.sh`, `update-trial.sh`, `RUSTNDRAG_UPDATES`, `RUSTNDRAG_NOTES`, Schlüssel samt Sicherung, Wechsel von Schlüssel oder Zertifikat nie in derselben Version. Checkliste: `dist/appcast.xml` mit hochladen; nach dem Veröffentlichen die feste Adresse abrufen und die Version prüfen; nie ein Release ohne `appcast.xml` als neuestes.
- [ ] **Step 3:** `CLAUDE.md`: Statuszeile, Architektur, Befehle, Regel „No network access“ mit der Ausnahme, Sparkle-Texte als Ausnahme bei den Texten, Satz zur Alltagskopie, bekannte Lücken. Hauptdesign: Verweis am Punkt „Kein Netzwerkzugriff“.
- [ ] **Step 4:** Spec auf den umgesetzten Stand bringen, samt Entscheidungen aus der Umsetzung. Commit `docs: describe automatic updates`

### Task 8: Abnahme und Version 1.1.0

- [ ] **Step 1:** Mit `scripts/update-trial.sh` wiederholen: Update mit Klick und automatisch beim Beenden, kein Internet (Server aus: still bei der täglichen Suche, Meldung von Hand), Update-Fund während einer Aufnahme, beide Sprachen.
- [ ] **Step 2:** Ganzen Branch prüfen lassen, Funde beheben.
- [ ] **Step 3:** Nutzer fragen, ob nach `main` übernommen wird. Danach der Checkliste in `DEVELOPMENT.md` für 1.1.0 folgen, mit Zustimmung vor Upload zu Apple, Push und Veröffentlichen.
- [ ] **Step 4:** Der Nutzer installiert 1.1.0 auf jedem Mac einmal von Hand. Das erste echte Update ist erst mit der nächsten Version prüfbar; das kommt bis dahin in `CLAUDE.md` unter „Known gaps“.
