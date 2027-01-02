# Hellerer dunkler Modus und deutlichere Leisten: Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Ziel:** Der dunkle Modus bekommt einen dunkelgrauen statt fast schwarzen Grund, und die schwebenden Leisten heben sich von den Kacheln ab.

**Aufbau:** Ein neues Modul `src/ui/theme.rs` ersetzt einmal beim Start das dunkle Theme von `gpui-component` durch eine Kopie mit geänderten Farben. Spätere Wechsel über `Theme::sync_system_appearance` laden dann immer diese Kopie. Farben, die das Theme nicht kennt (Auswahl, Leisten), liefert das Modul passend zum Modus.

**Technik:** Rust, GPUI 0.3.0, `gpui-component` 1.2.0

**Spec:** `docs/superpowers/specs/2027-01-02-hellerer-hintergrund-design.md`

## Global Constraints

- `export PATH=$HOME/.cargo/bin:$PATH` vor jedem `cargo`.
- Dunkles Theme: `background #1e1e1e`, `muted #2c2c2c`, `border #363636`, `input #454545`, `muted_foreground #a8a8a8`, `switch #545454`, `secondary_active #383838`.
- Auswahl: dunkel `#1f6fe5`, hell `#0a5fd8`, Text darauf weiß.
- Leiste dunkel: Fläche `#454545`, Linie `#6b6b6b`, Namensfeld `#2c2c2c` mit Rahmen `#6b6b6b`, Anzahl `#c8c8c8`.
- Leiste hell: wie bisher (`theme.muted`, `theme.switch`, Feld `theme.background` mit `theme.input`), nur die Anzahl `#666666`.
- Der helle Modus ändert sich sonst nicht. Größe, Form, Schatten und Inhalt der Leisten bleiben.
- Kommentare deutsch, Bezeichner und Commits englisch. Clippy meldet nur die drei bekannten Hinweise.
- Tests berühren weder echte Fenster noch `~/Pictures`, `~/Library`, Papierkorb oder Zwischenablage.

## Review Focus

- Wechsel Hell, Dunkel, Hell bei laufender App: Jeder Modus behält seine Farben, auch nach mehreren Wechseln (Aufgabe 1).
- Start im hellen Modus, erst später dunkel: Auch dann gelten die neuen Farben (Aufgabe 1).
- Symbol in der Leiste unter dem Zeiger und gedrückt: sichtbar anders als die Leiste (Aufgabe 2).
- Leiste über einer Kachel: beide Flächen verschieden (Aufgabe 2).
- Ausgewähltes Bild nach einem Moduswechsel: Rahmen und Name in der Farbe des neuen Modus (Aufgabe 2).

### Aufgabe 1: Theme-Modul

**Dateien:**
- Neu: `src/ui/theme.rs` mit Tests darin
- Ändern: `src/ui/mod.rs`, `src/ui/app.rs:178` und die Testaufbauten in `src/ui/grid/tests.rs`, `src/ui/editor/tests.rs`, `src/ui/app/preferences_tests.rs`, `src/ui/title_row.rs`: `theme::init` statt `gpui_component::init`

**Schnittstellen, alle `pub(super)`:**
- `fn init(cx: &mut App)`: ruft `gpui_component::init` und tauscht dann das dunkle Theme
- `fn selected(cx: &App) -> Hsla`
- `struct BarColors { fill, border, field, field_border, count: Hsla }`
- `fn bar(cx: &App) -> BarColors`

- [ ] **Schritt 1: Tests schreiben**, die vorerst nicht übersetzen:
  - `dark_colors_survive_every_change_of_mode`: nach `init` in der Folge Hell, Dunkel, Hell, Dunkel je `Theme::change`; dunkel gelten die sieben Werte oben, hell bleibt `background` weiß und `muted` `#f5f5f5`.
  - `bar_and_tile_differ_in_dark_mode`: `bar(cx).fill != theme.muted`.
  - `contrasts_are_as_specified`: relative Leuchtdichte nach WCAG. Dunkel: Linie zu Kachel ≥ 2,6, Text auf Leiste ≥ 7, Anzahl auf Leiste ≥ 4,5, leiser Text auf Grund ≥ 4,5, Auswahl zu Grund ≥ 3. In beiden Modi: Anzahl auf Leiste ≥ 4,5, Weiß auf Auswahl ≥ 4,5.
