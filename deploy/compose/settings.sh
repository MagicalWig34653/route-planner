#!/usr/bin/env bash
# Zeigt und ändert die Werte, die der Server vor dem Start braucht. Alles andere stellst du in der App unter
# „Server verwalten“ ein. Vor jeder Änderung bleibt die bisherige Datei als .env.bak.… erhalten.
#
# Aufruf: deploy/compose/settings.sh [Optionen]
#   ohne Option        Werte zeigen
#   --set NAME=WERT    Wert ändern (mehrfach möglich)
#   --apply            danach gleich neu starten
#   --check            Werte prüfen
# Namen:
#   ROUTE_PLANNER_PUBLIC_URL        öffentliche Adresse. Eine neue Adresse startet den Umzug: Beide gelten nebeneinander
#   ROUTE_PLANNER_PORT              Port auf diesem Server
#   ROUTE_PLANNER_MAP_DIR           Ordner mit den Kartendaten
#   ROUTE_PLANNER_CACHE_MB          Obergrenze des Zwischenspeichers für Karten aus S3, in Megabyte
#   ROUTE_PLANNER_ACCOUNT_MB        Platz für die Routen eines Kontos, in Megabyte
#   ROUTE_PLANNER_TRUSTED_PROXIES   Proxys mit öffentlicher Adresse, durch Komma getrennt; darf leer sein
set -euo pipefail
# shellcheck source=deploy/compose/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

KEYS="ROUTE_PLANNER_PUBLIC_URL ROUTE_PLANNER_PORT ROUTE_PLANNER_MAP_DIR ROUTE_PLANNER_CACHE_MB ROUTE_PLANNER_ACCOUNT_MB ROUTE_PLANNER_TRUSTED_PROXIES"
CHECK=0 APPLY=0 CHANGES=()
while [ $# -gt 0 ]; do
  case "$1" in
    --set) { [ $# -ge 2 ] && [[ $2 == *=* ]]; } || fail "Nach --set kommt NAME=WERT."; CHANGES+=("$2"); shift ;;
    --apply) APPLY=1 ;;
    --check) CHECK=1 ;;
    -h|--help) usage ;;
    *) fail "Diese Option gibt es nicht: $1 (Hilfe: --help)" ;;
  esac
  shift
done
need_env

# Everything is checked before anything is written.
for change in ${CHANGES[@]+"${CHANGES[@]}"}; do
  valid "${change%%=*}" "${change#*=}" || fail "Es wurde nichts geändert."
done
if [ "${#CHANGES[@]}" -gt 0 ]; then
  backup="$(mktemp "$ENV_FILE.bak.$(date +%Y%m%d-%H%M%S).XXXXXX")"
  cp "$ENV_FILE" "$backup"
  for change in "${CHANGES[@]}"; do set_env "${change%%=*}" "${change#*=}"; done
  echo "Gespeichert. Die bisherigen Werte stehen in $backup."
  [ "$APPLY" = 1 ] || echo "Damit es gilt: deploy/compose/update.sh --redeploy"
elif [ "$CHECK$APPLY" = 00 ]; then
  for key in $KEYS; do echo "$key=$(env_value "$key")"; done
fi
if [ "$CHECK" = 1 ]; then
  for key in $KEYS; do valid "$key" "$(env_value "$key")" || fail "$key in $ENV_FILE stimmt nicht."; done
  echo "Die Werte sind in Ordnung."
fi
[ "$APPLY" = 0 ] || exec "$ROOT/deploy/compose/update.sh" --redeploy
