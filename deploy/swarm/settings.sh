#!/usr/bin/env bash
# Zeigt und ändert die Werte, die der Server vor dem Start braucht. Alles andere stellst du in der App unter
# „Server verwalten“ ein. Vor jeder Änderung bleibt die bisherige Datei als .env.bak.… erhalten.
#
# Aufruf: deploy/swarm/settings.sh [Optionen]
#   ohne Option                Werte zeigen
#   --set NAME=WERT            Wert ändern (mehrfach möglich)
#   --db-password-file DATEI   neues Passwort der Datenbank (wird ein neues Secret)
#   --ai-key-file DATEI        Schlüssel der Claude API aus einer Datei (so steht er nicht im Verlauf der Shell)
#   --apply                    danach gleich neu ausrollen
#   --check                    Werte prüfen
# Namen:
#   ROUTE_PLANNER_PUBLIC_URL        öffentliche Adresse. Eine neue Adresse startet den Umzug: Beide gelten nebeneinander
#   ROUTE_PLANNER_PORT              Port auf dem Node
#   ROUTE_PLANNER_MAP_DIR           Ordner mit den Kartendaten auf dem Node
#   ROUTE_PLANNER_CACHE_MB          Obergrenze des Zwischenspeichers für Karten aus S3, in Megabyte
#   ROUTE_PLANNER_ACCOUNT_MB        Platz für die Routen eines Kontos, in Megabyte
#   ROUTE_PLANNER_TRUSTED_PROXIES   Proxys mit öffentlicher Adresse, durch Komma getrennt; darf leer sein
#   ROUTE_PLANNER_AI_KEY            Schlüssel der Claude API; leer: eine Probe-KI antwortet. Wird nie angezeigt
#   ROUTE_PLANNER_AI_MODEL          Modell der KI; leer: claude-opus-5-6
#   ROUTE_PLANNER_CHANNEL           stable (nur Veröffentlichungen) oder rolling (jede geprüfte Neuerung);
#                                   gilt ab dem nächsten update.sh
#   ROUTE_PLANNER_NODE              Node, auf dem der Routenplaner läuft (ID aus docker node ls)
#   DB_HOST DB_PORT DB_NAME DB_USER vorhandene MariaDB
set -euo pipefail
# shellcheck source=deploy/swarm/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

KEYS="ROUTE_PLANNER_PUBLIC_URL ROUTE_PLANNER_PORT ROUTE_PLANNER_MAP_DIR ROUTE_PLANNER_CACHE_MB ROUTE_PLANNER_ACCOUNT_MB ROUTE_PLANNER_TRUSTED_PROXIES ROUTE_PLANNER_NODE DB_HOST DB_PORT DB_NAME DB_USER ROUTE_PLANNER_CHANNEL ROUTE_PLANNER_AI_KEY ROUTE_PLANNER_AI_MODEL"
UPDATE_SCRIPT=deploy/swarm/update.sh
CHECK=0 APPLY=0 CHANGES=() PW_FILE=""
while [ $# -gt 0 ]; do
  case "$1" in
    --set) { [ $# -ge 2 ] && [[ $2 == *=* ]]; } || fail "Nach --set kommt NAME=WERT."; CHANGES+=("$2"); shift ;;
    --db-password-file) { [ $# -ge 2 ] && [ -r "$2" ]; } || fail "Nach --db-password-file kommt eine lesbare Datei."; PW_FILE="$2"; shift ;;
    --ai-key-file) [ $# -ge 2 ] || fail "Nach --ai-key-file kommt eine Datei."; key="$(read_key_file "$2")"; CHANGES+=("ROUTE_PLANNER_AI_KEY=$key"); shift ;;
    --apply) APPLY=1 ;;
    --check) CHECK=1 ;;
    -h|--help) usage ;;
    *) fail "Diese Option gibt es nicht: $1 (Hilfe: --help)" ;;
  esac
  shift
done
need_manager
need_env
# Without a change of values, a new password alone should not list them.
if [ -z "$PW_FILE" ] || [ "${#CHANGES[@]}" -gt 0 ] || [ "$CHECK" = 1 ]; then
  apply_settings "$CHECK" "$APPLY" ${CHANGES[@]+"${CHANGES[@]}"}
fi
if [ -n "$PW_FILE" ]; then
  secret="$(stack_name)_db_password_$(date +%Y%m%d%H%M%S)"
  printf '%s' "$(cat "$PW_FILE")" | docker secret create "$secret" - >/dev/null || fail "Das Secret $secret ließ sich nicht anlegen."
  set_env DB_PASSWORD_SECRET "$secret"
  echo "Neues Passwort als Secret $secret gespeichert."
  [ "$APPLY" = 1 ] || echo "Damit es gilt: $UPDATE_SCRIPT --redeploy"
fi
[ "$APPLY" = 0 ] || exec "$ROOT/deploy/swarm/update.sh" --redeploy
