# Animation beim Löschen: Design

Stand: 2027-01-02. Status: umgesetzt, vom Nutzer in der echten App ausprobiert und für gut befunden.

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer, **[V]** Vorschlag, **[E]** Entscheidung des Autors. Baut auf der [Animation beim Kopieren und Herausziehen](2027-01-02-animation-kopieren-ziehen-design.md) auf.

## Absicht

Auch das Löschen einer Aufnahme soll eine Animation bekommen [N]. Bisher verschwindet die Kachel schlagartig, und alle Bilder dahinter springen eine Stelle weiter. Die Animation soll Freude machen und zeigen, was verschwunden ist und wohin die übrigen Bilder gerückt sind.

Misslungen wäre es, wenn man beim Aufräumen auf sie warten müsste oder ein Bild zerfällt, das in Wahrheit noch da ist.

## Ansätze

Verglichen in einem Wegwerf-Prototyp im Browser.

- **A, Schrumpfen:** wird am Platz kleiner und blendet aus. Am ruhigsten.
- **B, Fallenlassen:** fällt nach unten aus dem Fenster. War die Empfehlung des Autors, weil es zum Kopieren passt und sich beim Aufräumen weniger abnutzt.
- **C, Zerfallen (gewählt [N]: „am coolsten“):** löst sich in Stücke auf.

Das Nachrücken der übrigen Bilder gehört dazu, so wie im Prototyp [N].

Gezeichnet wird mit GPUI im eigenen Fenster, wie beim Kopieren [E]: Jedes Stück ist ein Ausschnitt des Vorschaubilds. Core Animation oder ein eigener Shader brächten nativen Code ohne sichtbaren Gewinn.

## Das Bild zerfällt

- Das Bild teilt sich an seinem Platz in kleine, etwa quadratische Stücke, 12 nebeneinander. Sie treiben auseinander und leicht nach unten, werden halb so groß und blenden aus. Dauer 450 ms, einzelne Stücke sind bis zu 120 ms früher fertig [N].
- Rahmen, Name und Größe der Kachel blenden in 120 ms aus [N].
- Mehrere gelöschte Bilder zerfallen leicht versetzt, das letzte beginnt höchstens 160 ms nach dem ersten [N]. Je mehr es sind, desto gröber werden die Stücke, damit es bei ⌘A flüssig bleibt [E].
- Es beginnt erst, wenn der Papierkorb die Aufnahme angenommen hat [V]. Was sich nicht löschen lässt, bleibt stehen, und die Meldung kommt wie bisher.
- Nur Bilder, von denen etwas zu sehen ist, zerfallen. Ohne Vorschaubild blendet nur die Kachel aus [E].

## Die Lücke schließt sich

- Die übrigen Kacheln gleiten in 220 ms an ihre neuen Plätze und beginnen 60 ms nach dem Zerfallen. Wer die Zeile wechselt, gleitet quer durchs Raster [N].
- Wird währenddessen weiter gelöscht, gleiten sie von dort weiter, wo sie gerade sind [E].
- Rückt das Raster dabei selbst, etwa weil am Ende die letzte Zeile wegfällt, gleiten die Kacheln trotzdem von dort los, wo man sie zuletzt gesehen hat [E].
- Auswahl, Anzahl und Tastatur gelten sofort für den neuen Stand, wie bisher. Ein Klick während des Gleitens trifft die Kachel, die man unter dem Zeiger sieht [E].
- Nur Löschen bewegt das Raster. Suche, neue Aufnahmen, Zoom und Fenstergröße ändern es weiter ohne Animation und beenden ein laufendes Gleiten [E].

## Verhalten daneben

- Nichts wartet auf die Animation, die Stücke nehmen keine Klicks an [V].
- Ein laufender Kopierflug oder das Häkchen läuft weiter [E].
- Mit „Bewegung reduzieren“ blenden die gelöschten Kacheln samt Bild in 120 ms aus, und die übrigen stehen sofort an ihrem Platz [V].

## Für die Umsetzung

- Zeiten, Maße und Bahnen kommen zu den anderen in `src/ui/motion.rs` [E].
- Die Stücke fliegen unregelmäßig, aber aus einer festen Rechnung statt aus echtem Zufall, damit Tests sie nachrechnen können [E].
- Nach dem Ende fordert die App keine weiteren Bilder an. Das Vorschaubild eines gelöschten Bildes lebt, bis es zerfallen ist, und wird dann mit `drop_image` freigegeben [E].
- Keine neue Abhängigkeit, kein neuer nativer Code [E].
- Tests prüfen: Beginn erst nach dem Erfolg, Scheitern, mehrere Bilder, schnelles Weiterlöschen, Löschen am Ende einer gescrollten Library, Löschen des letzten Bildes, den reduzierten Ablauf und das Freigeben der Bilder. Wie flüssig es wirkt, prüft der Nutzer in der echten App, auch mit vielen Bildern auf einmal [E].

## Bei der Umsetzung entschieden

- Zusammen sind es höchstens 480 Stücke je Löschen. Nur bei mehr als 240 sichtbaren Bildern werden es mehr, weil jedes mindestens 2 hat [E].
- Springt das Raster beim Löschen weit, etwa zu einem ausgewählten Bild am anderen Ende, gleitet nichts, und die Kacheln stehen sofort an ihrem Platz. Sonst wäre das Fenster kurz leer. Es gleitet nur, wenn wenigstens eine Zeile schon vorher zu sehen war. Das kam nach dem Ausprobieren dazu [E].
- Scheitert ein Teil des Löschens, schiebt die Meldung das Raster wie bisher sofort nach unten. Das Gleiten gleicht das nicht aus [E].
- Von der Fenstergröße beendet nur eine andere Breite das Gleiten, denn die Höhe ändert keine Plätze [E].
- Die Animation gibt das Vorschaubild am Ende frei. Im Zwischenspeicher der Library bleibt es wie bisher, bis es dort verdrängt wird oder das Fenster schließt [E].
- Die Stücke blenden ab gut einem Drittel ihres Wegs aus, nicht ihrer Zeit, so wie im Prototyp [E].
- Rutscht eine Kachel beim Nachrücken nach oben aus dem sichtbaren Bereich, verschwindet sie sofort statt hinauszugleiten. Dem Nutzer vor der Umsetzung gesagt [V].
- Die Stücke liegen über dem Raster, aber unter oberer Zeile und Leisten [E].

## Nicht enthalten

- Löschen rückgängig machen und Zurücklegen aus dem Papierkorb.
- Ein Flug zum Papierkorb im Dock, die App zeichnet nur im eigenen Fenster.
- Löschen von Objekten im Editor, Töne und ein Schalter in den Einstellungen.

## Design-Datei und Doku

`design/rustndrag.figcraft` bleibt unverändert, weil kein neuer ruhender Zustand entsteht [E]. `DESIGN.md` bekommt Löschen und Nachrücken im Abschnitt „Motion“, der bisher nur das Weitergeben erlaubt, und `CLAUDE.md` eine Zeile in der Statustabelle.
