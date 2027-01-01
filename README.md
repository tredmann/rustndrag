# Rustndrag

Screenshot-App für macOS, geschrieben in Rust mit [GPUI](https://crates.io/crates/gpui).

Rustndrag nimmt einen Bereich, ein einzelnes Fenster oder den ganzen Bildschirm auf. Jede Aufnahme landet ohne Nachfrage in einer Library. Dort lässt sie sich suchen, umbenennen, kopieren, löschen und als PNG-Datei in andere Apps ziehen. Die Leertaste zeigt das markierte Bild groß, die Pfeiltasten blättern dabei weiter. Für jede Aufnahmeart gibt es in den Einstellungen ein systemweites Tastenkürzel, anfangs ist keines belegt. macOS meldet nicht immer, dass eine andere App ein Kürzel schon benutzt. Auf den Hinweis „Schon von einer anderen App belegt“ ist deshalb kein Verlass: Bleibt er aus, kann das Kürzel trotzdem vergeben sein.

Ein Doppelklick öffnet eine Aufnahme im Editor. In den Einstellungen lässt sich wählen, dass er nach jeder einzelnen Aufnahme von selbst aufgeht.

Die Oberfläche gibt es auf Deutsch und Englisch. Sie richtet sich beim Start nach der Sprache des Macs oder der, die dort für Rustndrag eingestellt ist. Passt keine, erscheint sie auf Englisch.

Die App greift nicht auf das Netzwerk zu.

Rustndrag ist inspiriert von SnapNDrag, aber ein eigenständiges Projekt ohne Verbindung zu dessen Hersteller. Es enthält weder Code noch Grafiken oder Klänge daraus.

## Editor

Der Editor schneidet Aufnahmen zu und setzt Rechtecke, Pfeile und Text darauf. Alles bleibt auch nach dem Schließen änderbar, das Original wird nie überschrieben. Gespeichert wird nach jedem Schritt von selbst. „Original“ entfernt die ganze Bearbeitung, ⌘Z holt sie zurück, solange das Fenster offen ist.

| Taste | Wirkung |
|---|---|
| V, C, R, A, T | Auswahl, Zuschneiden, Rechteck, Pfeil, Text |
| ⇧ beim Ziehen | Quadrat, beim Pfeil 45°-Schritte |
| Enter | Zuschnitt übernehmen, im Text eine neue Zeile |
| Esc | abbrechen, Text beenden, Markierung aufheben; schließt nie das Fenster |
| Pfeiltasten, mit ⇧ | markiertes Objekt um 1 oder 10 Pixel verschieben |
| Löschtaste | markiertes Objekt entfernen |
| ⌘Z, ⇧⌘Z | Rückgängig, Wiederholen |
| ⌘C | bearbeitetes Bild kopieren, beim Tippen den markierten Text |
| ⌘+, ⌘−, ⌘0 | vergrößern, verkleinern, einpassen |
| ⌘W | Fenster schließen |

Ein Doppelklick auf einen Text ändert ihn. Am Griff ⠿ lässt sich das Bild in eine andere App ziehen. Kopieren und Herausziehen geben in Editor und Library immer den bearbeiteten Stand weiter. Lässt er sich nicht speichern, wird nichts weitergegeben, und eine Meldung nennt den Grund.

## Voraussetzungen

- Mac mit Apple Silicon, macOS 14 oder neuer
- [rustup](https://rustup.rs): Die passende Rust-Version steht in `rust-toolchain.toml` und wird beim ersten Bauen geladen.
- Xcode, weil eine Abhängigkeit Swift-Code übersetzt

## Bauen

Einmalig das Entwicklungszertifikat anlegen:

```sh
scripts/dev-cert.sh
```

Danach bei jedem Bauen:

```sh
scripts/bundle.sh
open dist/Rustndrag.app
```

`bundle.sh` baut, signiert und prüft das Paket. Erst wenn alles geklappt hat, ersetzt es ein vorhandenes `dist/Rustndrag.app`.

Tests laufen mit `cargo test`. Liegt auch ein Rust aus Homebrew auf dem Mac, muss `~/.cargo/bin` im `PATH` davor stehen; `bundle.sh` sorgt selbst dafür.

## Signieren

macOS knüpft die Erlaubnis zur Bildschirmaufnahme an die Signatur. Deshalb wird jeder Build mit demselben Zertifikat signiert, sonst müsste man sie nach jedem Bauen neu erteilen.

`dev-cert.sh` erzeugt dafür das selbst signierte Zertifikat „Rustndrag Dev“ (zehn Jahre gültig) und legt es in den Anmelde-Schlüsselbund. Von den Programmen erhält nur `codesign` Zugriff auf den Schlüssel. Gibt es das Zertifikat schon, passiert nichts. Fragt macOS beim ersten Signieren nach dem Anmeldepasswort, ist „Immer erlauben“ die richtige Antwort. Wer das Zertifikat löscht und neu anlegt, muss die Bildschirmaufnahme danach einmal neu erlauben.

| Variable | Bedeutung | Vorgabe |
|---|---|---|
| `RUSTNDRAG_SIGN_IDENTITY` | genauer Name der Identität | `Rustndrag Dev` |
| `RUSTNDRAG_CODESIGN_FLAGS` | weitere Optionen für `codesign` (nur `bundle.sh`) | leer |
| `RUSTNDRAG_KEYCHAIN` | Pfad eines anderen Schlüsselbunds, zum Testen | Anmelde-Schlüsselbund, bei `bundle.sh` die Suchliste |

Fehlt die Identität oder ist ihr Name nicht eindeutig, bricht `bundle.sh` ab. Es weicht nie auf eine andere aus.

Zertifikate, mit denen Rustndrag nie signiert werden soll, lassen sich in `scripts/identity.local` sperren, ein Name pro Zeile. Verglichen wird mit dem Namen und dem Inhaber des Zertifikats. Git ignoriert die Datei.

Das Zertifikat gilt nur auf diesem Mac. Die Weitergabe an einen anderen Mac, mit Developer ID und Notarisierung, steht noch aus.

## Bildschirmaufnahme erlauben

Fehlt die Erlaubnis, zeigt Rustndrag beim Aufnehmen einen Hinweis und öffnet auf Klick die passende Stelle in den Systemeinstellungen. Danach kann ein Neustart der App nötig sein.

Die App dafür mit `open` oder im Finder starten. Startet man das Programm im Paket direkt aus dem Terminal, gilt die Erlaubnis des Terminals und nicht die von Rustndrag.

## Speicherorte

| Was | Wo |
|---|---|
| Aufnahmen | `~/Pictures/Rustndrag Library/`, pro Aufnahme ein Ordner mit `original.png` und `meta.json`, nach einer Bearbeitung auch `edits.json` und `edited.png` |
| Einstellungen | `~/Library/Application Support/Rustndrag/settings.json` |
| Cache (Vorschaubilder, Dateien zum Herausziehen) | `~/Library/Caches/app.rustndrag.Rustndrag/` |

Gelöschte Aufnahmen liegen im Papierkorb von macOS, jede als Ordner. Er heißt nicht wie die Aufnahme, sondern nach ihrem Zeitpunkt und vier zufälligen Zeichen, zum Beispiel `20261231-080100-096-ed6a`; das Bild darin ist `original.png`. So kommt eine Aufnahme zurück:

1. Den ganzen Ordner aus dem Papierkorb direkt nach `~/Pictures/Rustndrag Library/` ziehen, nicht in einen Unterordner und ohne ihn umzubenennen. „Zurücklegen“ bietet der Finder hier nicht immer an.
2. Rustndrag mit Cmd+Q beenden und neu starten. Die Library wird nur beim Start eingelesen, das Fenster zu schließen genügt nicht.

Name und Aufnahmezeit sind danach wieder da, sie stehen in `meta.json` im selben Ordner.

Der Cache darf jederzeit weg, solange die App nicht läuft.

Mit `RUSTNDRAG_LIBRARY` liegt alles zusammen in einem anderen Ordner, auch Einstellungen (`.settings.json`) und Cache (`.cache/`). Das ist für Versuche gedacht, die echte Library bleibt dabei unberührt:

```sh
open --env RUSTNDRAG_LIBRARY="$HOME/rustndrag-versuch" dist/Rustndrag.app
```

## Eine Sprache ergänzen

Am Beispiel Französisch:

1. `locales/en.yml` nach `locales/fr.yml` kopieren und die Texte übersetzen. Platzhalter wie `%{name}` bleiben, wie sie sind.
2. `resources/fr.lproj/InfoPlist.strings` anlegen, mit der Begründung für die Bildschirmaufnahme.
3. `fr` in `resources/Info.plist` unter `CFBundleLocalizations` und in `src/ui/language.rs` eintragen, dort auch, ab wann die Mehrzahl gilt.

`cargo test` meldet fehlende Texte, abweichende Platzhalter und vergessene Einträge.

## Icon

`resources/icon.icns` entsteht mit `scripts/icon.sh` aus `scripts/icon.swift`.

## Lizenz

[MIT](LICENSE)
