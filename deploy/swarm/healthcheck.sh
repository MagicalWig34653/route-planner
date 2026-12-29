#!/usr/bin/env bash
# Zeigt, ob der Routenplaner im Swarm läuft und bereit ist (die Datenbank eingeschlossen).
#
# Aufruf: deploy/swarm/healthcheck.sh
set -euo pipefail
# shellcheck source=deploy/swarm/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
case "${1:-}" in "") ;; -h|--help) usage ;; *) fail "Diese Option gibt es nicht: $1" ;; esac
need_manager
need_env
docker service ps "$(stack_name)_app" --filter desired-state=running 2>/dev/null ||
  fail "Den Stack $(stack_name) gibt es nicht. Starte ihn mit deploy/swarm/update.sh --redeploy."
app_running "$(image_name):$(env_value ROUTE_PLANNER_TAG)" || {
  show_service
  fail "Der Routenplaner ist nicht bereit (Meldungen oben)."
}
echo "Alles läuft (Fassung $(env_value ROUTE_PLANNER_TAG))."
