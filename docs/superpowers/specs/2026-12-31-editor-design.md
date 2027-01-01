# Editor, Etappe 2a: Design

Stand: 2026-12-31. Status: umgesetzt. Am 2027-01-01 vom Nutzer von Hand geprüft und freigegeben.

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer, **[V]** unwidersprochener Vorschlag, **[E]** Entscheidung des Autors.

## Absicht

Der Nutzer schneidet Screenshots nach der Aufnahme am häufigsten zu, hebt Stellen mit Rechtecken hervor, schreibt Text dazu und setzt manchmal Pfeile [N]. Genau das soll Rustndrag jetzt können, vom Aufnehmen bis zum Weitergeben ohne andere App.

## Umfang

Etappe 2 ist geteilt [N]:

- **2a (diese Spec):** Editor-Fenster, Zuschneiden, Rechteck, Text, Pfeil, Kopieren und Herausziehen des bearbeiteten Bildes.
- **2b (eigene Spec):** Oval, Textmarker, Weichzeichnen, Emoji-Werkzeug, Export als PNG oder JPEG.

**Nicht in 2a:**

- Gefülltes Rechteck und Texthintergrund. Der Nutzer verwendet einen roten Rahmen ohne Füllung und Text direkt auf dem Bild [N].
- Unkenntlichmachen. Das kommt mit dem Weichzeichnen in 2b.
- Mehrere Objekte zugleich markieren, Objekte kopieren, Reihenfolge ändern, drehen.
- Freie Farbwahl, Wahl der Schriftart.

**Fehlschlag wäre:** Das Original geht verloren oder ändert sich. Etwas Weggeschnittenes gelangt doch in eine ausgegebene Datei. Library und ausgegebenes Bild zeigen verschiedene Stände.

## Ansätze

| | Idee | Vorteil | Nachteil |
|---|---|---|---|
| **A (gewählt [N])** | Ein Zeichenweg: derselbe Code zeichnet Objekte im Fenster und in der Datei. | Anzeige und Ausgabe stimmen überein, jedes Werkzeug wird einmal gebaut. | Flüssigkeit bei großen Bildern muss erst gemessen werden. |
| B | GPUI zeichnet im Fenster, eigener Code die Datei. | Flüssiges Verschieben ist sicher. | Text und Linien können abweichen, jedes Werkzeug wird doppelt gebaut. |
| C | Markieren-Werkzeug von macOS einbetten. | Wenig Arbeit. | Objekte bleiben nicht dauerhaft änderbar, scheidet aus. |

**Zuerst ein Wegwerf-Test** [V]: ein Bild mit 5120 × 2880 Pixeln und 20 Objekten, eines wird verschoben. Ziel sind 60 Bilder pro Sekunde, unter 30 gilt Ansatz A als gescheitert. Dazwischen geht es mit A weiter, und der Nutzer erfährt den Messwert [E]. Das Bild selbst muss dafür nicht bei jedem Schritt neu gezeichnet werden, nur die Objekte darüber. Scheitert der Test, geht die Wahl zurück an den Nutzer.

Ergebnis vom 2026-12-31 (M1 Max): Verschieben 118 Bilder pro Sekunde, großes Rechteck aufziehen mindestens 117. Selbst wenn jedes Mal alles neu gezeichnet wird, sind es noch 75. Ansatz A gilt damit. Gezeichnet wird mit CoreGraphics und CoreText von macOS [E].

## Fenster und Ablauf

```
┌────────────────────────────────────────────────────┐
│ [Auswahl] [Zuschneiden] [▭] [→] [T]                │
│ Farbe ■   Linie ━ 3      [Original] [⠿] [Kopieren] │
├────────────────────────────────────────────────────┤
│                    (das Bild)                      │
└────────────────────────────────────────────────────┘
```

