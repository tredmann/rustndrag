# Rustndrag Etappe 0 und 1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Eine signierte Mac-App, die Bereich, Fenster oder Bildschirm aufnimmt, alles in einer durchsuchbaren Library ablegt und Bilder per Herausziehen oder Kopieren weitergibt.

**Architecture:** Ein Rust-Crate mit Library- und Binary-Target. Reine Logik (Geometrie, Speicher, Suche, Auswahlzustand) ist von GPUI und macOS getrennt und automatisch getestet. Systemzugriffe liegen hinter dem Trait `CaptureBackend`. Die Auswahl läuft auf einem Standbild in einem GPUI-Popup-Fenster pro Monitor.

**Tech Stack:** Rust 1.100.1, `gpui` 0.3.0, `gpui_platform` 0.3.0, `gpui-component` 1.2.0, `screencapturekit` 12.0.2 (Feature `macos_14_0`), `global-hotkey` 0.11.0, `core-graphics`, `objc2-app-kit` 0.3.2, `image` 0.25, `serde`/`serde_json`, `chrono`, `trash` 5.4, `thiserror`, `anyhow`, `unicode-normalization`, `tempfile` (dev).

**Spec:** `docs/superpowers/specs/2026-12-30-rustndrag-design.md`

## Global Constraints

- Mindestversion macOS 14, nur Apple Silicon (`aarch64-apple-darwin`).
- `gpui` exakt `=0.3.0`, weil `gpui-component` 1.2.0 genau diese Version verlangt.
- Oberflächentexte auf Deutsch, alle in `src/ui/strings.rs`.
- Kein Netzwerkzugriff, keine Telemetrie. Keine Grafiken, Klänge oder Dateien aus SnapNDrag.
- Library: `~/Pictures/Rustndrag Library/`. Originale sind verlustfreie PNGs und werden nach dem Anlegen nie verändert.
- Defekte Einträge werden gemeldet und übersprungen, nie gelöscht.
- Bundle-ID `app.rustndrag.Rustndrag`, App-Name `Rustndrag`. Die Bundle-ID danach nicht mehr ändern, sonst geht die Berechtigung verloren.
- Das Zertifikat der Firma des Nutzers wird nie benutzt. Kein Skript wählt eine Identität automatisch aus.
- Nativer Code (`objc2`, `core-graphics`) nur in `src/capture/` und `src/platform.rs`.
- Commit-Nachrichten enden mit `Co-Authored-By: Claude Code <noreply@anthropic.com>`.

## Review Focus

1. **Berechtigung fehlt oder wurde entzogen:** Es entsteht kein Eintrag und kein schwarzes Bild, stattdessen erscheint die Erklärung. → Task 6
2. **Auswahl nach links oben, über den Rand oder nur ein Klick:** Der Bereich wird normalisiert und begrenzt. Unter 3×3 Punkten wird nichts gespeichert. → Task 2
3. **Zweiter Monitor mit negativer Position und anderem Skalierungsfaktor:** Der Ausschnitt sitzt pixelgenau. → Task 2
4. **Namen mit `/`, `:`, führendem Punkt, leer oder überlang:** Die herausgezogene Datei hat einen gültigen, erkennbaren Namen. → Task 5
5. **Hotkey während einer laufenden Auswahl oder von einer anderen App belegt:** Der zweite Druck wird ignoriert, ein belegter Hotkey wird in den Einstellungen gemeldet. → Task 6 und 9

## Dateistruktur

| Datei | Aufgabe |
|---|---|
| `spike/` | Wegwerf-Crate für Etappe 0, wird nach dem Test gelöscht |
| `Cargo.toml`, `src/main.rs`, `src/lib.rs` | Einstieg, Modulliste |
| `src/geometry.rs` | Punkte, Pixel, Normalisieren, Begrenzen |
| `src/library/entry.rs` | `Entry`, `Meta`, Dateiformat |
| `src/library/store.rs` | Laden, Anlegen, Umbenennen, Löschen auf der Platte |
| `src/library/query.rs` | Suche, Sortierung, nächster Name |
| `src/output.rs` | Dateiname, Datei zum Herausziehen, Zwischenablage |
| `src/thumbs.rs` | Vorschaubilder erzeugen und zwischenspeichern |
| `src/settings.rs` | Einstellungen laden und speichern |
| `src/capture/mod.rs` | Typen, Trait `CaptureBackend`, `CaptureError` |
| `src/capture/macos.rs` | ScreenCaptureKit, Fensterliste, Berechtigung |
| `src/capture/flow.rs` | Ablauf vom Auslösen bis zum gespeicherten Eintrag |
| `src/overlay/selection.rs` | Zustand der Auswahl, ohne GPUI |
| `src/overlay/view.rs` | GPUI-Fenster pro Monitor |
| `src/hotkeys.rs` | systemweite Hotkeys |
| `src/platform.rs` | sonstige AppKit-Aufrufe |
| `src/ui/` | `app.rs`, `library_window.rs`, `settings_window.rs`, `strings.rs` |
| `resources/Info.plist`, `resources/icon.icns` | Bundle-Dateien |
| `scripts/` | `dev-cert.sh`, `bundle.sh`, `release.sh` |

