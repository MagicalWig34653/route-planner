# shellcheck shell=bash
# Shared helpers of the scripts next to it. Sourced, not executed.
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
ENV_FILE="$ROOT/.env"

fail() { echo "Fehler: $*" >&2; exit 1; }
step() { echo "==> $*"; }
usage() { sed -n '2,/^set -euo/{/^#/p;}' "$0" | sed 's/^# \{0,1\}//'; exit 0; }

need_docker() {
  command -v docker >/dev/null || fail "Docker fehlt."
  docker compose version >/dev/null 2>&1 || fail "Docker Compose v2 fehlt."
  docker info >/dev/null 2>&1 || fail "Docker läuft nicht oder du darfst es nicht benutzen."
}
need_env() { [ -r "$ENV_FILE" ] || fail "$ENV_FILE fehlt. Richte zuerst mit deploy/compose/setup.sh ein."; }
compose() { docker compose --env-file "$ENV_FILE" -f "$ROOT/deploy/compose/compose.yaml" "$@"; }
planner() { compose exec -T app /usr/local/bin/route-planner "$@"; }

env_value() { sed -n "s/^$1=//p" "$ENV_FILE" | tail -1; }
set_env() { # KEY VALUE, keeps mode and order
  local tmp
  tmp="$(mktemp "$ENV_FILE.XXXXXX")"
  K="$1" V="$2" awk 'BEGIN{k=ENVIRON["K"]; v=ENVIRON["V"]} index($0,k"=")==1{print k"="v; f=1; next} {print} END{if(!f) print k"="v}' "$ENV_FILE" >"$tmp"
  chmod 600 "$tmp"
  mv "$tmp" "$ENV_FILE"
}

wait_ready() {
  step "Warten, bis der Routenplaner bereit ist"
  for _ in $(seq 1 90); do
    planner healthcheck >/dev/null 2>&1 && return 0
    sleep 2
  done
  compose logs --tail 30 app >&2 || true
  return 1
}

# The rules for the values in .env, used by setup.sh and settings.sh. The service checks them again.
valid() { # KEY VALUE
  case "$1" in
    ROUTE_PLANNER_PUBLIC_URL)
      [[ $2 =~ ^https://[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+(:[0-9]+)?$ ]] ||
        [[ $2 =~ ^http://([A-Za-z0-9-]+\.)*localhost(:[0-9]+)?$ ]] ||
        { echo "Die Adresse muss mit https:// beginnen und einen Namen haben, zum Beispiel https://routen.example.org."; return 1; } ;;
    ROUTE_PLANNER_PORT)
      { [[ $2 =~ ^[0-9]{1,5}$ ]] && [ "$2" -ge 1 ] && [ "$2" -le 65535 ]; } || { echo "Der Port muss eine Zahl von 1 bis 65535 sein."; return 1; } ;;
    ROUTE_PLANNER_CACHE_MB)
      [[ $2 =~ ^[0-9]{1,7}$ ]] || { echo "Der Zwischenspeicher ist eine Zahl in Megabyte."; return 1; } ;;
    ROUTE_PLANNER_ACCOUNT_MB)
      # Installations from before this setting have none.
      [[ $2 =~ ^([1-9][0-9]{0,6})?$ ]] || { echo "Der Platz je Konto ist eine Zahl in Megabyte, mindestens 1."; return 1; } ;;
    ROUTE_PLANNER_MAP_DIR)
      [[ $2 =~ ^[^:\$\"\'\#\ ]+$ ]] || { echo "Trage einen Ordner ohne Leerzeichen und Sonderzeichen ein."; return 1; } ;;
    ROUTE_PLANNER_TRUSTED_PROXIES)
      [[ $2 =~ ^[0-9A-Fa-f:.,\ ]*$ ]] || { echo "Trage einzelne IP-Adressen ein, durch Komma getrennt."; return 1; } ;;
    *) echo "Diesen Wert gibt es nicht: $1"; return 1 ;;
  esac
}
