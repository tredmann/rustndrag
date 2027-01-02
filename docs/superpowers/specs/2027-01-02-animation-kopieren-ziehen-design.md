# Animation beim Kopieren und Herausziehen: Design

Stand: 2027-01-02. Status: vom Nutzer freigegeben und umgesetzt, Prüfung von Hand in der echten App offen.

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer, **[V]** Vorschlag, **[E]** Entscheidung des Autors.

## Absicht

Kopieren mit ⌘C und das Herausziehen sollen eine Animation bekommen [N]. Sie soll vor allem Freude machen [N]. Nebenbei schließt sie eine Lücke: Bisher meldet die App beim Kopieren nur Fehler, ein gelungenes ⌘C bleibt stumm.

Misslungen wäre es, wenn man auf die Animation warten müsste oder sie etwas bestätigt, das nicht geschehen ist.

## Ansätze

Verglichen in einem Wegwerf-Prototyp im Browser, weil `design/rustndrag.figcraft` keine Bewegung zeigt [E].

- **A, Bestätigung:** ein Häkchen an Bild und Leiste, beim Ziehen ein kleines Bild am Zeiger. Am ruhigsten.
- **B, Freude (gewählt [N], für beides):** Ein Abzug fliegt in die Leiste, beim Ziehen hebt sich das Bild selbst ab.
- **Mischung:** Kopieren aus A, Ziehen aus B. War die Empfehlung des Autors, weil ⌘C sehr oft gedrückt wird.

Technisch:

- **Mit GPUI im eigenen Fenster gezeichnet (gewählt [E]):** keine neue Abhängigkeit, kein neuer nativer Code, in Tests prüfbar.
- **Mit Core Animation in einer Ebene über dem Fenster:** ein zweiter Weg zu zeichnen und zusätzlicher `unsafe`-Code, ohne sichtbaren Gewinn.

## Kopieren in der Library

- Ein Abzug des Vorschaubilds löst sich um 8 Punkt nach rechts oben, mit dem Schatten der schwebenden Leisten, und fliegt schrumpfend ins Kopiersymbol der Auswahlleiste. Dauer 520 ms [V].
- Bei der Ankunft wird das Symbol zum Häkchen und nach etwa einer Sekunde wieder zum Kopiersymbol [V].
- Der Flug beginnt erst, wenn das Bild an die Zwischenablage übergeben ist [V]. Bei einem Fehler oder wenn ein neueres Kopieren schneller war, fliegt nichts.
- Bei mehreren ausgewählten Bildern fliegt das eine, das kopiert wurde [V].
- ⌘C und Klick auf das Symbol verhalten sich gleich [E].
- Ein weiteres Kopieren bricht den laufenden Flug ab und beginnt neu [V]. Nichts wartet auf die Animation, sie nimmt keine Klicks an [E].
- Ist das Bild aus dem Sichtbereich gescrollt oder sein Vorschaubild noch nicht da, erscheint nur das Häkchen [E]. Verschwindet die Leiste während des Flugs, blendet der Abzug aus [E].

## Herausziehen aus der Library

- Das Bild hebt sich genau von seinem Platz ab und schrumpft in 260 ms auf 110 Punkt an der längeren Seite neben dem Zeiger. Darunter steht wie bisher das blaue Schild mit dem Namen oder der Anzahl [V].
- Mehrere Bilder bilden einen Stapel aus höchstens drei, das gezogene liegt oben [V]. Ohne Vorschaubild erscheint nur das Schild [E].
- Die Originale im Raster sind währenddessen blass (35 % Deckkraft), auch solange das Ziehen außerhalb des Fensters läuft [V].
- Wer im Fenster loslässt, sieht die Bilder in 220 ms an ihren Platz zurückfliegen [V]. Ist der Platz nicht mehr zu sehen oder bricht das Ziehen ab, verschwinden sie ohne Flug [E].
- Ab dem Fensterrand zeigt macOS weiter sein PNG-Symbol. Das Vorbereiten der Dateien und der Zeitpunkt der Übergabe bleiben unverändert [E].