---

### Task 1: Etappe 0, Wegwerf-Test für Auswahl und Herausziehen

Keine automatischen Tests, kein Review. Der Code wird nicht übernommen, nur die Erkenntnisse.

**Files:**
- Create: `spike/Cargo.toml`, `spike/src/main.rs`, `.gitignore` (`target/`, `dist/`, `spike/`)
- Create: `docs/superpowers/notes/etappe-0.md`

**Interfaces:**
- Produces: die Entscheidung „A trägt“ oder „Auswahl auf C umstellen“ und gemessene Zeiten.

Bekannt aus dem Quellcode von `gpui_platform_macos` 0.3.0: `WindowKind::PopUp` erzeugt ein nicht aktivierendes Panel auf Ebene 101 mit `CanJoinAllSpaces | FullScreenAuxiliary`, und `start_external_drag` ist implementiert.

- [ ] **Step 1: Prototyp bauen.** Ein normales Fenster mit Knopf „Auswahl starten (3 s)“ und einem Testbild, das per `on_drag` plus `external_drag_payload(ExternalDragPayload::Files(FileDragPaths::new([(pfad, false)])))` herausziehbar ist. Der Knopf wartet 3 Sekunden, nimmt alle Monitore auf (`SCScreenshotManager::capture_image`) und öffnet pro Monitor ein `PopUp`-Fenster mit `display_id`, `titlebar: None`, `is_movable: false` und Monitorgröße. Darin: Standbild, Abdunkelung, aufziehbares Rechteck, Esc schließt alles. Die Zeit von Auslösen bis erstem Bild wird ausgegeben.
- [ ] **Step 2: Starten.** `cd spike && cargo run --release`. Erwartet: Fenster erscheint. Beim ersten Mal fragt macOS nach der Bildschirmaufnahme für das Terminal.
- [ ] **Step 3: Mit dem Nutzer prüfen** und jede Zeile in `docs/superpowers/notes/etappe-0.md` mit Ja oder Nein festhalten:
  - Das Standbild deckt Menüleiste und Dock ab und sitzt ohne Versatz.
  - Es funktioniert auf jedem angeschlossenen Monitor.
  - Es erscheint über einer App im Vollbildmodus, ohne den Space zu wechseln.
  - Esc wirkt sofort, ohne vorherigen Klick.
  - Das Aufziehen ist flüssig. Zeit bis zum ersten Bild: Ziel unter 200 ms.
  - Herausziehen klappt in Finder, Mail und einen Browser-Upload.
- [ ] **Step 4: Entscheidung treffen.** Alles Ja: weiter mit Task 2. Ein Nein bei der Auswahl, das ein kleiner Eingriff über `objc2` am `NSWindow` nicht behebt: anhalten, den Nutzer informieren und Task 7 auf Ansatz C umplanen. Ein Nein beim Herausziehen: `NSDraggingSource` in `src/platform.rs` einplanen und Task 8 anpassen.
- [ ] **Step 5: Aufräumen und committen.** `spike/` löschen, Eintrag aus `.gitignore` entfernen.

```bash
git add .gitignore docs/superpowers/notes/etappe-0.md
git commit -m "docs: record capture overlay spike results"
```

---

### Task 2: Projektgerüst und Geometrie

**Files:**
- Create: `Cargo.toml`, `src/lib.rs`, `src/main.rs`, `src/geometry.rs`
- Test: `#[cfg(test)]` in `src/geometry.rs`

**Interfaces:**
- Produces:
  - `struct PointF { x: f64, y: f64 }`, `struct RectF { x: f64, y: f64, w: f64, h: f64 }`, `struct PixelRect { x: u32, y: u32, w: u32, h: u32 }`
  - `RectF::from_corners(a: PointF, b: PointF) -> RectF`, `RectF::contains(&self, p: PointF) -> bool`, `RectF::intersect(&self, other: &RectF) -> Option<RectF>`
  - `fn selection_to_pixels(sel: RectF, display_size: (f64, f64), image_size: (u32, u32)) -> Option<PixelRect>`. `sel` ist in Punkten relativ zur linken oberen Ecke des Monitors.
  - `fn global_to_display(p: PointF, display_frame: RectF) -> PointF`
  - `const MIN_SELECTION: f64 = 3.0`

- [ ] **Step 1: Gerüst anlegen.** Edition 2024, Abhängigkeiten aus dem Tech Stack, `main.rs` öffnet ein leeres Fenster „Rustndrag“ über `gpui_platform::application()` und ruft `gpui_component::init(cx)` auf.
- [ ] **Step 2: Bauen.** `cargo build`. Erwartet: Erfolg, genau eine `gpui`-Version in `cargo tree -i gpui`.
- [ ] **Step 3: Tests schreiben**

