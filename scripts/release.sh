#!/bin/bash
# Baut Rustndrag für andere Macs: signiert mit einer Developer ID, lässt die App
# von Apple notarisieren und legt sie als dist/Rustndrag-<Version>.zip ab. Dazu
# kommt dist/appcast.xml, daraus erfahren installierte Apps von der Version.
# Dabei wird die App zu Apple hochgeladen.
#
#   RUSTNDRAG_SIGN_IDENTITY   genauer Name, „Developer ID Application: …“ (Pflicht)
#   RUSTNDRAG_NOTARY_PROFILE  Profil aus „notarytool store-credentials“ (Pflicht)
#   RUSTNDRAG_NOTES           Markdown-Datei mit den Neuerungen, sie stehen im
#                             Update-Fenster (Pflicht)
#
# Der Appcast wird mit dem Sparkle-Schlüssel „rustndrag“ aus dem Schlüsselbund
# signiert. Vorhandene Dateien werden erst ersetzt, wenn die neuen fertig und
# geprüft sind.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/identity.sh
source "$root/scripts/identity.sh"

app=$root/dist/Rustndrag.app
name=${RUSTNDRAG_SIGN_IDENTITY:-}
profile=${RUSTNDRAG_NOTARY_PROFILE:-}
notes=${RUSTNDRAG_NOTES:-}
account=rustndrag

# --- Prüfen, bevor lange gebaut wird -----------------------------------------

[ -n "$name" ] || fail "RUSTNDRAG_SIGN_IDENTITY fehlt."
[[ $name == "Developer ID Application: "* ]] ||
    fail "„${name}“ ist keine Developer ID Application."
reject_foreign_identity "$name"
[ -n "$profile" ] || fail "RUSTNDRAG_NOTARY_PROFILE fehlt."
{ [ -f "$notes" ] && /usr/bin/grep -q '[^[:space:]]' "$notes"; } ||
    fail "RUSTNDRAG_NOTES fehlt oder zeigt auf keine Datei mit Inhalt."
sparkle=$("$root/scripts/sparkle.sh")
# Mit einem anderen Schlüssel lehnten alle installierten Apps das Update ab.
public=$(/usr/bin/plutil -extract SUPublicEDKey raw -o - "$root/resources/updates.plist")
found=$("$sparkle/bin/generate_keys" --account "$account" -p) ||
    fail "Der Sparkle-Schlüssel „${account}“ fehlt im Schlüsselbund."
[ "$found" = "$public" ] ||
    fail "Der Sparkle-Schlüssel im Schlüsselbund passt nicht zu SUPublicEDKey in resources/updates.plist."
xcrun notarytool history --keychain-profile "$profile" > /dev/null ||
    fail "Die Anmeldung bei Apple mit dem Profil „${profile}“ klappt nicht."

# --- Bauen und signieren -----------------------------------------------------

# Ohne Zeitstempel von Apple wird die App nicht notarisiert.
RUSTNDRAG_UPDATES=1 RUSTNDRAG_SIGN_IDENTITY=$name RUSTNDRAG_CODESIGN_FLAGS=--timestamp "$root/scripts/bundle.sh"

version=$(/usr/bin/plutil -extract CFBundleShortVersionString raw -o - "$app/Contents/Info.plist")
zip=$root/dist/Rustndrag-$version.zip

work=$(mktemp -d "$root/dist/.release.XXXXXX")
trap 'rm -rf "$work"' EXIT

# --- Notarisieren ------------------------------------------------------------

/usr/bin/ditto -c -k --keepParent "$app" "$work/upload.zip"
echo "Lade die App zu Apple hoch und warte auf das Ergebnis …"
submitted=0
xcrun notarytool submit "$work/upload.zip" --keychain-profile "$profile" \
    --wait --output-format json > "$work/result.json" || submitted=$?

# Auf den Rückgabewert allein ist kein Verlass: Er kann auch bei einer Ablehnung 0 sein.
result_value() {
    /usr/bin/plutil -extract "$1" raw -o - "$work/result.json" 2> /dev/null
}
id=$(result_value id) || id=
status=$(result_value status) || status=
if [ "$submitted" -ne 0 ] || [ "$status" != Accepted ]; then
    cat "$work/result.json" >&2
    if [ -n "$id" ]; then
        xcrun notarytool log "$id" --keychain-profile "$profile" >&2 || true
    fi
    fail "Apple hat die App nicht notarisiert (Status: ${status:-unbekannt})."
fi

xcrun stapler staple "$app"
xcrun stapler validate "$app"
spctl --assess --type execute --verbose=2 "$app"

# --- Ablegen -----------------------------------------------------------------

# Noch einmal packen, damit das angeheftete Ticket im Zip ist.
feed=$work/feed
mkdir "$feed"
/usr/bin/ditto -c -k --keepParent "$app" "$feed/Rustndrag-$version.zip"
# Unter demselben Namen wie das Zip, so findet generate_appcast die Neuerungen.
cp "$notes" "$feed/Rustndrag-$version.md"
"$sparkle/bin/generate_appcast" --account "$account" --embed-release-notes --maximum-deltas 0 \
    --download-url-prefix "https://github.com/tredmann/rustndrag/releases/download/v$version/" "$feed"
"$root/scripts/check-appcast.sh" "$feed/appcast.xml" "$feed/Rustndrag-$version.zip" "$version"
mv -f "$feed/Rustndrag-$version.zip" "$zip"
mv -f "$feed/appcast.xml" "$root/dist/appcast.xml"
echo "Fertig: ${zip} und ${root}/dist/appcast.xml"
