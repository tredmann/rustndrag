# Gemeinsame Prüfungen von dev-cert.sh und bundle.sh, wird mit "source" geladen.
# shellcheck shell=bash

fail() {
    printf 'Fehler: %s\n' "$*" >&2
    exit 1
}

# Bricht ab, wenn ein Name aus identity.local im Namen oder im Inhaber eines
# Zertifikats vorkommt. Die Datei liegt nur lokal und darf fehlen: ein Name pro
# Zeile, leere Zeilen und solche mit "#" am Anfang zählen nicht.
reject_foreign_identity() {
    local file names name lower
    file=$(dirname "${BASH_SOURCE[0]}")/identity.local
    [ -e "$file" ] || return 0
    names=$(tr '[:upper:]' '[:lower:]' < "$file") || fail "${file} lässt sich nicht lesen."
    lower=$(printf '%s' "$1" | tr '[:upper:]' '[:lower:]')
    while read -r name; do
        case $name in
            "" | "#"*) continue ;;
        esac
        [[ $lower != *"$name"* ]] || fail "Mit „${1}“ wird Rustndrag nie signiert."
    done <<< "$names"
}

# Gibt den Inhaber (Subject) des Zertifikats mit diesem SHA-1-Wert aus. Scheitert,
# wenn er sich nicht lesen lässt.
#   $1 SHA-1-Wert, $2 Schlüsselbund (leer: alle aus der Suchliste)
certificate_subject() {
    local list pem subject
    list=$(/usr/bin/security find-certificate -a -Z -p ${2:+"$2"}) || return 1
    pem=$(printf '%s\n' "$list" | CERTIFICATE_HASH="$1" /usr/bin/awk '
        /^SHA-1 hash: / { found = ($3 == ENVIRON["CERTIFICATE_HASH"]) }
        found && /^-----BEGIN CERTIFICATE-----$/ { inside = 1 }
        inside { print }
        inside && /^-----END CERTIFICATE-----$/ { exit }')
    [ -n "$pem" ] || return 1
    subject=$(printf '%s\n' "$pem" |
        /usr/bin/openssl x509 -noout -subject -nameopt oneline,utf8,-esc_msb) || return 1
    [ -n "$subject" ] || return 1
    printf '%s\n' "$subject"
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
