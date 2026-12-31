# Gemeinsame Prüfungen von dev-cert.sh und bundle.sh, wird mit "source" geladen.
# shellcheck shell=bash

fail() {
    printf 'Fehler: %s\n' "$*" >&2
    exit 1
}

# Die Identität dieser Firma liegt zufällig auf dem Entwicklungs-Mac und ist
# für Rustndrag tabu.
reject_foreign_identity() {
    local lower
    lower=$(printf '%s' "$1" | tr '[:upper:]' '[:lower:]')
    case $lower in
        *"gesperrte firma"*) fail "Mit „${1}“ wird Rustndrag nie signiert." ;;
    esac
}

# Gibt die SHA-1-Werte aller Identitäten aus, die genau so heißen, einen pro
# Zeile. Ohne "-v", weil macOS einem selbst signierten Zertifikat nicht vertraut
# und es dort weglässt. Der Name wird ganz verglichen, weil "codesign" und
# "security" sich sonst mit einem Teil davon zufriedengeben.
#   $1 Name, $2 Schlüsselbund (leer: alle aus der Suchliste)
identity_hashes() {
    local list
    list=$(/usr/bin/security find-identity -p codesigning ${2:+"$2"}) || return 1
    printf '%s\n' "$list" | IDENTITY_NAME="$1" /usr/bin/awk '
        match($0, /^ *[0-9]+\) [0-9A-F]+ "/) {
            split($0, field, " ")
            rest = substr($0, RLENGTH + 1)
            wanted = ENVIRON["IDENTITY_NAME"] "\""
            if (rest == wanted || index(rest, wanted " (CSSMERR_") == 1) print field[2]
        }' | sort -u
}
