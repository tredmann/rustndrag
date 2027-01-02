# Animation beim Kopieren und Herausziehen: Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Ziel:** Nach einem gelungenen Kopieren fliegt ein Abzug ins Kopiersymbol, und beim Ziehen hebt sich das Bild von seinem Platz ab und fliegt beim Loslassen im Fenster zurück, in Library und Editor.

**Aufbau:** `src/ui/motion.rs` rechnet ohne Fenster aus, wo ein Bild zu einem Zeitpunkt liegt. `src/ui/flights.rs` ist eine Ansicht je Fenster, die fliegende Bilder über allem zeichnet und das Häkchen verwaltet. Library und Editor sagen ihr nur, was von wo wohin fliegt. Die Uhr ist `cx.background_executor().now()`, damit Tests sie stellen können und ein Ziehen, das ins Fenster zurückkommt, nicht neu abhebt.

**Technik:** Rust, GPUI 0.3.0, `gpui-component` 1.2.0 (`gpui_component::animation::cubic_bezier`)

**Spec:** `docs/superpowers/specs/2027-01-02-animation-kopieren-ziehen-design.md`

## Global Constraints

- `export PATH=$HOME/.cargo/bin:$PATH` vor jedem `cargo`. Keine neue Abhängigkeit, kein neuer nativer Code.
- Zeiten: Kopieren Library 520 ms, Editor 560 ms, Abheben 260 ms, Zurück 220 ms, Häkchen 1240 ms, davon 200 ms Zeichnen, Ausblenden bei Abbruch 120 ms.
- Maße: Anheben 8 Punkt nach rechts und oben, am Zeiger 110 Punkt, Abzug im Editor 180 Punkt, jeweils längere Seite. Ruhelage 12 Punkt rechts unter dem Zeiger. Stapel höchstens 3, je 7 Punkt versetzt. Originale 35 % Deckkraft.
- Kurven: `AUS = cubic_bezier(0.16, 1., 0.3, 1.)`, `EIN_AUS = cubic_bezier(0.5, 0., 0.2, 1.)`.
- Schatten fliegender Bilder: derselbe wie der der Leisten (0 6 20, Schwarz 40 %).
- Alle diese Werte stehen nur in `motion.rs`.
- Fliegende Bilder nehmen keine Mausereignisse an. Nach dem Ende wird kein Bild mehr angefordert.
- Bei `cx.reduce_motion()` fliegt und schrumpft nichts.
- Dateien, Zeitpunkt der Übergabe und `DRAG_WAIT` in `handout.rs` bleiben unverändert.
- Kommentare deutsch, Bezeichner und Commits englisch. Clippy meldet nur die drei bekannten Hinweise. Vor jedem Commit `cargo +stable fmt`.
- Tests berühren weder echte Fenster noch `~/Pictures`, `~/Library`, Papierkorb oder Zwischenablage.

## Review Focus

- ⌘C mehrmals schnell hintereinander: immer genau ein fliegender Abzug, das Häkchen beginnt neu (Aufgabe 3).
- Auswahl während des Flugs aufgehoben, die Leiste ist weg: Der Abzug blendet aus, statt auf eine leere Stelle zu fliegen (Aufgabe 4).
- Ziehen verlässt das Fenster und kommt zurück: Das Bild steht gleich klein am Zeiger und hebt nicht noch einmal ab (Aufgabe 5).
- Während des Ziehens gescrollt oder gesucht, der Platz ist nicht mehr zu sehen: kein Flug an eine falsche Stelle (Aufgabe 5).
- Fenster während des Flugs geschlossen: keine Panik, alle Bilder freigegeben (Aufgabe 3).

---

### Task 1: Ruhende Zustände in der Design-Datei

**Files:**
- Modify: `design/rustndrag.figcraft`

