#!/usr/bin/env bash
# Richtet den Routenplaner auf diesem Server ein: legt .env mit erzeugten Schlüsseln an (nur für dich lesbar),
# holt und startet ihn mit einer eigenen MariaDB und zeigt den Link für den ersten Admin.
# Eine vorhandene .env bleibt immer unverändert.
#
# Aufruf: deploy/compose/setup.sh [Optionen]
#   --public-url ADRESSE   öffentliche Adresse, zum Beispiel https://routen.example.org
#   --port PORT            Port auf diesem Server, auf den dein TLS-Proxy zeigt (Standard 8080)
#   --map-dir ORDNER       Ordner mit den Kartendaten (Standard: data in diesem Projektordner)
#   --channel STAND        rolling/fortlaufend: jede geprüfte Neuerung (Standard); stable/stabil: nur Veröffentlichungen
#   --ai-key-file DATEI      Datei mit dem Schlüssel der Claude API (sonst wird gefragt; leer: Probe-KI)
#   --ai-model NAME          Modell der KI (Standard claude-opus-5-6)
#   --yes                  nicht nachfragen
set -euo pipefail
# shellcheck source=deploy/compose/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

PUBLIC_URL="" PORT=8080 MAP_DIR=../../data CHANNEL="" AI_KEY_FILE="" AI_MODEL="" YES=0
while [ $# -gt 0 ]; do
  case "$1" in
    --yes) YES=1; shift; continue ;;
    -h|--help) usage ;;
    --public-url|--port|--map-dir|--channel|--ai-key-file|--ai-model) [ $# -ge 2 ] || fail "Nach $1 fehlt der Wert." ;;
    *) fail "Diese Option gibt es nicht: $1 (Hilfe: --help)" ;;
  esac
  case "$1" in
    --public-url) PUBLIC_URL="$2" ;;
    --port) PORT="$2" ;;
    --channel) CHANNEL="$2" ;;
    --ai-key-file) AI_KEY_FILE="$2" ;;
    --ai-model) AI_MODEL="$2" ;;
    --map-dir) MAP_DIR="$(cd "$2" 2>/dev/null && pwd)" || fail "Den Ordner $2 gibt es nicht." ;;
  esac
  shift 2
done

need_docker
[ ! -e "$ENV_FILE" ] || fail "$ENV_FILE gibt es schon, es wurde nichts geändert.
  Neue Fassung holen und starten:  deploy/compose/update.sh
  Neuer Link für den ersten Admin: deploy/compose/admin.sh"

if [ -z "$PUBLIC_URL" ]; then
  { [ "$YES" = 0 ] && [ -t 0 ]; } || fail "Es fehlt --public-url."
  read -r -p "Öffentliche Adresse (zum Beispiel https://routen.example.org): " PUBLIC_URL
fi
[[ $PUBLIC_URL == *://* ]] || PUBLIC_URL="https://$PUBLIC_URL"
PUBLIC_URL="${PUBLIC_URL%/}"
valid ROUTE_PLANNER_PUBLIC_URL "$PUBLIC_URL" || fail "Es wurde nichts geändert."
valid ROUTE_PLANNER_PORT "$PORT" || fail "Es wurde nichts geändert."
if port_taken "$PORT"; then
  fail "Port $PORT ist auf diesem Server schon belegt. Nimm mit --port einen anderen."
fi
choose_channel "$YES"
choose_ai "$YES"

step "$ENV_FILE anlegen"
(umask 077; cp "$ROOT/.env.example" "$ENV_FILE")
set_env ROUTE_PLANNER_PUBLIC_URL "$PUBLIC_URL"
set_env ROUTE_PLANNER_PORT "$PORT"
set_env ROUTE_PLANNER_CHANNEL "$CHANNEL"
set_env ROUTE_PLANNER_AI_KEY "$AI_KEY"
set_env ROUTE_PLANNER_AI_MODEL "$AI_MODEL"
set_env ROUTE_PLANNER_MAP_DIR "$MAP_DIR"
set_env ROUTE_PLANNER_DATA_KEY "$(random_hex 32)"
set_env MARIADB_PASSWORD "$(random_hex 24)"
set_env MARIADB_ROOT_PASSWORD "$(random_hex 24)"
# Another registry than ghcr.io, for a mirror or a test.
[ -z "${ROUTE_PLANNER_IMAGE:-}" ] || set_env ROUTE_PLANNER_IMAGE "$ROUTE_PLANNER_IMAGE"
[ "$MAP_DIR" != ../../data ] || mkdir -p "$ROOT/data"

unfinished() {
  [ $? = 0 ] || cat >&2 <<END

Die Einrichtung ist noch nicht fertig, $ENV_FILE bleibt. Behebe die Ursache oben, dann:
  1. deploy/compose/update.sh --redeploy
  2. deploy/compose/admin.sh
END
}
trap unfinished EXIT

"$ROOT/deploy/compose/update.sh" --redeploy

echo
echo "Der Routenplaner läuft auf http://127.0.0.1:$PORT."
echo "Bewahre eine Kopie von $ENV_FILE getrennt von den Sicherungen auf, darin steht der Schlüssel für deine Daten."
if [ ! -e "$(cd "$ROOT/deploy/compose" && cd "$MAP_DIR" && pwd)/manifest.json" ]; then
  echo "Es liegen noch keine Kartendaten bereit. Lege sie in den Ordner data oder trage in der App einen S3-Speicher ein."
fi
if ! curl -fsS --max-time 10 "$PUBLIC_URL/ready" >/dev/null 2>&1; then
  echo
  echo "$PUBLIC_URL antwortet noch nicht. Richte jetzt deinen TLS-Proxy ein (Vorlage: deploy/proxy/nginx.conf.example)."
  echo "Der Link unten geht erst danach. Dauert es länger als eine Stunde, holst du mit deploy/compose/admin.sh einen neuen."
fi
echo
"$ROOT/deploy/compose/admin.sh"
