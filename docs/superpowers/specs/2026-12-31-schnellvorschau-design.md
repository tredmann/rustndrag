# Schnellvorschau mit der Leertaste: Design

Stand: 2026-12-31. Status: vom Nutzer freigegeben, umgesetzt.

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer, **[V]** unwidersprochener Vorschlag, **[E]** Entscheidung des Autors.

## Absicht

In SnapNDrag vergrößert die Leertaste den markierten Screenshot in einem eigenen Fenster. Der Nutzer möchte das auch in Rustndrag, noch vor Etappe 2 [N]. Im Hauptdesign war es für Etappe 3 vorgesehen.

## Verhalten

- Leertaste in der Library öffnet das markierte Bild groß in einem eigenen Fenster, erneute Leertaste schließt es [N].
- Bei offener Vorschau bewegen die Pfeiltasten die Markierung in der Library, und die Vorschau zeigt das neu markierte Bild [N]. Links und rechts gehen ein Bild weiter, hoch und runter eine Zeile, wie heute im Raster. Das Raster scrollt mit [E].
- Die Tasten wirken gleich, egal ob gerade die Vorschau oder die Library vorn ist [E].
- Auch Esc schließt die Vorschau [E]. Ist keine offen, hebt Esc seit 2027-01-02 die Markierung auf ([Spec](2027-01-02-auswahl-und-kacheln-design.md)).
- Die Vorschau folgt der Markierung auch sonst: bei einem Klick auf ein anderes Bild, nach dem Löschen und nach einer neuen Aufnahme. Ist nichts mehr markiert, schließt sie sich [E].
- Sind mehrere Bilder markiert, zeigt sie das zuletzt angesteuerte. Eine Pfeiltaste markiert danach wie bisher nur noch ein Bild [E].
- Ist nichts markiert, passiert bei der Leertaste nichts [E].
- Im Such- und im Namensfeld schreibt die Leertaste weiter ein Leerzeichen [E].
- Eine gehaltene Leertaste öffnet und schließt nicht im Wechsel [E].
- Das Fenster trägt den Namen der Aufnahme, nicht `original.png` [E].
- Wird die Library geschlossen, schließt sich auch die Vorschau. Sie zählt nicht als eigenes Fenster und hält die App nicht offen [E].
- Die Vorschau erscheint nie in einer Aufnahme, wie die anderen eigenen Fenster [E].
- Fehlt die Bilddatei, erscheint eine Meldung in der Library [E].

## Ansätze

| | Idee | Vorteil | Nachteil |
|---|---|---|---|
| **A (gewählt [N])** | Quick Look von macOS (`QLPreviewPanel`), wie im Finder. SnapNDrag Pro 4.5.6 verwendet es ebenfalls. | Vertrautes Verhalten, Vergrößern und Vollbild sind dabei. | Aussehen und Knöpfe bestimmt macOS. |
| B | Eigenes GPUI-Fenster. | Volle Kontrolle. | Zoom, Vollbild und Animation müssten nachgebaut werden. |

## Original statt Kopie

Seit dem [Editor](2026-12-31-editor-design.md) gilt das nur noch für unbearbeitete Aufnahmen, bei bearbeiteten zeigt Quick Look `edited.png`. Was bei Änderungen über die Vorschau-App geschieht, steht dort unter „Speichern“.

Quick Look bekommt das Original, keine Kopie [N]. Über den Knopf zum Öffnen in der Vorschau-App lässt sich das Original damit verändern. Der Nutzer kennt dieses Risiko und nimmt es an. Rustndrag selbst ändert Originale weiterhin nie.

Folge: Nach einer solchen Änderung können Vorschaubild und Dateigröße in der Library veraltet sein [E]. Das wird nicht automatisch erkannt.

## Nicht enthalten

- Löschen, Umbenennen oder Kopieren aus der Vorschau heraus.
- Mehrere Vorschaufenster zugleich.
- Doppelklick: bleibt für den Editor aus Etappe 2 frei.

## Technik

- Natives nur in `src/platform/quick_look.rs`. Die Bindung ist `objc2-quick-look-ui` 0.3.2, passend zu `objc2` [E].
- Vorab geprüft: Quick Look arbeitet mit einem GPUI-Fenster zusammen, die Tasten kommen an. Ansatz A bleibt damit bestehen.
- Quick Look bekommt immer nur das eine markierte Bild, nicht die ganze Library. So bestimmt allein das Raster, wohin eine Pfeiltaste führt, auch bei hoch und runter [E].
- Ob die Vorschau offen ist, merkt sich Rustndrag nicht, sondern fragt das Fenster. Es kann sich auch selbst schließen, etwa mit Esc oder seinem Knopf [E].
- macOS schließt die Vorschau nicht mit der Library. Das übernimmt Rustndrag [E].
- Scheitert die Anzeige, schließt sich die Vorschau, statt das vorige Bild stehen zu lassen [E].
- Die Oberfläche kennt nur die Schnittstelle `Viewer`. Tests setzen dort einen Ersatz ohne echtes Fenster ein [E].

## Prüfung

- Automatisch: Öffnen und Schließen, Folgen der Markierung, leere und mehrfache Auswahl, Textfelder, gehaltene Taste, Schließen mit der Library, Beenden der App.
- Von Hand: Leertaste und Pfeiltasten im echten Fenster, Vergrößern und Vollbild, Aufnahme bei offener Vorschau.
