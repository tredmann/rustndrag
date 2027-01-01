# Ausfall eines Monitors und neuere Metadaten: Design

Stand: 2027-01-01. Status: vom Nutzer freigegeben, umgesetzt.

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer, **[V]** unwidersprochener Vorschlag, **[E]** Entscheidung des Autors.

## Absicht

Zwei Funde aus dem Code-Review vom 2027-01-01 werden behoben [N]. Die beiden anderen (Ordner mit Bildnamen im Cache, Speicherreste gelöschter Aufnahmen) bleiben, weil sie praktisch nie auffallen [E].

## 1. Ein Monitor fällt beim Aufnehmen aller Monitore aus

**Heute:** Die Aufnahme bricht beim ersten Fehler ab. Schon gespeicherte Bilder erscheinen in der Library, sind aber nicht markiert, und die übrigen Monitore werden nicht mehr versucht.

**Neu:**

- Jeder Monitor wird für sich aufgenommen. Scheitert einer, kommen die anderen trotzdem an die Reihe [E].
- Die gelungenen Bilder werden wie sonst übernommen, das letzte ist markiert [E].
- Der Fehler wird gemeldet, bei mehreren der erste. Die Library kommt nach vorn, auch bei „Editor öffnen“ und „Im Hintergrund bleiben“, denn Fehler zeigt sie immer [E].
- Der Editor öffnet sich dann nicht, auch wenn nur ein Bild gelungen ist. Er läge über der Meldung [E].
- Gelingt kein Bild, bleibt es beim heutigen Verhalten.

**Verworfen:** Beim ersten Fehler aufhören und nur die bisherigen Bilder markieren. Das wäre etwas weniger Umbau, ließe aber Monitore aus, die funktionieren.

## 2. `meta.json` aus einer neueren Version

**Heute:** Die Versionsnummer wird nicht geprüft. Das war Absicht und ist durch einen Test festgehalten: Ein Eintrag mit höherer Version und einem zusätzlichen Feld bleibt benutzbar, das Feld bleibt beim Umbenennen erhalten. Ändert eine neuere Version aber die Bedeutung eines Feldes, liest die ältere es falsch und schreibt es beim Umbenennen so zurück.

**Neu:**

- Eine höhere Version als 1 macht den Eintrag zu einem defekten Eintrag mit dem Grund, dass er aus einer neueren Version von Rustndrag stammt. Er wird angezeigt, nie geändert und nie gelöscht, wie bei `edits.json` [E].
- Zuerst wird nur die Version gelesen, der Rest darf anders aussehen [E].
- Für später gilt: Ein bloß zusätzliches Feld erhöht die Version nicht, und unbekannte Felder bleiben weiter erhalten. Erhöht wird nur, wenn eine ältere Version die Datei falsch verstehen würde [E].

Rustndrag hat bisher nur Version 1 geschrieben. Vorhandene Aufnahmen sind nicht betroffen.

**Verworfen:** Neuere Einträge anzeigen und nur das Umbenennen sperren. Ein falsch gelesener Eintrag sähe dann gültig aus, und es gäbe einen zweiten Umgang mit neueren Dateien neben dem von `edits.json`.

## Prüfung

Automatisch:

- zwei Monitore, der erste oder der zweite scheitert: das andere Bild ist gespeichert und markiert, die Meldung steht in der Library, kein Editor, bei allen drei Einstellungen für „Nach der Aufnahme“
- beide scheitern: eine Meldung, kein Eintrag
- `meta.json` mit höherer Version, auch mit unbekanntem Aufbau: defekter Eintrag mit Grund, Datei unverändert
- Version 1 mit unbekanntem Feld: lesbar, das Feld übersteht das Umbenennen

Von Hand ist nichts nötig. Ein echter Ausfall eines Monitors lässt sich kaum gezielt herbeiführen und bleibt ungeprüft.
