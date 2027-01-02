# Neues App-Icon: Design

Stand: 2027-01-02. Status: vom Nutzer freigegeben, umgesetzt, veröffentlicht mit 1.1.1.

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer, **[V]** unwidersprochener Vorschlag, **[E]** Entscheidung des Autors.

> Die Farbe ist ersetzt: Seit [App-Icon in Kirsche](2027-01-02-icon-kirsche-design.md) ist die Fläche kirschrot mit Vignette. Alles andere gilt weiter.

## Absicht

Der Nutzer hat ein fertiges Icon geliefert, das das bisherige ersetzt [N]: eine Fläche in Lagune (`#00A3C4`), darauf ein halbtransparenter weißer Bildschirm und ein weißer Ausschnitt. Bisher waren es Eckmarken mit orangem Pfeil auf Dunkelgrün.

## Ansätze

- **A (gewählt [V]): gelieferte PNGs ins Repository, `icon.icns` daraus bauen.** Das Icon bleibt genau wie geliefert, alle Größen sind enthalten.
- **B: nur die gelieferte `icon.icns` kopieren.** Ihr fehlen 16 und 32 Pixel in einfacher Auflösung, und `scripts/icon.sh` würde sie beim nächsten Lauf mit dem alten Icon überschreiben.
- **C: in `scripts/icon.swift` nachzeichnen.** Mehr Arbeit und mögliche Abweichungen von der Vorlage.

## Entscheidungen

- Die PNGs und `icon-macos-1024.svg` liegen unverändert in `resources/icon/` [V]. Rand und Schatten sind in den PNGs enthalten; bei 16 und 32 Pixeln ist das Symbol etwas größer und die hintere Form deckender.
- `scripts/icon.sh` baut daraus `resources/icon.icns`. `scripts/icon.swift` entfällt [V].
- In `design/rustndrag.figcraft` liegt das Icon als Komponente „App-Icon“ auf der Seite „Bausteine“ [N], aus dem SVG als bearbeitbare Ebenen und deshalb ohne Schatten [E]. Seine Farben sind keine Variablen, weil sie im Code nicht vorkommen und in Hell und Dunkel gleich sind [E].
- Das Icon wird mit dem Repository unter MIT veröffentlicht [V].

## Nicht enthalten

- Farben oder Symbole der Oberfläche.
- Ein Release. Die installierte App zeigt das neue Icon erst mit der nächsten Version.
- Eigene Varianten des Icons für dunkle oder getönte Darstellung in macOS.
