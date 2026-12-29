#!/usr/bin/env bash
# Spielt eine Sicherung zurück. Der jetzige Inhalt der Datenbank wird ersetzt und vorher gesichert.
#
# Aufruf: deploy/compose/restore.sh DATEI.sql.gz [--yes] [--skip-backup]
#   --yes           nicht nachfragen
#   --skip-backup   den jetzigen Stand nicht sichern, zum Beispiel weil die Datenbank kaputt ist
set -euo pipefail
# shellcheck source=deploy/compose/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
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
[ -n "$file" ] || fail "Welche Sicherung? deploy/compose/restore.sh DATEI.sql.gz"
[ -r "$file" ] || fail "$file ist nicht lesbar."
gzip -t "$file" 2>/dev/null || fail "$file ist beschädigt. Es wurde nichts geändert."
need_docker
need_env
if [ "$YES" = 0 ]; then
  [ -t 0 ] || fail "Zum Bestätigen fehlt --yes."
  read -r -p "Alle Konten und Routen werden durch die Sicherung ersetzt. Zum Bestätigen ERSETZEN eingeben: " answer
  [ "$answer" = ERSETZEN ] || fail "Abgebrochen, es wurde nichts geändert."
fi
if [ "$BACKUP" = 1 ]; then
  step "Jetzigen Stand sichern"
  "$ROOT/deploy/compose/backup.sh" || fail "Das ging nicht, es wurde nichts geändert. Ist die Datenbank kaputt, hilft --skip-backup."
fi
# shellcheck disable=SC2016 # expands inside the container
sql() { compose exec -T db sh -c 'MYSQL_PWD="$MARIADB_ROOT_PASSWORD" exec mariadb -uroot "$@"' sh "$@"; }
step "Zurückspielen"
compose stop app
{ sql -e 'DROP DATABASE route_planner; CREATE DATABASE route_planner CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci' &&
  gunzip -c "$file" | sql route_planner; } ||
  fail "Das Zurückspielen ging nicht (Meldung oben). Die Datenbank ist jetzt unvollständig, deshalb bleibt der
Routenplaner angehalten. Spiele eine heile Sicherung ein: deploy/compose/restore.sh DATEI --skip-backup"
compose start app
wait_ready || fail "Der Routenplaner wird nach dem Zurückspielen nicht bereit (Meldungen oben)."
step "Zurückgespielt: $file"