```rust
#[test]
fn corners_normalize_in_any_direction() {
    let r = RectF::from_corners(PointF { x: 50., y: 40. }, PointF { x: 10., y: 20. });
    assert_eq!(r, RectF { x: 10., y: 20., w: 40., h: 20. });
}
#[test]
fn retina_selection_doubles() {
    let sel = RectF { x: 10., y: 20., w: 100., h: 50. };
    assert_eq!(selection_to_pixels(sel, (1512., 982.), (3024, 1964)),
        Some(PixelRect { x: 20, y: 40, w: 200, h: 100 }));
}
#[test]
fn selection_is_clamped_to_display() {
    let sel = RectF { x: -20., y: 900., w: 120., h: 500. };
    assert_eq!(selection_to_pixels(sel, (1000., 1000.), (1000, 1000)),
        Some(PixelRect { x: 0, y: 900, w: 100, h: 100 }));
}
#[test]
fn tiny_selection_is_rejected() {
    let sel = RectF { x: 5., y: 5., w: 2., h: 80. };
    assert_eq!(selection_to_pixels(sel, (1000., 1000.), (1000, 1000)), None);
}
#[test]
fn negative_display_origin_maps_to_local() {
    let frame = RectF { x: -1920., y: -200., w: 1920., h: 1080. };
    assert_eq!(global_to_display(PointF { x: -1900., y: -150. }, frame), PointF { x: 20., y: 50. });
}
```

- [ ] **Step 4: Fehlschlag prüfen.** `cargo test geometry`. Erwartet: Kompilierfehler, Typen fehlen.
- [ ] **Step 5: Implementieren.** Kanten in Pixeln runden (`round`), nicht Breite und Höhe, damit benachbarte Auswahlen lückenlos sind.
- [ ] **Step 6: Tests laufen lassen.** `cargo test geometry`. Erwartet: 5 passed.
- [ ] **Step 7: Commit** `feat: add project skeleton and geometry`

---

### Task 3: Library auf der Platte

**Files:**
- Create: `src/library/mod.rs`, `src/library/entry.rs`, `src/library/store.rs`
- Test: `tests/store.rs`

**Interfaces:**
- Produces:
  - `enum CaptureMode { Region, Window, Screen }`, in JSON als `"region"`, `"window"`, `"screen"`
  - `struct Meta { version: u32, name: String, captured_at: DateTime<Local>, mode: CaptureMode, app_name: Option<String>, window_title: Option<String>, width: u32, height: u32, scale: f32, extra: serde_json::Map<String, Value> }`, `extra` mit `#[serde(flatten)]`, damit spätere Felder erhalten bleiben. `version` ist 1.
  - `struct Entry { id: String, dir: PathBuf, meta: Meta, file_size: u64 }`, `Entry::original_path(&self) -> PathBuf`
  - `struct NewEntry { image: RgbaImage, meta: Meta }`
  - `struct LoadResult { entries: Vec<Entry>, broken: Vec<(PathBuf, String)> }`
  - `Store::open(root: PathBuf) -> Result<Store, StoreError>`, `Store::load(&self) -> Result<LoadResult, StoreError>`, `Store::add(&self, new: NewEntry) -> Result<Entry, StoreError>`, `Store::rename(&self, entry: &mut Entry, name: &str) -> Result<(), StoreError>`, `Store::delete(&self, entry: &Entry) -> Result<(), StoreError>`

**Format:** `<root>/<id>/original.png` und `<root>/<id>/meta.json` (eingerückt). `id` ist `YYYYMMDD-HHMMSS-mmm` plus vier zufällige Hex-Zeichen.

- [ ] **Step 1: Tests schreiben** (jeweils mit `tempfile::tempdir()`)

| Test | Zusicherung |
|---|---|
| `add_then_load_roundtrips` | geladener Eintrag hat gleiche `meta`, und die Pixel von `original.png` sind identisch |
| `open_creates_missing_root` | fehlender Ordner samt Elternordner wird angelegt |
| `broken_entries_are_reported_and_kept` | Ordner mit kaputtem `meta.json` und Ordner ohne `original.png` stehen in `broken`, der gesunde Eintrag wird geladen, alle Ordner existieren danach noch |
| `leftover_temp_dirs_are_ignored` | `.tmp-abc/` erscheint weder in `entries` noch in `broken` |
| `rename_keeps_original_and_unknown_fields` | nach Umbenennen gleiche Bytes in `original.png`, ein fremdes Feld `"folder": "Arbeit"` bleibt in `meta.json` |
| `failed_add_leaves_nothing` | Wurzel schreibgeschützt: `add` liefert `Err`, `load` findet 0 Einträge und 0 defekte |
| `finder_files_are_ignored` | `.DS_Store` und lose Dateien im Wurzelordner stören nicht |

- [ ] **Step 2: Fehlschlag prüfen.** `cargo test --test store`. Erwartet: Kompilierfehler.
- [ ] **Step 3: Implementieren.** `add` schreibt den ganzen Eintrag nach `<root>/.tmp-<id>/`, ruft `sync_all` auf und benennt den Ordner dann um. Bei Fehlern wird der Temp-Ordner entfernt. `rename` schreibt `meta.json.tmp` und benennt um. `delete` nutzt `trash::delete` (macOS-Papierkorb). Leere Namen beim Umbenennen liefern `StoreError::EmptyName`.
- [ ] **Step 4: Tests laufen lassen.** `cargo test --test store`. Erwartet: 7 passed.
- [ ] **Step 5: Commit** `feat: add on-disk screenshot library`

