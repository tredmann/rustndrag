#!/bin/bash
# Erzeugt resources/icon.icns aus den PNGs in resources/icon/. Nur nach einer
# Änderung am Icon nötig, das Ergebnis liegt im Repository.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir "$work/icon.iconset"
for points in 16 32 128 256 512; do
    cp -X "$root/resources/icon/icon-$points.png" \
        "$work/icon.iconset/icon_${points}x${points}.png"
    cp -X "$root/resources/icon/icon-$((points * 2)).png" \
        "$work/icon.iconset/icon_${points}x${points}@2x.png"
done
iconutil --convert icns --output "$root/resources/icon.icns" "$work/icon.iconset"
echo "Geschrieben: $root/resources/icon.icns"
