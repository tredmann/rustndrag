# Integrierte Titelleiste Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Library, Editor und Einstellungen verlieren ihre Titelleiste, und die Fußzeile der Library wird durch schwebende Leisten ersetzt.

**Architecture:** `src/ui/title_row.rs` liefert allen drei Fenstern die obere Zeile und die passenden Fensteroptionen. Darunter steckt `TitleBar` aus `gpui-component`, das Verschieben und Doppelklick schon beherrscht. In der Library füllt das Raster das Fenster; Verlauf, obere Zeile und Leisten liegen darüber und stehen in `src/ui/library_window/bars.rs`.

**Tech Stack:** Rust, gpui =0.3.0, gpui-component =1.2.0. Keine neuen Abhängigkeiten.

**Spec:** `docs/superpowers/specs/2027-01-01-integrierte-titelleiste-design.md` (verbindlich). Bildvorlage: Seite „Neu: integrierte Titelleiste“ in `design/rustndrag.figcraft`.

## Global Constraints

- Obere Zeile 52 Punkt, Einstellungen 44. Ampelknöpfe links bei 20 Punkt, senkrecht mittig. Inhalt beginnt bei 97 Punkt, im Vollbild bei 12.
- Kleinste Fenster bleiben: Library 620 × 360, Editor 640 × 420, Einstellungen 480 × 320.
- Sichtbare Texte nur in `locales/*.yml`, benutzt nur über `src/ui/strings.rs`. Beide Sprachen vollständig.
- Kein neuer nativer Code, keine Bilddateien, keine neuen Tastenkürzel.
- Ein Fenster schließt sich nie im eigenen Ereignis. Der UI-Thread wird nie blockiert.
- Kommentare deutsch, Bezeichner und Commits englisch.
- Tests berühren weder `~/Pictures`, `~/Library`, Papierkorb noch Zwischenablage. Echte Fenster vorher ankündigen. Nur selbst gestartete Programme beenden.
- Befehle mit `PATH=$HOME/.cargo/bin:$PATH`. Vor jedem Commit `cargo +stable fmt`, `cargo test`, `cargo clippy --all-targets` (nur die drei bekannten Hinweise).
- Branch `design/titelleiste`. Commits enden mit `Co-Authored-By: Claude Code <noreply@anthropic.com>`. Nicht hochladen, nicht nach `main` übernehmen.

## Review Focus

1. **Text im Suchfeld mit der Maus markieren:** Das Fenster darf dabei nicht wandern. → Task 1
2. **Kopieren während einer offenen Eingabe im Namensfeld:** Der Name wird übernommen, das Bild kopiert. → Task 4
3. **Beenden, während das Namensfeld den Fokus hat:** Das Feld verschwindet, ⌘F wirkt danach trotzdem noch. → Task 4
4. **Fehler erscheint, während gescrollt ist:** Das oberste Bild bleibt oben, nichts liegt unter dem Hinweis. → Task 3
5. **Sehr langer Name:** Weder Auswahlleiste noch Editorzeile werden breiter. → Task 4 und 5

## Dateistruktur

| Datei | Aufgabe |
|---|---|
| `src/ui/title_row.rs` (neu) | obere Zeile und Fensteroptionen für alle drei Fenster |
| `src/ui/icons.rs` (neu) | die drei Symbole als SVG |
| `src/ui/library_window/bars.rs` (neu) | obere Zeile, Verlauf, Auswahlleiste, Treffer, Zoom der Library |
| `src/ui/library_window/tests.rs` (neu) | Tests zum Library-Fenster |
| `src/ui/library_window.rs` | Zustand, Ereignisse, Zusammensetzen; `toolbar` und `footer` entfallen |
| `src/ui/grid.rs` | Ränder oben und unten, Kopieren von außen aufrufbar |
| `src/ui/editor/toolbar.rs`, `src/ui/settings_window.rs` | benutzen die obere Zeile |
| `src/ui/app.rs`, `src/ui/app/editors.rs`, `src/ui/app/preferences.rs` | Fensteroptionen |
| `locales/*.yml`, `src/ui/strings.rs` | neue Texte |

---

### Task 1: Obere Zeile in allen drei Fenstern, Probe in der echten App

Das größte Risiko zuerst. Danach sehen die Fenster noch nicht fertig aus: Die Library behält Raster und Fußzeile, nur die Titelleiste ist weg.

