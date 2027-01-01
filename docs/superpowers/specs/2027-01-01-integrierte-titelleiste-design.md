# Integrierte Titelleiste und schwebende Leisten: Design

Stand: 2027-01-01. Status: am 2027-01-01 freigegeben [N] und gebaut.

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer gesagt oder gewählt, **[V]** Vorschlag, dem der Nutzer nicht widersprochen hat, **[E]** Entscheidung des Autors.

Vorlage war die Seite „Neu: integrierte Titelleiste“ in `design/rustndrag.figcraft`. Seit dem Bau zeigen die normalen Ansichten dort diesen Stand, die Seite ist entfernt. Widersprechen sich Bild und Text, gilt dieser Text.

## Absicht

Viele heutige Mac-Apps haben keine abgesetzte Titelleiste mehr, sie geht in die Oberfläche über. Rustndrag soll auch so aussehen [N]. Nebenbei bekommen die Bilder der Library mehr Platz.

## Ziele

- Library, Editor und Einstellungen haben keine eigene Titelleiste mehr.
- Die Fußzeile der Library wird durch schwebende Leisten ersetzt.
- Jede heutige Funktion bleibt erreichbar. Nur die Anzahl ohne Auswahl und ohne Suche fällt weg, siehe „Auswahlleiste“.
- Das Fenster verhält sich weiter wie jedes Mac-Fenster: verschieben, Doppelklick, Vollbild, graue Ampelknöpfe im Hintergrund.

## Geprüfte Wege

Gezeichnet waren acht Varianten der Library.

| Weg | Abwägung |
|---|---|
| **A: Ampelknöpfe in der Werkzeugleiste** | kleinster Umbau, alle Beschriftungen bleiben. **Gewählt** [N] |
| Kapseln wie im Finder, Suche in der Mitte, schmale Leiste, ein Aufnahmeknopf | näher an anderen Apps, aber versteckte Suche, unbeschriftete Aufnahme oder ein Klick mehr |
| Seitenleiste links, Details rechts | Platz für Ordner oder Angaben, kosten heute aber eine Spalte |

Für unten: drei Kapseln, eine Leiste in der Mitte oder **eine Leiste nur bei Auswahl, links, plus Zoom rechts** [N].

Für gescrollte Bilder oben: feste Fläche, durchscheinend, alles schwebend oder **ein sanfter Verlauf** [N]. Ein Weichzeichner wie bei Apple scheidet aus: In GPUI 0.3.0 war keiner für Inhalte im Fenster zu finden.

## Gemeinsam für alle drei Fenster

- Die Titelleiste ist durchsichtig, und der Inhalt reicht bis an den oberen Rand (`appears_transparent`).
- Die Ampelknöpfe bleiben die echten von macOS, nur an neuer Stelle: links 20 Punkt, senkrecht mittig in der oberen Zeile [E].
- Die obere Zeile ist 52 Punkt hoch, in den Einstellungen 44 [E].
- **Verschieben:** Freie Flächen der oberen Zeile verschieben das Fenster. Knöpfe und Felder tun das nicht, auch nicht der Griff zum Herausziehen. Dazu steckt jedes Bedienelement der Zeile in `title_row::control` [E].
- **Doppelklick** auf freie Flächen tut, was in den Systemeinstellungen für Titelleisten gewählt ist [E].
- **Vollbild:** Die Ampelknöpfe sind dort nicht zu sehen, der Inhalt rückt auf 12 Punkt an den linken Rand [E].
- Der Fenstertitel bleibt gesetzt, für Mission Control, Menü „Fenster“ und Bedienungshilfen [E].
- Das Verhalten steht an einer Stelle, die alle drei Fenster benutzen [E].

## Library

### Obere Zeile

Ampelknöpfe, daneben Bereich, Fenster, Bildschirm, rechts die Suche mit Lupe. Breiten und Beschriftungen bleiben wie heute [N].

### Raster und Verlauf

- Das Raster füllt das ganze Fenster. Die erste Reihe beginnt ungescrollt bei 68 Punkt: 52 für die obere Zeile und der heutige Abstand von 16.
- Der Verlauf liegt über dem Raster und unter der Bedienung, von 0 bis 68 Punkt. Er hat die Farbe des Fensters und wird gleichmäßig schwächer: ganz deckend erst am Rand, etwa 62 % auf Höhe der Knöpfe, 0 bei 68 [N]. Ungescrollt verdeckt er nichts [V]. Der erste Entwurf deckte neben den Knöpfen noch über 90 % und wirkte in der echten App dort schwarz. Der Nutzer wollte die Bilder durchscheinen sehen, ein wenig wie Glas bei Apple.
- Knöpfe und Suche bekommen eine deckende Fläche, damit kein Bild durchscheint [V].
- Klicks in der oberen Zeile treffen nie ein Bild darunter. Scrollen geht dort weiterhin [E].
- Unten endet das Raster mit 68 Punkt freiem Platz. So lassen sich auch die letzten Namen über die Leisten scrollen [V].
- Springt die Auswahl zu einem Bild, per Pfeiltaste oder nach einer Aufnahme, liegt es danach zwischen oberer Zeile und Leisten, nicht darunter [E]. Ist die Zeile höher als dieser Platz, steht ihr Anfang unter der oberen Zeile, und das Ende liegt unter den Leisten [E].
- Der Rollbalken beginnt unter der oberen Zeile [E].
- Bis zum unteren Fensterrand sind Bilder zu sehen. GPUI lässt Zeilen weg, die erst im unteren Innenabstand beginnen, deshalb zeichnet das Raster dort eine Zeile mehr [E].