- [ ] **Schritt 1:** FigCraft ohne Fenster starten: `/Applications/FigCraft.app/Contents/MacOS/figcraft-cli mcp --headless` mit `design/` als Lese- und Schreibordner. Ist die Datei im offenen Fenster geladen, den Nutzer bitten, sie dort zu schließen.
- [ ] **Schritt 2:** Als Komponenten ergänzen, mit vorhandenen Variablen und Platzhalterbildern: „Bild am Zeiger“ (110 Punkt, Schatten, Namensschild 6 darunter), „Stapel am Zeiger“ (drei Bilder, 7 versetzt), Kachel-Variante „wird gezogen“ (Bild 35 %), Kopiersymbol-Variante „Häkchen“, Knopf „Kopieren“ mit Häkchen bei gleicher Breite, Häkchen am Bild (26 Punkt, rund, Farben der Leiste) für reduzierte Bewegung.
- [ ] **Schritt 3:** Alle neuen Komponenten hell und dunkel exportieren und ansehen. Erwartet: keine festen Farben, nichts überlappt das Schild.
- [ ] **Schritt 4:** Commit von Design-Datei, Spec und Plan: `docs: specify the copy and drag animation`

### Task 2: Bewegungen rechnen

**Files:**
- Create: `src/ui/motion.rs` (mit Tests darin), Modify: `src/ui/mod.rs`

**Interfaces – Produces:**

```rust
pub(super) struct Pose { pub bounds: Bounds<Pixels>, pub opacity: f32 }
pub(super) struct Track { /* Stützstellen mit Zeitpunkt 0..1, Pose, Kurve bis zur nächsten */ }
impl Track {
    pub fn copy_from_tile(from: Bounds<Pixels>, target: Point<Pixels>) -> Track;
    pub fn copy_over_picture(center: Point<Pixels>, picture: Size<Pixels>, target: Point<Pixels>) -> Track;
    pub fn lift(from: Bounds<Pixels>, rest: Bounds<Pixels>) -> Track;
    pub fn grow(grip: Point<Pixels>, rest: Bounds<Pixels>) -> Track;
    pub fn home(from: Bounds<Pixels>, to: Bounds<Pixels>) -> Track;
    pub fn into_grip(from: Bounds<Pixels>, grip: Point<Pixels>) -> Track;
    pub fn fade_out(from: Pose) -> Track;
    pub fn duration(&self) -> Duration;
    /// Nach dem Ende die letzte Pose.
    pub fn pose(&self, elapsed: Duration) -> Pose;
}
/// Gleiches Seitenverhältnis, längere Seite `side`.
pub(super) fn fit(picture: Size<Pixels>, side: f32) -> Size<Pixels>;
/// Ruhelage des `index`-ten Bilds im Stapel, relativ zum Zeiger.
pub(super) fn rest(picture: Size<Pixels>, index: usize) -> Bounds<Pixels>;
```

Stützstellen wie im Prototyp:

| Bewegung | Verlauf |
|---|---|
| `copy_from_tile` | 0: `from` → (AUS) 0,28: 8 nach rechts oben → (EIN_AUS) 0,94: mittig auf `target`, längere Seite 18 → 1: Deckkraft 0 |
| `copy_over_picture` | 0: mittig auf `center`, 8 tiefer, 90 % von 180, Deckkraft 0 → (AUS) 0,32: 180, deckend → (EIN_AUS) 0,94: auf `target`, längere Seite 22 → 1: Deckkraft 0 |
| `lift`, `home` | AUS, immer deckend |
| `grow` | AUS, beginnt mit 20 % von `rest` mittig auf `grip`, Deckkraft 0 → 1 bis 0,3 |
| `into_grip` | AUS, endet mit 20 % mittig auf `grip`, Deckkraft ab 0,7 von 1 auf 0 |

- [ ] **Schritt 1: Tests schreiben**
  - `a_copy_starts_on_the_tile_and_ends_on_the_icon`: `pose(0)` ist genau `from`; bei 28 % von 520 ms ist der Ursprung um (8, -8) verschoben und die Größe gleich; am Ende liegt die Mitte auf `target`, längere Seite 18, Deckkraft 0.
  - `pictures_keep_their_shape`: `fit(1200×750, 110.)` = 110×68,75; `fit(420×900, 110.)` hat Höhe 110. Für jede Bewegung bleibt das Seitenverhältnis an elf Zeitpunkten gleich (±0,01).
  - `tracks_last_as_long_as_specified`: 520, 560, 260, 260, 220, 220, 120 ms in der Reihenfolge der Konstruktoren.
  - `after_the_end_the_last_pose_stays`: `pose(duration)` = `pose(10 * duration)`.
  - `stacked_pictures_are_offset`: `rest(s, 0).origin` = (12, 12), `rest(s, 2).origin` = (26, 26).