**Files:**
- Create: `src/ui/title_row.rs`, `src/ui/library_window/tests.rs`
- Modify: `src/ui/mod.rs`, `src/ui/library_window.rs`, `src/ui/editor/toolbar.rs`, `src/ui/settings_window.rs`, alle drei `window_options`

**Interfaces:**
- Produces:
  - `pub(super) const HEIGHT: f32 = 52.;`, `pub(super) const SETTINGS_HEIGHT: f32 = 44.;`
  - `pub(super) fn window_options(title: SharedString, height: f32) -> WindowOptions`
  - `pub(super) fn title_row(height: f32, window: &Window) -> TitleBar`
  - `pub(super) fn library(names: &[&str], cx: &mut TestAppContext) -> (TempDir, VisualTestContext)` in `library_window/tests.rs`: öffnet das echte Library-Fenster über `AppState::show_library`, Aufbau wie `grid/tests.rs`

- [ ] **Step 1: Tests schreiben**

In `library_window/tests.rs`. `start_window_move` ist auf der Testplattform `unimplemented!()`, ein Verschieben zeigt sich also als Panik. `drag_from(point, cx)` drückt, bewegt um 20 Punkt und lässt los. Die obere Zeile bekommt `debug_selector` `title-row`, Knöpfe `region`, `window`, `screen`, das Suchfeld `search`.

```rust
#[gpui::test]
#[should_panic(expected = "not implemented")]
fn free_space_in_the_title_row_moves_the_window(cx: &mut TestAppContext)
// drag_from(Mitte zwischen screen.right() und search.left(), y 26)

#[gpui::test]
fn controls_in_the_title_row_do_not_move_the_window(cx: &mut TestAppContext)
// Text ins Suchfeld setzen, dann drag_from(search.center()) und drag_from(screen.center()): keine Panik

#[gpui::test]
fn title_row_leaves_room_for_the_traffic_lights(cx: &mut TestAppContext)
// title-row: Höhe 52, oben 0; region.left() == px(97.)
```

- [ ] **Step 2:** `cargo test --lib library_window` → schlägt fehl, `title-row` fehlt.

- [ ] **Step 3: `title_row.rs` schreiben**

`window_options` baut auf `TitleBar::window_options()` auf, das `app_owns_titlebar_drag` setzt; ohne das behandelt macOS Doppelklicks zusätzlich selbst. `titlebar`: Titel gesetzt, `appears_transparent: true`, `traffic_light_position: point(px(20.), px((height - 14.) / 2.))`.

`title_row` ist `TitleBar::new()` mit `.h(px(height))`, ohne Rand, durchsichtig, `.pl(px(97.))`, im Vollbild `.pl(px(12.))`, `.pr(px(12.))`.

- [ ] **Step 4: Einbauen**

- Library: Inhalt von `toolbar` in `title_row(HEIGHT, window)`.
- Editor: die erste Zeile von `toolbar` in `title_row(HEIGHT, window)`. Darunter die Zeile mit Farbe und Linie, unverändert `h_6`, Rand seitlich und unten 12, oben 0.
- Einstellungen: `title_row(SETTINGS_HEIGHT, window)` mit `strings::settings()` mittig im Fenster, halbfett, über `error_strip`. Höhe des Fensters 780 statt 810.
- Alle drei `window_options` mit `..title_row::window_options(titel, höhe)`. Größen sonst unverändert.
- Koordinaten in `editor/tests/tools.rs`, die sich durch die neue Höhe verschieben, über `debug_bounds` statt fester Zahlen bestimmen. Keine Aussage eines Tests abschwächen.

- [ ] **Step 5:** `cargo test` → alles grün.

- [ ] **Step 6: Probe in der echten App**

Ankündigen, `scripts/bundle.sh`, dann mit eigener Library starten (`examples/fill_library.rs` füllt sie). In allen drei Fenstern prüfen, der Nutzer hilft bei den Griffen:

| Prüfung | Erwartet |
|---|---|
| an freier Fläche ziehen | Fenster wandert |
| Text in Suche markieren, Zoom ziehen | Fenster bleibt |
| Doppelklick auf freie Fläche | genau eine Aktion laut Systemeinstellung |
| Ampelknöpfe | mittig in der Zeile, grau im Hintergrund, Größenänderung lässt sie stehen |
| Vollbild und zurück | Inhalt bei 12 Punkt, danach wieder 97, Knöpfe an ihrer Stelle |

**Geht etwas nicht: anhalten und den Nutzer fragen**, nicht mit Task 2 weitermachen.