- **Doppelklick** in der Library öffnet den Editor [V]. Jede Aufnahme hat höchstens ein Editor-Fenster, ein weiterer Doppelklick holt es nach vorn [E]. Mehrere Aufnahmen können zugleich offen sein.
- In den Einstellungen gibt es nach der Aufnahme zusätzlich die Wahl **„Editor öffnen“**, wie im Hauptdesign vorgesehen. Standard bleibt die Library. Entstehen bei einer Aufnahme mehrere Bilder, öffnet sich stattdessen die Library [E].
  - Scheitert die Aufnahme ganz oder teilweise, öffnet sich kein Editor, sondern wie bisher die Library mit der Meldung [E].
  - Ein unbekannter Wert dieser Einstellung, etwa aus einer neueren Version, gilt als Standard. Die übrigen Einstellungen bleiben erhalten [E].
- Der Fenstertitel ist der Name der Aufnahme und folgt einem Umbenennen [E].
- Das Bild wird in das Fenster eingepasst, aber nie über seine wirkliche Größe hinaus vergrößert. ⌘+ und ⌘− ändern die Ansicht zwischen 10 und 800 %, ⌘0 passt wieder ein. Ist das Bild größer als das Fenster, lässt es sich mit dem Trackpad oder Mausrad schieben [E].
  - Die Stufen sind 10, 25, 50, 75, 100, 150, 200, 400 und 800 %, gezoomt wird um die Fenstermitte. 100 % heißt ein Bildpixel je Gerätepixel. ⌘= vergrößert ebenfalls, weil ⌘+ sonst auf manchen Tastaturen ⇧ verlangt. Ein eingepasstes Bild bleibt es auch, wenn sich die Fenstergröße ändert [E].
  - Rund um das Bild bleiben 16 Punkte frei, auch eingepasst und am Ende des Schiebens. Sonst wären Griffe am Bildrand nicht zu erreichen [E].
- Weitere Editor-Fenster öffnen sich versetzt zum zuletzt geöffneten, nicht genau darüber [E].
- ⌘W oder der rote Knopf schließt das Fenster. Esc schließt es nie [E].
- Wird die Aufnahme in der Library gelöscht, schließt sich ihr Editor [E].
- Für eine Aufnahme, die es nicht mehr gibt oder die gerade gelöscht wird, öffnet sich kein Editor, ebenso wenig während des Beendens [E].
- Das Original wird beim Öffnen einmal gelesen. Ändert es eine andere App danach, zeigt der Editor bis zum nächsten Öffnen noch das alte Bild. Kopieren und Herausziehen benutzen das neue [E].
- Lässt sich das Original nicht lesen, steht der Grund im Fenster statt des Bildes [E].
- Ein Editor zählt wie die Library als eigenes Fenster: Solange einer offen ist, endet die App nicht von selbst [E].

## Werkzeuge

| Werkzeug | Taste [V] | Bedienung |
|---|---|---|
| Auswahl | A [E] | Klick markiert, Ziehen verschiebt, Griffe ändern die Größe |
| Zuschneiden | Z | Rahmen aufziehen, Enter übernimmt, Esc bricht ab |
| Rechteck | R | aufziehen; mit ⇧ wird es ein Quadrat |
| Pfeil | P | vom Anfang zur Spitze ziehen; mit ⇧ in 45°-Schritten |
| Text | T | hinklicken und tippen |

Die Tasten in dieser Tabelle sind ersetzt, es gelten V, C, R, A und T: siehe [mehrsprachige Oberfläche](2027-01-01-mehrsprachigkeit-design.md).

