#!/bin/bash
# Baut dist/Rustndrag.app und signiert es.
#
#   RUSTNDRAG_SIGN_IDENTITY   genauer Name der Identität (Vorgabe: Rustndrag Dev)
#   RUSTNDRAG_CODESIGN_FLAGS  weitere Optionen für codesign, durch Leerzeichen getrennt
#   RUSTNDRAG_KEYCHAIN        nur dieser Schlüsselbund (Vorgabe: die Suchliste)
#
# Fehlt die Identität, bricht das Skript ab. Es weicht nie auf eine andere aus.
# Ein vorhandenes Paket wird erst ersetzt, wenn das neue signiert und geprüft ist.
set -euo pipefail

# Ein Rust aus Homebrew würde sonst das von rustup verdecken.
export PATH="$HOME/.cargo/bin:$PATH"

root=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/identity.sh
source "$root/scripts/identity.sh"

target=aarch64-apple-darwin
plist=$root/resources/Info.plist
app=$root/dist/Rustndrag.app
name=${RUSTNDRAG_SIGN_IDENTITY:-Rustndrag Dev}
keychain=${RUSTNDRAG_KEYCHAIN:-}

plist_value() {
    /usr/bin/plutil -extract "$1" raw -o - "$plist"
}

# --- Prüfen, bevor lange gebaut wird -----------------------------------------

reject_foreign_identity "$name"

flags=()
read -r -a flags <<< "${RUSTNDRAG_CODESIGN_FLAGS:-}"
for flag in ${flags[@]+"${flags[@]}"}; do
    case $flag in
        # Auch gebündelt wie in „-fs“.
        --sign* | -[!-]*s* | -s*)
            fail "Die Identität kommt nur aus RUSTNDRAG_SIGN_IDENTITY, nicht aus RUSTNDRAG_CODESIGN_FLAGS (${flag})."
            ;;
    esac
done

/usr/bin/plutil -lint -s "$plist"
version=$(/usr/bin/awk -F'"' '
    /^\[/ { package = ($0 == "[package]") }
    package && /^version *=/ { print $2; exit }' "$root/Cargo.toml")
[ -n "$version" ] || fail "In Cargo.toml steht keine Version."
for key in CFBundleShortVersionString CFBundleVersion; do
    value=$(plist_value "$key")
    [ "$value" = "$version" ] ||
        fail "Cargo.toml hat Version ${version}, ${key} in resources/Info.plist aber ${value}."
done

hashes=$(identity_hashes "$name" "$keychain") ||
    fail "Die Identitäten im Schlüsselbund lassen sich nicht lesen."
case $hashes in
    "") fail "Die Identität „${name}“ fehlt. Das Entwicklungszertifikat legt scripts/dev-cert.sh an." ;;
    *$'\n'*) fail "Die Identität „${name}“ gibt es mehrfach, sie ist nicht eindeutig." ;;
esac

# --- Bauen -------------------------------------------------------------------

minimum=$(plist_value LSMinimumSystemVersion)
export MACOSX_DEPLOYMENT_TARGET=$minimum
(cd "$root" && cargo build --release --target "$target" --target-dir "$root/target")
binary=$root/target/$target/release/rustndrag
built_for=$(vtool -show-build "$binary" | /usr/bin/awk '$1 == "minos" { print $2 }')
[ "$built_for" = "$minimum" ] ||
    fail "Das Programm verlangt macOS ${built_for}, in Info.plist steht ${minimum}."

# --- Zusammenstellen und signieren -------------------------------------------

mkdir -p "$root/dist"
work=$(mktemp -d "$root/dist/.bundle.XXXXXX")
cleanup() {
    # Unterbrochen, als das alte Paket schon weg und das neue noch nicht da war.
    if [ -e "$work/old.app" ] && [ ! -e "$app" ]; then
        mv "$work/old.app" "$app"
    fi
    rm -rf "$work"
}
trap cleanup EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

new=$work/Rustndrag.app
mkdir -p "$new/Contents/MacOS" "$new/Contents/Resources"
cp -X "$plist" "$new/Contents/Info.plist"
cp -X "$root/resources/icon.icns" "$new/Contents/Resources/icon.icns"
cp -X "$binary" "$new/Contents/MacOS/$(plist_value CFBundleExecutable)"

# Über den SHA-1-Wert, weil codesign bei Namen auch Teiltreffer nimmt.
/usr/bin/codesign --force --options runtime ${keychain:+--keychain "$keychain"} \
    ${flags[@]+"${flags[@]}"} --sign "$hashes" "$new"

/usr/bin/codesign --verify --strict --verbose=2 "$new"
/usr/bin/codesign --display --extract-certificates="$work/cert" "$new" 2> /dev/null
signed_with=$(/usr/bin/shasum "$work/cert0" | cut -d ' ' -f 1 | tr '[:lower:]' '[:upper:]')
[ "$signed_with" = "$hashes" ] || fail "Das Paket trägt nicht die Signatur von „${name}“."

# --- Ersetzen ----------------------------------------------------------------

if [ -e "$app" ]; then
    mv "$app" "$work/old.app"
fi
mv "$new" "$app"
echo "Fertig: ${app} (Version ${version}, signiert mit „${name}“)"