- [ ] **Step 7:** Commit `feat: integrate the title bar into the window content`

### Task 2: Texte und Symbole

**Files:** Create `src/ui/icons.rs`; Modify `locales/de.yml`, `locales/en.yml`, `src/ui/strings.rs`, `src/ui/mod.rs`

**Interfaces:**
- Produces: `strings::edit() -> SharedString`, `strings::hits(count: usize) -> String`, `strings::selection_count(selected: usize, total: usize) -> String`, `icons::search() -> Icon`, `icons::edit() -> Icon`, `icons::copy() -> Icon`
- `selection_status` behält nur den Fall mehrerer Bilder; der Schlüssel `selection_status.plain` entfällt in beiden Dateien, `copies_first` wird zu `selection_status`.

- [ ] **Step 1: Tests** in `strings.rs`, alte Erwartungen zu `selection_status(0|1, 7)` ersetzen:

```rust
assert_eq!(edit(), "Bearbeiten");
assert_eq!(hits(1), "1 Treffer");
assert_eq!(hits(6), "6 Treffer");
assert_eq!(selection_count(1, 16), "1 von 16");
// Englisch:
assert_eq!(edit(), "Edit");
assert_eq!(hits(1), "1 result");
assert_eq!(hits(6), "6 results");
assert_eq!(selection_count(3, 16), "3 of 16");
```

- [ ] **Step 2:** `cargo test --lib strings` → übersetzt nicht, die Funktionen fehlen.
- [ ] **Step 3:** Texte und Funktionen ergänzen, `hits` mit `current().plural` wie `entries`.
- [ ] **Step 4: Symbole** über `Icon::default().data(..)`. Gemeinsam: `viewBox="0 0 16 16"`, `fill="none"`, `stroke="currentColor"`, `stroke-width="1.3"`, runde Enden und Ecken. Pfade aus der Vorlage:

| Symbol | `d` |
|---|---|
| search | `M11 7 A4 4 0 1 1 3 7 A4 4 0 1 1 11 7 Z M10 10 L13.5 13.5` |
| edit | `M3 13 L3.6 10.4 L11 3 L13 5 L5.6 12.4 Z M9.5 4.5 L11.5 6.5` |
| copy | `M6 5 H13 A1 1 0 0 1 14 6 V13 A1 1 0 0 1 13 14 H6 A1 1 0 0 1 5 13 V6 A1 1 0 0 1 6 5 Z M3 11 A1 1 0 0 1 2 10 V3 A1 1 0 0 1 3 2 H10 A1 1 0 0 1 11 3` |

- [ ] **Step 5:** `cargo test` → grün. Commit `feat: add texts and icons for the floating bars`

### Task 3: Raster über die volle Höhe, Verlauf

**Files:** Create `src/ui/library_window/bars.rs`; Modify `src/ui/grid.rs`, `src/ui/library_window.rs`; Test `src/ui/library_window/tests.rs`

**Interfaces:**
- Consumes: `title_row`, `library(..)` aus Task 1, `icons::search` aus Task 2
- Produces:
  - `Grid::set_top_inset(&mut self, inset: f32, cx: &mut Context<Self>)`; ruft `notify` nur bei einer Änderung
  - `pub(super) const BOTTOM_INSET: f32 = 68.;` in `grid.rs`
  - in `bars.rs`: `impl LibraryWindow { fn top_row(&self, window: &Window, cx: &App) -> impl IntoElement }` und `fn fade(cx: &App) -> impl IntoElement`

- [ ] **Step 1: Tests** (Fenster 960 × 680, 40 Einträge, sofern nicht anders gesagt)

```rust
fn first_row_starts_below_the_title_row            // cell der ersten Reihe: top() == px(68.)
fn jumping_keeps_the_picture_between_the_bars      // Pfeil runter bis zum letzten, dann hoch bis zum ersten Bild:
                                                   // ausgewählte Zelle immer top() >= px(52.) und bottom() <= px(680. - 68.)
fn clicks_on_the_title_row_do_not_reach_pictures   // um 100 gescrollt, Klick auf freie Fläche bei y 26: selected() unverändert
fn the_title_row_still_scrolls_the_grid            // Mausrad bei y 26 bewegt die erste Zelle
fn a_notice_pushes_the_grid_down                   // gescrollt, dann model.report("x"): dieselbe Zelle bleibt oberste,
                                                   // ihre top() >= notice.bottom(), "fade" ist weg; nach clear_errors wieder wie vorher
fn no_hits_keeps_the_shortcuts                     // Suche ohne Treffer, Fokus im Raster, ⌘F fokussiert das Suchfeld
```