- Nach dem Zeichnen ist das neue Objekt markiert und das Werkzeug wieder „Auswahl“ [V].
- Ein Klick ohne Ziehen erzeugt weder Rechteck noch Pfeil [E].
- Als Ziehen zählt eine Bewegung ab 3 Punkten. Wer beim Auswählen weniger wackelt, verschiebt nichts [E].
- Griffe gehen vor Objekten und haben ebenfalls 6 Punkte Spielraum [E].
- Wird ein Rechteck mit der Maus gezeichnet, verschoben oder in der Größe geändert, rastet es so ein, dass seine Linie ganze Bildpixel bedeckt. Dasselbe gilt beim Ändern der Linienstärke. Sonst wären ungerade Linien unscharf. Pfeile rasten nicht ein [E].
- Ein Ziehen endet auch, wenn die Maus außerhalb des Fensters losgelassen wird. Schließen und Beenden übernehmen es, andere Tasten als Esc und ⇧ wirken so lange nicht auf die Objekte [E].
- Zeichnende Werkzeuge, auch Zuschneiden und Text, heben die Markierung auf. Sonst träfe eine neue Farbe noch das vorige Objekt. „Auswahl“ lässt sie stehen [E].
- Als Ziehen zählen nur Bewegungen der Maus und absichtliches Scrollen oder Zoomen. Verschiebt sich die Bildfläche von selbst, etwa durch eine neue Fenstergröße, bewegt sich kein Objekt [E].
- Kleine Objekte bleiben mit der Maus verschiebbar: Seiten unter 36 Punkten haben keinen mittleren Griff. Sind beide Seiten kürzer als 32 Punkte, rücken die Eckgriffe nach außen, ebenso die Griffe eines so kurzen Pfeils [E].
- Ein Pfeil wird nie kürzer als ein Bildpixel. Zieht man ein Ende genau auf das andere, bleibt die letzte sichtbare Form [E].
- Bei überlappenden Objekten trifft der Klick das oberste, neuere liegen oben. Ein Rechteck wird nur an seiner Linie getroffen, mit 6 Punkten Spielraum, damit Objekte darin erreichbar bleiben [E].
- Das Rechteck hat acht Griffe, der Pfeil je einen an Anfang und Spitze. Text hat keine Griffe, seine Größe ändert die Schriftgröße [E].
- Löschtaste entfernt das markierte Objekt, Pfeiltasten verschieben es um 1 Pixel, mit ⇧ um 10. Esc bricht ein laufendes Ziehen ab, wechselt sonst zurück zur „Auswahl“ und hebt danach die Markierung auf [E].
- Objekte dürfen über den Bildrand ragen, ausgegeben wird nur, was im sichtbaren Ausschnitt liegt [E].
- Die Buchstaben-Tasten gelten nicht, während Text getippt wird.

**Text**

- Enter macht eine neue Zeile. Ein Klick daneben, Esc oder ein anderes Werkzeug beendet die Eingabe und behält den Text. Umgebrochen wird nicht von selbst [E].
- Doppelklick auf einen Text ändert ihn, mit jedem Werkzeug außer „Zuschneiden“. Ein leerer Text verschwindet [E].
  - Leer heißt: nur Leerraum. Wird ein vorhandener Text so geleert, ist das Löschen ein Schritt. Ohne Änderung entsteht kein Schritt [E].
  - Ist noch nichts getippt, bleibt das Textwerkzeug, und der nächste Klick beginnt dort. Sonst beendet der Klick daneben nur die Eingabe, der Text ist danach markiert [E].
- Die erste Zeile liegt mittig auf dem Klick. Neben dem Bild beginnt kein Text, dort wäre er nicht zu sehen [E].
- Was getippt wird, steht bis zum Ende der Eingabe für sich: Speichern, Umbenennen oder eine Änderung von außen stören es nicht, und gespeichert wird erst danach. Ist das geänderte Objekt inzwischen von außen gelöscht, kommt Getipptes als neues dazu. Wurde nichts geändert, bleibt es weg, und es entsteht kein Schritt [E].
- Verliert das Fenster den Fokus, bleibt die Eingabe offen [E].
- Beim Tippen gelten Löschtaste, Pfeiltasten, Tabulator, ⌘A, ⌘C, ⌘X und ⌘V dem Text, ⌃⌘Leertaste öffnet die Emoji-Palette. Gelöscht und übersprungen wird immer ein ganzes sichtbares Zeichen [E].
  - Dazu die am Mac üblichen Tasten: ⌘← und ⌘→ oder Pos1 und Ende gehen an Anfang und Ende der Zeile, ⌘↑ und ⌘↓ des Textes, ⌥← und ⌥→ wortweise, mit ⇧ markieren sie. ⌥⌫ löscht das Wort davor, ⌥⌦ das dahinter, ⌘⌫ bis zum Zeilenanfang; ist etwas markiert, löschen sie nur das [E].
  - Als Wort zählen Buchstaben, Ziffern und jedes Emoji, nicht Leerraum und Satzzeichen. Ein Doppelklick im offenen Text markiert das Wort [E].
  - ⇧Tabulator tut nichts, damit der Fokus beim Text bleibt [E].
