# Etappe 0: Ergebnisse des Wegwerf-Tests (2026-12-30)

**Entscheidung: Ansatz A trägt.** Auswahl und Herausziehen bleiben in GPUI.

Geprüft vom Nutzer an einem MacBook (M1 Max, eingebautes Display, 3456 × 2234 Retina).

| Prüfung | Ergebnis |
|---|---|
| Standbild deckt Menüleiste und Dock ab, ohne Versatz | Ja |
| Erscheint über einer Vollbild-App, ohne den Space zu wechseln | Ja |
| Esc wirkt sofort, ohne vorherigen Klick | Ja, nach der Korrektur unten |
| Aufziehen ist flüssig | Ja |
| Herausziehen in Finder, Mail und Browser-Upload | Ja |
| Mehrere Monitore | **Nicht geprüft**, kein zweiter Monitor angeschlossen |
| Zeit bis zum ersten Bild unter 200 ms | **Kein Messwert notiert**, in Task 7 nachmessen |

## Erkenntnisse für Task 7 und 8

- **Overlays nur über `cx.defer` schließen.** Während eines Fenster-Events hat GPUI das eigene Fenster aus der App-Liste entnommen. Ein `handle.update` darauf scheitert mit „window not found“. Im Test blieb das Overlay deshalb dauerhaft über dem Bildschirm. Fehler von `update` nie mit `let _ =` verschlucken.
- `WindowKind::PopUp` mit `focus: true`, danach `makeKeyWindow` über `objc2`. Ob der zusätzliche Aufruf nötig ist, wurde nicht getrennt geprüft.
- `cx.open_window` liefert einen `Task<Result<WindowHandle<V>>>`, das Fenster entsteht also asynchron.
- Monitor zuordnen: `u64::from(display.id()) == SCDisplay::display_id() as u64`.
- `RenderImage` erwartet BGRA. Die Version von `image` muss zu GPUI passen (0.25).
- Herausziehen: `on_drag` plus `external_drag_payload(ExternalDragPayload::Files(FileDragPaths::new([(pfad, false)])))` genügt, kein eigenes `NSDraggingSource`.

## Bauen

- GPUI 0.3.0 braucht Rust ab 1.100. Homebrew-Rust 1.99 steht hier zuerst im `PATH`, deshalb `PATH=$HOME/.cargo/bin:$PATH` voranstellen.
- Die Metal-Toolchain ist nicht installiert. Mit dem Feature `runtime_shaders` von `gpui_platform` geht es ohne sie.
