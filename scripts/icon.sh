#!/bin/bash
# Erzeugt resources/icon.icns aus scripts/icon.swift. Nur nach einer Änderung am
# Icon nötig, das Ergebnis liegt im Repository.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir "$work/icon.iconset"
swift "$root/scripts/icon.swift" "$work/icon.iconset"
iconutil --convert icns --output "$root/resources/icon.icns" "$work/icon.iconset"
echo "Geschrieben: $root/resources/icon.icns"