- T oder der Textknopf beendet beim Tippen den Text und behält das Werkzeug, für den nächsten Text [E].
- Die Einfügemarke blinkt nicht, und um den offenen Text liegt kein Rahmen [E].
- Die Ansicht folgt der Einfügemarke: Nach Tippen, Einfügen und Bewegen rückt sie gerade so weit, dass die Marke zu sehen ist, soweit sich das Bild schieben lässt. Wer selbst scrollt, bleibt dort bis zur nächsten Taste. Eine eingepasste Ansicht bewegt sich nicht [E].
- ⌘Z beim Tippen beendet die Eingabe und nimmt sie als Ganzes zurück. Steht in ihr nichts Neues, endet sie nur, und der Schritt davor bleibt. ⇧⌘Z beendet sie ebenfalls [E].
- Farbe und Schriftgröße ändern beim Tippen diesen Text, ohne die Eingabe zu beenden. Alles zusammen ist ein Schritt [E].
- In eingefügtem Text wird jede Art von Zeilenwechsel zu einer neuen Zeile. Steuerzeichen außer dem Tabulator entfallen [E].
- Schrift ist die Systemschrift, halbfett. Umlaute, Akzente über Tottasten und Emoji aus der macOS-Palette müssen funktionieren [E].
- Text mit gemischter Schreibrichtung, etwa Hebräisch in einem deutschen Satz, wird gezeichnet, aber nicht besonders unterstützt: Einfügemarke und Markierung können darin an der falschen Stelle stehen [E].
- Ein Tabulator, etwa aus eingefügtem Text, erscheint so breit wie ein Leerzeichen. CoreText kennt Tabstopps nur bis 336 Pixel, dahinter hätte er keine Breite [E].

**Eigenschaften**

- **Farbe:** Rot, Orange, Gelb, Grün, Blau, Violett, Schwarz, Weiß. Start ist Rot, für alle Werkzeuge gemeinsam [V], die Palette ist [E].
- **Linie:** 1, 2, 3, 5, 8 oder 12 Punkte, Start 3. Gilt für Rechteck und Pfeil, die Pfeilspitze wächst mit [E].
- **Schriftgröße:** 12, 16, 20, 28, 40 oder 64 Punkte, Start 20 [E].
- Punkte beziehen sich auf den Retina-Faktor der Aufnahme: 3 Punkte sind bei Faktor 2 im Bild 6 Pixel breit. So wirken Linien auf jedem Monitor gleich stark [E].
- Ist ein Objekt markiert, ändert die Auswahl dieses Objekt. Die zuletzt benutzten Werte bleiben für das nächste Mal erhalten, auch nach einem Neustart [V].
- Bei einem markierten Text und beim Textwerkzeug zeigt die Leiste die Schriftgröße, sonst die Linie. Ihre Höhe bleibt dabei gleich [E].

**Zuschneiden**

