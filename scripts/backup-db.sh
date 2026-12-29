#!/usr/bin/env bash
# Sichert die externe Datenbank des Swarm nach backups/ (nur für dich lesbar) und zeigt den Pfad. Der Datenschlüssel
# gehört nicht dazu: Bewahre ihn getrennt auf. Bilder in einem S3-Speicher sind ebenfalls nicht enthalten.
# Mit Docker Compose: deploy/compose/backup.sh.
#
# Aufruf (auf einem Swarm-Manager): scripts/backup-db.sh
set -euo pipefail
# shellcheck source=deploy/swarm/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/../deploy/swarm/lib.sh"
case "${1:-}" in "") ;; -h|--help) usage ;; *) fail "Diese Option gibt es nicht: $1" ;; esac
need_manager
need_env
load_env
umask 077
mkdir -p "$ROOT/backups"
name="route-planner-$(date -u +%Y%m%dT%H%M%SZ).sql.gz"
trap 'rm -f "$ROOT/backups/$name.part"' EXIT
if ! db_client backup "$ROOT/backups" \
  "mariadb-dump -h \"\$DB_HOST\" -P \"\$DB_PORT\" -u \"\$DB_USER\" --single-transaction --hex-blob \"\$DB_NAME\" | gzip >/work/$name.part
mv /work/$name.part /work/$name"; then
  echo "$ONE_OFF_OUT" >&2
  fail "Die Sicherung ging nicht (Meldung oben)."
fi
echo "$ROOT/backups/$name"
