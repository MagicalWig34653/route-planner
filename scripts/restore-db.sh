#!/usr/bin/env bash
# Spielt eine Sicherung in die externe Datenbank des Swarm zurück. Der jetzige Inhalt wird ersetzt und vorher
# gesichert. Mit Docker Compose: deploy/compose/restore.sh.
#
# Aufruf (auf einem Swarm-Manager): scripts/restore-db.sh DATEI.sql.gz [--yes] [--skip-backup]
#   --yes           nicht nachfragen
#   --skip-backup   den jetzigen Stand nicht sichern, zum Beispiel weil die Datenbank kaputt ist
set -euo pipefail
# shellcheck source=deploy/swarm/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/../deploy/swarm/lib.sh"
file="" YES=0 BACKUP=1
for option in "$@"; do
  case "$option" in
    --yes) YES=1 ;;
    --skip-backup) BACKUP=0 ;;
    -h|--help) usage ;;
    -*) fail "Diese Option gibt es nicht: $option (Hilfe: --help)" ;;
    *) file="$option" ;;
  esac
done
[ -n "$file" ] || fail "Welche Sicherung? scripts/restore-db.sh DATEI.sql.gz"
[ -r "$file" ] || fail "$file ist nicht lesbar."
[[ $(basename "$file") =~ ^[A-Za-z0-9._-]+$ ]] || fail "Der Dateiname darf nur Buchstaben, Ziffern, Punkt, _ und - haben."
gzip -t "$file" 2>/dev/null || fail "$file ist beschädigt. Es wurde nichts geändert."
folder="$(cd "$(dirname "$file")" && pwd)" name="$(basename "$file")"
need_manager
need_env
load_env
if [ "$YES" = 0 ]; then
  [ -t 0 ] || fail "Zum Bestätigen fehlt --yes."
  read -r -p "Alle Konten und Routen werden durch die Sicherung ersetzt. Zum Bestätigen ERSETZEN eingeben: " answer
  [ "$answer" = ERSETZEN ] || fail "Abgebrochen, es wurde nichts geändert."
fi
before=""
if [ "$BACKUP" = 1 ]; then
  step "Jetzigen Stand sichern"
  before="$("$ROOT/scripts/backup-db.sh")" || fail "Das ging nicht, es wurde nichts geändert. Ist die Datenbank kaputt, hilft --skip-backup."
  echo "$before"
fi
step "Routenplaner anhalten"
docker service scale --detach=false "$(stack_name)_app=0" >/dev/null || fail "Der Routenplaner ließ sich nicht anhalten."
# The tables go first: the backup may be older than a table added since.
step "Zurückspielen"
restored=0
db_client restore "$folder" \
  'db() { mariadb "${server[@]}" "$@" "$DB_NAME"; }
{ echo "SET FOREIGN_KEY_CHECKS=0;"
  db -N -e "SELECT CONCAT(\"DROP TABLE \`\", table_name, \"\`;\") FROM information_schema.tables WHERE table_schema = DATABASE()"
} >/tmp/drop.sql
db </tmp/drop.sql
gunzip -c /work/'"$name"' | db' || restored=$?
if [ "$restored" != 0 ]; then
  echo "$ONE_OFF_OUT" >&2
  fail "Das Zurückspielen ging nicht (Meldung oben). Die Datenbank ist jetzt unvollständig, deshalb bleibt der
Routenplaner angehalten. Spiele eine heile Sicherung ein: scripts/restore-db.sh DATEI --skip-backup${before:+
Der Stand von eben: $before}"
fi
step "Routenplaner wieder starten"
docker service scale --detach=true "$(stack_name)_app=1" >/dev/null
for _ in $(seq 1 90); do
  ! app_running "$(image_name):$(env_value ROUTE_PLANNER_TAG)" || break
  sleep 2
done
app_running "$(image_name):$(env_value ROUTE_PLANNER_TAG)" || { show_service; fail "Der Routenplaner wird nach dem Zurückspielen nicht bereit."; }
step "Zurückgespielt: $file"