- [ ] **Step 2:** `cargo test --lib library_window` → die neuen Tests schlagen fehl.
- [ ] **Step 3: `grid.rs`:** Innenabstand der `uniform_list`: oben `top_inset`, unten `BOTTOM_INSET`. Die Zeilen bringen ihre 16 Punkt Abstand selbst mit, daher ist `top_inset` 52 und nicht 68. Der Rollbalken liegt in einer eigenen Ebene, die bei `top_inset` beginnt und unten am Fensterrand endet.
- [ ] **Step 4: Fenster zusammensetzen**
  - **Ohne Hinweis:** Raster über das ganze Fenster mit `top_inset` 52, darüber `fade`, darüber `top_row`.
  - **Mit Hinweis:** von oben nach unten Platz von 52 Punkt, Hinweise (`debug_selector` `notice`), Raster mit `top_inset` 0; kein `fade`.
  - `top_row` bekommt `block_mouse_except_scroll`. Aufnahmeknöpfe und Suche liegen auf `theme.background`. Die Suche bekommt `icons::search` als Präfix.
  - Leertexte stehen mittig im ganzen Fenster.
- [ ] **Step 5: `fade`** (`debug_selector` `fade`), Farbe `theme.background`, nimmt keine Maus an: 0 bis 41 Punkt von 100 % auf 90 %, 41 bis 68 Punkt von 90 % auf 0 %. Zwei Flächen mit `linear_gradient(180., ..)`, lückenlos.
- [ ] **Step 6:** `cargo test` → grün, auch `grid` und `editor`. Commit `feat: let the library grid run under the title row`

### Task 4: Schwebende Leisten

**Files:** Modify `src/ui/library_window/bars.rs`, `src/ui/library_window.rs`, `src/ui/grid.rs`; Test `src/ui/library_window/tests.rs`

**Interfaces:**
- Consumes: alles aus Task 2 und 3
- Produces:

```rust
#[derive(Debug, PartialEq)]
enum LeftBar { Hidden, Hits(usize), One { total: usize }, Many { selected: usize, total: usize }, Quitting }
fn left_bar(model: &LibraryModel) -> LeftBar
// Grid:
pub(super) fn copy_first(&mut self, cx: &mut Context<Self>)   // Inhalt des heutigen `copy`, das ihn nun aufruft
```

Reihenfolge: `Quitting`, dann Auswahl, dann `Hits` bei nicht leerer Suche und mindestens einem Treffer, sonst `Hidden`.

- [ ] **Step 1: Tests**

```rust
fn left_bar_follows_selection_and_search
// keine Auswahl: Hidden; Suche "a": Hits(n); Suche ohne Treffer: Hidden; ein Bild: One; zwei: Many; Jobs geschlossen: Quitting, auch ohne Auswahl
fn copy_icon_does_the_same_as_the_shortcut
// Zwischenablage-Ersatz wie in den vorhandenen Tests zu handout::copy; danach hat das Raster den Fokus
fn copy_icon_takes_over_an_open_name        // Namen tippen, Symbol klicken: Eintrag heißt neu, Kopie ist da
fn edit_icon_opens_the_editor               // genau ein Editor; zweiter Klick öffnet keinen weiteren
fn clicks_on_the_bars_do_not_reach_pictures // Klick auf "selection-bar" neben den Feldern und auf "zoom-bar": Auswahl unverändert
fn bars_never_overlap
// Breiten 620, 759, 760, 960, beide Sprachen, ein langer Name (200 Zeichen) und drei von 1000 Bildern:
// selection-bar.right() + 8 <= zoom-bar.left(); name-field 130 breit unter 760, sonst 180
fn quitting_while_typing_a_name_keeps_the_shortcuts
// Fokus im Namensfeld, Jobs schließen und wieder öffnen: ⌘F fokussiert die Suche
```

- [ ] **Step 2:** `cargo test --lib library_window` → schlägt fehl.
- [ ] **Step 3: Leisten bauen** und `footer` samt `strings::name()` als sichtbarem Wort entfernen (bleibt als `aria_label`).

