# Designdatei in FigCraft: Design

Stand: 2027-01-01. Status: vom Nutzer freigegeben, umgesetzt.

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer, **[V]** unwidersprochener Vorschlag, **[E]** Entscheidung des Autors.

## Absicht

Änderungen am Aussehen werden künftig zuerst in FigCraft besprochen [N]. Dafür gibt es die heutige Oberfläche als bearbeitbare Datei.

## Entscheidungen

- **Eine Datei im Repo:** `design/rustndrag.figcraft` [V]. So gehört zu jedem Stand des Codes ein Stand des Designs.
- **Echte Ebenen statt Screenshots** [V]. Screenshots wären schneller, ließen sich aber nicht ändern.
- **Vier Seiten** [E]: „Ansichten dunkel“, „Ansichten hell“, „Bausteine“, „Grundlagen“.
- **Bausteine als Komponenten** [V], die Ansichten benutzen Kopien davon. Ohne sie müsste jede Änderung mehrfach gemacht werden.
- **Farben als Variablen mit den Modi Dunkel und Hell** [V]. Sie heißen wie im Code, ihre Beschreibung nennt die Herkunft [E].
- **Ansichten** [V]: Library (gefüllt, ein und mehrere Bilder ausgewählt, leer, ohne Treffer, mit Fehlern), fehlende Berechtigung, Editor (Objekt markiert, Zuschneiden, Text, Speichern fehlgeschlagen), Einstellungen (Vorgaben, Eingabefehler), Overlay (Bereich, Fenster). Alles dunkel, die Hauptansichten auch hell.
- **Texte auf Deutsch** [V], aus `locales/de.yml`.
- **Neutrale Platzhalterbilder** [V], weil das Repository öffentlich ist.
- **Ablauf** [V]: erst in FigCraft besprechen, dann Spec, dann Code. Danach wird die Datei nachgezogen. Die Regel steht in `CLAUDE.md`.
- **Steuerung über `figcraft-cli mcp`**, beschränkt auf den Ordner `design/` [E]. Sie arbeitet ohne Fenster: Das offene Fenster lehnt `design/` ab, solange in FigCraft ein anderer Agentenordner eingestellt ist. Der Port 7100 verlangt eine Anmeldung und wird nicht gebraucht.
- **Schrift SF Pro mit `opsz` 17 und −0,25 Punkt Zeichenabstand bei 14 Punkt** [E]. Damit sind Texte so breit wie in der App.
- **App-Icon als Komponente** auf der Seite „Bausteine“, seit dem [neuen App-Icon](2027-01-02-app-icon-design.md) [N].

## Genauigkeit

Maße und Farben stammen aus dem Code und aus `gpui-component` 1.2.0. Mit der laufenden App verglichen ist nur die dunkle Library. Editor, Einstellungen, Overlay und alle hellen Ansichten sind nicht mit der App verglichen. Ampelknöpfe und Berechtigungshinweis zeichnet macOS, sie sind angenähert. Seit der [integrierten Titelleiste](2027-01-01-integrierte-titelleiste-design.md) gibt es keine eigene Titelleiste mehr, die Ansichten sind nachgezogen.

## Nicht enthalten

- Änderungen am Code oder am Aussehen der App.
- Englische Ansichten, Menüs, Tooltips, Schnellvorschau, Zustände unter dem Mauszeiger.
- Ein automatischer Abgleich zwischen Datei und Code.