---

### Task 4: Suche, Sortierung, Namen und Einstellungen

**Files:**
- Create: `src/library/query.rs`, `src/settings.rs`
- Test: `#[cfg(test)]` in beiden Dateien

**Interfaces:**
- Consumes: `Entry`, `Meta`, `CaptureMode` aus Task 3
- Produces:
  - `fn filter_sorted(entries: &[Entry], query: &str) -> Vec<usize>`, neueste zuerst
  - `fn next_name(entries: &[Entry], prefix: &str, digits: usize) -> String`
  - `enum AfterCapture { ShowLibrary, StayInBackground }`
  - `struct Settings { show_cursor: bool, window_shadow: bool, dim: bool, crosshair: bool, all_displays: bool, after_capture: AfterCapture, name_prefix: String, name_digits: usize, thumb_size: f32, hotkey_region: Option<String>, hotkey_window: Option<String>, hotkey_screen: Option<String> }`
  - `Settings::load(path: &Path) -> (Settings, Option<PathBuf>)` (zweiter Wert: Sicherung einer defekten Datei), `Settings::save(&self, path: &Path) -> io::Result<()>`

**Vorgaben:** `show_cursor` an, `window_shadow` aus, `dim` an, `crosshair` an, `all_displays` aus, `ShowLibrary`, Präfix `screenshot_`, 1 Stelle, `thumb_size` 180, alle Hotkeys `None`. Pfad: `~/Library/Application Support/Rustndrag/settings.json`.

- [ ] **Step 1: Tests schreiben**

| Test | Zusicherung |
|---|---|
| `search_matches_name_app_and_title` | `"chrome"` findet `app_name: "Google Chrome"`, `"rechn"` findet Fenstertitel „Rechnungen“, Groß- und Kleinschreibung egal |
| `all_words_must_match` | `"chrome rechn"` findet nur Einträge mit beidem |
| `umlauts_match_decomposed_text` | Suche `"übersicht"` findet einen Titel mit zerlegtem `u\u{308}` (NFC über `unicode-normalization`) |
| `empty_query_returns_all_newest_first` | Reihenfolge nach `captured_at` absteigend |
| `next_name_continues_highest` | mit `screenshot_2`, `screenshot_9`, `Rechnung` folgt `screenshot_10`; leer folgt `screenshot_1`; 3 Stellen folgt `screenshot_001` |
| `defaults_match_spec` | alle Vorgaben oben |
| `missing_fields_use_defaults` | `{"dim": false}` lädt, Rest sind Vorgaben |
| `broken_settings_are_backed_up` | defekte Datei wird nach `settings.json.bak` verschoben, Vorgaben werden geliefert |

- [ ] **Step 2: Fehlschlag prüfen.** `cargo test query` und `cargo test settings`. Erwartet: Kompilierfehler.
- [ ] **Step 3: Implementieren.** Speichern über Temp-Datei und Umbenennen.
- [ ] **Step 4: Tests laufen lassen.** Erwartet: 8 passed.
- [ ] **Step 5: Commit** `feat: add search, naming and settings`

---

### Task 5: Ausgabe und Vorschaubilder

**Files:**
- Create: `src/output.rs`, `src/thumbs.rs`
- Test: `tests/output.rs`

**Interfaces:**
- Consumes: `Entry` aus Task 3
- Produces:
  - `fn safe_file_name(name: &str) -> String` (ohne Endung)
  - `fn prepare_drag_file(entry: &Entry, cache: &Path) -> io::Result<PathBuf>`, Ergebnis `<cache>/drag/<id>/<name>.png`
  - `fn clipboard_item(entry: &Entry) -> io::Result<gpui::ClipboardItem>` über `Image::from_bytes(ImageFormat::Png, …)`
  - `fn thumbnail(entry: &Entry, cache: &Path) -> anyhow::Result<PathBuf>`, Ergebnis `<cache>/thumbs/<id>.png`, längste Kante höchstens 512 Pixel
  - `fn cleanup_drag_files(cache: &Path, older_than: Duration) -> io::Result<()>`

Cache: `~/Library/Caches/app.rustndrag.Rustndrag/`.

- [ ] **Step 1: Tests schreiben**

```rust
#[test]
fn file_names_are_safe() {
    assert_eq!(safe_file_name("Rechnung 12/2026"), "Rechnung 12-2026");
    assert_eq!(safe_file_name("a:b"), "a-b");
    assert_eq!(safe_file_name(".versteckt"), "versteckt");
    assert_eq!(safe_file_name("  "), "screenshot");
    assert_eq!(safe_file_name("Übersicht 🎉"), "Übersicht 🎉");
    assert!(safe_file_name(&"ü".repeat(400)).len() <= 200);
}
```

Dazu: `drag_file_has_entry_name_and_same_bytes`, `renamed_entry_replaces_old_drag_file` (im Ordner `<id>` liegt danach nur die neue Datei), `thumbnail_keeps_aspect_ratio` (2000×1000 ergibt 512×256), `small_images_are_not_upscaled` (40×30 bleibt 40×30), `cleanup_removes_only_old_files`.

