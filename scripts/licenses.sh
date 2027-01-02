#!/bin/bash
# Erzeugt THIRD-PARTY-LICENSES neu, nötig nach jeder Änderung an Cargo.lock oder an
# der Version von Sparkle.
# Braucht cargo-about: cargo install cargo-about --locked --features cli
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
# shellcheck source=scripts/identity.sh
source "$root/scripts/identity.sh"

# Diese Dateien ordnet cargo-about keiner Lizenz zu, sie kommen ungekürzt ans Ende.
own_texts=(
    gpui-kit-assets/LICENSE-LUCIDE
    chrono/LICENSE.txt
    exr/LICENSE.md
    granit-parser/LICENSE
    granit-parser/.licenses/ChenYuheng-MIT
    granit-parser/.licenses/Ethiraric-MIT
    libm/LICENSE.txt
)

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cargo about generate --frozen --config licenses/about.toml licenses/about.hbs -o "$work/list"
# Mustertexte ohne Rechteinhaber verweisen auf die Hinweise am Ende.
sed -E 's/^Copyright \(c\) <year> <(owner|copyright holders)>\.? *$/Copyright (c) the respective authors, see "Additional notices"/' \
    "$work/list" > "$work/result"
cat licenses/additional.txt >> "$work/result"

cargo metadata --locked --format-version 1 --filter-platform aarch64-apple-darwin > "$work/metadata"
# Trennlinie, Name und Lizenztext ans Ende.
append() {
    {
        printf '\n%s\n%s\n\n' "$(printf '%.0s-' {1..80})" "$1"
        cat "$2"
        echo
    } >> "$work/result"
}

for entry in "${own_texts[@]}"; do
    package=${entry%%/*}
    manifest=$(/usr/bin/python3 -c '
import json, sys
found = [p["manifest_path"] for p in json.load(open(sys.argv[1]))["packages"] if p["name"] == sys.argv[2]]
if len(found) == 1: print(found[0])' "$work/metadata" "$package")
    [ -n "$manifest" ] || fail "Das Paket ${package} fehlt oder kommt mehrfach vor."
    text=$(dirname "$manifest")/${entry#*/}
    [ -f "$text" ] || fail "${entry} fehlt."
    append "$package" "$text"
done

# Nennt auch die Lizenzen dessen, was in Sparkle steckt.
sparkle=$(scripts/sparkle.sh)
append Sparkle "$sparkle/LICENSE"

mv "$work/result" THIRD-PARTY-LICENSES
echo "Fertig: THIRD-PARTY-LICENSES"
