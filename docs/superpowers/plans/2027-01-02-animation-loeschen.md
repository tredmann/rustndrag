# Animation beim Löschen: Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Ziel:** Nach einem gelungenen Löschen zerfällt das Bild an seinem Platz in Stücke, und die übrigen Kacheln gleiten an ihre neuen Plätze.

**Aufbau:** Das Modell meldet gelöschte Aufnahmen mit ihren alten Positionen. `src/ui/grid/glide.rs` rechnet daraus, wie weit jede Kachel noch von ihrem neuen Platz entfernt ist, das Raster verschiebt sie beim Zeichnen. `src/ui/debris.rs` ist eine Ansicht wie `Flights` und zeichnet Stücke und verblassende Kacheln. Sie liegt über dem Raster und unter oberer Zeile, Leisten und `Flights`, denn ohne Treffer oder Bilder wird das Raster gar nicht gezeichnet. Uhr ist `cx.background_executor().now()`.

**Technik:** Rust, GPUI 0.3.0, `gpui-component` 1.2.0

**Spec:** `docs/superpowers/specs/2027-01-02-animation-loeschen-design.md`

## Global Constraints

- `export PATH=$HOME/.cargo/bin:$PATH` vor jedem `cargo`. Keine neue Abhängigkeit, kein neuer nativer Code.
- Zeiten: Zerfallen 450 ms, einzelne Stücke bis 120 ms kürzer; Versatz je Bild 40 ms, zusammen höchstens 160 ms; Kachel verblasst in 120 ms; Gleiten 220 ms nach 60 ms Warten.
- Stücke: 12 nebeneinander, etwa quadratisch, am Ende halb so groß, Deckkraft voll bis 35 % der Zeit, dann auf 0. Höchstens rund 480 Stücke je Löschen, mindestens 2 nebeneinander.
- Drift wie im Prototyp: waagerecht ±45 Punkt nach Lage im Bild, senkrecht ±35 und 24 nach unten, dazu je ±25 unregelmäßig aus einer festen Rechnung.
- Kurven: Stücke `cubic_bezier(0.3, 0.6, 0.6, 1.)`, Gleiten die vorhandene `Ease::Out`.
- Alle diese Werte stehen nur in `motion.rs`.
- Bei `cx.reduce_motion()`: Kachel samt Bild verblasst in 120 ms, nichts zerfällt oder gleitet.
- Nichts nimmt Mausereignisse an, nach dem Ende wird kein Bild mehr angefordert, Bilder werden mit `drop_image` freigegeben.
- Kommentare deutsch, Bezeichner und Commits englisch. Clippy meldet nur die drei bekannten Hinweise. Vor jedem Commit `cargo +stable fmt`.
- Tests löschen nur über `set_delete` im Temp-Ordner und berühren weder `~/Pictures`, `~/Library`, Papierkorb noch Zwischenablage.

## Review Focus

- Mehrmals schnell ⌫: Keine Kachel springt, jede gleitet von dort weiter, wo sie gerade ist (Aufgabe 3).
- Am Ende einer gescrollten Library gelöscht, das Raster rückt selbst nach: Das Gleiten beginnt trotzdem am zuletzt gesehenen Platz (Aufgabe 3).
- Das letzte Bild gelöscht oder der letzte Treffer einer Suche: Das Raster ist weg, das Bild zerfällt trotzdem (Aufgabe 4).
- Von mehreren lässt sich eines nicht löschen: Nur die anderen zerfallen, es gleitet an seinen Platz (Aufgabe 4).
- Neue Aufnahme, Suche, Zoom oder Fenstergröße während des Gleitens: Das Gleiten endet, keine Kachel bleibt verschoben stehen (Aufgabe 3).

---

### Task 1: Das Modell meldet Gelöschtes

**Files:**
- Modify: `src/ui/model.rs` (`LibraryEvent`, `deletion_ended`), `src/ui/grid.rs` (Arm im `match`, noch leer)
- Test: `tests/library_model.rs`

**Interfaces – Produces:**

```rust
/// Eine gelöschte Aufnahme, die in der Anzeige war.
pub struct Gone { pub entry: Entry, pub position: usize, pub selected: bool }
LibraryEvent::Deleted(Vec<Gone>) // aufsteigend nach `position`, der Stand davor
```

