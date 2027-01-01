# Vorbereitung für ein öffentliches Repository: Design

Stand: 2027-01-01. Status: vom Nutzer freigegeben, umgesetzt. Öffentlich unter `tredmann/rustndrag` [N].

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer, **[V]** unwidersprochener Vorschlag, **[E]** Entscheidung des Autors.

## Absicht

Der Nutzer möchte den Quellcode öffentlich auf GitHub stellen [N]. Dabei werden alle Dateien und die ganze Historie sichtbar. Am Verhalten der App ändert sich nichts.

## Entscheidungen

- **Lizenz:** MIT [N], in `LICENSE` und `Cargo.toml`.
- **Autor:** In allen Commits steht die private Adresse des Nutzers [N], auch in neuen.
- **Firma:** Ihr Name steht weder in den Dateien noch in der Historie [V]. Die Historie wird dafür einmal umgeschrieben. Das ist gefahrlos, weil noch nichts hochgeladen ist. Alle Commits bekommen dadurch neue Kennungen.
- **Gesperrte Zertifikate:** Die Sperre bleibt, die Namen stehen jetzt in `scripts/identity.local`, einer pro Zeile [V]. Git ignoriert die Datei. Groß- und Kleinschreibung zählt nicht, leere Zeilen und solche mit `#` am Anfang auch nicht [E].
- **Ohne diese Datei** ist kein Name gesperrt [E]. Auch dann wählt kein Skript selbst eine Identität aus. Lässt sich die Datei nicht lesen, bricht das Skript ab [E].
- **SnapNDrag:** README und `CLAUDE.md` nennen es als Vorbild und stellen klar, dass es keine Verbindung zum Hersteller gibt [V].
- **Specs, Pläne und `CLAUDE.md`** bleiben im Repository [V].
- `Cargo.toml` verhindert mit `publish = false` ein versehentliches Veröffentlichen auf crates.io [E].

## Nicht enthalten

- Das Hochladen selbst. Es braucht eine eigene Zustimmung.
- Eine fertige App zum Herunterladen. Dafür fehlen die Notarisierung und eine Liste der Lizenzen aller Abhängigkeiten.
- Übersetzung von README, Specs oder Oberfläche. Die Oberfläche ist inzwischen übersetzt, siehe [mehrsprachige Oberfläche](2027-01-01-mehrsprachigkeit-design.md), die README englisch, siehe [englische README](2027-01-01-englische-readme-design.md).

## Prüfung

- Ein gesperrter Name wird abgelehnt, ein anderer angenommen, auch ohne die Datei.
- Alle Tests laufen, das Paket lässt sich bauen und signieren.
- In keinem Commit stehen noch Firmenname oder Firmenadresse. Der Inhalt der Dateien ist vor und nach dem Umschreiben gleich.
