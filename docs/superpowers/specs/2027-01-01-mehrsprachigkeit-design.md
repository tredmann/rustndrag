# Mehrsprachige Oberfläche: Design

Stand: 2027-01-01. Status: vom Nutzer freigegeben, umgesetzt.

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer, **[V]** unwidersprochener Vorschlag, **[E]** Entscheidung des Autors.

## Absicht

Das Repository ist öffentlich, deshalb soll die App nicht nur auf Deutsch benutzbar sein [N]. Sie erkennt die Sprache des Macs und nutzt sie, sonst Englisch [N]. Zum Start gibt es Deutsch und Englisch. Weitere Sprachen wie Französisch sollen sich später leicht ergänzen lassen [N].

Diese Spec ersetzt „Oberfläche auf Deutsch“ im Hauptdesign.

## Ansätze

- **A: eine Rust-Datei pro Sprache.** Ein fehlender Text verhindert den Build, Übersetzer müssen aber Rust bearbeiten. War die Empfehlung des Autors.
- **B: YAML-Dateien mit `rust-i18n`.** Gewählt [N]. Einfach zu übersetzen, und die Bibliothek steckt über `gpui-component` schon in der App. Fehlende Texte bemerkt der Compiler nicht, und Mehrzahlformen kennt die Bibliothek nicht. Beides gleichen die Entscheidungen unten aus.
- **C: Fluent.** Stark bei Grammatik, aber neue Abhängigkeiten und mehr Technik, als zwei Sprachen brauchen.

## Sprache wählen

- Es gilt die Reihenfolge der bevorzugten Sprachen in macOS [V]. Bei „Französisch, dann Deutsch“ erscheint Deutsch. Passt keine, erscheint Englisch [N].
- Den Abgleich übernimmt macOS (`NSBundle`), nicht eigener Code [E]. Es erkennt auch Varianten wie Deutsch (Österreich). Am 2027-01-01 ausprobiert.
- Die Sprache wird einmal beim Start gelesen, vor der ersten möglichen Fehlermeldung. Eine Umstellung wirkt nach dem Neustart der App [V].
- Keine eigene Sprachauswahl in der App [V]. macOS kann die Sprache pro App festlegen, und das gilt auch hier.
- `gpui-component` bekommt dieselbe Sprache, weil beide dieselbe Einstellung von `rust-i18n` nutzen. Für Deutsch hat es keine Texte und bleibt dort wie bisher englisch [E].

## Texte

- Die Texte liegen in `locales/de.yml` und `locales/en.yml` und werden in die App einkompiliert [E]. `build.rs` sorgt dafür, dass Cargo nach einer Änderung daran neu baut; von selbst bemerkt es sie nicht [E].
- `src/ui/strings.rs` bleibt die einzige Stelle, über die die Oberfläche an Texte kommt [E]. Aus den Konstanten werden Funktionen. Welche Meldung zu welchem Fehler gehört, steht weiter dort.
- Jede Meldung ist in der YAML-Datei ein ganzer Satz mit benannten Platzhaltern, soweit es geht. Bisher zusammengesetzte Satzteile werden aufgelöst, weil andere Sprachen anders bauen [E].
- Mehrzahl: Texte mit Anzahl haben die Formen `one` und `other`. Welche gilt, entscheidet eine kleine Regel pro Sprache in Rust [E]. Im Französischen zählt zum Beispiel auch 0 als Einzahl.
- Dezimalzeichen und Anführungszeichen richten sich nach der Sprache: „1,8 MB“ und “1.8 MB” [E].
- Die deutschen Texte bleiben wortgleich [E]. „Library“ heißt in beiden Sprachen so [E].
- `rust-i18n` wird eine direkte Abhängigkeit in genau der Version, die `gpui-component` mitbringt (4.2.4) [E]. Bei zwei Versionen hätte jede ihre eigene Spracheinstellung.

## Tasten der Werkzeuge

Die Tasten im Editor stammten von den deutschen Namen. Künftig gelten in jeder Sprache die englischen [N]. So ändert ein Sprachwechsel keine Taste, und Übersetzer müssen keine festlegen. Auf Deutsch ändern sich dadurch vier Tasten, „A“ wechselt von der Auswahl zum Pfeil.

