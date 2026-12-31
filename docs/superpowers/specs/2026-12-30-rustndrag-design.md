# Rustndrag: Design

Stand: 2026-12-30. Status: vom Nutzer freigegeben, vor der Umsetzung des Plans.

Kennzeichnung: **[N]** hat der Nutzer so gesagt oder gewählt. **[V]** ist ein Vorschlag aus dem Gespräch, dem nicht widersprochen wurde. **[E]** ist eine Entscheidung des Autors, die der Nutzer beim Lesen prüfen soll.

## Absicht

Der Nutzer arbeitet mit SnapNDrag Pro (4.5.6) und möchte dasselbe auf einem anderen Mac nutzen, kann die App dort aber nicht mehr laden [N]. Im deutschen App Store ist sie nicht mehr gelistet. Rustndrag baut sie in Rust mit GPUI nach [N], im Funktionsumfang möglichst vollständig [N].

Am wichtigsten sind dem Nutzer [N]:

1. eine Library, in der alle Screenshots liegen,
2. Aufnahme von Bereich, einzelnem Fenster oder ganzem Bildschirm,
3. direkt danach zuschneiden und einfache Formen und Text ergänzen.

## Ziele

- Vom Hotkey bis zum fertigen, annotierten Bild in einer anderen App ohne Umweg über den Finder.
- Jede Aufnahme landet ohne Nachfrage in der Library.
- Das Original bleibt immer erhalten, jede Bearbeitung ist rücknehmbar.
- Die App läuft auf einem zweiten Mac, nicht nur auf dem Entwicklungsrechner.

## Nicht-Ziele

- Import der bestehenden SnapNDrag-Library [N].
- Registrierung, Werbung, AppleScript, Anbindung an EasyCrop, FileChute und andere Yellow-Mug-Apps [V].
- Windows, Linux, App Store, Cloud-Sync, Videoaufnahme, Scroll-Aufnahme, OCR [E].

## Was ein Fehlschlag wäre

- Eine Aufnahme geht verloren oder ein Original wird überschrieben.
- Das Auswählen eines Bereichs fühlt sich träge an.
- Es dauert mehr Schritte als in SnapNDrag, bis ein Bild in einer anderen App liegt.

## Rahmenbedingungen

- Der Ziel-Mac ist der gleiche wie der Entwicklungs-Mac [N]: Apple Silicon, dort läuft macOS 27.3.1. Mindestversion der App ist macOS 14 [V], kein Intel-Build.
- Rust, GPUI 0.3 mit `gpui-component` 1.2 [E]. Beide sind auf crates.io veröffentlicht (geprüft am 2026-12-30: `gpui` 0.3.0, `gpui-component` 1.2.0). GPUI bringt eine Schnittstelle zum Herausziehen von Dateien (`external_drag_payload`) und Fenster über allen anderen (`WindowKind::PopUp`) mit. Beides reicht auf macOS aus, das hat Etappe 0 an einem MacBook mit eingebautem Display gezeigt; mehrere Monitore sind noch ungeprüft (`docs/superpowers/notes/etappe-0.md`). `Cargo.toml` legt beide Versionen zusammen fest: `gpui` auf genau 0.3.0, `gpui-component` auf genau 1.2.0.
- Oberflächen entstehen in GPUI. Wo GPUI eine Systemfunktion nicht anbietet (Fensterebene, Menüleiste, Teilen, Drucken, notfalls Herausziehen), ist ein schmaler nativer Aufruf über `objc2` erlaubt [E].
- Aufnahme über ScreenCaptureKit.
- Vergleichsmaßstab ist SnapNDrag Pro 4.5.6, installiert auf dem Entwicklungs-Mac. Der Umfang steht vollständig in diesem Dokument.
- macOS verlangt die Berechtigung „Bildschirmaufnahme“. Sie hängt an der Code-Signatur, deshalb muss jeder Build mit derselben Identität signiert werden.
- **Signatur:** Der Nutzer hat eine eigene Developer ID, die auf diesem Mac noch nicht installiert ist [N]. Entwickelt wird mit einem selbst erstellten lokalen Zertifikat [E]. Für die Weitergabe an den anderen Mac wird mit der eigenen Developer ID signiert und notarisiert. Die Identität ist eine Build-Einstellung. Das auf diesem Mac vorhandene Zertifikat der Firma des Nutzers wird nicht verwendet [E]. Nach dem Wechsel der Identität muss die Berechtigung einmal neu erteilt werden.
- Oberfläche auf Deutsch, Texte an einer Stelle gesammelt [E].
- Kein Netzwerkzugriff, keine Telemetrie [E].
- Eigener Name und eigenes Icon. Keine Grafiken, Klänge oder Dateien aus SnapNDrag [E].