## Editor

Auf einer eigenen Seite des Prototyps gezeigt, weil der Nutzer es vor der Freigabe sehen wollte [N]. Die Einzelheiten sind Vorschläge [V].

- **Kopieren:** Ein Abzug, an der längeren Seite 180 Punkt, erscheint über der Mitte des Bildes und fliegt in den Knopf „Kopieren“. Dauer 560 ms. Der zeigt dann etwa eine Sekunde lang ein Häkchen und bleibt dabei gleich breit.
- **Ziehen am Griff ⠿:** Das Bild wächst aus dem Griff an den Zeiger, mit demselben Maß und Schild wie in der Library. Im Fenster losgelassen, schrumpft es in den Griff zurück.
- Der Abzug zeigt den bearbeiteten Stand, nie einen älteren und nie das unbeschnittene Original. Beim Kopieren wartet der Abzug kurz auf sein Vorschaubild, statt gleich wegzufallen [E]. Lässt es sich nicht laden, erscheint nur das Häkchen. Fehlt es beim Ziehen noch, erscheint nur das Schild.

## Bewegung reduzieren

Ist die Einstellung in macOS an, fliegt und schrumpft nichts [V]:

- Kopieren: Am Bild und im Symbol blendet ein Häkchen ein und wieder aus. Im Editor nur im Knopf.
- Ziehen: Das kleine Bild steht sofort am Zeiger und verschwindet beim Loslassen.

`gpui-component` liest die Einstellung beim Start der App. Eine Änderung gilt daher erst nach dem nächsten Start [E].

## Für die Umsetzung

- Zeiten, Maße und Kurven stehen an einer Stelle, ebenso die gemeinsame Darstellung für Library und Editor [E].
- Nach dem Ende einer Animation fordert die App keine weiteren Bilder an [E].
- Ein Vorschaubild, das gerade fliegt, kann aus dem Zwischenspeicher fallen. Es muss sichtbar bleiben und danach mit `drop_image` freigegeben werden [E].
- Unit-Tests prüfen, wann eine Animation beginnt und wann nicht, Abbruch und Neubeginn, das Zurückfliegen und den reduzierten Ablauf. Wie flüssig es wirkt, prüft der Nutzer in der echten App mit einer Test-Library, auch hell und auf Englisch [E].

## Bei der Umsetzung entschieden

- Das Häkchen bei reduzierter Bewegung blendet in 120 ms ein und in 220 ms aus [E].
- Liegt in einem Stapel ein Bild, dessen Platz nicht zu sehen ist, steht es gleich am Zeiger [E].
- Hat der Editor sein Bild noch nie gezeichnet, erscheint beim Kopieren nur das Häkchen [E].
- Wird gleich nach dem Kopieren gezogen und im Fenster losgelassen, ersetzt der Rückflug den laufenden Flug und das Häkchen [E].
- Ob ein Ziehen aus dem Fenster und zurück richtig weiterläuft, können die Tests nicht nachstellen. Es ist nur am Quelltext von GPUI geprüft [E].

## Nicht enthalten

- Das eigene Bild am Zeiger außerhalb des Fensters. GPUI gibt dort das PNG-Symbol fest vor, es bräuchte einen nativen Eingriff an GPUI vorbei.
- Töne, ein Schalter in den Einstellungen und Animationen an anderen Stellen.
- Kopieren mehrerer Bilder auf einmal.

## Design-Datei und Doku

- Vor dem Code kommen in `design/rustndrag.figcraft` die ruhenden Zustände dazu: Bild mit Schild am Zeiger, Stapel, blasse Kachel, Häkchen in Leiste und Knopf [E].
- Danach bekommt `DESIGN.md` einen Abschnitt zu Bewegung, und die Statustabelle in `CLAUDE.md` eine Zeile.