- Beim Zuschneiden ist das ganze Original zu sehen, außerhalb des Rahmens abgedunkelt. Der Rahmen hat acht Griffe und lässt sich verschieben, bleibt aber innerhalb des Bildes. Er ist mindestens 10 × 10 Pixel groß, ein kleineres Original begrenzt das weiter [E]. Auch nach einer fremden Änderung am Original kann weniger übrig bleiben; der Rest gehört zum gewählten Ausschnitt und gilt [E].
  - Ziehen außerhalb des Rahmens zieht einen neuen auf, innen verschiebt es ihn. Ist der Rahmen das ganze Bild, zieht es auch innen einen neuen auf, denn zu verschieben gäbe es nichts [E].
  - Der Rahmen liegt auf ganzen Bildpixeln. Mit ⇧ wird er an den Ecken ein Quadrat, soweit Platz und Mindestgröße es erlauben [E].
  - Ein Klick oder ein Ziehen ganz neben dem Bild ändert den Rahmen nicht [E].
  - Solange das Werkzeug gewählt ist, gehört die Maus dem Rahmen: Objekte sind zu sehen, aber nicht zu treffen, und ein Doppelklick öffnet keinen Text [E].
  - Beim Einschalten ist das ganze Original eingepasst, beim Verlassen der gültige Ausschnitt. Rückgängig und Wiederholen behalten einen gewählten Zoom [E].
  - Enter gilt dem Rahmen auch dann, wenn ein Knopf den Fokus hat; den drückt die Leertaste. Ein unberührter Rahmen ist kein Schritt, auch wenn sich der gespeicherte Zuschnitt inzwischen von außen geändert hat; die Änderung bleibt dann stehen. Ein Rahmen um das ganze Bild hebt den Zuschnitt auf [E].
  - ⌘Z und ⇧⌘Z verwerfen nur den Rahmen und beenden das Werkzeug. Erst der nächste Druck ändert den Verlauf [E].
  - Z oder der Knopf lässt einen schon offenen Rahmen stehen [E].
  - Der offene Rahmen steht für sich: Speichern, Umbenennen oder eine Änderung von außen stören ihn nicht [E].
- Ein Zuschnitt lässt sich später wieder aufziehen. Objekte behalten ihre Position am Original, wie im Hauptdesign.
- Außer beim Weitergeben gilt: Wer das Werkzeug mitten im Zuschneiden wechselt oder das Fenster schließt, verwirft den angefangenen Rahmen [E]. Bleibt das Fenster nach einem Fehler doch offen, bleibt auch der Rahmen [E].

**Rückgängig**

- ⌘Z und ⇧⌘Z für jede Änderung an Objekten, ihren Eigenschaften und am Zuschnitt. Ein Ziehen, eine gehaltene Pfeiltaste oder eine Texteingabe ist ein Schritt. Der Verlauf beginnt mit dem Stand beim Öffnen und gilt, bis das Fenster geschlossen wird [E].
  - Übernimmt der Editor einen Stand, den eine andere App verändert hat, ist das kein eigener Schritt [E].
  - Eine gehaltene Pfeiltaste speichert schon währenddessen, denn macOS meldet das Loslassen nicht in jedem Fall [E].
- **„Original“** entfernt alle Objekte und den Zuschnitt, ohne Rückfrage, weil auch das rücknehmbar ist [E].
  - Ein offener Text oder Zuschnittrahmen verfällt dabei, ⌘Z bringt den gespeicherten Stand davor zurück. Gibt es nichts Gespeichertes zu entfernen, ist der Knopf gesperrt, auch bei offenem Text oder Rahmen. Sonst ginge Getipptes unwiederbringlich verloren [E].

## Weitergeben

- **⌘C** und „Kopieren“ legen im Editor immer das ganze bearbeitete Bild in die Zwischenablage, auch wenn ein Objekt markiert ist. Während der Texteingabe kopiert ⌘C den markierten Text [E].
  - Während eines Ziehens mit der Maus tut ⌘C nichts, sonst ginge ein halb fertiger Stand hinaus [E].