| | Auswahl `selection-bar` | Treffer `hits-bar` | Zoom `zoom-bar` |
|---|---|---|---|
| Lage | links 16, unten 16 | links 16, unten 20 | rechts 16, unten 20 |
| Höhe | 44 | 36 | 36 |
| Inhalt | siehe Spec, Abstand 10 | `strings::hits`, Rand 14 | Regler 140 breit, Rand 14 |

  Alle: Fläche `theme.muted` deckend, Rand 1 Punkt in `theme.switch`, runde Enden, Schatten 0/6/20 schwarz 40 %, `block_mouse_except_scroll`, `text_sm`. `Quitting` steht in der Form von `hits-bar`.

  Namensfeld 28 hoch mit runden Enden. Symbole als runde `ghost`-Knöpfe, 32 Punkt, `debug_selector` `edit-icon` und `copy-icon`, mit `accessibility_label`. Tooltips: `strings::edit()` und `strings::tool(&strings::copy(), "⌘C")`.

  `Many`: ab 760 Punkt `selection_status`, darunter `selection_count` mit `selection_status` als Tooltip.

- [ ] **Step 4: Klicks:** Beide Symbole rufen erst `commit_name`, dann `Grid::copy_first` oder `AppState::show_editor`, dann `focus_grid`. Verschwindet das Namensfeld beim Beenden, während es den Fokus hat, bekommt ihn das Raster.
- [ ] **Step 5:** `cargo test` → grün. Commit `feat: replace the library footer with floating bars`

### Task 5: Name im Editor

**Files:** Modify `src/ui/editor/toolbar.rs`; Test `src/ui/editor/tests/tools.rs`

**Interfaces:** Consumes `title_row` aus Task 1, `EditorWindow::name`

- [ ] **Step 1: Tests**

```rust
fn title_row_shows_the_name_from_900_points
// 899: "editor-name" fehlt; 900: vorhanden, Mitte == Fenstermitte (±1)
fn long_names_stay_between_the_buttons
// 200 Zeichen, Breiten 900 und 1100, beide Sprachen: name.left() >= tool-text.right() und name.right() <= original.left()
fn title_row_follows_a_rename
// umbenennen: Fenstertitel und `name` der Ansicht sind der neue Name
fn title_row_fits_the_smallest_window
// 640, beide Sprachen: tool-text.right() <= original.left(), copy.right() <= 628
```

- [ ] **Step 2:** `cargo test --lib editor` → schlägt fehl.
- [ ] **Step 3:** Name absolut mittig in der oberen Zeile, `theme.muted_foreground`, einzeilig mit `truncate`, höchstens Fensterbreite minus 740 Punkt. Er nimmt keine Maus an, damit sich das Fenster auch dort verschieben lässt. Nach einer Umbenennung wird neu gezeichnet.
- [ ] **Step 4:** `cargo test` → grün. Commit `feat: show the image name in the editor title row`

### Task 6: Vergleich mit der Vorlage, Nachziehen

**Files:** Modify `design/rustndrag.figcraft`, Spec, `docs/superpowers/specs/2026-12-30-rustndrag-design.md:107`, `CLAUDE.md`, bei Bedarf `README.md` und `DEVELOPMENT.md`

- [ ] **Step 1: Echte App** ankündigen, bauen, mit eigener Library starten. Die Liste „Von Hand“ der Spec abarbeiten: drei Fenster, hell und dunkel, gescrollt, kleinstes Fenster auf Englisch. Mit den Bildern aus FigCraft vergleichen, Abweichungen über 2 Punkt beheben oder in der Spec begründen.
- [ ] **Step 2: FigCraft:** „Ansichten dunkel“ und „Ansichten hell“ auf den gebauten Stand bringen, Auswahlleiste, Treffer, Zoom und obere Zeile als Bausteine anlegen, alten Baustein „Titelleiste“ und die Seite „Neu: integrierte Titelleiste“ entfernen. Vorher prüfen, dass der Nutzer die Datei nicht geändert oder offen hat. Jede Ansicht als Bild ansehen. Auf private Pfade und Namen durchsuchen.
- [ ] **Step 3: Texte:** Spec-Status auf „gebaut“, Entscheidungen aus der Umsetzung ergänzen. Im Hauptdesign beim Namensfeld auf die Spec verweisen. In `CLAUDE.md` Statuszeile, neue Dateien in der Architekturtabelle und nicht Geprüftes unter „Known gaps“.
- [ ] **Step 4:** Nutzer fragen, ob er `docs/images/library.png` neu aufnimmt oder ein Testbild freigibt.
- [ ] **Step 5:** `cargo test`, `cargo clippy --all-targets` → grün, drei bekannte Hinweise. Commit `docs: bring design file and docs in line with the title row`