- [ ] **Step 2: Fehlschlag prüfen.** `cargo test --test output`. Erwartet: Kompilierfehler.
- [ ] **Step 3: Implementieren.** Kopieren mit `std::fs::copy` (auf APFS ein sofortiger Klon). Kürzen an Zeichengrenzen, die 200 sind Bytes. Der Export kopiert nur das Bild, nie `meta.json`.
- [ ] **Step 4: Tests laufen lassen.** Erwartet: 6 passed.
- [ ] **Step 5: Commit** `feat: add drag files, clipboard and thumbnails`

---

### Task 6: Aufnahme-Backend und Ablauf

**Files:**
- Create: `src/capture/mod.rs`, `src/capture/macos.rs`, `src/capture/flow.rs`
- Test: `tests/capture_flow.rs`, `examples/capture_smoke.rs`

**Interfaces:**
- Consumes: `RectF`, `PointF`, `PixelRect`, `selection_to_pixels` (Task 2), `Store`, `NewEntry`, `CaptureMode` (Task 3), `next_name`, `Settings` (Task 4)
- Produces:

```rust
pub struct DisplayInfo { pub id: u32, pub frame: RectF, pub scale: f32 } // id = CGDirectDisplayID = u64::from(gpui::DisplayId)
pub struct WindowInfo { pub id: u32, pub frame: RectF, pub app_name: String, pub title: Option<String> }
pub struct FrozenDisplay { pub info: DisplayInfo, pub image: Arc<RgbaImage> }

pub trait CaptureBackend: Send + Sync {
    fn has_permission(&self) -> bool;
    fn request_permission(&self);
    fn displays(&self) -> Result<Vec<DisplayInfo>, CaptureError>;
    fn display_under_cursor(&self) -> Result<u32, CaptureError>;
    fn capture_display(&self, id: u32, show_cursor: bool) -> Result<RgbaImage, CaptureError>;
    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError>; // vorderstes zuerst
    fn capture_window(&self, id: u32, show_cursor: bool, shadow: bool) -> Result<RgbaImage, CaptureError>;
}
pub enum CaptureError { PermissionMissing, DisplayGone, WindowGone, System(String), Store(StoreError) }

pub enum Selection { Region { display: u32, rect: RectF }, Window(WindowInfo), Cancelled }
pub struct Frozen { pub displays: Vec<FrozenDisplay>, pub windows: Vec<WindowInfo> }

impl CaptureFlow { // hält Arc<dyn CaptureBackend>, Store
    pub fn begin(&self, settings: &Settings) -> Result<Option<Frozen>, CaptureError>; // None: läuft bereits
    pub fn finish(&self, frozen: Frozen, sel: Selection, settings: &Settings) -> Result<Option<Entry>, CaptureError>;
    pub fn capture_screens(&self, settings: &Settings) -> Result<Vec<Entry>, CaptureError>;
}
```

- [ ] **Step 1: Tests mit `FakeBackend` schreiben**

| Test | Zusicherung |
|---|---|
| `missing_permission_stores_nothing` | `begin` und `capture_screens` liefern `PermissionMissing`, `capture_*` wurde nie aufgerufen, Library leer |
| `region_is_cropped_from_frozen_image` | 2x-Monitor, Auswahl 10/20/100/50: gespeichertes Bild ist 200×100 und zeigt genau die Pixel ab (20, 40) |
| `cancel_stores_nothing` | `Ok(None)`, Library leer |
| `click_without_drag_stores_nothing` | Auswahl 1×1 liefert `Ok(None)` |
| `window_metadata_is_kept` | App-Name, Fenstertitel und Modus `window` in `meta` |
| `closed_window_reports_error` | Backend meldet `WindowGone`, Library leer |
| `second_begin_is_ignored` | zweites `begin` vor `finish` liefert `Ok(None)`, nach `finish` (auch bei Fehler oder Abbruch) geht es wieder |
| `all_displays_creates_one_entry_each` | 2 Monitore, `all_displays` an: 2 Einträge, sonst nur der unter dem Mauszeiger |

- [ ] **Step 2: Fehlschlag prüfen.** `cargo test --test capture_flow`. Erwartet: Kompilierfehler.
- [ ] **Step 3: `flow.rs` implementieren.** Bei Region ist `app_name` die App des vordersten Fensters, das die Mitte der Auswahl enthält.
- [ ] **Step 4: Tests laufen lassen.** Erwartet: 8 passed.
- [ ] **Step 5: `macos.rs` implementieren.**
  - Berechtigung: `CGPreflightScreenCaptureAccess` und `CGRequestScreenCaptureAccess`.
  - Bilder: `SCScreenshotManager::capture_image` mit `SCContentFilter`, Größe aus `SCShareableContentInfo::pixel_size()`, Pixel über `CGImageExt::rgba_data()`.
  - Monitoraufnahmen schließen alle Fenster der eigenen App aus. Dadurch muss vorher nichts ausgeblendet werden.
  - Fensterschatten: `with_ignores_shadows_single_window(!shadow)`.
  - Reihenfolge der Fenster aus `CGWindowListCopyWindowInfo(OnScreenOnly | ExcludeDesktopElements)`, weil ScreenCaptureKit keine Reihenfolge zusichert. Nur Ebene 0, mindestens 40×40 Punkte, ohne eigene Fenster.
  - Koordinaten: global, Ursprung oben links am Hauptmonitor, wie bei CoreGraphics.
