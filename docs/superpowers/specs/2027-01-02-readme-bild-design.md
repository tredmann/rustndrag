# Bild für die README

Datum: 2027-01-02. Status: vom Nutzer freigegeben.

`docs/images/library.png` zeigt die Library in der README. Bisher war es das nackte Fenster mit durchsichtigen Ecken. Auf dem dunklen GitHub war sein Rand kaum zu erkennen, und der Verlauf unter der Titelleiste kam nicht vor.

## Entscheidungen

- **Farbiger Hintergrund** mit Rand und Schatten um das Fenster [N], damit man es auf hellem wie dunklem GitHub erkennt.
- **Wellen in den Farben des App-Icons** [N], rund um `#00A3C4`, seit [App-Icon in Kirsche](2027-01-02-icon-kirsche-design.md) in Kirschrot. Die erste Probe in den Farben des Schreibtischbilds von macOS hat der Nutzer dafür verworfen. Die Wellen sind selbst gezeichnet, denn Apples Bilder gehören nicht in ein öffentliches Repository [E].
- **Etwas gescrollt** [N], sodass die oberste Reihe unter den Knöpfen liegt und durch den Verlauf scheint.
- **Ein Bild ist ausgewählt**, damit auch die Auswahlleiste zu sehen ist. Dunkler Modus, englische Oberfläche, 960 × 680 Punkte [V].
- **Nur erfundene Bilder** [V], 15 statt 9, sonst gäbe es kaum etwas zu scrollen. Sie entstehen im Skript und liegen nicht als Dateien im Repository [E].
- **Wiederholbar** [V]: `scripts/readme-picture/` enthält Hintergrund und Skript. Es braucht Pillow, aber nur, wer das Bild erneuert [E].
- **Scrollen, Auswählen und Fotografieren bleiben Handarbeit** [E]. Dafür bräuchte das Terminal die Berechtigung „Bedienungshilfen“, das lohnt für ein Bild pro Aussehen nicht.
- **Erneuert wird es vor einem Release**, wenn sich das Aussehen der Library geändert hat [V]. Das steht in der Checkliste in `DEVELOPMENT.md`.

## Nicht dabei

- Bilder von Editor und Einstellungen.
- Eine helle Fassung.