- [ ] **Schritt 2:** `cargo test --lib motion` schlägt fehl (Modul fehlt).
- [ ] **Schritt 3:** `motion.rs` umsetzen, Bounds und Deckkraft linear zwischen den Stützstellen mit dem Wert der Kurve.
- [ ] **Schritt 4:** `cargo test --lib motion` besteht.
- [ ] **Schritt 5:** Commit `feat: compute the paths of flying pictures`

### Task 3: Ansicht für fliegende Bilder und Häkchen

**Files:**
- Create: `src/ui/flights.rs`, `src/ui/flights/tests.rs`; Modify: `src/ui/mod.rs`, `src/ui/icons.rs`

**Interfaces – Consumes:** `Track`, `Pose`. **Produces:**

```rust
/// Merkt sich beim Zeichnen, wo ein Element liegt.
pub(super) type Place = Rc<Cell<Option<Bounds<Pixels>>>>;
pub(super) fn record(place: &Place) -> impl IntoElement;      // canvas, absolute, size_full

pub(super) enum CopyFrom { Tile(Bounds<Pixels>), Picture { center: Point<Pixels>, size: Size<Pixels> } }
pub(super) struct Mark { pub number: u64, pub tile: String }

pub(super) struct Flights { /* ... */ }                        // impl Render
impl Flights {
    pub fn new(cx: &mut Context<Self>) -> Flights;
    /// Hier liegt das Kopiersymbol. Das Fenster leert den Platz vor jedem Zeichnen.
    pub fn target(&self) -> &Place;
    /// Ohne `start`, ohne Ziel oder bei reduzierter Bewegung beginnt gleich das Häkchen.
    pub fn copied(&mut self, tile: &str, start: Option<(Arc<RenderImage>, CopyFrom)>, cx: &mut Context<Self>);
    pub fn send_home(&mut self, sheets: Vec<(Arc<RenderImage>, Track)>, cx: &mut Context<Self>);
    pub fn mark(&self) -> Option<&Mark>;
}
/// Kopiersymbol oder Häkchen in einem 16-Punkt-Feld. Das Häkchen wird von links aufgedeckt.
pub(super) fn copy_sign(mark: Option<&Mark>, cx: &App) -> impl IntoElement;
// icons.rs
pub fn check() -> Icon;                                        // "M3 8.5 L6.5 12 L13 4.5"
```

- [ ] **Schritt 1: Tests schreiben** mit einem kleinen Testfenster, das `Flights` und ein Ziel zeigt. Zeit mit `cx.executor().advance_clock`, danach neu zeichnen. Fliegende Bilder haben `debug_selector` `flight-0`, `flight-1`, das Häkchen `copy-check`.
  - `the_check_appears_when_the_picture_arrives`: nach 260 ms `flight-0` da, `mark()` leer; nach 520 ms `flight-0` weg, `mark()` gesetzt; 1240 ms später leer.
  - `copying_again_restarts_the_flight`: dreimal `copied` im Abstand von 100 ms: nur `flight-0`, und `mark()` erst 520 ms nach dem letzten Aufruf. Erneut während des Häkchens: `mark()` sofort leer, danach höhere `number`.
  - `without_picture_or_motion_only_the_check_appears`: `start` leer, und mit `cx.set_reduce_motion(true)`: kein `flight-0`, `mark()` sofort.
  - `a_flight_fades_when_its_target_is_gone`: Ziel nach 200 ms entfernen, nach weiteren 120 ms kein `flight-0` und kein `mark()`.
  - `nothing_is_drawn_after_the_end`: nach dem Ende zählt ein Zähler in `render` über 1 s keine weiteren Aufrufe.
  - `pictures_are_released_at_the_end_and_with_the_window`: `Weak<RenderImage>` ist nach Ende, nach Abbruch und nach Schließen mitten im Flug nicht mehr aufrufbar.
