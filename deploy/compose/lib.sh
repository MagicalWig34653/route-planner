# shellcheck shell=bash
# Helpers of the Compose way. Sourced, not executed.
# shellcheck source=deploy/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/../lib.sh"

need_docker() {
  command -v docker >/dev/null || fail "Docker fehlt."
  docker compose version >/dev/null 2>&1 || fail "Docker Compose v2 fehlt."
  docker info >/dev/null 2>&1 || fail "Docker läuft nicht oder du darfst es nicht benutzen."
}
need_env() { [ -r "$ENV_FILE" ] || fail "$ENV_FILE fehlt. Richte zuerst mit deploy/compose/setup.sh ein."; }
compose() { docker compose --env-file "$ENV_FILE" -f "$ROOT/deploy/compose/compose.yaml" "$@"; }
planner() { compose exec -T app /usr/local/bin/route-planner "$@"; }

wait_ready() {
  step "Warten, bis der Routenplaner bereit ist"
  for _ in $(seq 1 90); do
    planner healthcheck >/dev/null 2>&1 && return 0
    sleep 2
  done
  compose logs --tail 30 app >&2 || true
  return 1
}
