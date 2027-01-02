#!/bin/bash
# Prüft, ob installierte Apps dieses Update finden und annehmen würden.
#
#   scripts/check-appcast.sh <appcast.xml> <zip> <Version> [Adresse vor dem Dateinamen]
#
# Die Signatur wird mit dem öffentlichen Schlüssel aus der App im Zip geprüft. Der
# private Schlüssel ist dafür nicht nötig.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/identity.sh
source "$root/scripts/identity.sh"

[ $# -ge 3 ] || fail "Aufruf: scripts/check-appcast.sh <appcast.xml> <zip> <Version> [Adresse]"
appcast=$1
zip=$2
version=$3
prefix=${4:-https://github.com/tredmann/rustndrag/releases/download/v$version/}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
/usr/bin/ditto -x -k "$zip" "$work"

app_value() {
    /usr/bin/plutil -extract "$1" raw -o - "$work/Rustndrag.app/Contents/Info.plist"
}
[ "$(app_value CFBundleVersion)" = "$version" ] ||
    fail "Im Zip steckt Version $(app_value CFBundleVersion), nicht ${version}."
public=$(app_value SUPublicEDKey)
[ -n "$public" ] || fail "Die App im Zip hat keinen öffentlichen Schlüssel."

signature=$(/usr/bin/python3 -I - "$appcast" "$version" "$(app_value LSMinimumSystemVersion)" \
    "$prefix$(basename "$zip")" "$(stat -f %z "$zip")" <<'END'
import sys
import xml.etree.ElementTree as ET

path, version, minimum, url, length = sys.argv[1:]
sparkle = "{http://www.andymatuschak.org/xml-namespaces/sparkle}"
items = ET.parse(path).getroot().findall("./channel/item")
if len(items) != 1:
    sys.exit(f"Fehler: Der Appcast enthält {len(items)} Versionen statt einer.")
item = items[0]
enclosure = item.find("enclosure")
if enclosure is None:
    sys.exit("Fehler: Im Appcast fehlt der Download.")
for name, found, wanted in [
    ("die Version", item.findtext(sparkle + "version"), version),
    ("die Mindestversion", item.findtext(sparkle + "minimumSystemVersion"), minimum),
    ("die Adresse", enclosure.get("url"), url),
    ("die Größe", enclosure.get("length"), length),
]:
    if found != wanted:
        sys.exit(f"Fehler: Im Appcast ist {name} {found}, erwartet war {wanted}.")
if not (item.findtext("description") or "").strip():
    sys.exit("Fehler: Im Appcast fehlen die Neuerungen.")
print(enclosure.get(sparkle + "edSignature") or sys.exit("Fehler: Im Appcast fehlt die Signatur."))
END
)

/usr/bin/xcrun swift - "$public" "$signature" "$zip" <<'END' ||
import CryptoKit
import Foundation
let args = CommandLine.arguments
guard let key = Data(base64Encoded: args[1]), let signature = Data(base64Encoded: args[2]),
      let publicKey = try? Curve25519.Signing.PublicKey(rawRepresentation: key),
      let zip = FileManager.default.contents(atPath: args[3]),
      publicKey.isValidSignature(signature, for: zip)
else { exit(1) }
END
    fail "Die Signatur im Appcast passt nicht zum Zip oder zum Schlüssel in der App."
echo "Appcast in Ordnung: Version ${version}"
