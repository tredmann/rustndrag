# Hellerer dunkler Modus und deutlichere Leisten: Design

Stand: 2027-01-02. Status: vom Nutzer freigegeben, umgesetzt, vom Nutzer in der echten App gesehen.

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer, **[V]** unwidersprochener Vorschlag, **[E]** Entscheidung des Autors.

## Absicht

Der Hintergrund des Hauptfensters wirkt zu dunkel, und die schwebenden Leisten unten haben zu wenig Kontrast [N]. Ursache: Der Grund ist mit `#0a0a0a` fast schwarz, und die Leisten haben dieselbe Farbe wie die Kacheln (`#262626`). Über einer Kachel trennen sie nur Linie und Schatten.

## Ansätze

Verglichen auf der Seite „Neu: hellerer Hintergrund“ in `design/rustndrag.figcraft` [N].

- **A (gewählt [N]): dunkelgrauer Grund, Leisten eine Stufe heller.** Wirkt wie ein übliches dunkles Mac-Fenster, die Bilder bleiben das Hellste.
- **B: mittelgrauer Grund.** Noch heller, aber alles wirkt flauer.
- **C: wie A, mit fast weißen Leisten.** Stärkster Kontrast über dunklen Bildern, zieht aber den Blick von den Bildern weg und hebt sich über hellen kaum ab.

## Farben im dunklen Modus

| Rolle | Bisher | Neu | |
|---|---|---|---|
| Grund (`background`) | `#0a0a0a` | `#1e1e1e` | [N] |
| Kachel, Arbeitsfläche des Editors (`muted`) | `#262626` | `#2c2c2c` | [N] |
| Linien (`border`) | `#262626` | `#363636` | [N] |
| Rahmen von Knöpfen und Feldern (`input`) | `#2f2f2f` | `#454545` | [N] |
| Leiser Text (`muted-foreground`) | `#a3a3a3` | `#a8a8a8` | [N] |
| Auswahl | `#0a5fd8` | `#1f6fe5` | [N] |
| Leiste: Fläche | `#262626` | `#454545` | [N] |
| Leiste: Linie, Trenner, Symbol unter dem Zeiger | `#404040` | `#6b6b6b` | [N] |
| Leiste: Namensfeld | wie Eingabefelder | `#2c2c2c`, Rahmen `#6b6b6b` | [N] |
| Leiste: Anzahl | `#a3a3a3` | `#c8c8c8` | [N] |
| Schalter aus (`switch`) | `#404040` | `#545454` | [E] |
| Gewähltes Farbfeld im Editor (`secondary-active`) | `#212121` | `#383838` | [E] |

Die letzten beiden waren auf der Seite nicht zu sehen. Ohne Anpassung gingen sie auf dem helleren Grund unter.

Gerechnete Kontraste: Linie der Leiste zur Kachel 2,6:1 statt 1,5:1, Text in der Leiste 9,2:1, Anzahl 5,7:1, leiser Text auf dem Grund 7:1, Auswahlrahmen zum Grund 3,5:1, Weiß auf dem Auswahlblau 4,7:1.

## Weitere Entscheidungen

- **Alle Fenster:** Library, Editor und Einstellungen bekommen denselben Grund [V]. Sonst passten sie nicht zusammen.
- **Heller Modus** bleibt [V], auch sein Auswahlblau `#0a5fd8`. Einzige Ausnahme: Die Anzahl in der Auswahlleiste wird `#666666` statt `#737373` [V], denn bisher liegt sie mit 4,35:1 knapp unter 4,5:1, danach bei etwa 5,3:1.
- **Eigene Farben für die Leisten** [E]: Sie hängen nicht mehr an der Farbe der Kacheln, damit sich beides getrennt einstellen lässt.
- **Eine Stelle im Code** [E]: Ein neues Modul `src/ui/theme.rs` setzt die geänderten Farben des dunklen Themes einmal beim Start und liefert Auswahl- und Leistenfarben passend zum Modus. Alle übrigen Farben kommen weiter aus `gpui-component`.
- **Verlauf** oben in der Library folgt dem neuen Grund von selbst.
- Das Etikett am Mauszeiger beim Herausziehen benutzt weiter dieselbe Farbe wie die Auswahl.

## Nicht enthalten

- Größe, Form, Schatten und Inhalt der Leisten.
- Das Overlay der Aufnahme, Anmerkungsfarben, Blau der Griffe im Editor.
- Der zu schwache rote Fehlertext im hellen Modus. Er bleibt als bekannte Lücke in `DESIGN.md`.
- Eine Einstellung für die Helligkeit.

## Danach

- FigCraft: Die Werte von A werden zum Modus „Dunkel“, die Modi A, B und C und die Vergleichsseite entfallen, die festen Farben des Verlaufs werden nachgezogen.
- `DESIGN.md` mit neuen Werten und der geschlossenen Lücke. `CLAUDE.md` bekommt die Statuszeile und `src/ui/theme.rs` in der Architektur.
- `docs/images/library.png` zeigte noch das alte Aussehen und ist mit [Bild für die README](2027-01-02-readme-bild-design.md) erneuert.

## Prüfung

- Automatisch: Die Farben gelten nach dem Start und nach jedem Wechsel zwischen Hell und Dunkel. Im dunklen Modus unterscheiden sich Leiste und Kachel. Die Symbole heben sich unter dem Zeiger und gedrückt weiter von der Leiste ab. Mindestkontraste der Tabelle werden nachgerechnet.
- Von Hand, mit eigener Test-Library: alle drei Fenster in Hell und Dunkel, Leisten über hellen und dunklen Bildern, Wechsel des Modus bei laufender App.