### Auswahlleiste unten links

Sie schwebt 16 Punkt vom linken und unteren Rand, ist 44 Punkt hoch und hat runde Enden und einen Schatten.

| Zustand | Inhalt |
|---|---|
| nichts ausgewählt, keine Suche | keine Leiste [N] |
| nichts ausgewählt, Suche mit Treffern | kleine Kapsel „6 Treffer“ [N] |
| ein Bild | Namensfeld, „1 von 16“, Bearbeiten, Kopieren |
| mehrere Bilder | „3 von 16 ausgewählt, ⌘C kopiert nur das erste Bild“, Kopieren |
| App wird beendet | „Wird beendet…“, auch ohne Auswahl, sonst nichts [V] |

- **Bearbeiten und Kopieren sind nur Symbole** [N], Stift und zwei Blätter. Der Tooltip nennt den Namen, beim Kopieren mit Kürzel: „Kopieren (⌘C)“. Bedienungshilfen bekommen denselben Namen.
- **Kopieren** tut dasselbe wie ⌘C im Raster, **Bearbeiten** dasselbe wie ein Doppelklick. Eine offene Eingabe im Namensfeld gilt vorher, wie heute beim Verlassen des Felds [E].
- Nach einem Klick auf ein Symbol hat wieder das Raster die Tastatur, damit Pfeiltasten und Leertaste weitergehen [E].
- **Namensfeld:** Enter im Raster springt hinein, Enter und Verlassen übernehmen, Esc verwirft. Alles wie heute.
- Die Leiste erscheint und verschwindet ohne Animation [E].
- Zwischen Anzahl und Symbolen steht ein dünner Trenner. Die Symbole bekommen unter der Maus eine eigene Farbe, weil sie keine Beschriftung haben [E].
- Verschwindet ein Feld oder Knopf mit dem Fokus, bekommt das Raster die Tastatur. Sonst wirkten ⌘F und die Pfeiltasten nicht mehr [E].
- **Doppelklick auf ein Bild, über dem dabei die Leiste erscheint:** Der zweite Klick gehört weiter dem Bild und öffnet den Editor, in der Leiste löst er nichts aus. Beginnt ein Doppelklick auf der Leiste, gilt er der Leiste. Herausziehen mit dem zweiten Druck geht an dieser Stelle nicht, es passiert dann nichts [E].
- **Treffer:** Die Kapsel ist 36 Punkt hoch wie der Zoom und steht auf derselben Höhe [E]. Sie erscheint, solange im Suchfeld etwas steht, und weicht der Auswahlleiste, sobald ein Bild ausgewählt ist. Ohne Treffer gibt es keine Kapsel, das sagt schon der Text in der Mitte [E].
- **Folge der Wahl:** Ohne Auswahl und ohne Suche steht nirgends mehr, wie viele Bilder da sind. Heute steht dort „0 von 16 ausgewählt“.

### Zoom unten rechts

Der Regler schwebt immer, 16 Punkt vom rechten Rand, 36 Punkt hoch, mittig zur Auswahlleiste. Das Wort „Zoom“ entfällt sichtbar und bleibt als Name für Bedienungshilfen [V].

Klicks auf beide Leisten treffen nie ein Bild darunter, Scrollen geht weiter [E].

### Schmales Fenster

Die kleinste Breite bleibt 620 Punkt. Unter 760 Punkt [E]

- ist das Namensfeld 130 statt 180 Punkt breit [V],
- steht bei mehreren Bildern nur „3 von 16“, der ganze Satz steht im Tooltip [V].

### Hinweise und leere Library

- Fehler und defekte Einträge stehen wie heute direkt unter der oberen Zeile [V]. Solange einer zu sehen ist, beginnt das Raster darunter, mit dem heutigen Abstand und ohne Verlauf. Sonst lägen die Bilder unter dem Hinweis [E]. Die Stelle beim Scrollen bleibt dabei gleich, ein oben angeschnittenes Bild bleibt angeschnitten [E].
- Die Texte für leere Library, keine Treffer und Laden stehen weiter in der Mitte, bei einem Hinweis in der Mitte des Platzes darunter [E].