- [ ] **Step 6: Von Hand prüfen.** `cargo run --example capture_smoke` schreibt jeden Monitor und das vorderste Fenster nach `target/smoke/` und gibt die Maße aus. Erwartet: volle Retina-Auflösung, richtige Farben, Fenster ohne Schatten.
- [ ] **Step 7: Commit** `feat: add screen capture backend and flow`

---

### Task 7: Auswahl-Overlay

**Files:**
- Create: `src/overlay/mod.rs`, `src/overlay/selection.rs`, `src/overlay/view.rs`
- Test: `#[cfg(test)]` in `src/overlay/selection.rs`

**Interfaces:**
- Consumes: `Frozen`, `Selection`, `WindowInfo` (Task 6), Geometrie (Task 2), Erkenntnisse aus `docs/superpowers/notes/etappe-0.md`
- Produces:
  - `enum OverlayMode { Region, Window }`
  - `SelectionState::new(mode: OverlayMode, displays: Vec<DisplayInfo>, windows: Vec<WindowInfo>)` mit `mouse_down(display: u32, p: PointF)`, `mouse_move(display: u32, p: PointF)`, `mouse_up(&mut self) -> Option<Selection>`, `cancel(&mut self) -> Selection`, `highlight(&self, display: u32) -> Option<RectF>`, `size_label(&self) -> Option<String>`. Punkte sind lokal zum Monitor.
  - `fn run_overlay(frozen: Frozen, mode: OverlayMode, settings: &Settings, cx: &mut App) -> Task<(Frozen, Selection)>`

- [ ] **Step 1: Tests schreiben**

| Test | Zusicherung |
|---|---|
| `drag_in_any_direction_selects` | Ziehen von (50,40) nach (10,20) ergibt `Region { rect: 10/20/40/20 }` |
| `drag_stays_on_start_display` | Bewegung mit negativen Koordinaten wird am Rand des Startmonitors begrenzt |
| `label_shows_pixels` | 100×50 Punkte bei Faktor 2 ergibt `"200 × 100"` |
| `frontmost_window_wins` | bei zwei überlappenden Fenstern wird das erste der Liste hervorgehoben |
| `window_across_displays_is_clipped_for_highlight` | `highlight` liefert pro Monitor nur den sichtbaren Teil |
| `click_on_desktop_in_window_mode_keeps_waiting` | `mouse_up` ohne Fenster darunter liefert `None` |
| `cancel_mid_drag` | `cancel` liefert `Cancelled` |

- [ ] **Step 2: Fehlschlag prüfen**, `cargo test selection`, dann **implementieren**, dann erneut laufen lassen. Erwartet: 7 passed.
- [ ] **Step 3: `view.rs` implementieren.** Ein `WindowKind::PopUp`-Fenster pro Monitor wie im Test aus Task 1. Standbild als `RenderImage` (GPUI erwartet BGRA, also Kanäle tauschen). Abdunkeln mit 35 % Schwarz außerhalb der Auswahl, Fadenkreuz über die volle Breite und Höhe, Maße neben dem Mauszeiger. Esc und Rechtsklick brechen ab. Alle Fenster teilen sich eine `Entity<SelectionState>` und schließen gemeinsam. Wird ein Monitor während der Auswahl getrennt, gilt das als Abbruch.
- [ ] **Step 4: Von Hand prüfen.** Die Liste aus Task 1, Step 3 erneut durchgehen, dazu Abdunkeln und Fadenkreuz einzeln abschalten.
- [ ] **Step 5: Commit** `feat: add selection overlay`

---

### Task 8: Library-Fenster

**Files:**
- Create: `src/ui/mod.rs`, `src/ui/app.rs`, `src/ui/library_window.rs`, `src/ui/strings.rs`
- Modify: `src/main.rs`
- Test: `tests/library_model.rs`

**Interfaces:**
- Consumes: alles aus Task 3 bis 7
- Produces:
  - `struct LibraryModel` (GPUI-Entity) mit `visible(&self) -> &[usize]`, `set_query(&mut self, q: String, cx)`, `select(&mut self, id: &str, extend: bool, cx)`, `selected(&self) -> Vec<&Entry>`, `added(&mut self, entry: Entry, cx)`, `rename_selected(&mut self, name: &str, cx) -> Result<(), StoreError>`, `delete_selected(&mut self, cx) -> Result<(), StoreError>`
  - `struct AppState` (GPUI-Global) mit `start_capture(mode: CaptureMode, cx: &mut App)`. Hotkeys, Knöpfe und Menü rufen nur diese Funktion auf.

- [ ] **Step 1: Tests mit `gpui::TestAppContext` schreiben**

