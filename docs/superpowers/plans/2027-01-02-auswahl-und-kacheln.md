# Markierung aufheben und Kacheln ohne Rahmen: Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans. Steps use checkbox syntax.

**Goal:** In der Library lässt sich die Markierung aufheben, und nicht markierte Bilder liegen ohne Rahmen auf dem Hintergrund.

**Architecture:** `LibraryModel::clear_selection` leert nur die Auswahl. Das Raster ruft es bei Esc und beim Druck neben alle gezeichneten Kacheln auf. Ein `TileLook` beschreibt das Aussehen einer Kachel, für das Raster und für gelöschte Kacheln.

**Tech Stack:** Rust, GPUI.

**Spec:** `docs/superpowers/specs/2027-01-02-auswahl-und-kacheln-design.md`

## Global Constraints

- Maße und Abstände der Kacheln bleiben gleich. Linie: 1 Punkt, `theme.input`, außen um das Bild.
- Keine neuen Texte, keine neuen Clippy-Hinweise, Kommentare auf Deutsch.

## Review Focus

- Klick auf den Rollbalken: Die Markierung bleibt (Task 1).
- Unfertiger Name beim Klick ins Leere: Er wird gespeichert (Task 1).
- Esc bei offener Vorschau: Nur die Vorschau schließt sich (Task 1).
- Doppelklick in eine Lücke: Er öffnet keinen Editor (Task 1).
- Gelöschte Kachel ohne Vorschau: Sie behält beim Ausblenden ihre Fläche (Task 2).

### Task 1: Markierung aufheben

**Files:** `src/ui/model.rs`, `src/ui/preview.rs`, `src/ui/grid.rs`; Tests: `src/ui/library_window/tests/deselecting.rs`, `src/ui/library_window/tests.rs`

**Produces:** `LibraryModel::clear_selection(&mut self, cx)`, `Preview::is_wanted(&self) -> bool` für `grid`.

- [x] Tests schreiben: Lücke, Rand, unter der letzten Zeile, ⌘ und ⇧, Platz neben einem schmalen Bild, Leiste, Rollbalken, Esc mit und ohne Vorschau und in den Feldern, unfertiger Name, Pfeiltaste danach. Sie scheitern.
- [x] Umsetzen, Tests laufen durch, `a_short_last_row_at_the_edge_takes_clicks` erwartet neben dem Bild jetzt keine Auswahl.
- [x] Commit.

### Task 2: Kacheln

**Files:** `src/ui/grid.rs`, `src/ui/debris.rs`; Tests: `src/ui/library_window/tests/tiles.rs`

**Produces:** `enum TileLook { Bare, Framed, Selected }`, `tile_frame(thumb_size: f32, look: TileLook, cx: &App) -> Div`, `Remains::look`.

- [x] Tests schreiben: Fläche und Linie je Zustand in beiden Modi, gleiche Maße beim Markieren, ohne Vorschau. Sie scheitern.
- [x] Umsetzen, Tests laufen durch.
- [x] Commit.

### Task 3: Design und Dokumentation

- [x] Komponenten in `design/rustndrag.figcraft`, `DESIGN.md`, `CLAUDE.md`, Spec nachziehen.
- [x] `cargo test`, `cargo clippy --all-targets`, `cargo +stable fmt --check`, `scripts/bundle.sh`, Prüfung in der App mit Test-Library.
- [x] Commit, Review des ganzen Branches.