## Editor

- Obere Zeile: Ampelknöpfe, Werkzeuge, in der Mitte der Name des Bildes, rechts Original, Herausziehen, Kopieren [V].
- Die zweite Zeile mit Farbe und Linie oder Schriftgröße bleibt oben. Schwebend würde sie das Bild verdecken, das gerade bearbeitet wird [V].
- Der Name ist gedämpft, wird bei Bedarf gekürzt und folgt einer Umbenennung sofort. Unter 900 Punkt Fensterbreite entfällt er, darüber ist er höchstens so breit wie das Fenster minus 780 Punkt, sonst berührte er die Werkzeuge [E]. Er lässt sich hier nicht ändern.
- Meldungen liegen weiter über dem Bild, unter den beiden Zeilen.

## Einstellungen

„Einstellungen“ steht mittig in der oberen Zeile, auf derselben Fläche wie der Rest. Darunter bleibt alles gleich. Die obere Zeile scrollt nicht mit [E].

## Technik

- **Symbole:** eigene, einfache SVG im Code, gezeichnet über `Icon::data` aus `gpui-component`. Die App hat bisher keine Bilddateien für die Oberfläche und braucht dafür keine [E].
- **Raster:** oberer und unterer Rand als Innenabstand der Liste. GPUI rechnet ihn beim Springen zu einem Eintrag ein.
- **Neue Texte** in `locales/de.yml` und `en.yml`: „Bearbeiten“ / „Edit“ und die kurze Anzahl „%{selected} von %{total}“ / „%{selected} of %{total}“, dazu die Treffer mit Ein- und Mehrzahl: „1 Treffer“, „6 Treffer“ / „1 result“, „6 results“.
- **Fenstergrößen:** Die Titelleiste zählt jetzt zum Inhalt. Die Zahlen bleiben trotzdem: Library anfangs 960 × 680, mindestens 620 × 360, Editor anfangs 1100 × 760, mindestens 640 × 420, Einstellungen 810 hoch. Die zuerst geplanten 780 reichten nicht, der Inhalt ließ sich um 6 Punkt scrollen [E].

Zuerst wird in der echten App ausprobiert, ob Verschieben, Doppelklick, Vollbild und die Lage der Ampelknöpfe funktionieren. Die Testplattform von GPUI kann Fenster nicht verschieben. Geht etwas davon nicht, wird vor dem Weiterbauen gefragt [E].

## Prüfung

**Automatisch**

- Auswahlleiste: Inhalt für kein, ein und mehrere Bilder, beim Suchen mit 0, 1 und mehreren Treffern und beim Beenden, auf Deutsch und Englisch.
- Kopieren und Bearbeiten über die Symbole tun dasselbe wie ⌘C und Doppelklick, eine offene Eingabe im Namensfeld geht nicht verloren.
- Ein Klick auf obere Zeile oder Leisten ändert die Auswahl nicht.
- Erstes und letztes Bild liegen nach dem Springen im freien Bereich, mit und ohne Hinweis.
- Breiten 620, 759 und 760 Punkt: Nichts überlappt.
- Der Name im Editor folgt einer Umbenennung und entfällt unter 900 Punkt.

**Von Hand in der echten App, mit eigener Test-Library**

- Verschieben, Doppelklick, Vollbild, Fenster im Hintergrund, in allen drei Fenstern.
- Scrollen mit hellen und dunklen Bildern, im hellen und im dunklen Modus.
- Vergleich mit der Vorlage in FigCraft.
- Englische Texte im kleinsten Fenster.

## Nicht enthalten

- Ordner, Seitenleiste, Details zum Bild, mehrere Bilder auf einmal kopieren.
- Neue Tastenkürzel, auch keins für Bearbeiten.
- Änderungen an Overlay, Schnellvorschau und Menüs.
- Ein Weichzeichner.

## Zum Abschluss

- In FigCraft: „Ansichten dunkel“ und „Ansichten hell“ auf den gebauten Stand bringen, die Leisten als Bausteine anlegen, den alten Baustein „Titelleiste“ und die Seite „Neu: integrierte Titelleiste“ entfernen. Neu als Ansicht sind: gescrollt, Suche ohne Auswahl und kleinstes Fenster [E].
- `docs/images/library.png` für die README neu aufnehmen, mit erfundenen Testbildern in einer eigenen Library [N]. Die Ampelknöpfe stammen aus einer zweiten Aufnahme desselben Fensters, weil es beim Foto nicht vorn war.
- Im Hauptdesign verweist die Stelle zum Namensfeld „unten im Fenster“ auf diese Spec.
- Statustabelle in `CLAUDE.md` ergänzen.