- [ ] **Schritt 1: Tests schreiben**
  - `deleting_reports_the_old_positions`: Aufnahmen a bis e, b und d ausgewählt und gelöscht: genau ein `Deleted` mit den Positionen `[1, 3]`.
  - `a_failed_deletion_is_not_reported`: d scheitert: nur Position `[1]`. Scheitern alle, kommt kein Ereignis.
  - `deleting_outside_the_hits_is_not_reported`: Eine Suche, die erst nach dem Auftrag beginnt und b ausblendet: kein Ereignis für b.
- [ ] **Schritt 2:** `cargo test --test library_model` schlägt fehl, `Deleted` fehlt.
- [ ] **Schritt 3:** Umsetzen. `deletion_ended` sammelt die `Gone` vor `entries.retain` und meldet sie vor `entries_changed`. So kommt das Ereignis vor den Beobachtern an. Gibt es `PartialEq` für `Entry` nicht, trägt `Gone` nur `id`, `name` und `file_size` statt `entry`.
- [ ] **Schritt 4:** `cargo test` besteht.
- [ ] **Schritt 5:** Commit `feat: report deleted pictures with their positions`

### Task 2: Stücke berechnen

**Files:**
- Modify: `src/ui/motion.rs` (samt Tests darin)

**Interfaces – Produces:**

```rust
pub(super) struct Shard { /* Ausschnitt, Drift, Dauer */ }
impl Shard {
    /// Der Ausschnitt des Bilds, ab dessen linker oberer Ecke.
    pub fn part(&self) -> Bounds<Pixels>;
    /// Wo das Stück jetzt liegt, in Koordinaten des Bilds `picture`.
    pub fn pose(&self, elapsed: Duration) -> Pose;
}
/// `pictures` zerfallen zusammen, `seed` unterscheidet sie.
pub(super) fn shatter(picture: Bounds<Pixels>, pictures: usize, seed: usize) -> Vec<Shard>;
pub(super) fn shatter_delay(index: usize, pictures: usize) -> Duration;
pub(super) const SHATTER: Duration;   // 450 ms
pub(super) fn tile_opacity(elapsed: Duration) -> f32; // 1 auf 0 in 120 ms
/// Anteil des Wegs, der noch fehlt: 1 bis 60 ms, 0 ab 280 ms.
pub(super) fn glide_left(elapsed: Duration) -> f32;
pub(super) const GLIDE: Duration;     // 280 ms, samt Warten
```

- [ ] **Schritt 1: Tests schreiben**
  - `shards_cover_the_picture`: 148×100: 12 × 8 Stücke. Ihre Flächen ergeben zusammen das Bild, keine zwei überschneiden sich, und bei 0 ms liegt jedes genau auf seinem Ausschnitt mit Deckkraft 1.
  - `shards_end_half_as_big_and_invisible`: bei `SHATTER` halbe Größe, Deckkraft 0. Jede Dauer liegt zwischen 330 und 450 ms.
  - `shards_drift_apart_and_down`: Die Mitte aller Stücke wandert um 24 ± 10 Punkt nach unten, die äußeren Spalten bewegen sich im Mittel nach außen.
  - `many_pictures_make_coarser_shards`: für 1, 5, 24 und 200 Bilder nimmt die Zahl je Bild nicht zu. Bei 24 Bildern sind es zusammen höchstens 480. Auch ein Bild von 2×300 und eines von 300×2 ergeben mindestens zwei Stücke und nirgends NaN.
  - `later_pictures_wait_at_most_160_ms`: 2 Bilder: 0 und 40 ms. 24 Bilder: das letzte unter 160 ms.
  - `shards_are_the_same_every_time`: gleicher `seed`, gleiche Posen, anderer `seed`, andere.
  - `tiles_wait_and_then_glide`: `glide_left` ist 1 bei 0 und 60 ms, 0 bei 280 ms, dazwischen fallend.
- [ ] **Schritt 2:** `cargo test --lib motion` schlägt fehl.
- [ ] **Schritt 3:** Umsetzen. Unregelmäßig wird es durch eine kleine Streufunktion aus `seed`, Spalte und Zeile (Ganzzahl-Multiplikation und Verschieben), kein Zufallspaket.
- [ ] **Schritt 4:** `cargo test --lib motion` besteht.
- [ ] **Schritt 5:** Commit `feat: compute how a deleted picture falls apart`

### Task 3: Die Lücke schließt sich

**Files:**
- Create: `src/ui/grid/glide.rs`
- Modify: `src/ui/grid.rs`
- Test: in `glide.rs`, `src/ui/library_window/tests.rs`

