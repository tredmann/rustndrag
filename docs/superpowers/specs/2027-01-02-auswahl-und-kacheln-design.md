# Markierung aufheben und Kacheln ohne Rahmen: Design

Stand: 2027-01-02. Status: vom Nutzer freigegeben, umgesetzt, veröffentlicht mit 1.4.0.

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer, **[V]** unwidersprochener Vorschlag, **[E]** Entscheidung des Autors.

## Absicht

- Ist in der Library einmal ein Bild markiert, lässt sich der Zustand ohne Markierung praktisch nicht mehr herstellen [N]. Nur ⌘- oder ⇧-Klick auf das markierte Bild hebt sie heute auf, und das findet man kaum.
- Die Bilder sollen wie in SnapNDrag direkt auf dem Hintergrund liegen, ohne ständigen grauen Rahmen [N].

## Ansätze für ein markiertes Bild

- **A: graue Fläche und blauer Name, ohne blauen Rahmen.** Nah am Original, war die Empfehlung.
- **B: Fläche und Name grau, ganz wie im Original.** Am ruhigsten, fällt aber am wenigsten auf.
- **C (gewählt [N]): graue Fläche, blauer Rahmen und blauer Name.** Markierte Bilder bleiben wie heute, nur die übrigen verlieren ihren Rahmen.

## Markierung aufheben

- Ein Klick auf eine freie Stelle im Raster hebt die Markierung auf, wie im Finder [V]. Es gilt schon das Drücken der Maustaste, wie beim Markieren [E].
- Mit ⌘ oder ⇧ bleibt sie dabei stehen, damit ein Fehlklick keine Mehrfachauswahl zerstört [V].
- Frei ist alles außerhalb der Kacheln: die Lücken, der Rand und der Platz unter der letzten Zeile. Zur Kachel gehören weiterhin Name, Dateigröße und der leere Platz neben einem schmalen Bild, auch wenn dort keine Fläche mehr zu sehen ist [E]. So bleiben schmale Bilder leicht zu treffen.
- Klicks auf Leisten, obere Zeile und Rollbalken ändern die Markierung nicht [E].
- Esc schließt zuerst eine offene Vorschau und hebt sonst die Markierung auf [V]. In Such- und Namensfeld behält Esc seine Bedeutung [E].
- Ein noch nicht übernommener Name wird beim Klick ins Leere gespeichert, wie beim Klick auf ein anderes Bild [E].
- Ohne Markierung verschwindet die Auswahlleiste, und eine offene Vorschau schließt sich. Beides ist schon so festgelegt ([Titelleiste](2027-01-01-integrierte-titelleiste-design.md), [Schnellvorschau](2026-12-31-schnellvorschau-design.md)).
- Die Pfeiltasten machen beim zuletzt angesteuerten Bild weiter [V].

## Kacheln

Entwurf in FigCraft, hell und dunkel, vom Nutzer freigegeben [N].

| Zustand | Aussehen |
|---|---|
| nicht markiert | keine Fläche, kein Rahmen; 1 Punkt dünne Linie in der Farbe `input` außen um das Bild [N] |
| markiert | wie bisher: Fläche `muted`, Rahmen 2 Punkt und Name in Auswahlblau, keine dünne Linie [N] |
| ohne Vorschau | behält Fläche und grauen Rahmen, sonst stünde der Text lose im Raum [V] |
| lädt noch | leerer Platz; eine graue Kachel würde beim Scrollen aufblitzen [V] |

- Die dünne Linie trennt dunkle Bilder vom dunklen und weiße vom hellen Hintergrund [N]. Sie gehört nur zur Anzeige und nie zum ausgegebenen Bild [E].
- Größen und Abstände bleiben gleich, beim Markieren springt nichts [V].
- Beim Herausziehen verblasst die Linie mit dem Bild. Beim Löschen blendet eine nicht markierte Kachel ohne Fläche aus [E].

## Umsetzung

- `LibraryModel` bekommt eine Funktion, die die Auswahl leert und den Ausgangspunkt für die Pfeiltasten behält.
- `grid.rs`: Klick ins Leere und Esc; `tile_frame` kennt Kacheln mit und ohne Fläche, auch für `debris.rs`.
- `design/rustndrag.figcraft`: Komponente „Kachel“ nach dem Entwurf, die Ansichten folgen ihr. „Kachel, gezogen“ ist markiert und bleibt, wie sie ist.
- `DESIGN.md`: Abschnitte zu Kachel, Linien und Tiefe. Die Statustabelle in `CLAUDE.md` bekommt eine Zeile.

## Prüfung

- Automatisch: Klick in Lücke, Rand und unter die letzte Zeile; mit ⌘ und ⇧; Klick auf Kachel, Leiste und Rollbalken; Esc mit und ohne Vorschau und in den Feldern; unfertiger Name; Pfeiltaste danach; Fläche und Linie je Zustand; unveränderte Maße beim Markieren.
- Von Hand in der App mit eigener Test-Library: Aussehen hell und dunkel mit sehr dunklen und weißen Bildern, Esc bei offener Vorschau, Herausziehen und Löschen.

## Nicht enthalten

- Auswahl durch Aufziehen eines Rahmens mit der Maus.
- Ein Menüpunkt „Auswahl aufheben“.

Release und README-Bild waren zuerst ausgenommen. Nach der Prüfung in der App hat der Nutzer das Release beauftragt [N]. Es wird 1.4.0, weil neue Funktionen dazukommen, und das README-Bild ist dafür erneuert [E].
