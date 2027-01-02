# Automatische Updates: Design

Stand: 2027-01-02. Status: vom Nutzer freigegeben, umgesetzt. Das erste echte Update, auf 1.1.2, hat geklappt.

Kennzeichnung wie im [Hauptdesign](2026-12-30-rustndrag-design.md): **[N]** vom Nutzer, **[V]** unwidersprochener Vorschlag, **[E]** Entscheidung des Autors.

## Absicht

Der Nutzer entwickelt Rustndrag auf einem Mac und benutzt es auch auf anderen. Bisher muss er jede neue Version dort von Hand herunterladen und austauschen. Künftig findet die App neue Versionen selbst und installiert sie [N].

**Ziele**

- Eine veröffentlichte Version kommt mit einem Klick auf jeden Mac, auf Wunsch ganz ohne.
- Kein eigener Server: Alles liegt in den GitHub-Releases [N].
- Nach einem Update läuft die App wie vorher: Library, Einstellungen und Berechtigung zur Bildschirmaufnahme bleiben.

**Nicht enthalten:** Beta-Kanal, Teil-Updates (das Zip hat nur 11 MB), Rückkehr zu einer älteren Version, Veröffentlichen ohne Zustimmung, Bauen auf GitHub [E].

**Ein Fehlschlag wäre**

- Eine Bearbeitung geht beim Neustart verloren.
- Nach einem gescheiterten Update startet keine Version mehr.
- Die App installiert etwas, das nicht vom Nutzer stammt.
- Ein Update-Fenster stört eine laufende Aufnahme.

## Ansätze