**Interfaces – Consumes:** `LibraryEvent::Deleted`, `motion::{glide_left, GLIDE}`. **Produces:**

```rust
pub(super) struct Glide { .. }
impl Glide {
    /// `removed`: alte Positionen, aufsteigend. `carried`: wie weit Kacheln eines noch
    /// laufenden Gleitens gerade verschoben sind. `order`: die Anzeige nach dem Löschen.
    pub fn new(removed: Vec<usize>, carried: HashMap<String, Point<Pixels>>,
               order: Vec<String>, scrolled: Pixels, started: Instant) -> Glide;
    /// Verschiebung der Kachel an der neuen Stelle `position`.
    pub fn offset(&self, id: &str, position: usize, layout: &Layout, thumb_size: f32, now: Instant) -> Point<Pixels>;
}
```

Verschiebung am Anfang = Platz der alten Position − Platz der neuen + Scrollposition davor − danach + `carried`. Die alte Position ist die neue plus die Zahl der davor gelöschten. Die Scrollposition danach steht erst fest, wenn `uniform_list` sie begrenzt hat: `render_rows` schreibt sie im ersten Bild nach dem Löschen bei jedem Aufruf neu, der letzte gilt. (GPUI ruft `render_rows` vorher auch zum Messen auf.)

- [ ] **Schritt 1: Tests schreiben**
  - In `glide.rs`, `the_old_place_follows_from_the_removed_positions`: gelöscht `[1, 3]`, 4 Spalten: neue Position 0 bewegt sich nicht, 1 kommt von 2, 2 von 4, also aus der nächsten Zeile.
  - `remaining_tiles_glide_to_their_new_places` (Library mit 12 Bildern): Nach dem Löschen von „02“ liegt `cell-03` zuerst genau an seinem alten Platz, nach 60 ms noch immer, nach 150 ms dazwischen, nach 280 ms am früheren Platz von „02“. `cell-05` kommt aus der zweiten Zeile. `cell-01` bewegt sich nie.
  - `deleting_again_goes_on_from_where_the_tiles_are`: 150 ms nach dem ersten noch einmal ⌫: Direkt davor und danach liegt jede übrige Kachel auf weniger als 1 Punkt gleich.
  - `gliding_starts_where_the_tiles_were_seen`: 41 Bilder, ganz nach unten gescrollt, das letzte gelöscht, sodass die letzte Zeile wegfällt: `cell-40` liegt zuerst auf weniger als 1 Punkt am alten Platz und am Ende an dem, den es ohne Animation hätte.
  - `other_changes_end_the_gliding`: je einmal während des Gleitens Suche, `set_thumb_size`, neue Fenstergröße und eine neue Aufnahme: Alle Kacheln liegen sofort an ihrem Platz.
  - `a_gliding_tile_takes_the_click`: Klick auf die sichtbare Stelle von `cell-03` nach 150 ms wählt „03“.
  - `nothing_glides_with_reduced_motion`.
  - `no_frames_are_requested_after_the_gliding`: nach 280 ms ist `Grid::glide` `None`.
- [ ] **Schritt 2:** `cargo test --lib library_window` schlägt bei den neuen Tests fehl.
- [ ] **Schritt 3:** Umsetzen. `cell()` bekommt die Verschiebung als `.relative().left(..).top(..)`, damit wandern auch Mausfläche, `places` und Ziehen mit. Solange geglitten wird, fordert `Grid::render` das nächste Bild an, ein Zeitgeber über `GLIDE` beendet es sicher. Der Beobachter des Modells vergleicht `visible()` mit `order` und beendet das Gleiten bei einer Abweichung, `update_layout` bei jeder Änderung.
- [ ] **Schritt 4:** `cargo test` besteht.
- [ ] **Schritt 5:** Commit `feat: let the remaining pictures glide into the gap`

### Task 4: Das Bild zerfällt

**Files:**
- Create: `src/ui/debris.rs`, `src/ui/debris/tests.rs`
- Modify: `src/ui/mod.rs`, `src/ui/grid.rs`, `src/ui/library_window.rs`
- Test: `src/ui/library_window/tests.rs`

**Interfaces – Consumes:** `motion::{shatter, shatter_delay, tile_opacity, SHATTER}`. **Produces:**