- **Herausziehen** aus dem Editor geht über den Griff [⠿] in der Leiste, weil Ziehen auf dem Bild schon zeichnet und verschiebt [E].
  - Ein Druck auf den Griff übernimmt schon, was offen ist, auch wenn danach kein Ziehen folgt [E].
  - Ein Druck auf den gesperrten Griff zeigt den Grund, falls etwas gescheitert ist. Ließ sich die Datei nicht vorbereiten, versucht er es noch einmal [E].
- **Überall gilt der bearbeitete Stand:** Kopieren, Herausziehen, Vorschaubild, Dateigröße in der Library und Schnellvorschau. Ist eine offene Schnellvorschau gerade bei diesem Bild, zeigt sie den neuen Stand [E].
- Die Ausgabe hat die volle Auflösung des sichtbaren Ausschnitts und wartet, bis der neueste Stand fertig gezeichnet ist. Ein veralteter Stand wird nie ausgegeben [E].
- Ist beim Kopieren oder Herausziehen noch ein Zuschneiderahmen oder eine Texteingabe offen, wird sie vorher übernommen. Sonst ginge hinaus, was abgedunkelt schon wie entfernt aussieht [E].
  - Das gilt auch beim Weitergeben aus der Library, und dort nur für die Editoren der Aufnahmen, die wirklich hinausgehen. Ein Ziehen mit der Maus, das in so einem Editor noch läuft, wird wie beim Schließen übernommen. Ein unberührter Rahmen ist auch hier kein Schritt. Vorschaubild und Schnellvorschau beenden keine offene Eingabe [E].
- Der Griff im Editor ist erst benutzbar, wenn das Bild fertig ist. In der Library bleibt es bei höchstens 2 Sekunden Warten, danach bricht das Ziehen mit einer Meldung ab [E].
  - Dafür entsteht die Datei zum Herausziehen schon beim Öffnen und nach jedem Speichern oder Umbenennen. Das Ziehen bereitet sie trotzdem neu vor, damit es auch eine fremde Änderung am Original bemerkt [E].
  - Hat eine andere App die Datei schon bekommen, bleibt sie bis zum nächsten Ziehen, wie sie ist. Der Griff ist dann trotzdem frei [E].
  - War beim Drücken noch etwas offen, wartet auch das Ziehen aus dem Editor bis zu 2 Sekunden auf das Speichern [E].
  - Ist die Maustaste schon losgelassen, wenn das Ziehen an macOS gehen soll, beginnt in Editor und Library keines. Eine Meldung erscheint nur, wenn vorher auf die Dateien gewartet wurde [E]. Schließt sich der Editor, endet sein Ziehen ebenfalls [E].
- Solange sich ein Stand nicht speichern lässt, wird diese Aufnahme nirgends ausgegeben, auch nicht aus der Library. Eine Meldung nennt den Grund [E].
  - Vorschaubild und Schnellvorschau geben nichts weiter. Sie zeigen dann das letzte gespeicherte Bild [E]. Kurz nach einem gescheiterten Speichern kann darin noch das nicht gespeicherte Bild zu sehen sein; Kopieren und Herausziehen bleiben auch dann gesperrt [E].
- Wird mehrmals kurz nacheinander kopiert, gilt das letzte Kopieren, auch wenn ein früheres länger auf das Speichern wartet [E]. Das gilt über Library und alle Editoren hinweg, und auch ein im Editor kopierter Text löst ein noch wartendes Bild ab [E].
- Scheitert das Kopieren, bleibt die Zwischenablage, wie sie war. Meldungen zum Kopieren und Herausziehen stehen dort, wo es begonnen hat, im Editor bis zum Ausblenden mit ✕. Ist er schon zu oder schließt er sich von selbst, zeigt sie die Library [E].
  - Die Library öffnet sich dafür oder kommt nach vorn, auch wenn kein anderes Fenster mehr offen ist. Die App endet nicht, bevor das entschieden ist: Auch das Vorbereiten einer Ziehdatei zählt als offener Auftrag. Dasselbe gilt für ein Kopieren oder Ziehen aus einer Library, die inzwischen zu ist [E].
  - Kommt eine solche Meldung während des Beendens, bleibt die App einmal offen. Die Library zeigt den Grund zusammen mit dem Hinweis, dass noch einmal beendet werden kann, auch wenn er schon im offenen Editor steht. Das nächste Beenden oder das Schließen des letzten Fensters beendet sie [E].
