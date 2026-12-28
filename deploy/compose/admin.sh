#!/usr/bin/env bash
# Zeigt einen Link für den ersten Admin, oder für einen Admin, der alle Passkeys verloren hat.
# Der Link gilt einmal und 60 Minuten. Ältere Links gelten danach nicht mehr.
#
# Aufruf: deploy/compose/admin.sh [--email ADRESSE]
#   ohne Option        erster Admin, solange es noch keinen gibt
#   --email ADRESSE    neue Anmeldung für einen vorhandenen Admin; seine bisherigen Passkeys gelten danach nicht mehr
set -euo pipefail
# shellcheck source=deploy/compose/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

case "${1:-}" in
  "") [ $# = 0 ] || fail "Diese Option gibt es nicht (Hilfe: --help)" ;;
  -h|--help) usage ;;
  --email) [ $# = 2 ] || fail "Nach --email fehlt die Adresse." ;;
  *) fail "Diese Option gibt es nicht: $1 (Hilfe: --help)" ;;
esac
need_docker
need_env
if ! out="$(planner admin-link "$@" 2>&1)"; then
  case "$out" in
    *"already an admin"*) fail "Es gibt schon einen Admin. Neue Anmeldung für ihn: deploy/compose/admin.sh --email ADRESSE" ;;
    *"no admin has this address"*) fail "Es gibt keinen Admin mit dieser Adresse." ;;
    *"not an e-mail address"*) fail "Das ist keine E-Mail-Adresse: $2" ;;
    *) echo "$out" >&2; fail "Der Link konnte nicht erstellt werden. Läuft der Routenplaner? deploy/compose/healthcheck.sh" ;;
  esac
fi
echo "Öffne diesen Link in deinem Browser. Er gilt einmal und 60 Minuten:"
echo
grep -E '^https?://' <<<"$out"