## Ansätze

| | Idee | Vorteil | Nachteil |
|---|---|---|---|
| **A (gewählt [N])** | Alles in GPUI. Die Auswahl läuft auf einem Standbild in einem Vollbildfenster pro Monitor. | Volle Kontrolle über die Auswahl, fast alles in einer Technik. | Das Bild friert während der Auswahl ein. Mehrere Monitore und Vollbild-Spaces brauchen Feinarbeit. |
| B | Apples `screencapture` übernimmt die Auswahl. | Wenig Arbeit, zuverlässig. | Keine eigene Optik, „letzte Auswahl“ nicht möglich. |
| C | Auswahlfenster nativ in AppKit. | Volle Kontrolle, Bild läuft live weiter. | Zwei Oberflächentechniken, am meisten systemnaher Code. |

**Rückfallebene:** Scheitert der Test aus Etappe 0, wird nur die Auswahl auf C umgestellt. Sie liegt deshalb hinter einer schmalen Schnittstelle: Aufnahmemodus hinein, Bild plus Metadaten oder Abbruch heraus.

## Aufnahme

**Modi:** Bereich, Fenster, Bildschirm, Bildschirm mit Timer (Standard 5 Sekunden, Countdown sichtbar, aber nicht im Bild), letzte Auswahl, letztes Fenster.

**Ablauf bei Bereich und Fenster**

1. Die eigenen Fenster verschwinden, alle Monitore werden aufgenommen.
2. Pro Monitor liegt das Standbild abgedunkelt über allem, mit Fadenkreuz.
3. Bereich: aufziehen. Der gewählte Teil ist hell, die Maße in Pixeln stehen daneben. Loslassen nimmt auf. Eine Auswahl bleibt auf einem Monitor [E].
4. Fenster: Das Fenster unter dem Mauszeiger wird hervorgehoben, ein Klick nimmt es auf. Es wird einzeln aufgenommen, verdeckte Teile sind also vollständig enthalten. Die Aufnahme entsteht beim Klick und darf vom Standbild leicht abweichen [E]. Ruht der Mauszeiger kurz auf einem Fenster, erscheint es in der Auswahl vollständig vorn, auch wenn andere es verdecken [N]. Das ist nur Anzeige: Die echten Fenster bleiben, wo sie sind, und ein Klick trifft immer das Fenster, das dort wirklich vorn liegt [E].
5. Esc bricht jederzeit ab, ohne Eintrag in der Library.

**Bildschirm** nimmt den Monitor unter dem Mauszeiger auf. Optional alle Monitore, dann ein Eintrag pro Monitor [E].

**Letzte Auswahl** nimmt denselben Bereich sofort neu auf. Gibt es den Monitor oder das Fenster nicht mehr, startet die normale Auswahl.

**Optionen:** Mauszeiger im Bild (an), Fensterschatten (aus), Auslöseton (aus), Abdunkeln (an), Fadenkreuz (an). Die Vorgaben entsprechen SnapNDrag. Der Mauszeiger erscheint nur in Bildschirm- und Fensteraufnahmen, das Standbild für die Auswahl und damit jede Bereichsaufnahme ist immer ohne ihn.

**Hotkeys** wirken systemweit, sind für jeden Modus frei belegbar und anfangs aus, wie im Original.

**Nach der Aufnahme** kommt das Library-Fenster nach vorn und die neue Aufnahme ist markiert. In den Einstellungen lässt sich stattdessen „Editor öffnen“ oder „im Hintergrund bleiben“ wählen [E].

