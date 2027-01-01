#!/usr/bin/env bash
# Richtet den Routenplaner in einem Docker-Swarm ein, mit einer vorhandenen MariaDB: legt .env und die Secrets an,
# rollt ihn aus und zeigt den Link für den ersten Admin. Eine vorhandene .env bleibt immer unverändert.
# Vorher brauchst du eine leere Datenbank und einen Benutzer dafür (siehe README).
#
# Aufruf (auf einem Swarm-Manager): deploy/swarm/setup.sh [Optionen]
#   --public-url ADRESSE       öffentliche Adresse, zum Beispiel https://routen.example.org
#   --db-host HOST             MariaDB-Server
#   --db-password-file DATEI   Passwort des Datenbank-Benutzers (sonst wird gefragt)
#   --db-port PORT             Standard 3306
#   --db-name NAME             Standard route_planner
#   --db-user NAME             Standard route_planner
#   --port PORT                Port auf diesem Node, auf den dein TLS-Proxy zeigt (Standard 8080)
#   --map-dir ORDNER           Ordner mit den Kartendaten (Standard: data in diesem Projektordner)
#   --stack NAME               Name des Stacks (Standard route-planner)
#   --data-key-file DATEI      Datenschlüssel einer früheren Einrichtung übernehmen (sonst wird er erzeugt)
#   --channel STAND            rolling/fortlaufend: jede geprüfte Neuerung (Standard); stable/stabil: nur Veröffentlichungen
#   --ai-key-file DATEI          Datei mit dem Schlüssel der Claude API (sonst wird gefragt; leer: Probe-KI)
#   --ai-model NAME              Modell der KI (Standard claude-opus-5-6)
#   --yes                      nicht nachfragen
set -euo pipefail
# shellcheck source=deploy/swarm/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

PUBLIC_URL="" DB_HOST="" DB_PORT=3306 DB_NAME=route_planner DB_USER=route_planner PW_FILE="" PORT=8080
MAP_DIR="" STACK=route-planner KEY_FILE="" CHANNEL="" AI_KEY_FILE="" AI_MODEL="" YES=0
while [ $# -gt 0 ]; do
  case "$1" in
    --yes) YES=1; shift; continue ;;
    -h|--help) usage ;;
    --public-url|--db-host|--db-password-file|--db-port|--db-name|--db-user|--port|--map-dir|--stack|--data-key-file|--channel|--ai-key-file|--ai-model)
      [ $# -ge 2 ] || fail "Nach $1 fehlt der Wert." ;;
    *) fail "Diese Option gibt es nicht: $1 (Hilfe: --help)" ;;
  esac
  case "$1" in
    --public-url) PUBLIC_URL="$2" ;;
    --db-host) DB_HOST="$2" ;;
    --db-password-file) PW_FILE="$2" ;;
    --db-port) DB_PORT="$2" ;;
    --db-name) DB_NAME="$2" ;;
    --db-user) DB_USER="$2" ;;
    --port) PORT="$2" ;;
    --channel) CHANNEL="$2" ;;
    --ai-key-file) AI_KEY_FILE="$2" ;;
    --ai-model) AI_MODEL="$2" ;;
    --map-dir) MAP_DIR="$(cd "$2" 2>/dev/null && pwd)" || fail "Den Ordner $2 gibt es nicht." ;;
    --stack) STACK="$2" ;;
    --data-key-file) KEY_FILE="$2" ;;
  esac
  shift 2
done

need_manager
[ ! -e "$ENV_FILE" ] || fail "$ENV_FILE gibt es schon, es wurde nichts geändert.
  Neue Fassung holen und starten:  deploy/swarm/update.sh
  Neuer Link für den ersten Admin: deploy/swarm/admin.sh"

ask() { # NAME OPTION PROMPT [hidden]
  [ -z "${!1}" ] || return 0
  { [ "$YES" = 0 ] && [ -t 0 ]; } || fail "Es fehlt $2."
  if [ "${4:-}" = hidden ]; then read -r -s -p "$3: " "${1?}"; echo; else read -r -p "$3: " "${1?}"; fi
}
ask PUBLIC_URL --public-url "Öffentliche Adresse (zum Beispiel https://routen.example.org)"
ask DB_HOST --db-host "MariaDB-Server"
PASSWORD=""
if [ -n "$PW_FILE" ]; then
  [ -r "$PW_FILE" ] || fail "$PW_FILE ist nicht lesbar."
  PASSWORD="$(cat "$PW_FILE")"
fi
ask PASSWORD --db-password-file "Passwort des Datenbank-Benutzers $DB_USER" hidden
[ -z "$KEY_FILE" ] || [ -r "$KEY_FILE" ] || fail "$KEY_FILE ist nicht lesbar."

