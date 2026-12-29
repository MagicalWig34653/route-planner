#!/usr/bin/env bash
# Zeigt einen Link für den ersten Admin, oder für einen Admin, der alle Passkeys verloren hat.
# Der Link gilt einmal und 60 Minuten. Ältere Links gelten danach nicht mehr.
#
# Aufruf: deploy/swarm/admin.sh [--email ADRESSE]
#   ohne Option        erster Admin, solange es noch keinen gibt
#   --email ADRESSE    neue Anmeldung für einen vorhandenen Admin; seine bisherigen Passkeys gelten danach nicht mehr
set -euo pipefail
# shellcheck source=deploy/swarm/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

case "${1:-}" in
  "") [ $# = 0 ] || fail "Diese Option gibt es nicht (Hilfe: --help)" ;;
  -h|--help) usage ;;
  --email) [ $# = 2 ] || fail "Nach --email fehlt die Adresse." ;;
  *) fail "Diese Option gibt es nicht: $1 (Hilfe: --help)" ;;
esac
need_manager
need_env
load_env
tag="$(env_value ROUTE_PLANNER_TAG)"
[ -n "$tag" ] || fail "Der Routenplaner läuft noch nicht. Starte ihn mit deploy/swarm/update.sh --redeploy."
code=0
planner_once admin "$tag" admin-link "$@" || code=$?
show_admin_link "$ONE_OFF_OUT" "$code" deploy/swarm/admin.sh "$@"