- [ ] **Schritt 2:** `cargo test --lib ui::theme` scheitert beim Übersetzen.
- [ ] **Schritt 3: Modul schreiben.** `ThemeConfig` aus `Theme::global(cx).dark_theme` klonen, die sieben Felder in `colors` setzen, über `Theme::update` als `dark_theme` eintragen und mit `Theme::change` den aktuellen Modus neu laden. Aufrufe von `gpui_component::init` ersetzen.
- [ ] **Schritt 4:** `cargo test --lib ui::theme` ist grün.

### Aufgabe 2: Leisten und Auswahl

**Dateien:**
- Ändern: `src/ui/library_window/bars.rs` (`bar`, `divider`, `icon_button`, `name_field`, Anzahl), `src/ui/grid.rs` (`cell`), `src/ui/handout.rs` (`DragLabel`, `SELECTED` entfällt)
- Test: `src/ui/library_window/tests.rs`

- [ ] **Schritt 1: Tests.** In `icons_light_up_under_the_mouse` vergleicht `bar` mit `theme::bar(cx).fill`. Neu: `bar_stands_out_from_the_tiles` (die gemalte Fläche von `selection-bar` ist in beiden Modi `theme::bar(cx).fill`, dunkel nicht `theme.muted`) und `selection_follows_the_mode` (die gemalte Farbe des Auswahlrahmens ist nach jedem Wechsel `theme::selected(cx)`).
- [ ] **Schritt 2:** Die neuen Tests scheitern.
- [ ] **Schritt 3:** Farben aus `theme::bar` und `theme::selected` verwenden, `SELECTED` löschen.
- [ ] **Schritt 4:** `cargo test`, `cargo +stable fmt`, `cargo clippy --all-targets`.
- [ ] **Schritt 5: Commit** mit Aufgabe 1 und der Spec: `feat: make dark mode lighter and let the floating bars stand out`

### Aufgabe 3: Designdatei und Dokumentation

**Dateien:** `design/rustndrag.figcraft`, `DESIGN.md`, `CLAUDE.md`, die Spec und die Spec der integrierten Titelleiste (Verweis)

- [ ] **Schritt 1: FigCraft** in einer Kopie: Werte von „A Dunkelgrau“ und `switch-off #545454`, `ghost-selected #383838` in den Modus „Dunkel“, im Modus „Hell“ `bar-muted-foreground #666666`, Verläufe „Verlauf oben“ dunkel auf `#1e1e1e`. Modi A, B, C und die Vergleichsseite löschen. Farbproben auf „Grundlagen“ prüfen. Alle Seiten ansehen, dann übernehmen; vorher prüfen, dass die Datei seitdem nicht geändert wurde.
- [ ] **Schritt 2: `DESIGN.md`**: neue Werte im Kopf und Text, Leisten als eigene Farben, Lücke bei der Anzahl entfernt, die beim Fehlertext bleibt.
- [ ] **Schritt 3: `CLAUDE.md`**: Statuszeile und `src/ui/theme.rs`. Spec auf „umgesetzt“.
- [ ] **Schritt 4: Commit**: `docs: bring the design file and DESIGN.md up to date with the lighter dark mode`

### Aufgabe 4: Prüfung in der echten App

- [ ] `scripts/bundle.sh`, dann nach Ankündigung mit eigener Test-Library (`RUSTNDRAG_LIBRARY`) öffnen. Library, Editor und Einstellungen in Hell und Dunkel, Leisten über hellen und dunklen Bildern.
