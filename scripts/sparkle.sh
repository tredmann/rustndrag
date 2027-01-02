#!/bin/bash
# Lädt Sparkle in der festgelegten Version nach target/sparkle und gibt den Ordner
# aus. Darin liegen Sparkle.framework, bin/ und LICENSE. Ist er schon da, wird
# nichts geladen.
set -euo pipefail

version=2.11.2
checksum=5bf1bedbee125ed4de7fa2499969976ba5bd8e2a5bd0c2e3a6ad8757178ac528

root=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=scripts/identity.sh
source "$root/scripts/identity.sh"

target=$root/target/sparkle/$version
if [ ! -d "$target" ]; then
    mkdir -p "$root/target/sparkle"
    work=$(mktemp -d "$root/target/sparkle/.load.XXXXXX")
    trap 'rm -rf "$work"' EXIT
    echo "Lade Sparkle ${version} …" >&2
    /usr/bin/curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
        --output "$work/archive" \
        "https://github.com/sparkle-project/Sparkle/releases/download/$version/Sparkle-$version.tar.xz"
    found=$(/usr/bin/shasum -a 256 "$work/archive" | cut -d ' ' -f 1)
    [ "$found" = "$checksum" ] ||
        fail "Sparkle ${version} hat die Prüfsumme ${found}, erwartet war ${checksum}."
    mkdir "$work/content"
    /usr/bin/tar -xJf "$work/archive" -C "$work/content"
    mv "$work/content" "$target"
fi
echo "$target"