| Werkzeug | Bisher | Neu, in jeder Sprache |
|---|---|---|
| Auswahl / Select | A | V |
| Zuschneiden / Crop | Z | C |
| Rechteck / Rectangle | R | R |
| Pfeil / Arrow | P | A |
| Text / Text | T | T |

Alle übrigen Kürzel bleiben, wie sie sind.

## App-Paket

- `Info.plist` nennt Englisch als Grundsprache und führt beide Sprachen auf [E].
- Die Begründung in der Abfrage zur Bildschirmaufnahme steht pro Sprache in `resources/<sprache>.lproj/InfoPlist.strings` [E]. `scripts/bundle.sh` kopiert diese Ordner in das Paket.
- Programmkennung und Zertifikat bleiben gleich, damit die erteilte Berechtigung weiter gilt.

## Eine Sprache ergänzen

1. `locales/fr.yml` anlegen.
2. `resources/fr.lproj/InfoPlist.strings` anlegen.
3. Die Sprache in `Info.plist` und in die Sprachliste samt Mehrzahlregel in Rust eintragen.

Eine unvollständige Sprache lässt die Tests scheitern. Halb übersetzte Sprachen gibt es deshalb nicht [E]. Die Schritte kommen auch in die README, inzwischen in `DEVELOPMENT.md` ([englische README](2027-01-01-englische-readme-design.md)).

## Nicht enthalten

- Weitere Sprachen als Deutsch und Englisch.
- Umschalten ohne Neustart.
- Übersetzung von Specs, Code-Kommentaren und Skriptausgaben.
- Rein technische Meldungen im Terminal. Sie bleiben deutsch [V]. Übernimmt eine davon den Text einer sichtbaren Meldung, hat sie deren Sprache.
- Der Anfang neuer Namen bleibt `screenshot_`, bestehende Aufnahmen und Einstellungen ändern sich nicht.

## Prüfung

Automatisch:

- Alle Sprachdateien haben dieselben Texte und dieselben Platzhalter, keiner ist leer.
- Jeder in Rust verwendete Text ist vorhanden.
- Sprachliste, YAML-Dateien, `lproj`-Ordner und `Info.plist` nennen dieselben Sprachen.
- Die neuen Werkzeugtasten wählen das richtige Werkzeug, und die Hinweise in der Werkzeugleiste nennen sie.
- Mehrzahl, Dateigrößen und Fehlermeldungen sind in beiden Sprachen geprüft. Die vorhandenen Tests laufen weiter mit deutschen Texten. Die Sprache in Tests gilt nur für den jeweiligen Test, weil sie nebeneinander laufen.
- Die Auswahl der Sprache ist mit festen Listen geprüft, unabhängig vom Mac, auf dem die Tests laufen.

Von Hand, mit eigener Test-Library und vorher angekündigt:

- Start auf Deutsch, Englisch und Französisch (dann Englisch), dazu die Spracheinstellung pro App.
- Passen die englischen Texte in Library, Einstellungen und Werkzeugleiste?
- Gilt die Berechtigung zur Bildschirmaufnahme nach dem neuen Build weiter?

Ergebnis vom 2027-01-01: Library und Menüleiste in der echten App angesehen, auf Deutsch, Englisch und Französisch (dann Englisch), jeweils mit einer Spracheinstellung nur für diesen Start. Werkzeugleiste und Auswahl „Nach der Aufnahme“ passen in den Tests auch auf Englisch in schmale Fenster. Nicht angesehen: Einstellungen und Editor auf Englisch, die Spracheinstellung pro App in den Systemeinstellungen, die übersetzte Abfrage von macOS und eine Aufnahme mit dem neuen Build.

## Dokumentation

`CLAUDE.md` und README nennen danach die Sprachdateien und die neue Regel für sichtbare Texte. Das Hauptdesign, das Editor-Design und die Spec zur Veröffentlichung bekommen an den ersetzten Stellen einen Verweis hierher.
