# Englische README mit Screenshot: Design

Stand: 2027-01-01. Status: vom Nutzer freigegeben, umgesetzt.

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer, **[V]** unwidersprochener Vorschlag, **[E]** Entscheidung des Autors.

## Absicht

Das Repository ist öffentlich. Wer es findet, soll auf Englisch lesen und sehen, was die App tut, ohne sich durch Bauanleitungen zu arbeiten.

## Entscheidungen

- **README auf Englisch** [N], als einzige Fassung [N]. Zwei Sprachen müssten bei jeder Änderung doppelt gepflegt werden.
- **Teile für Entwickler in einer eigenen Datei** [N]: `DEVELOPMENT.md`, ebenfalls englisch [V]. Darin stehen Bauen, Testen, Signieren, eine Sprache ergänzen und das Icon. Die README verweist unter „Installation“ darauf, weil es noch keinen fertigen Download gibt [V].
- **Screenshot des Library-Fensters auf Englisch** [N] in `docs/images/library.png`. Er zeigt Aufnahmen des Nutzers [N], kopiert in eine Test-Library. Seit der [integrierten Titelleiste](2027-01-01-integrierte-titelleiste-design.md) zeigt er erfundene Testbilder [N]. Hintergrund und Aufbau regelt inzwischen [Bild für die README](2027-01-02-readme-bild-design.md).
- **Nichts Privates im Bild:** Von der Aufnahme des Browsers ist nur der Seiteninhalt zu sehen, ohne Tabs und Profilbild [V]. Zwei Aufnahmen hätten das Fenster kaum gefüllt, deshalb gibt es von einer mehrere Ausschnitte und Beispielnamen [E].

## Nicht enthalten

- Ein Bild des Editors. Es lässt sich nur mit Bedienung von Hand aufnehmen.
- Übersetzung von `CLAUDE.md`, Specs, Code-Kommentaren und Skriptausgaben.

Diese Spec ersetzt „Übersetzung von README“ unter „Nicht enthalten“ in der Spec zur [Veröffentlichung](2027-01-01-veroeffentlichung-design.md).