- [ ] **Schritt 2:** `cargo test --lib flights` schlägt fehl.
- [ ] **Schritt 3:** Umsetzen. Zeichnen über `window.request_animation_frame()` nur, solange etwas fliegt. Das Ende setzt ein Timer, dessen Task beim Neubeginn ersetzt wird. Jedes Bild nach dem Ende mit `cx.drop_image(image, None)` freigeben, außerhalb von `render`. Zeichnet das Raster es noch, lädt GPUI es einfach neu.
- [ ] **Schritt 4:** `cargo test --lib flights` besteht.
- [ ] **Schritt 5:** Commit `feat: add a layer for flying pictures`

### Task 4: Kopieren in der Library

**Files:**
- Modify: `src/ui/handout.rs` (`copy`, `DragSource`), `src/ui/grid.rs`, `src/ui/library_window.rs`, `src/ui/library_window/bars.rs`
- Test: `src/ui/library_window/tests.rs`

**Interfaces – Consumes:** `Flights`, `CopyFrom`, `copy_sign`, `record`. **Produces:**

```rust
// DragSource, aufgerufen nach `write_to_clipboard`, sonst nie
fn copied(&mut self, copy: Copied, cx: &mut Context<Self>);
pub(super) struct Copied { pub entry: Entry, pub path: PathBuf, pub number: u64 } // path: die kopierte Datei
// Grid
pub fn flights(&self) -> &Entity<Flights>;
/// Das gezeigte Bild und wo es liegt, nur wenn es ganz oder teilweise zu sehen ist.
fn shown_picture(&self, id: &str, cx: &App) -> Option<(Arc<RenderImage>, Bounds<Pixels>)>;
```

- [ ] **Schritt 1: Tests schreiben**
  - `a_copied_picture_flies_into_the_icon`: `right`, `cmd-c`: `flight-0` beginnt genau auf dem Bild der Kachel (`picture-<name>`), nach 520 ms `copy-check`. Dasselbe per Klick auf `copy-icon`.
  - `with_several_selected_the_copied_one_flies`: `cmd-a cmd-c`: Start auf dem Bild der ersten Kachel, genau ein Flug.
  - `a_failed_copy_shows_no_flight`: Original gelöscht wie in `copy_icon_says_why_there_is_no_copy`: weder `flight-0` noch `copy-check`.
  - `a_picture_out_of_sight_only_gets_the_check`: `long_library`, Auswahl oben, ans Ende gescrollt, `cmd-c`.
  - `losing_the_selection_ends_the_flight`: nach 200 ms Auswahl aufheben, nach weiteren 120 ms kein Flug.
  - `reduced_motion_marks_the_picture`: `tile-check` auf der kopierten Kachel, kein Flug, nach 1240 ms weg.
  - `flights_do_not_take_clicks`: Klick auf eine Kachel unter dem fliegenden Abzug wählt sie aus.
- [ ] **Schritt 2:** `cargo test --lib library_window` schlägt bei den neuen Tests fehl.
- [ ] **Schritt 3:** Umsetzen.
  - Lage des Bilds: Ein `canvas` im Rahmen jeder Kachel merkt sich je Id `ObjectFit::Contain.get_bounds(innen, bildgröße)`. Die Sammlung wird in `Grid::render` geleert und gilt nur, soweit sie den Bereich unter `top_inset` schneidet.
  - `LibraryWindow` beobachtet `Flights`, leert `target()` vor dem Zeichnen und hängt die Ansicht als letztes Kind an. `icon_button` für Kopieren bekommt `copy_sign` statt `.icon`, Größe, Name und Tooltip bleiben.
  - `DragSource::copied` im Editor in dieser Aufgabe leer.
- [ ] **Schritt 4:** `cargo test` besteht ganz.
- [ ] **Schritt 5:** Commit `feat: let copied pictures fly into the copy icon`

