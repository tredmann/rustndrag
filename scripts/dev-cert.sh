#!/bin/bash
# Legt einmalig das selbst signierte Zertifikat an, mit dem Rustndrag auf diesem
# Mac signiert wird. Gibt es das Zertifikat schon, passiert nichts.
#
#   RUSTNDRAG_SIGN_IDENTITY  Name des Zertifikats (Vorgabe: Rustndrag Dev)
#   RUSTNDRAG_KEYCHAIN       Schlüsselbund (Vorgabe: der Anmelde-Schlüsselbund)
#
# Das Anmeldepasswort fragt nur macOS selbst ab, dieses Skript sieht es nie.
set -euo pipefail
umask 077

# shellcheck source=scripts/identity.sh
source "$(dirname "$0")/identity.sh"

name=${RUSTNDRAG_SIGN_IDENTITY:-Rustndrag Dev}
keychain=${RUSTNDRAG_KEYCHAIN:-$HOME/Library/Keychains/login.keychain-db}

reject_foreign_identity "$name"
# Der Name landet in der Konfiguration von openssl. Ohne Doppelpunkt kann er
# auch keine „Developer ID Application: …“ nachahmen.
[[ $name =~ ^[A-Za-z0-9][A-Za-z0-9\ ._-]*$ ]] ||
    fail "Der Name „${name}“ darf nur Buchstaben, Ziffern, Leerzeichen, Punkt, _ und - enthalten."
# Beide Pfade landen unten in einem Befehl für „security -i“.
unsafe=$'*["\\\\\n]*'
# shellcheck disable=SC2053
[[ $keychain != $unsafe ]] ||
    fail "Der Pfad des Schlüsselbunds enthält \", \\ oder einen Zeilenumbruch: ${keychain}"
[ -f "$keychain" ] || fail "Den Schlüsselbund ${keychain} gibt es nicht."

existing=$(identity_hashes "$name" "$keychain") ||
    fail "Der Schlüsselbund ${keychain} lässt sich nicht lesen."
if [ -n "$existing" ]; then
    echo "„${name}“ gibt es schon in ${keychain}, nichts zu tun."
    exit 0
fi

# Ein Zertifikat ohne seinen Schlüssel ist keine Identität. Ein zweites mit
# demselben Namen würde nur verwirren.
certificates=$(/usr/bin/security find-certificate -a "$keychain") ||
    fail "Der Schlüsselbund ${keychain} lässt sich nicht lesen."
if printf '%s\n' "$certificates" | grep -Fx -e "    \"labl\"<blob>=\"${name}\"" \
    -e "    \"alis\"<blob>=\"${name}\"" > /dev/null; then
    fail "In ${keychain} liegt ein Zertifikat „${name}“ ohne seinen Schlüssel. Bitte erst in der Schlüsselbundverwaltung prüfen und dort löschen."
fi

# Vor mktemp, damit kein Signal dazwischen den Ordner liegen lässt.
work=
trap '[ -z "$work" ] || rm -rf "$work"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 131' QUIT
trap 'exit 143' TERM
work=$(mktemp -d "${TMPDIR:-/tmp}/rustndrag-cert.XXXXXX")
# shellcheck disable=SC2053
[[ $work != $unsafe ]] ||
    fail "Der Pfad aus TMPDIR enthält \", \\ oder einen Zeilenumbruch: ${work}"
chmod 700 "$work"

# Immer das LibreSSL von macOS: Ein OpenSSL 3 aus Homebrew verschlüsselt
# PKCS#12-Dateien so, dass "security" sie nicht lesen kann.
openssl=/usr/bin/openssl

cat > "$work/cert.conf" <<CONF
[req]
distinguished_name = subject
x509_extensions = extensions
prompt = no
[subject]
CN = $name
[extensions]
basicConstraints = critical, CA:FALSE
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
subjectKeyIdentifier = hash
CONF

"$openssl" rand -hex 24 > "$work/password"
"$openssl" req -x509 -newkey rsa:2048 -sha256 -nodes -days 3650 \
    -config "$work/cert.conf" -keyout "$work/key.pem" -out "$work/cert.pem" 2> "$work/log" ||
    fail "Das Zertifikat ließ sich nicht erzeugen: $(cat "$work/log")"
"$openssl" pkcs12 -export -name "$name" -inkey "$work/key.pem" -in "$work/cert.pem" \
    -out "$work/identity.p12" -passout "file:$work/password"

# Nur codesign darf den Schlüssel benutzen, deshalb "-T" und nie "-A". Der Befehl
# geht über die Standardeingabe, damit das Kennwort in keiner Prozessliste steht.
printf 'import "%s" -k "%s" -f pkcs12 -P %s -T /usr/bin/codesign\n' \
    "$work/identity.p12" "$keychain" "$(cat "$work/password")" |
    /usr/bin/security -i > "$work/log" 2>&1 ||
    fail "Der Import ist fehlgeschlagen: $(cat "$work/log")"

# "security -i" meldet nicht jeden Fehler über den Rückgabewert.
imported=$(identity_hashes "$name" "$keychain") ||
    fail "Der Schlüsselbund ${keychain} lässt sich nicht lesen."
[ -n "$imported" ] || fail "Das Zertifikat fehlt nach dem Import: $(cat "$work/log")"

echo "„${name}“ liegt jetzt in ${keychain} (SHA-1 ${imported})."
echo "Beim ersten Signieren fragt macOS, ob codesign den Schlüssel benutzen darf."