- Bis ein neues Vorschaubild fertig ist, bleibt das alte stehen. In der Schnellvorschau löst jeder neue Wunsch den vorigen ab, und Schließen geht immer vor [E].
- Ausgegebene Dateien enthalten weder Weggeschnittenes noch Objektdaten.

## Speichern

- Im Ordner der Aufnahme kommen zwei Dateien hinzu [E]:
  - `edits.json`: Version, Zuschnitt und Objekte in Pixeln des Originals, lesbar. Das ist die Wahrheit.
  - `edited.png`: das fertige Bild. Es lässt sich jederzeit neu erzeugen; fehlt es oder passt es nicht zu `edits.json`, geschieht das von selbst.
- `original.png` wird nie geschrieben. Ohne Objekte und Zuschnitt gibt es keine der beiden Dateien, dann gilt das Original [E].
- Gespeichert wird nach jedem abgeschlossenen Schritt im Hintergrund, geschrieben wird erst neben die Datei und dann umbenannt. Eine Texteingabe wird spätestens beim Schließen oder Beenden übernommen [E].
  - Alle Aufnahmen teilen sich eine Reihe beim Speichern. Das Zeichnen eines 5K-Bildes dauert rund 0,1 Sekunden, ein ganzes Speichern dauerte in einem einzelnen Durchlauf mit einem künstlichen 5K-Bild 0,25 Sekunden; mehrere Editoren warten also höchstens kurz aufeinander [E].
- Eine Änderung, die erst während des Beendens kommt, wird nicht mehr angenommen. Die App bleibt dann offen, der Grund steht im Editor, und die Aufnahme wird bis zum nächsten gelungenen Speichern nicht ausgegeben [E].
- Beenden wartet auf offenes Speichern wie bisher. Scheitert das Speichern, steht der Grund im Editor. Das erste Schließen lässt ihn dann offen, das zweite schließt ihn und verwirft den ungespeicherten Stand [E].
  - Schließen wartet auf offenes Speichern und sagt das im Fenster, damit es nicht hängengeblieben wirkt [E]. Ein Ziehen, das erst währenddessen beginnt, wird noch übernommen und gespeichert [E].
  - Diese Hinweise liegen über dem oberen Rand des Bildes, damit es sich nicht unter der Maus verschiebt [E].
  - Die Fehlermeldung lässt sich mit ✕ ausblenden, weil sie den Bildrand verdeckt. Der Stand bleibt ungespeichert; ein neuer Fehler und das erste Schließen zeigen sie wieder [E].
  - Nach dem Verwerfen gilt überall wieder der zuletzt gespeicherte Stand. Ändert sich nach dem ersten Schließen noch etwas an der Bearbeitung, zählt das nächste Schließen wieder als erstes [E].
