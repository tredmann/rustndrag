# Linke Kante des aktiven Knopfs: Design

Stand: 2027-01-02. Status: vom Nutzer freigegeben, umgesetzt, noch nicht veröffentlicht.

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer, **[V]** unwidersprochener Vorschlag, **[E]** Entscheidung des Autors.

## Absicht

Aktive Knöpfe haben links keinen Rahmen [N]. Der Rahmen soll ringsum gleich aussehen.

## Ursache

In einer Gruppe zeichnet `gpui-component` die linke Kante nur beim ersten Knopf. Bei allen anderen dient die rechte Kante des Nachbarn als Trennlinie, und die bleibt grau. Betroffen sind Werkzeuge, Linienstärke und Schriftgröße im Editor sowie „Nach der Aufnahme“ und die Stellenzahl in den Einstellungen.

## Ansätze

- **Eigene linke Kante (gewählt [N]):** Der aktive Knopf bekommt eine linke Kante und rückt 1 Punkt nach links, über die graue Trennlinie.
- **`gpui-component` ändern:** verlangt eine eigene, gepflegte Kopie für eine einzige Linie.
- **Hellen Rahmen weglassen:** einfacher, aber der aktive Knopf fiele weniger auf.

## Verhalten

- Der erste Knopf einer Gruppe bleibt, wie er ist; er hat seine linke Kante schon [V].
- Beim Umschalten verschieben sich weder Beschriftungen noch Nachbarn [V].
- Editor und Einstellungen bauen solche Gruppen an einer gemeinsamen Stelle, `src/ui/choice.rs`, statt mit je einer eigenen Funktion [V]. Sie kennt die Position jedes Knopfs selbst, damit kein Aufrufer den ersten gesondert behandeln muss [E].
- Ein Test prüft die Lage der Knöpfe im Editor [V].
- `DESIGN.md` nennt die Regel, `design/rustndrag.figcraft` zeigt sie [V]. FigCraft kennt im Auto-Layout keine Überlappung: Dort hat die Komponente die linke Kante, und in den Ansichten verliert der linke Nachbar seine Trennlinie. Das Bild ist dasselbe [E].

## Bewusst nicht dabei

Farben und Größen der Knöpfe. Die Aufnahmeknöpfe der Library haben keinen aktiven Zustand und bleiben unverändert.
