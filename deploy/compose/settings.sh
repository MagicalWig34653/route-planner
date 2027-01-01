#!/usr/bin/env bash
# Zeigt und ändert die Werte, die der Server vor dem Start braucht. Alles andere stellst du in der App unter
# „Server verwalten“ ein. Vor jeder Änderung bleibt die bisherige Datei als .env.bak.… erhalten.
#
# Aufruf: deploy/compose/settings.sh [Optionen]
#   ohne Option        Werte zeigen
#   --set NAME=WERT    Wert ändern (mehrfach möglich)
#   --ai-key-file DATEI  Schlüssel der Claude API aus einer Datei (so steht er nicht im Verlauf der Shell)
#   --apply            danach gleich neu starten
#   --check            Werte prüfen
# Namen:
#   ROUTE_PLANNER_PUBLIC_URL        öffentliche Adresse. Eine neue Adresse startet den Umzug: Beide gelten nebeneinander
#   ROUTE_PLANNER_PORT              Port auf diesem Server
#   ROUTE_PLANNER_MAP_DIR           Ordner mit den Kartendaten
#   ROUTE_PLANNER_CACHE_MB          Obergrenze des Zwischenspeichers für Karten aus S3, in Megabyte
#   ROUTE_PLANNER_ACCOUNT_MB        Platz für die Routen eines Kontos, in Megabyte
#   ROUTE_PLANNER_TRUSTED_PROXIES   Proxys mit öffentlicher Adresse, durch Komma getrennt; darf leer sein
#   ROUTE_PLANNER_AI_KEY            Schlüssel der Claude API; leer: eine Probe-KI antwortet. Wird nie angezeigt
#   ROUTE_PLANNER_AI_MODEL          Modell der KI; leer: claude-opus-5-6
#   ROUTE_PLANNER_CHANNEL           stable (nur Veröffentlichungen) oder rolling (jede geprüfte Neuerung);
#                                   gilt ab dem nächsten update.sh
set -euo pipefail
# shellcheck source=deploy/compose/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

KEYS="ROUTE_PLANNER_PUBLIC_URL ROUTE_PLANNER_PORT ROUTE_PLANNER_MAP_DIR ROUTE_PLANNER_CACHE_MB ROUTE_PLANNER_ACCOUNT_MB ROUTE_PLANNER_TRUSTED_PROXIES ROUTE_PLANNER_CHANNEL ROUTE_PLANNER_AI_KEY ROUTE_PLANNER_AI_MODEL"
UPDATE_SCRIPT=deploy/compose/update.sh
CHECK=0 APPLY=0 CHANGES=()
while [ $# -gt 0 ]; do
  case "$1" in
    --set) { [ $# -ge 2 ] && [[ $2 == *=* ]]; } || fail "Nach --set kommt NAME=WERT."; CHANGES+=("$2"); shift ;;
    --ai-key-file) [ $# -ge 2 ] || fail "Nach --ai-key-file kommt eine Datei."; key="$(read_key_file "$2")"; CHANGES+=("ROUTE_PLANNER_AI_KEY=$key"); shift ;;
    --apply) APPLY=1 ;;
    --check) CHECK=1 ;;
    -h|--help) usage ;;
    *) fail "Diese Option gibt es nicht: $1 (Hilfe: --help)" ;;
  esac
  shift
done
need_env
apply_settings "$CHECK" "$APPLY" ${CHANGES[@]+"${CHANGES[@]}"}
[ "$APPLY" = 0 ] || exec "$ROOT/deploy/compose/update.sh" --redeploy
