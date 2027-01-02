#!/bin/bash
# Baut zwei Versionen einer Versuchs-App, um Updates auf diesem Mac auszuprobieren.
# Nichts wird hochgeladen, und im Schlüsselbund ändert sich nichts.
#
#   scripts/update-trial.sh <leerer Ordner>
#
#   RUSTNDRAG_SIGN_IDENTITY   genauer Name, „Developer ID Application: …“ (Pflicht)
#
# Die App hat eine eigene Kennung, damit sie weder die Berechtigung noch die
# Vorgaben der echten berührt, und eine eigene Library im Zielordner. Danach trägt dist/Rustndrag.app die Developer ID.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/identity.sh
source "$root/scripts/identity.sh"

old=0.0.1
new=0.0.2
port=8765
name=${RUSTNDRAG_SIGN_IDENTITY:-}
target=${1:-}

[[ $name == "Developer ID Application: "* ]] ||
    fail "RUSTNDRAG_SIGN_IDENTITY fehlt oder ist keine Developer ID Application."
reject_foreign_identity "$name"
{ [ -n "$target" ] && [ -d "$target" ] && [ -z "$(ls -A "$target")" ]; } ||
    fail "Aufruf: scripts/update-trial.sh <leerer Ordner>"
target=$(cd "$target" && pwd)

RUSTNDRAG_UPDATES=1 "$root/scripts/bundle.sh"
sparkle=$("$root/scripts/sparkle.sh")
hash=$(identity_hashes "$name")

# Ein Schlüssel nur für diesen Versuch, in der Form, die Sparkle erwartet. Mit Swift,
# weil das openssl von macOS kein Ed25519 kennt.
key=$target/private-key
pair=$(/usr/bin/xcrun swift - <<'END'
import CryptoKit
let key = Curve25519.Signing.PrivateKey()
print(key.rawRepresentation.base64EncodedString(), key.publicKey.rawRepresentation.base64EncodedString())
END
)
(umask 077 && printf '%s\n' "${pair% *}" > "$key")
public=${pair#* }

# Legt eine Kopie der gebauten App mit dieser Version an.
#   $1 Version, $2 Zielordner
make_app() {
    local app=$2/Rustndrag.app plist
    plist=$app/Contents/Info.plist
    mkdir -p "$2"
    /usr/bin/ditto "$root/dist/Rustndrag.app" "$app"
    /usr/bin/plutil -replace CFBundleShortVersionString -string "$1" "$plist"
    /usr/bin/plutil -replace CFBundleVersion -string "$1" "$plist"
    /usr/bin/plutil -replace CFBundleIdentifier -string app.rustndrag.Rustndrag.UpdateTrial "$plist"
    /usr/bin/plutil -replace CFBundleName -string "Rustndrag Versuch" "$plist"
    /usr/bin/plutil -replace CFBundleDisplayName -string "Rustndrag Versuch" "$plist"
    # Nicht über „open --env“: Nach dem Update startet Sparkle die App ohne diese
    # Angabe, und sie öffnete dann die echte Library.
    /usr/libexec/PlistBuddy -c "Add :LSEnvironment dict" \
        -c "Add :LSEnvironment:RUSTNDRAG_LIBRARY string $target/library" "$plist"
    /usr/bin/plutil -replace SUFeedURL -string "http://localhost:$port/appcast.xml" "$plist"
    /usr/bin/plutil -replace SUPublicEDKey -string "$public" "$plist"
    /usr/bin/plutil -replace RustndragUpdateTrial -bool true "$plist"
    /usr/bin/plutil -replace NSAppTransportSecurity -json '{"NSAllowsLocalNetworking":true}' "$plist"
    /usr/bin/codesign --force --options runtime --sign "$hash" "$app"
    /usr/bin/codesign --verify --strict --deep "$app"
}

mkdir "$target/library"
make_app "$old" "$target/app"
make_app "$new" "$target/new"
mkdir "$target/feed"
/usr/bin/ditto -c -k --keepParent "$target/new/Rustndrag.app" "$target/feed/Rustndrag-$new.zip"
printf '## Trial\n\n- Only for testing updates\n' > "$target/feed/Rustndrag-$new.md"
"$sparkle/bin/generate_appcast" --ed-key-file "$key" --embed-release-notes \
    --maximum-deltas 0 --download-url-prefix "http://localhost:$port/" "$target/feed"

cat <<END
Fertig. So geht es weiter:
  (cd "$target/feed" && python3 -m http.server $port --bind 127.0.0.1)
  open "$target/app/Rustndrag.app"
END
