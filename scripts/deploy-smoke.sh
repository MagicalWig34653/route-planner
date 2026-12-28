#!/usr/bin/env bash
# Goes through the life of an installation with the scripts in deploy/compose and their defaults: new installation,
# changed settings, update from an older version, way back, backup and restore. Needs docker, git, curl and a free
# port 8080. Works in a temporary folder with a local copy of this repository; nothing is published.
#
# Usage: scripts/deploy-smoke.sh [OLD_COMMIT]   (default: the first version that has these scripts)
set -euo pipefail
SOURCE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OLD="$(git -C "$SOURCE" rev-parse "${1:-$(git -C "$SOURCE" log --first-parent --diff-filter=A --format=%H -- deploy/compose/update.sh | tail -1)}")"
WORK="$(mktemp -d)" HERE="" URL=http://localhost:8080
unset COMPOSE_PROJECT_NAME

die() { echo "FAIL: $*" >&2; exit 1; }
case_() { printf '\n### %s\n' "$*"; }
ok() { # description command...
  local what="$1"; shift
  "$@" >/dev/null || die "$what"
  echo "ok: $what"
}
[ -z "$(docker volume ls -q --filter label=com.docker.compose.project=route-planner)" ] ||
  die "there is an installation called route-planner on this machine, not touching it"
cleanup() {
  status=$?
  if [ -n "$HERE" ] && [ -f "$HERE/.env" ]; then
    [ "$status" = 0 ] || (cd "$HERE" && docker compose --env-file .env -f deploy/compose/compose.yaml logs --tail 40) >&2 || true
    ROUTE_PLANNER_TAG=x docker compose --env-file "$HERE/.env" -f "$HERE/deploy/compose/compose.yaml" down -v >/dev/null 2>&1 || true
  fi
  rm -rf "$WORK"
}
trap cleanup EXIT

run() { echo "\$ deploy/compose/$*"; "$HERE/deploy/compose/$1" "${@:2}"; }
runs() { [ "$(docker inspect -f '{{index .Config.Labels "org.opencontainers.image.revision"}}' route-planner-app-1)" = "$1" ]; }
env_of() { docker inspect -f '{{range .Config.Env}}{{println .}}{{end}}' route-planner-app-1 | sed -n "s/^$1=//p"; }
share() { # puts something into the database, prints its address
  curl -fsS "$URL/api/shared-links" -H "origin: $URL" -H 'content-type: application/gpx+xml' \
    -d '<gpx><trk><trkseg><trkpt lat="52" lon="9"/><trkpt lat="52.1" lon="9"/></trkseg></trk></gpx>' | sed 's/.*"url":"\([^"]*\)".*/\1/'
}
kept() { [[ "$(curl -fsS "$1")" == *trkpt* ]]; }
gone() { [ "$(curl -s -o /dev/null -w '%{http_code}' "$1")" = 404 ]; }

git clone -q --bare "$SOURCE" "$WORK/origin.git"
NEW="$(git -C "$SOURCE" rev-parse HEAD)"
if [ "$NEW" = "$OLD" ]; then # only one version so far: the next one differs in nothing but its number
  NEW="$(git -C "$WORK/origin.git" -c user.name=test -c user.email=test@example.org commit-tree "$OLD^{tree}" -p "$OLD" -m next)"
fi
git -C "$WORK/origin.git" update-ref refs/heads/main "$OLD"
git -C "$WORK/origin.git" symbolic-ref HEAD refs/heads/main

case_ "1. New installation of $OLD"
HERE="$WORK/route-planner"
git clone -q "$WORK/origin.git" "$HERE"
out="$(run setup.sh --yes --public-url "$URL" 2>&1)" || { echo "$out"; die "setup.sh"; }
echo "$out"
link="$(grep -E "^$URL/setup#" <<<"$out")" || die "no link for the first admin"
ok "the old version runs" runs "$OLD"
ok "the app opens" curl -fsS "$URL/"
ok "the link is good for the first admin" grep -q first_admin <<<"$(curl -fsS "$URL/api/links/check" -H "origin: $URL" -H 'content-type: application/json' -d "{\"token\":\"${link#*#}\"}")"
ok ".env is private" test -z "$(find "$HERE/.env" -perm -044)"
if run setup.sh --yes --public-url "$URL" 2>/dev/null; then die "a second setup went through"; fi
ok "a second setup changes nothing" curl -fsS "$URL/ready"
first="$(share)"
ok "something is stored" kept "$first"

case_ "2. Change settings"
run settings.sh --set ROUTE_PLANNER_CACHE_MB=512 --apply
ok "the new value is in use" test "$(env_of ROUTE_PLANNER_CACHE_MB)" = 512
if run settings.sh --set ROUTE_PLANNER_PORT=abc; then die "a wrong port was accepted"; fi
if run settings.sh --set ROUTE_PLANNER_PUBLIC_URL=http://routes.example.org; then die "an address without https was accepted"; fi
ok "wrong values change nothing" grep -qx "ROUTE_PLANNER_PORT=8080" "$HERE/.env"
ok "the data is still there" kept "$first"

case_ "3. Update from $OLD to $NEW"
git -C "$WORK/origin.git" update-ref refs/heads/main "$NEW"
run update.sh --dry-run
ok "a dry run changes nothing" runs "$OLD"
run update.sh
ok "the new version runs" runs "$NEW"
ok "the data is still there" kept "$first"
backups=("$HERE"/backups/*.sql.gz)
ok "there is a backup from before" gzip -t "${backups[0]}"
second="$(share)"

case_ "4. Way back"
run update.sh --rollback
ok "the old version runs again" runs "$OLD"
ok "nothing is lost, neither from before nor from after the update" kept "$first"
ok "and it still works" kept "$second"

case_ "5. Restore the backup from before the update"
run restore.sh "${backups[0]}" --yes
ok "the state of the backup is back" kept "$first"
ok "later things are gone" gone "$second"
run healthcheck.sh

printf '\nAll cases passed: %s -> %s -> %s\n' "${OLD:0:7}" "${NEW:0:7}" "${OLD:0:7}"