**Fehlende Berechtigung:** Die App erklärt, was fehlt, öffnet auf Klick die passende Systemeinstellung und weist auf einen eventuell nötigen Neustart hin. Ein leeres oder schwarzes Bild wird nie still gespeichert.

## Library

```
┌──────────────────────────────────────────────────────────────┐
│ [Bereich|Fenster|Bildschirm]  [Timer 5 s ▾]    [Suche…] [⇪]  │
├──────────────┬───────────────────────────────────────────────┤
│ Alle      97 │  ┌───────┐  ┌───────┐  ┌───────┐              │
│ Ohne O.   72 │  │       │  │       │  │       │              │
│ Arbeit     9 │  └───────┘  └───────┘  └───────┘              │
│ Steuer     3 │  Karte      Hotel      Hotel 2                │
│ Hawaii     7 │  1,8 MB     1,7 MB     1,2 MB                 │
│ Papierk.  21 │                                               │
├──────────────┴───────────────────────────────────────────────┤
│ Name [Karte      ]  Format [PNG ▾]  Größe [100 %▾] Rahmen [–]│
│                    1 von 7 ausgewählt           ──●── Zoom   │
└──────────────────────────────────────────────────────────────┘
```

Der Aufbau folgt SnapNDrag, die Optik ist aktuelles macOS mit hellem und dunklem Modus [E].

- **Ordner:** eine Ebene, jede Aufnahme liegt in höchstens einem Ordner. „Alle“, „Ohne Ordner“ und „Papierkorb“ sind fest. Verschieben per Ziehen auf den Ordner. Beim Löschen eines Ordners wandern die Bilder nach „Ohne Ordner“ [E].
- **Ansichten:** Raster mit stufenloser Größe und Liste. Sortierung nach Datum, Name oder Größe, optional nach Datum gruppiert.
- **Suche:** filtert beim Tippen in Name, App-Name und Fenstertitel.
- **Papierkorb:** Löschen verschiebt dorthin, Zurücklegen ist möglich. Geleert wird nur von Hand und mit Rückfrage.
- **Umbenennen:** einzeln im Namensfeld unten im Fenster, mehrere mit Name plus fortlaufender Nummer (Startwert, Mindeststellen, älteste zuerst).
- **Neue Aufnahmen** heißen `screenshot_1`, `screenshot_2` und so weiter. Präfix und Stellenzahl sind einstellbar.
- **Leertaste** öffnet eine große Vorschau, **Doppelklick** den Editor [E].

**Speicherung**

- Ort: `~/Pictures/Rustndrag Library/`. Pro Aufnahme ein Ordner mit unverändertem Original (PNG), Metadaten, Annotationen und gerendertem Ergebnis, falls bearbeitet.
- Metadaten: Name, Zeitpunkt, Modus, App-Name, Fenstertitel, Pixelmaße, Retina-Faktor, Ordner, Papierkorb-Status, Ausgabeoptionen.
- Originale bleiben verlustfrei und in voller Auflösung, der Platzbedarf ist in Ordnung (Vergleich: rund 680 Aufnahmen brauchen in SnapNDrag 619 MB) [E].
- Metadaten und Annotationen sind lesbare Textdateien. Diese Dateien sind die Wahrheit, ein Suchindex darf ein beliebiges Format haben und lässt sich daraus jederzeit neu aufbauen.
- Geschrieben wird erst in eine temporäre Datei, dann umbenannt. Ein defekter Eintrag wird angezeigt und übersprungen, nie gelöscht.
- Die Library muss mit 5.000 Einträgen flüssig scrollen. Vorschaubilder entstehen im Hintergrund.

## Editor

Eigenes Fenster pro Aufnahme.

```
┌──────────────────────────────────────────────────────────────┐
│ [Auswahl][Zuschneiden] [▭][◯][→][T][Marker][Unschärfe][☺]    │
│ Farbe ■  Linie ━ 3                  [Kopieren] [Fertig]      │
├──────────────────────────────────────────────────────────────┤
│                        (das Bild)                            │
└──────────────────────────────────────────────────────────────┘
```

