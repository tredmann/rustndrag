# App-Icon in Kirsche: Design

Stand: 2027-01-02. Status: vom Nutzer freigegeben, umgesetzt, noch nicht veröffentlicht.

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer, **[V]** unwidersprochener Vorschlag, **[E]** Entscheidung des Autors.

## Absicht

Das App-Icon bekommt eine andere Farbe [N]. Der Nutzer hat es fertig geliefert: statt der flachen Fläche in Lagune (`#00A3C4`) eine in Kirsche mit Vignette, innen `#F32A52`, am Rand `#B50B2C`. Formen, Größen und Deckkraft bleiben wie beim [bisherigen Icon](2027-01-02-app-icon-design.md).

## Ansätze

- **A (gewählt [N]): gelieferte PNGs und SVG übernehmen, `icon.icns` mit `scripts/icon.sh` daraus bauen.** Quelle und Ergebnis passen sicher zusammen.
- **B: die gelieferte `icon.icns` kopieren.** Sie könnte von den PNGs im Repository abweichen.
- **C: das alte Icon selbst umfärben.** Mögliche Abweichungen von der Vorlage.

## Entscheidungen

- Die Dateien in `resources/icon/` sind unverändert die gelieferten [N].
- In `design/rustndrag.figcraft` bekommt die Ebene „Fläche“ der Komponente „App-Icon“ denselben Verlauf wie das SVG [N]. Die Farben sind weiterhin keine Variablen [E].
- `DESIGN.md` nennt Kirsche statt Lagune. Die Regel bleibt: Die Farbe des Icons kommt nicht in die Oberfläche [N].
- Die Wellen im README-Bild werden ebenfalls kirschrot [N], in denselben Formen und Helligkeitsstufen wie vorher [E].
- Das Fenster im README-Bild ist nicht neu fotografiert, sondern aus dem vorhandenen Bild übernommen [E]. Die Library sieht unverändert aus, und der alte Hintergrund samt Schatten ließ sich genau herausrechnen. Das war ein einmaliger Schritt ohne Skript im Repository. Der Ablauf in `DEVELOPMENT.md` gilt weiter.

## Nicht enthalten

- Farben oder Symbole der Oberfläche.
- Ein Release. Die installierte App zeigt das neue Icon erst mit der nächsten Version.
- Eigene Varianten des Icons für dunkle oder getönte Darstellung in macOS.