| Test | Zusicherung |
|---|---|
| `new_capture_is_first_and_selected` | nach `added` steht der Eintrag vorn und ist als einziger ausgewählt |
| `new_capture_clears_a_search_that_hides_it` | Suche `"xyz"` aktiv: nach `added` ist die Suche leer und der Eintrag sichtbar |
| `selection_drops_hidden_entries` | durch die Suche ausgeblendete Einträge sind nicht mehr ausgewählt und werden von `delete_selected` nicht gelöscht |
| `failed_rename_keeps_old_name` | leerer Name liefert `Err`, Anzeige unverändert |

- [ ] **Step 2: Fehlschlag prüfen**, `cargo test --test library_model`, dann `LibraryModel` **implementieren**, dann erneut laufen lassen. Erwartet: 4 passed.
- [ ] **Step 3: Fenster bauen** nach der Skizze im Design, ohne Seitenleiste, Timer, Teilen, Format, Größe und Rahmen (spätere Etappen).
  - Oben: `Bereich | Fenster | Bildschirm`, rechts die Suche. Unten: Name, „1 von 7 ausgewählt“, Zoomregler 100 bis 400.
  - Raster zeilenweise über `uniform_list`, darunter Name und Dateigröße. Vorschaubilder kommen aus dem Hintergrund-Executor, bis dahin eine graue Fläche.
  - Heller und dunkler Modus folgen dem System.
  - Tasten: Cmd+C kopieren, Cmd+F Suche, Cmd+A alles, Rücktaste löschen, Enter umbenennen, Pfeiltasten bewegen, Cmd+, Einstellungen, Cmd+Q beenden.
  - Leere Library: „Noch keine Screenshots. Nimm oben einen Bereich, ein Fenster oder den Bildschirm auf.“
  - Defekte Einträge: Hinweiszeile „2 Einträge konnten nicht gelesen werden“ mit Knopf „Im Finder zeigen“.
- [ ] **Step 4: Herausziehen anschließen.** `on_drag` am Vorschaubild, danach `external_drag_payload` mit `prepare_drag_file` für alle ausgewählten Einträge. Ein nicht ausgewähltes Bild wird beim Ziehen zuerst ausgewählt. Beim Start `cleanup_drag_files` mit 24 Stunden.
- [ ] **Step 5: `start_capture` anschließen.** Aufnahme im Hintergrund-Executor, Overlay und Oberfläche im Vordergrund. Danach je nach `after_capture` Library nach vorn oder im Hintergrund bleiben. Bei `PermissionMissing`: Dialog „Rustndrag darf den Bildschirm noch nicht aufnehmen.“ mit Knopf „Systemeinstellungen öffnen“ (`x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture`) und dem Hinweis, dass danach ein Neustart der App nötig sein kann. Andere Fehler als Meldung im Fenster mit Ursache.
- [ ] **Step 6: Leistung prüfen.** `examples/fill_library.rs <ordner> 5000` erzeugt Testeinträge, die Umgebungsvariable `RUSTNDRAG_LIBRARY` überschreibt den Library-Ordner. `RUSTNDRAG_LIBRARY=<ordner> cargo run --release`. Erwartet: Fenster in unter 2 Sekunden, Scrollen und Tippen in der Suche ohne Ruckeln.
- [ ] **Step 7: Von Hand prüfen.** Aufnehmen in allen drei Modi, Herausziehen in Finder, Mail, Slack und Browser, zwei Bilder zugleich, Einfügen in Vorschau.
- [ ] **Step 8: Commit** `feat: add library window`

---

### Task 9: Hotkeys und Einstellungen

**Files:**
- Create: `src/hotkeys.rs`, `src/ui/settings_window.rs`
- Modify: `src/ui/app.rs`, `src/ui/strings.rs`
- Test: `#[cfg(test)]` in `src/hotkeys.rs`

**Interfaces:**
- Consumes: `Settings` (Task 4), `AppState::start_capture` (Task 8)
- Produces:
  - `fn parse_hotkey(s: &str) -> Result<HotKey, HotkeyError>`, Schreibweise `"cmd+shift+KeyA"`
  - `enum HotkeyError { Invalid, NeedsModifier, Duplicate(CaptureMode), Taken }`
  - `struct Hotkeys` mit `apply(&mut self, settings: &Settings) -> Vec<(CaptureMode, HotkeyError)>` und `mode_for(&self, event_id: u32) -> Option<CaptureMode>`

- [ ] **Step 1: Tests schreiben:** `parses_modifiers_and_key`, `rejects_key_without_modifier` (`"KeyA"` ergibt `NeedsModifier`), `rejects_garbage` (`"cmd+"` ergibt `Invalid`), `reports_duplicates` (gleiche Kombination für zwei Modi ergibt `Duplicate`, der erste bleibt aktiv). Die Registrierung liegt dafür hinter einem kleinen Trait `Registrar`.
- [ ] **Step 2: Fehlschlag prüfen**, `cargo test hotkeys`, dann **implementieren**, dann erneut laufen lassen. Erwartet: 4 passed. Der `GlobalHotKeyManager` entsteht auf dem Hauptthread. Ereignisse kommen über `set_event_handler` in einen Kanal, den ein GPUI-Task liest. Nur `HotKeyState::Pressed` löst aus.
- [ ] **Step 3: Einstellungsfenster bauen.** Alle Felder aus `Settings`, Hotkey-Felder nehmen die nächste Tastenkombination auf und haben „Löschen“. Bei `Taken` steht daneben „Schon von einer anderen App belegt“. Jede Änderung wird sofort gespeichert und wirkt sofort.
- [ ] **Step 4: Beenden regeln.** Library-Fenster schließen beendet die App nur, wenn kein Hotkey gesetzt ist. Klick auf das Dock-Symbol (`on_reopen`) öffnet das Fenster wieder.
- [ ] **Step 5: Von Hand prüfen.** Hotkey aus einer Vollbild-App, zweimal schnell hintereinander, bei geschlossenem Library-Fenster, nach Neustart.
- [ ] **Step 6: Commit** `feat: add global hotkeys and settings`