### Task 5: Herausziehen aus der Library

**Files:**
- Modify: `src/ui/handout.rs` (`DragOut`, `draggable`, `DragLabel`), `src/ui/grid.rs`
- Test: `src/ui/grid/tests.rs`

**Interfaces – Consumes:** `Track`, `rest`, `fit`, `Flights::send_home`. **Produces:**

```rust
pub(super) enum Start { From(Bounds<Pixels>), Grip(Point<Pixels>) }     // Fensterkoordinaten
pub(super) struct Lifted { pub id: String, pub image: Arc<RenderImage>, pub start: Start }
pub(super) struct DragLook { pub label: SharedString, pub pictures: Vec<Lifted> }  // höchstens 3, das gezogene vorn
// `begin` in `draggable` gibt DragLook statt SharedString zurück
impl DragOut {
    /// Ob `id` gerade aus dieser Ansicht gezogen wird, auch außerhalb des Fensters.
    pub fn is_dragging(&self, id: &str) -> bool;
    /// Wo die Bilder bei diesem Zeiger liegen. Leer ohne laufendes Ziehen.
    pub fn poses(&self, pointer: Point<Pixels>, cx: &App) -> Vec<(String, Arc<RenderImage>, Bounds<Pixels>)>;
}
```

- [ ] **Schritt 1: Tests schreiben** (Selektoren `drag-picture-0..2`, `drag-label`)
  - `a_dragged_picture_lifts_off_its_place`: beim Beginn liegt `drag-picture-0` auf dem Bild der Kachel, nach 260 ms 12 Punkt rechts unter dem Zeiger mit längerer Seite 110; `drag-label` 6 Punkt unter dem untersten Bild.
  - `several_pictures_form_a_stack_of_three`: fünf ausgewählt, am dritten gezogen: drei Bilder, das dritte vorn, Schild „5 Einträge“ (bestehender Text).
  - `without_a_thumbnail_only_the_label_shows`.
  - `dragged_tiles_are_pale_until_the_end`: `is_dragging` wahr nach Beginn und nach `leave_window`, falsch nach `end_drag`.
  - `a_drag_coming_back_does_not_lift_off_again`: nach 300 ms hinaus und über `FileDropEvent::Entered` zurück: sofort 110 Punkt.
  - `released_inside_the_pictures_fly_home`: `end_drag`: `flight-0` beginnt an der letzten Lage am Zeiger, nach 220 ms weg.
  - `no_flight_home_to_a_place_out_of_sight`: während des Ziehens weggescrollt, und mit `stop_active_drag` beendet: kein `flight-0`.
  - `reduced_motion_shows_the_small_picture_at_once`: sofort 110 Punkt, nach `end_drag` kein Flug.
- [ ] **Schritt 2:** `cargo test --lib grid` schlägt bei den neuen Tests fehl.
- [ ] **Schritt 3:** Umsetzen.
  - GPUI setzt die Ansicht an `Maus - cursor_offset`, der zweite Parameter von `on_drag` ist dieser Abstand. Die Lage relativ zum Zeiger plus Abstand ergibt die Lage in der Ansicht.
  - Startzeit und Spuren liegen in `DragOut`, nicht im Elementzustand.
  - Der Rückflug beginnt im Loslassen aus `watch_mouse` (Phase Capture), solange `cx.has_active_drag()` und das eigene Ziehen noch läuft. Ziel ist die Lage aus `shown_picture` zu diesem Zeitpunkt.
  - Blass wird nur das Bild, nicht Rahmen und Name. Ein Ziehen aus dem Editor macht keine Kachel blass.
- [ ] **Schritt 4:** `cargo test` besteht ganz, auch alle bisherigen Tests zum Ziehen unverändert.
- [ ] **Schritt 5:** Commit `feat: lift dragged pictures off the library`

### Task 6: Editor

**Files:**
- Modify: `src/ui/editor/mod.rs`, `src/ui/editor/passing.rs`, `src/ui/editor/toolbar.rs`, `src/ui/editor/canvas.rs`
- Test: `src/ui/editor/tests/passing.rs`