```rust
pub(super) struct Remains {
    /// Ort und Aussehen der Kachel, Fensterkoordinaten.
    pub tile: Bounds<Pixels>, pub name: SharedString, pub size: SharedString, pub selected: bool,
    pub picture: Option<(Arc<RenderImage>, Bounds<Pixels>)>,
}
impl Debris {
    pub fn new(cx: &mut Context<Self>) -> Debris;
    /// Jedes Löschen läuft für sich, ein neues unterbricht das vorige nicht.
    pub fn add(&mut self, remains: Vec<Remains>, cx: &mut Context<Self>);
}
```

`Grid::debris() -> &Entity<Debris>` wie `flights()`. Testnamen beim Zeichnen: `gone-<Nummer>` für die Kachel, `shard-<Nummer>-<Stück>`.

- [ ] **Schritt 1: Tests schreiben**
  - `a_deleted_picture_falls_apart_at_its_place`: ⌫: Die Stücke decken zuerst genau `picture-b`, `gone-0` liegt auf `cell-b`. Nach 120 ms ist `gone-0` weg, nach 450 ms jedes Stück.
  - `it_starts_only_when_the_trash_has_taken_the_picture`: `set_delete` wartet auf einen Kanal: davor keine Stücke, `cell-b` steht noch. Danach Stücke.
  - `a_picture_that_stays_does_not_fall_apart`: zwei ausgewählt, eines scheitert: nur eine Nummer, das andere ist weiter als Kachel da, und die Meldung steht.
  - `the_last_picture_falls_apart_too`: einziges Bild gelöscht: Stücke, obwohl es keine Kachel mehr gibt. Ebenso der einzige Treffer einer Suche.
  - `only_visible_pictures_fall_apart`: `long_library`, ⌘A, ⌫: nicht mehr Nummern als vorher sichtbare Bilder.
  - `without_a_thumbnail_only_the_tile_fades`.
  - `reduced_motion_only_fades`: kein Stück; Kachel samt Bild nach 120 ms weg.
  - `deleting_twice_lets_both_fall_apart`: 100 ms versetzt, beide Nummern sind da.
  - `the_check_of_a_copy_stays_while_deleting`: ⌘C, 600 ms, ⌫: `copy-check` ist noch da, solange noch ein Bild ausgewählt ist.
  - `debris_does_not_take_clicks`.
  - In `debris/tests.rs`, `images_are_released_at_the_end_and_with_the_window`: schwache Verweise auf das Bild laufen nach dem Ende und nach dem Schließen ab.
- [ ] **Schritt 2:** `cargo test --lib library_window` und `cargo test --lib debris` schlagen fehl.
- [ ] **Schritt 3:** Umsetzen. Das Raster merkt sich neben `places` auch den Platz jeder Kachel mit `flights::record` und stellt beim Ereignis `Remains` für alles zusammen, was `below_inset().viewport_bounds()` schneidet. Ein Stück ist ein `div` mit `overflow_hidden`, darin das Vorschaubild, verschoben und mit vergrößert. Rahmen, Name und Größe zeichnet eine Funktion, die `cell()` mitbenutzt. Im Fenster kommt `Debris` direkt nach dem Inhalt, vor Verlauf, obere Zeile und Leisten.
- [ ] **Schritt 4:** `cargo test` besteht.
- [ ] **Schritt 5:** Commit `feat: let deleted pictures fall apart`

### Task 5: Doku und Prüfung

**Files:**
- Modify: `DESIGN.md`, `CLAUDE.md`, die Spec

- [ ] **Schritt 1:** `DESIGN.md`, Abschnitt „Motion“: Der erste Satz erlaubt jetzt auch Löschen. Dazu Zerfallen, Nachrücken und der reduzierte Ablauf.
- [ ] **Schritt 2:** `CLAUDE.md`: Zeile in der Statustabelle, `debris.rs` und `grid/glide.rs` in der Architektur.
- [ ] **Schritt 3:** `cargo +stable fmt --check`, `cargo clippy --all-targets`, `cargo test`.
- [ ] **Schritt 4:** `scripts/bundle.sh`. Mit Ankündigung die App mit einer Kopie der Test-Library öffnen, mindestens 200 Bilder. **Achtung:** Dort landet Gelöschtes im echten Papierkorb von macOS. Das vorher sagen.
- [ ] **Schritt 5:** Der Nutzer prüft: ein Bild, schnell hintereinander, ⌘A mit vielen Bildern, am Ende einer langen Library, heller Modus, „Bewegung reduzieren“ nach Neustart.
- [ ] **Schritt 6:** Abweichungen in die Spec, Status „umgesetzt“. Commit `docs: describe the delete animation`. Nach `main` nur, wenn der Nutzer es sagt.
