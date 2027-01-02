# Kleinere App: Design

Stand: 2027-01-02. Status: vom Nutzer freigegeben, umgesetzt, kommt mit der Version nach 1.1.0.

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer, **[V]** unwidersprochener Vorschlag, **[E]** Entscheidung des Autors.

## Absicht

Dem Nutzer fiel auf, dass Rustndrag über 30 MB belegt, das Vorbild dagegen nur wenige [N]. Die Programmdatei macht fast alles davon aus. Für Releases ist bisher nichts auf Größe eingestellt. Die veröffentlichte App soll ohne Nachteil im Gebrauch deutlich kleiner werden [V].

**Nicht enthalten:** weniger Arbeitsspeicher, andere Abhängigkeiten, eine andere Oberfläche als GPUI [E]. Die Größe des Vorbilds ist damit nicht erreichbar.

## Ansätze

Probeweise gebaut am 2027-01-02 mit Version 1.1.0, nur die Programmdatei, noch nicht gestartet:

| | Einstellung | Größe | Bewertung |
|---|---|---|---|
| heute | Vorgaben von Cargo | 33,1 MB | |
| **A (gewählt [V])** | `strip = "symbols"`, `lto = "fat"`, `codegen-units = 1` | 18,4 MB | optimiert weiter auf Tempo; baut länger, im Versuch 3:49 Minuten von null |
| B | A und `opt-level = "s"` | 14,6 MB | tauscht Tempo gegen Größe; Zeichnen und Bildbearbeitung könnten langsamer werden |
| C | nur Symbole entfernen | 24,8 MB (mit `strip` gemessen) | baut so schnell wie heute, lässt aber einen guten Teil liegen |

`panic = "abort"` bleibt weg: Es änderte, was nach einem Programmfehler geschieht, und gehört nicht in eine Änderung der Größe [E].

## Umsetzung

- `Cargo.toml` bekommt ein eigenes Profil `dist`, das von `release` erbt und die drei Einstellungen aus A setzt. `release` bleibt, wie es ist, damit Entwicklungs-Builds schnell bleiben [V].
- `bundle.sh` baut mit `dist`, wenn `RUSTNDRAG_UPDATES=1` gesetzt ist, sonst wie bisher mit `release`. Ein eigener Schalter ist nicht nötig: Die Variable steht schon für „Release“. So benutzt auch `update-trial.sh` das neue Profil [E].
- Alle Prüfungen in `bundle.sh` gelten weiter, auch die auf private Pfade und die kleinste macOS-Version. Sie müssen die Datei aus dem Ordner des benutzten Profils prüfen [E].
- `DEVELOPMENT.md` nennt das Profil, den längeren Bau und die Folge für Absturzberichte [E].

## Folgen

- Das Release ist anders gebaut als die Entwicklungsversion. Aufgefangen wird das durch den Test des Entwurfs auf einem anderen Mac, der schon in der Checkliste steht [E].
- Absturzberichte von macOS zeigen für eigenen Code nur noch Adressen statt Namen. Meldungen der App selbst sind nicht betroffen. Symbole getrennt aufzuheben ist nicht vorgesehen, bis es einmal gebraucht wird [V].

## Prüfung

1. `cargo test` und `cargo clippy --all-targets` ohne neue Hinweise.
2. `bundle.sh` ohne Variable baut wie bisher mit `release`; mit `RUSTNDRAG_UPDATES=1` entsteht eine gültig signierte App, deren Programmdatei unter 20 MB liegt.
3. Die klein gebaute App startet mit einer Test-Library. Von Hand, nach Ankündigung: Aufnahme, Bearbeiten, Kopieren, Ziehen und die Schnellvorschau.
4. Sparkle lädt, der Abschnitt „Updates“ erscheint in den Einstellungen.

Ein eigenes Release nur dafür gibt es nicht. Die Änderung kommt mit der nächsten Version [V].

**Ergebnis am 2027-01-02:** Programmdatei 18,2 statt 33,1 MB, ganze App mit Sparkle 20 statt 34 MB, Zip 9,5 statt 12,2 MB; der Bau dauerte 3:46 Minuten. Der Nutzer hat die kleinere App mit einer Test-Library und den Abschnitt „Updates“ in einer Versuchs-App ausprobiert, beides ohne Beanstandung.
