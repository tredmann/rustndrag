# Rustndrag

## Jede Änderung beginnt mit einem Brainstorming

Vor jeder Änderung zuerst den Skill `superpowers:brainstorming` ausführen und daraus eine Spec schreiben. Erst wenn der Nutzer die Spec freigegeben hat, wird umgesetzt.

Das gilt für neue Funktionen, geändertes Verhalten, Fehlerbehebungen und Umbauten, auch wenn sie klein wirken. Ausgenommen sind nur triviale Änderungen ohne Einfluss auf das Verhalten, zum Beispiel Tippfehler oder Formatierung. Im Zweifel ist eine Änderung nicht trivial.

Bei einem Fehler darf die Ursache vorher untersucht werden. Die Behebung selbst braucht eine Spec, bei kleinen Fehlern genügen wenige Sätze.

## Specs werden mit committet

Die Specs in `docs/superpowers/specs/` sind zusammen die vollständige Liste aller Funktionen und Entscheidungen.

- Jede Spec liegt dort als `JJJJ-MM-TT-<thema>-design.md` und wird spätestens mit der Umsetzung committet, nie weggelassen.
- Sie nennt die Funktion, jede Entscheidung mit Begründung und was bewusst nicht gemacht wird. Kennzeichnung wie in der ersten Spec: [N] vom Nutzer, [V] unwidersprochener Vorschlag, [E] Entscheidung des Autors.
- Entscheidungen, die erst während der Umsetzung fallen, werden vor dem Abschluss in der Spec nachgetragen.
- Ersetzt eine Spec eine frühere Entscheidung, bekommt die alte Stelle einen Verweis auf die neue Spec. Alte Specs werden nicht gelöscht.
