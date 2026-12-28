#!/usr/bin/env bash
# Sichert die Datenbank nach backups/ (nur für dich lesbar) und zeigt den Pfad. Die Datei .env gehört nicht dazu:
# Bewahre sie getrennt auf. Bilder in einem S3-Speicher sind ebenfalls nicht enthalten.
set -euo pipefail
# shellcheck source=deploy/compose/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
case "${1:-}" in "") ;; -h|--help) usage ;; *) fail "Diese Option gibt es nicht: $1" ;; esac
need_docker
need_env
umask 077
mkdir -p "$ROOT/backups"
file="$ROOT/backups/route-planner-$(date -u +%Y%m%dT%H%M%SZ).sql.gz"
trap 'rm -f "$file.part"' EXIT
# shellcheck disable=SC2016 # expands inside the container
compose exec -T db sh -c 'MYSQL_PWD="$MARIADB_ROOT_PASSWORD" exec mariadb-dump -uroot --single-transaction --hex-blob route_planner' |
  gzip >"$file.part"
mv "$file.part" "$file"
echo "$file"
