#!/usr/bin/env bash
# Zeigt, ob Routenplaner und Datenbank laufen.
set -euo pipefail
# shellcheck source=deploy/compose/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
need_docker
need_env
compose ps
planner healthcheck || fail "Der Routenplaner ist nicht bereit. Meldungen: docker logs route-planner-app-1"
echo "Alles läuft (Fassung $(env_value ROUTE_PLANNER_TAG))."