[[ $PUBLIC_URL == *://* ]] || PUBLIC_URL="https://$PUBLIC_URL"
PUBLIC_URL="${PUBLIC_URL%/}"
valid ROUTE_PLANNER_PUBLIC_URL "$PUBLIC_URL" || fail "Es wurde nichts geändert."
valid ROUTE_PLANNER_PORT "$PORT" || fail "Es wurde nichts geändert."
valid DB_HOST "$DB_HOST" || fail "Es wurde nichts geändert."
valid DB_PORT "$DB_PORT" || fail "Es wurde nichts geändert."
valid DB_NAME "$DB_NAME" || fail "Es wurde nichts geändert."
valid DB_USER "$DB_USER" || fail "Es wurde nichts geändert."
[[ $STACK =~ ^[a-z0-9][a-z0-9_-]{0,30}$ ]] || fail "Name des Stacks: Kleinbuchstaben, Ziffern, - und _."
! grep -qx "$STACK" <<<"$(docker stack ls --format '{{.Name}}')" || fail "Den Stack $STACK gibt es schon, es wurde nichts geändert."
! port_taken "$PORT" || fail "Port $PORT ist auf diesem Server schon belegt. Nimm mit --port einen anderen."

choose_channel "$YES"
choose_ai "$YES"

# A secret cannot be changed; a new value gets a new name.
new_secret() { # BASE_NAME <value on stdin> -> name
  local name="$1"
  ! docker secret inspect "$name" >/dev/null 2>&1 || name="$1_$(date +%Y%m%d%H%M%S)"
  docker secret create "$name" - >/dev/null || fail "Das Secret $name ließ sich nicht anlegen."
  echo "$name"
}

step "Secrets anlegen"
PW_SECRET="$(printf '%s' "$PASSWORD" | new_secret "${STACK}_db_password")"
if [ -z "$KEY_FILE" ] && docker secret inspect "${STACK}_data_key" >/dev/null 2>&1; then
  KEY_SECRET="${STACK}_data_key"
  dc_note "Das Secret $KEY_SECRET gibt es schon, sein Datenschlüssel wird weiter benutzt."
else
  if [ -n "$KEY_FILE" ]; then KEY="$(tr -d ' \n' <"$KEY_FILE")"; else
    KEY="$(random_hex 32)"
    (umask 077; printf '%s\n' "$KEY" >"$ROOT/data-key.txt")
  fi
  KEY_SECRET="$(printf '%s' "$KEY" | new_secret "${STACK}_data_key")"
fi

step "$ENV_FILE anlegen"
[ -n "$MAP_DIR" ] || { mkdir -p "$ROOT/data"; MAP_DIR="$ROOT/data"; }
valid ROUTE_PLANNER_MAP_DIR "$MAP_DIR" || fail "Es wurde nichts geändert."
(umask 077; cp "$ROOT/.env.example" "$ENV_FILE")
set_env ROUTE_PLANNER_PUBLIC_URL "$PUBLIC_URL"
set_env ROUTE_PLANNER_PORT "$PORT"
set_env ROUTE_PLANNER_CHANNEL "$CHANNEL"
set_env ROUTE_PLANNER_AI_KEY "$AI_KEY"
set_env ROUTE_PLANNER_AI_MODEL "$AI_MODEL"
set_env ROUTE_PLANNER_MAP_DIR "$MAP_DIR"
set_env STACK "$STACK"
set_env DB_HOST "$DB_HOST"
set_env DB_PORT "$DB_PORT"
set_env DB_NAME "$DB_NAME"
set_env DB_USER "$DB_USER"
set_env DB_PASSWORD_SECRET "$PW_SECRET"
set_env DATA_KEY_SECRET "$KEY_SECRET"
set_env ROUTE_PLANNER_NODE "$(this_node)"
# Another registry than ghcr.io, for a mirror or a test.
[ -z "${ROUTE_PLANNER_IMAGE:-}" ] || set_env ROUTE_PLANNER_IMAGE "$ROUTE_PLANNER_IMAGE"

unfinished() {
  [ $? = 0 ] || cat >&2 <<END

Die Einrichtung ist noch nicht fertig, $ENV_FILE bleibt. Behebe die Ursache oben (Werte: deploy/swarm/settings.sh), dann:
  1. deploy/swarm/update.sh --redeploy
  2. deploy/swarm/admin.sh
END
}
trap unfinished EXIT

"$ROOT/deploy/swarm/update.sh" --redeploy

echo
echo "Der Routenplaner läuft auf Port $PORT dieses Nodes."
if [ -e "$ROOT/data-key.txt" ]; then
  echo "Der Datenschlüssel steht in $ROOT/data-key.txt: Bewahre ihn getrennt von den Sicherungen auf und lösche die"
  echo "Datei dann. Ohne ihn sind die Geheimnisse in einer Sicherung nicht lesbar."
fi
if [ ! -e "$MAP_DIR/manifest.json" ]; then
  echo "Es liegen noch keine Kartendaten bereit. Lege sie in den Ordner $MAP_DIR oder trage in der App einen S3-Speicher ein."
fi
if ! curl -fsS --max-time 10 "$PUBLIC_URL/ready" >/dev/null 2>&1; then
  echo
  echo "$PUBLIC_URL antwortet noch nicht. Richte jetzt deinen TLS-Proxy ein (Vorlage: deploy/proxy/nginx.conf.example)."
  echo "Der Link unten geht erst danach. Dauert es länger als eine Stunde, holst du mit deploy/swarm/admin.sh einen neuen."
fi
echo
"$ROOT/deploy/swarm/admin.sh"