- Ist beim Beenden eine Änderung nicht gespeichert, auch von einem früheren Versuch, bleibt die App einmal offen und nennt Aufnahme und Grund. Noch einmal beenden verwirft die Änderung; ändert sich vorher etwas an einer Bearbeitung, kommt der Hinweis erneut [E].
- **Änderungen über die Vorschau-App:** Die Schnellvorschau zeigt bei bearbeiteten Aufnahmen `edited.png`, sonst wie bisher das Original.
  - Wird `edited.png` dort verändert, verwirft Rustndrag diese Änderung und erzeugt das Bild neu aus `edits.json` [E].
  - Hat sich das Original einer bearbeiteten Aufnahme geändert, wird das Bild neu erzeugt. Objekte behalten ihre Pixelposition, ein Zuschnitt wird auf die neue Bildgröße begrenzt. Bleibt davon nichts übrig, entfällt er, und eine Meldung sagt es [E]. Sie steht in der Library und, falls offen, im Editor der Aufnahme. Sie kann auch noch kommen, wenn schon ein neuer Zuschnitt gilt [E].
  - Ein Farbprofil, das eine andere App in das Original geschrieben hat, wird im bearbeiteten Bild nicht beachtet. Eigene Aufnahmen haben keines [E].
  - Der begrenzte Zuschnitt ersetzt den alten in `edits.json`. Bekommt das Original später wieder seine frühere Größe, bleibt es dabei. So stimmen Datei, Anzeige und Meldung überein [E].
  - Bemerkt Rustndrag eine solche Änderung beim Anzeigen oder Weitergeben, übernimmt die Library Dateigröße und Vorschaubild. Gesucht wird danach nicht [E].
  - Ob eine Datei noch dieselbe ist, zeigen Größe und Änderungszeit, die `edits.json` für Original und Ergebnis festhält [E]. Eine von Hand geänderte `edits.json` fällt deshalb bis zum nächsten Speichern nicht auf [E].
- `edits.json` ist getrennt von `meta.json`, damit Umbenennen und Bearbeiten nie dieselbe Datei schreiben [E]. Der zurückgestellte Mangel, dass Umbenennen die Metadaten nicht neu einliest, kann dadurch keine Bearbeitung überschreiben.
- Eine unlesbare `edits.json` oder eine mit neuerer Version macht die Aufnahme zu einem defekten Eintrag: gemeldet, nie gelöscht, nicht ausgebbar. Das Original ersatzweise auszugeben könnte Weggeschnittenes verraten [E].

## Technik

- Der Zeichencode kennt kein Fenster: hinein gehen Objekte, Ausschnitt und Maßstab, heraus kommt ein Bild. Welche Bibliothek zeichnet und wie Text gesetzt wird, entscheidet der Umsetzer nach dem Wegwerf-Test.
- Im Fenster ist jedes Objekt ein eigenes Bild. Verschieben behält dieses Bild, während des Ziehens bis auf ein halbes Gerätepixel genau. Es wird nur neu gezeichnet, wenn sich Objekt oder Zoom ändern, und reicht höchstens 512 Gerätepixel über den sichtbaren Bereich hinaus. Erst wenn Schieben darüber hinausführt, entsteht es neu [E].
- Die Grafikkarte nimmt Bilder bis 16384 Pixel Kantenlänge. Größere Originale werden im Fenster aus Kacheln zusammengesetzt [E].
- Natives nur in `src/platform.rs` und `src/platform/`, deutsche Texte nur in `src/ui/strings.rs`. Die Texte liegen inzwischen in `locales/`, siehe [mehrsprachige Oberfläche](2027-01-01-mehrsprachigkeit-design.md).

## Prüfung

Von Hand geprüft hat der Nutzer bis zum 2027-01-01 Rechteck, Pfeil, Farbe und Linie, Rückgängig, die Bildqualität bei 5K, Text und Zuschneiden. Offen sind Kopieren und Herausziehen aus dem Editor, „Editor öffnen“, Akzent-Menü und Emoji-Palette.

- **Automatisch:** Zeichnen gegen Referenzbilder bei Faktor 1 und 2, Zuschnitt ohne Reste außerhalb, Treffen und Verschieben von Objekten, Rückgängig, Speichern und Wiederöffnen, defekte und neuere `edits.json`, veraltetes oder fremd geändertes `edited.png`, geändertes Original, Weitergeben bei offenem Zuschneiderahmen und nach gescheitertem Speichern, unverändertes Original, jede Ausgabe mit bearbeitetem Stand, Löschen und Beenden bei offenem Editor.
- **Von Hand:** flüssiges Ziehen bei einem 5K-Bild, Text mit Umlauten und Emoji, Herausziehen in Finder und Mail, Aufnehmen, Bearbeiten und Weitergeben am Stück.