| | Idee | Vorteil | Nachteil |
|---|---|---|---|
| **A (gewählt [N])** | [Sparkle 2](https://sparkle-project.org) | Prüfen, Austauschen und Neustarten sind seit Jahren erprobt; braucht nur Dateien auf einem Webserver | fremdes Framework im Paket, Anbindung an Rust, zusätzlicher Schlüssel |
| B | eigener Updater | Aussehen der App, keine neue Abhängigkeit | der heikelste Teil wäre selbst gebaut und abzusichern |
| C | nur ein Hinweis mit Link | sehr wenig Code | der umständliche Teil bliebe |

## Verhalten

- **Suche:** einmal am Tag, ab Werk eingeschaltet, ohne Rückfrage beim Start [V]. Scheitert sie, etwa ohne Internet, bleibt das still; die App versucht es später wieder [E].
- **Von Hand:** Menüpunkt „Nach Updates suchen …“ im App-Menü über „Einstellungen…“ [V]. Hier wird jedes Ergebnis gezeigt, auch „Sie haben die neueste Version“ und Fehler [E].
- **Neue Version:** Das Standardfenster von Sparkle zeigt Version und Neuerungen und bietet Installieren, Später und Überspringen an [V].
- **Ganz automatisch:** auf Wunsch, ab Werk aus [V]. Das Update wird dann im Hintergrund geladen und beim nächsten Beenden eingespielt [E].
- **Aufnahme:** Solange eine Aufnahme läuft, erscheint kein Update-Fenster. Es kommt danach, beim Beenden gar nicht [E]. Umgekehrt startet keine Aufnahme, solange eine Suche von Hand läuft oder ein modaler Hinweis von Sparkle offen ist; Tastenkürzel verfallen dann und wirken nicht nach. Scheitert ein vom Nutzer gestarteter Download mitten in einer Auswahl, bricht der Hinweis sie ab [E].
- **Letztes Fenster:** Schließt der Nutzer das letzte Fenster der App, endet sie wie bisher, auch bei offenem Update-Fenster oder laufendem Download. Das Update wird beim nächsten Mal wieder angeboten [E].

### Einstellungen

Ein neuer Abschnitt am Ende des Einstellungsfensters [E]:

```
Updates
  [x] Automatisch nach Updates suchen
      Einmal am Tag bei GitHub. Über dich und deine Bilder wird nichts übertragen.
  [ ] Updates automatisch installieren
      Lädt neue Versionen im Hintergrund und installiert sie beim Beenden.
```

- Ist die Suche aus, ist der zweite Schalter gesperrt. Der Menüpunkt geht weiterhin [E].
- Beide Werte speichert Sparkle selbst, in den Benutzervorgaben von macOS und nicht in `settings.json`. So gibt es nur einen Stand, auch wenn der Schalter im Update-Fenster benutzt wird. Das Einstellungsfenster zeigt immer den aktuellen Wert [E].
- Das Aussehen wurde vor dem Code in `design/rustndrag.figcraft` angelegt und vom Nutzer freigegeben [N]. Mit dem Abschnitt ist das Fenster 930 statt 810 Punkt hoch, damit nichts gescrollt werden muss; auf kleineren Bildschirmen wird gescrollt [V].

### Beenden und Neustart

Das Update benutzt den vorhandenen Weg `AppState::quit`: Offene Namen, Texte und Bearbeitungen werden erst gespeichert [V]. Lässt sich etwas nicht speichern, bleibt die App offen und sagt warum, wie heute. Das Update wird dann nicht erzwungen, sondern beim nächsten Beenden eingespielt oder erneut angeboten. Wie bei ⌘Q gilt: Löst der Nutzer es nach der Meldung selbst noch einmal aus, endet die App in jedem Fall, und die nicht speicherbare Änderung ist verloren. Von allein versucht das Update es nie ein zweites Mal. Nach einem abgelehnten Neustart startet Sparkle die App auch beim nächsten normalen Beenden wieder [E].

### Sprache

Die Texte in Menü und Einstellungen stehen wie alle in `locales/*.yml`. Die Fenster von Sparkle bringen eigene Übersetzungen mit; das ist die einzige Ausnahme von der Regel für sichtbare Texte. Sie müssen der Sprache der App folgen, deshalb kommen nur Deutsch und Englisch von Sparkle ins Paket [E]. Die Neuerungen sind auf Englisch, wie schon auf GitHub [E].

## Sicherheit und Datenschutz

- **Herkunft:** Installiert wird nur, was mit dem eigenen Sparkle-Schlüssel (EdDSA) signiert ist. Das prüft Sparkle. Auf die Developer ID der laufenden App kommt es dabei nur an, wenn der Sparkle-Schlüssel wechselt. Der Schlüssel ist also die eigentliche Sperre und entsprechend zu schützen.
- **Schlüssel:** Der private Teil liegt nur im Schlüsselbund des Nutzers, der öffentliche in `Info.plist`. Vor dem Anlegen wird gefragt. Der Nutzer legt eine Sicherung außerhalb des Repos ab [V].
- **Verlust:** Sparkle erlaubt, den Schlüssel oder das Zertifikat zu wechseln, aber nicht beides in derselben Version. Das kommt in `DEVELOPMENT.md` [E].
- **Netzwerk:** Die App spricht nur für Updates mit GitHub, über HTTPS. GitHub sieht dabei die IP-Adresse und die übliche Kennung mit App-Name und Version. Die optionalen Systemdaten von Sparkle bleiben aus [V].
- Ersetzt „Kein Netzwerkzugriff“ im Hauptdesign, in `CLAUDE.md` und in der README durch: kein Netzwerkzugriff außer für Updates, abschaltbar. „Keine Telemetrie“ bleibt [V].

## Technik

- **Version:** Sparkle 2.11.2, fest vorgegeben samt Prüfsumme. Ein Skript lädt es beim Bauen; es kommt nicht ins Repo [E].
- **Anbindung:** Sparkle wird beim Start aus dem App-Paket geladen und über `objc2` angesprochen, nur in `src/platform/`. `cargo build` und `cargo test` brauchen Sparkle dadurch nicht. Der Rest der App kennt nur eine schmale Schnittstelle, die in Tests ersetzt wird [E].
- **Nur in Releases:** Allein `release.sh` legt Sparkle und die Update-Adresse ins Paket. Entwicklungs-Builds enthalten beides nicht und zeigen weder Menüpunkt noch Abschnitt; sonst ersetzten sie sich durch das Release. Auch mit gesetztem `RUSTNDRAG_LIBRARY` bleibt der Updater aus [E].
- **Fehlt etwas im Release:** Lässt sich Sparkle dort nicht laden, startet die App trotzdem und meldet es [E].
- **Paket:** Die XPC-Dienste von Sparkle entfallen, die App läuft ohne Sandbox. Übrige Teile werden von innen nach außen mit derselben Identität signiert, ohne `--deep` [E].
- **Lizenz:** Die Lizenz von Sparkle samt enthaltener Fremdteile kommt in `THIRD-PARTY-LICENSES` [E].

### Veröffentlichen

- Jedes Release enthält zusätzlich `appcast.xml` mit genau dieser Version: Nummer, Mindestversion von macOS, Neuerungen, Signatur und die feste Adresse des Zips unter seinem Tag [E].
- Die App fragt immer `https://github.com/tredmann/rustndrag/releases/latest/download/appcast.xml`. Ein Entwurf ist dort nicht sichtbar. Erst das Veröffentlichen bietet die Version an, und das geschieht weiter nur nach Zustimmung [V].
- `scripts/check-appcast.sh` prüft Appcast und Zip so, wie es eine installierte App täte, mit dem öffentlichen Schlüssel aus der App. Damit lässt sich auch ein schon veröffentlichtes Release prüfen [E].
- `release.sh` bekommt die Datei mit den Neuerungen als Eingabe, erzeugt den Appcast nach dem endgültigen Zip und prüft, ob die Signatur zum öffentlichen Schlüssel in `Info.plist` passt. Sonst bricht es ab [E].
- Die Checkliste in `DEVELOPMENT.md` kommt auf diesen Stand. Neu darin: Ein Release ohne `appcast.xml` darf nie das neueste sein, sonst scheitert die Suche bei allen.

## Einführung

Die erste Version mit Updates wird 1.1.0 [E]. Version 1.0.0 kennt die Funktion nicht, deshalb wird 1.1.0 auf jedem Mac einmal von Hand installiert [V]. Die App muss dafür im Programme-Ordner liegen.

## Zuerst ausprobieren

Vor allem anderen klärt ein Versuch mit zwei lokalen Versionen, signiert mit der Developer ID, und einem lokalen Appcast:

1. Sparkle lässt sich aus dem Rust-Programm laden, und seine Fenster funktionieren neben GPUI.
2. Der Neustart läuft über `AppState::quit`, auch wenn das Beenden abgelehnt wird.
3. Die Berechtigung zur Bildschirmaufnahme bleibt nach dem Update gültig.

Der Versuch läuft mit eigener Library und ersetzt nicht `/Applications/Rustndrag.app`. Weil der Updater dabei an sein muss, darf der Versuchsbau die Sperre durch `RUSTNDRAG_LIBRARY` umgehen; im Release geht das nicht. Scheitert einer der Punkte, wird vor dem Weiterbauen neu entschieden.

**Ergebnis vom 2027-01-02** mit `scripts/update-trial.sh`:

- Sparkle lädt aus dem Rust-Programm, das Update-Fenster erscheint auf Deutsch, Update und Neustart gelingen.
- Ein im Editor noch offener Text war nach dem Update gespeichert. Sparkle schickt je Klick genau eine Bitte zu beenden; sie läuft über denselben Weg wie „Beenden“ im Dock. Ein eigener Weg für Updates ist deshalb nicht nötig [E].
- Automatisch geladen, wird das Update beim Beenden eingespielt. Ein Zip mit einem veränderten Byte wird abgelehnt, die alte Version bleibt.
- **Vor 1.1.0 nicht geprüft:** ob die Berechtigung zur Bildschirmaufnahme ein Update übersteht. Der Versuch kam nicht so weit, und der Nutzer hat entschieden, trotzdem weiterzumachen [N]. Dafür spricht, dass beide Versionen für macOS dieselbe Signaturanforderung haben. Nachtrag 2027-01-02: Nach dem ersten echten Update, auf 1.1.2, gingen Aufnahmen ohne neue Nachfrage [N].
- **Nicht geprüft:** eine Aufnahme per Hotkey, während ein Hinweis von Sparkle wie „neueste Version“ offen ist. Solche Hinweise sind modal, und macOS gäbe der Auswahl dann weder Maus noch Tasten. Solange einer offen ist, startet deshalb keine Aufnahme [E].
- Der Versuch hat eine eigene Kennung und trägt den Ordner seiner Library fest in sich: Sparkle startet die App ohne die Umgebungsvariablen neu, und sie öffnete sonst die echte Library [E].

## Prüfung

**Automatisch:** Menüpunkt und Abschnitt erscheinen nur mit Updater; die Schalter lesen und setzen den Wert des Updaters; kein Update-Fenster während einer Aufnahme; Neustart mit offener und mit nicht speicherbarer Bearbeitung; alle Texte in beiden Sprachen.

**Von Hand:** Update mit Klick und automatisch, deutsch und englisch; kein Internet; veränderter Zip wird abgelehnt und die alte Version läuft weiter; Aufnahme nach dem Update ohne neue Freigabe; danach ein echtes Update von 1.1.0 auf die nächste Version auf einem anderen Mac.

## Dem Umsetzenden überlassen

Name und Zuschnitt der Module und Skripte, genaue Sparkle-Aufrufe, Art der Kennzeichnung eines Versuchsbaus, Feinschliff der Texte.