---

### Task 10: App-Paket und Entwicklungssignatur

**Files:**
- Create: `resources/Info.plist`, `resources/icon.icns`, `scripts/dev-cert.sh`, `scripts/bundle.sh`, `README.md`

**Interfaces:**
- Produces: `scripts/bundle.sh` erzeugt `dist/Rustndrag.app`. Die Identität kommt aus `RUSTNDRAG_SIGN_IDENTITY`, Vorgabe `Rustndrag Dev`.

- [ ] **Step 1: `Info.plist` schreiben.** `CFBundleIdentifier` `app.rustndrag.Rustndrag`, `LSMinimumSystemVersion` `14.0`, `CFBundleShortVersionString` `0.1.0`, `NSHighResolutionCapable` true, `NSScreenCaptureUsageDescription` „Rustndrag nimmt damit deine Screenshots auf.“ Dazu ein eigenes, schlichtes Icon.
- [ ] **Step 2: `dev-cert.sh` schreiben.** Erzeugt ein selbst signiertes Codesigning-Zertifikat `Rustndrag Dev` und importiert es in den Login-Schlüsselbund. Existiert es schon, passiert nichts. **Vor dem Ausführen den Nutzer fragen**, weil es den Schlüsselbund ändert.
- [ ] **Step 3: `bundle.sh` schreiben.** `cargo build --release --target aarch64-apple-darwin`, Paket zusammenstellen, `codesign --force --options runtime --sign "$RUSTNDRAG_SIGN_IDENTITY"`. Fehlt die Identität, bricht das Skript mit Hinweis auf `dev-cert.sh` ab. Es weicht nie auf eine andere Identität oder Ad-hoc aus.
- [ ] **Step 4: Prüfen.** `scripts/bundle.sh && codesign --verify --strict dist/Rustndrag.app && codesign -dvv dist/Rustndrag.app 2>&1 | grep Authority`. Erwartet: `Authority=Rustndrag Dev`.
- [ ] **Step 5: Berechtigung prüfen.** App starten, Aufnahme erlauben, Quelltext minimal ändern, neu bauen, starten. Erwartet: keine erneute Nachfrage. Dann die Erlaubnis entziehen und auslösen. Erwartet: Erklärung statt schwarzem Bild.
- [ ] **Step 6: README** mit Bauen, Signieren und Speicherorten. **Commit** `feat: add app bundle and dev signing`

---

### Task 11: Weitergabe an den anderen Mac

Braucht die Developer ID des Nutzers auf diesem Mac. Bis dahin ruht nur dieser Task.

**Files:**
- Create: `scripts/release.sh`
- Modify: `README.md`

- [ ] **Step 1: `release.sh` schreiben.** Verlangt `RUSTNDRAG_SIGN_IDENTITY` (beginnt mit `Developer ID Application:`) und `RUSTNDRAG_NOTARY_PROFILE`. Enthält die Identität `gesperrte firma`, bricht es ab. Ablauf: `bundle.sh` mit `--timestamp`, `ditto -c -k --keepParent`, `xcrun notarytool submit --wait`, `xcrun stapler staple`, erneut zippen nach `dist/Rustndrag-0.1.0.zip`.
- [ ] **Step 2: Der Nutzer** installiert die Developer ID und legt einmalig selbst das Profil an: `xcrun notarytool store-credentials rustndrag-notary`. Zugangsdaten landen nie im Repo.
- [ ] **Step 3: Ausführen und prüfen.** Das Hochladen zu Apple vorher vom Nutzer bestätigen lassen. `spctl -a -vv dist/Rustndrag.app`. Erwartet: `accepted`, `source=Notarized Developer ID`.
- [ ] **Step 4: Auf dem anderen Mac prüfen.** Zip übertragen, App nach `/Applications`, starten, Aufnahme erlauben, in allen drei Modi aufnehmen, in Mail ziehen. Damit ist Etappe 1 fertig.
- [ ] **Step 5: Commit** `feat: add notarized release script`

---

## Bewusst später

- **Etappe 2:** Editor samt „Editor öffnen“ nach der Aufnahme, Export als PNG und JPEG.
- **Etappe 3:** alles aus der Etappenliste im Design. Drei Punkte aus dem Design standen dort in keiner Etappe und kommen ebenfalls hierher: Sortieren nach Name und Größe, große Vorschau mit Leertaste, Auslöseton.