- **Werkzeuge:** Zuschneiden, Rechteck, Oval, Pfeil, Text, Textmarker, Weichzeichnen, Emoji. Der Pfeil ist eine Ergänzung [V], im Original wurde er nicht gefunden.
- **Eigenschaften:** Farbe, Linienstärke, Schriftgröße. Die zuletzt benutzten Werte bleiben erhalten.
- **Objekte** bleiben auch nach dem Schließen auswählbar, verschiebbar, skalierbar und löschbar, mit Rückgängig und Wiederholen.
- **Zuschneiden** verändert nur den sichtbaren Ausschnitt und lässt sich später wieder aufziehen. Annotationen behalten ihre Position am Original.
- **Speichern** passiert laufend. „Annotationen verwerfen“ stellt das Original wieder her.
- **Weichzeichnen** muss im Export unumkehrbar sein. Exporte enthalten nie das Original oder versteckte Ebenen.
- Anzeige und Export stimmen überein. Der Export hat immer die volle Pixelauflösung.

## Ausgabe

- **Herausziehen** aus Library, Editor und schwebendem Fenster in jede App, die Bilddateien annimmt. Übergeben wird eine Datei mit dem Namen der Aufnahme.
- **Kopieren** legt das Bild in die Zwischenablage.
- **Teilen** über das macOS-Teilen-Menü, **Drucken** über den macOS-Dialog.
- **Export** als PNG oder JPEG (Qualität einstellbar, Standard 75), auch für mehrere Aufnahmen.
- **Größe** (100, 75, 50, 25 % oder eigener Wert) und **Rahmen** (keiner, 1, 2, 4 Pixel) gelten pro Aufnahme und für jede Ausgabe [E].

Ausgegeben wird immer der bearbeitete Stand.

## Drumherum

- **Menüleisten-Symbol** mit allen Aufnahmemodi. Optional läuft die App ganz ohne Dock-Symbol.
- **Schwebendes Fenster:** eine Aufnahme als kleines Fenster über allen anderen, in Größe und Deckkraft verstellbar, optional in jedem Space.
- **Start beim Login**, anfangs aus.
- **Fenster schließen** beendet die App nicht, wenn Menüleisten-Symbol oder Hotkeys aktiv sind [E].

## Reihenfolge

| Etappe | Inhalt | Fertig, wenn |
|---|---|---|
| **0 Test** | Wegwerf-Prototyp: Standbild-Auswahl auf mehreren Monitoren und über Vollbild-Apps, Herausziehen in Mail und Finder | klar ist, ob A trägt oder die Auswahl auf C wechselt |
| **1 Kern** | Bereich, Fenster, Bildschirm, Hotkeys, Library mit Raster und Suche, Herausziehen, Kopieren, App-Paket, am Ende Signatur mit Developer ID und Notarisierung | der Nutzer damit auf dem anderen Mac aufnehmen und Bilder weitergeben kann |
| **2 Editor** | alle Werkzeuge, Zuschneiden, Export | Aufnehmen, Annotieren und Herausziehen am Stück klappt |
| **3 Rest** | Ordner, Papierkorb, Liste, Gruppierung, Stapel-Umbenennen, Timer, letzte Auswahl, Rahmen, Skalierung, Teilen, Drucken, Menüleiste, schwebendes Fenster, Login-Start | die Liste oben vollständig ist |

Bis Etappe 3 gibt es Löschen nur als Verschieben in den macOS-Papierkorb [E]. Jede Etappe bekommt einen eigenen Plan.

## Prüfung

- Automatisch: Speicherformat, Umgang mit defekten Einträgen, Suche, Umbenennen, Koordinaten bei Retina und mehreren Monitoren, Rendering gegen Referenzbilder.
- Von Hand: Berechtigung, Auswahl auf mehreren Monitoren mit verschiedener Auflösung, Vollbild-Spaces, Herausziehen in Finder, Mail, Slack und Browser.

## Dem Umsetzer überlassen

Crate-Auswahl für Aufnahme, Hotkeys und Menüleiste, Modulschnitt, Dateiformat der Metadaten, Suchindex, Rendering-Technik des Exports, genaue Farben, Abstände und Icons.