**Interfaces – Consumes:** alles aus Aufgabe 3 bis 5. **Produces:** `View::picture_center(&self) -> Point<Pixels>` (Mitte des sichtbaren Bildteils), `EditorWindow::sheet: Option<(Stamp, Arc<RenderImage>)>`.

- [ ] **Schritt 1: Tests schreiben**
  - `a_copy_flies_from_the_picture_to_the_button`: `cmd-c`: `flight-0` über der Bildmitte, nach 560 ms `copy-check` im Knopf `copy`. Die Breite von `copy` ist vorher, währenddessen und danach gleich, auf Deutsch und Englisch.
  - `the_flying_picture_shows_the_edited_state`: nach einem Zuschnitt auf 100×50 hat `flight-0` das Seitenverhältnis 2:1, auch wenn ⌘C den offenen Rahmen erst übernimmt.
  - `a_failed_copy_shows_nothing`: mit `block_saving`.
  - `a_picture_grows_out_of_the_grip_and_goes_back`: Ziehen am Griff: nach 260 ms 110 Punkt am Zeiger; im Fenster losgelassen `flight-0`, nach 220 ms weg.
  - `an_outdated_sheet_is_not_dragged`: Der Druck auf den Griff übernimmt einen offenen Zuschnitt: nur `drag-label`, kein `drag-picture-0`.
  - `replaced_and_closed_images_are_released` um das Vorschaubild erweitern.
- [ ] **Schritt 2:** `cargo test --lib editor` schlägt bei den neuen Tests fehl.
- [ ] **Schritt 3:** Umsetzen.
  - Kopieren: `copied` lädt im Hintergrund `thumbs::load_thumbnail(&entry.id, &copy.path, cache)` und startet dann, sofern `is_newest_copy(copy.number)` noch gilt. Scheitert das Laden, erscheint nur das Häkchen.
  - Ziehen: `prepare_drag_file` lädt das Vorschaubild mit. Es gilt nur, wenn sein Stempel der des Eintrags ist und nichts mehr gespeichert wird.
  - Im Knopf bleibt die Beschriftung unsichtbar stehen, solange das Häkchen darüber liegt. Die Wurzel bekommt `.relative()` und `Flights` als letztes Kind.
  - In der Spec ergänzen [E]: Beim Kopieren wartet der Abzug im Editor kurz auf sein Vorschaubild, statt gleich wegzufallen.
- [ ] **Schritt 4:** `cargo test` besteht ganz.
- [ ] **Schritt 5:** Commit `feat: animate copy and drag in the editor`

### Task 7: Doku und Prüfung

**Files:**
- Modify: `DESIGN.md`, `CLAUDE.md`, die Spec

- [ ] **Schritt 1:** `DESIGN.md`: Abschnitt „Motion“ auf Englisch: wofür es Bewegung gibt (nur Weitergeben), Zeiten, Kurven, reduzierter Ablauf, Werte stehen in `src/ui/motion.rs`.
- [ ] **Schritt 2:** `CLAUDE.md`: Zeile in der Statustabelle, `src/ui/motion.rs` und `src/ui/flights.rs` in der Architektur.
- [ ] **Schritt 3:** `cargo +stable fmt --check`, `cargo clippy --all-targets` (nur die drei bekannten Hinweise), `cargo test`.
- [ ] **Schritt 4:** `scripts/bundle.sh`, dann mit Ankündigung `open --env RUSTNDRAG_LIBRARY=<Testordner im Scratchpad> dist/Rustndrag.app`, gefüllt mit `examples/fill_library.rs`.
- [ ] **Schritt 5:** Der Nutzer prüft: ⌘C einzeln und schnell hintereinander, Ziehen mit einem und mehreren Bildern in eine andere App und zurück ins Fenster, Editor, heller Modus, Englisch, kleinstes Fenster, „Bewegung reduzieren“ nach Neustart der App.
- [ ] **Schritt 6:** Ergebnisse und Abweichungen in die Spec, Status „umgesetzt“. Commit `docs: describe the copy and drag animation`. Nach `main` nur, wenn der Nutzer es sagt.
