#!/bin/bash
# Baut Rustndrag für andere Macs: signiert mit einer Developer ID, lässt die App
# von Apple notarisieren und legt sie als dist/Rustndrag-<Version>.zip ab.
# Dabei wird die App zu Apple hochgeladen.
#
#   RUSTNDRAG_SIGN_IDENTITY   genauer Name, „Developer ID Application: …“ (Pflicht)
#   RUSTNDRAG_NOTARY_PROFILE  Profil aus „notarytool store-credentials“ (Pflicht)
#
# Ein vorhandenes Zip wird erst ersetzt, wenn das neue fertig und geprüft ist.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/identity.sh
source "$root/scripts/identity.sh"

app=$root/dist/Rustndrag.app
name=${RUSTNDRAG_SIGN_IDENTITY:-}
profile=${RUSTNDRAG_NOTARY_PROFILE:-}

# --- Prüfen, bevor lange gebaut wird -----------------------------------------

[ -n "$name" ] || fail "RUSTNDRAG_SIGN_IDENTITY fehlt."
[[ $name == "Developer ID Application: "* ]] ||
    fail "„${name}“ ist keine Developer ID Application."
reject_foreign_identity "$name"
[ -n "$profile" ] || fail "RUSTNDRAG_NOTARY_PROFILE fehlt."
xcrun notarytool history --keychain-profile "$profile" > /dev/null ||
    fail "Die Anmeldung bei Apple mit dem Profil „${profile}“ klappt nicht."

# --- Bauen und signieren -----------------------------------------------------

# Ohne Zeitstempel von Apple wird die App nicht notarisiert.
RUSTNDRAG_SIGN_IDENTITY=$name RUSTNDRAG_CODESIGN_FLAGS=--timestamp "$root/scripts/bundle.sh"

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
/usr/bin/ditto -c -k --keepParent "$app" "$work/release.zip"
mv -f "$work/release.zip" "$zip"
echo "Fertig: ${zip}"
