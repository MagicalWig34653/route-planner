#!/usr/bin/env bash
# Goes through the life of a Compose installation from the branch deploy with the defaults of setup.sh: new
# installation, changed settings, update (with newer operating files), versions that must not go live, way back,
# backup and restore. Needs docker with compose, git, curl and a free port 8080. Works in a temporary folder against a
# throwaway registry; nothing is published.
#
# Usage: scripts/deploy-smoke.sh [IMAGE]   (without one, the image is built from this folder)
set -euo pipefail
# shellcheck source=scripts/smoke-lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/smoke-lib.sh"
IMAGE="${1:-}" HERE="$WORK/route-planner" URL=http://localhost:8080
unset COMPOSE_PROJECT_NAME ROUTE_PLANNER_IMAGE

[ -z "$(docker volume ls -q --filter label=com.docker.compose.project=route-planner)" ] ||
  die "there is an installation called route-planner on this machine, not touching it"
cleanup() {
  status=$?
  if [ -f "$HERE/.env" ]; then
    [ "$status" = 0 ] || (cd "$HERE" && ROUTE_PLANNER_TAG="$(sed -n 's/^ROUTE_PLANNER_TAG=//p' .env | grep . || echo x)" docker compose --env-file .env -f deploy/compose/compose.yaml logs --tail 40) >&2 || true
    ROUTE_PLANNER_TAG=x docker compose --env-file "$HERE/.env" -f "$HERE/deploy/compose/compose.yaml" down -v >/dev/null 2>&1 || true
  fi
  docker rm -fv "$REGISTRY_NAME" >/dev/null 2>&1 || true
  docker image rm "route-planner:${E:0:7}" >/dev/null 2>&1 || true
  [ -z "${PUSH:-}" ] || for tag in "${A:0:7}" "${B:0:7}" "${C:0:7}" "${D:0:7}" "${E:0:7}" latest stable; do docker image rm "$PUSH:$tag" >/dev/null 2>&1 || true; done
  rm -rf "$WORK"
}
trap cleanup EXIT

run() { echo "\$ $*"; "$HERE/$1" "${@:2}"; }
runs() { [ "$(docker inspect -f '{{index .Config.Labels "org.opencontainers.image.revision"}}' route-planner-app-1)" = "$1" ]; }
env_of() { docker inspect -f '{{range .Config.Env}}{{println .}}{{end}}' route-planner-app-1 | sed -n "s/^$1=//p"; }
share() { # puts something into the database, prints its address
  curl -fsS "$URL/api/shared-links" -H "origin: $URL" -H 'content-type: application/gpx+xml' \
    -d '<gpx><trk><trkseg><trkpt lat="52" lon="9"/><trkpt lat="52.1" lon="9"/></trkseg></trk></gpx>' | sed 's/.*"url":"\([^"]*\)".*/\1/'
}
kept() { [[ "$(curl -fsS "$1")" == *trkpt* ]]; }
gone() { [ "$(curl -s -o /dev/null -w '%{http_code}' "$1")" = 404 ]; }
refused() { if "$HERE/$1" "${@:2}"; then return 1; fi; }

[ -n "$IMAGE" ] || { IMAGE=route-planner:smoke; docker build -q -t "$IMAGE" "$SOURCE" >/dev/null; }
start_registry
publish "$A" latest
make_origin

case_ "1. New installation"
git clone -q --depth 1 --single-branch -b deploy "file://$WORK/origin.git" "$HERE"
ok "stable without any release is refused" eval '! ROUTE_PLANNER_IMAGE="$PUSH" run deploy/compose/setup.sh --yes --public-url "$URL" --channel stable 2>/dev/null'
ok "and nothing is set up" test ! -e "$HERE/.env"
out="$(ROUTE_PLANNER_IMAGE="$PUSH" run deploy/compose/setup.sh --yes --public-url "$URL" 2>&1)" || { echo "$out"; die "setup.sh"; }
echo "$out"
link="$(grep -E "^$URL/setup#" <<<"$out")" || die "no link for the first admin"
ok "the newest version runs" runs "$A"
ok "by default it follows the rolling state" grep -qx "ROUTE_PLANNER_CHANNEL=rolling" "$HERE/.env"
ok "the app opens" curl -fsS "$URL/"
licenses="$(curl -fsS "$URL/licenses.html")" || die "the page with the license texts is missing"
for part in maplibre-gl svelte pmtiles brouter-core tokio aws-lc-sys "BRouter:" "Noto Sans" "DB-IP"; do
  ok "the license texts include $part" grep -q "$part" <<<"$licenses"
done
ok "with the notices of the standard library" curl -fsS -o /dev/null "$URL/licenses-rust.html"
ok "the link is good for the first admin" grep -q first_admin <<<"$(curl -fsS "$URL/api/links/check" -H "origin: $URL" -H 'content-type: application/json' -d "{\"token\":\"${link#*#}\"}")"
ok ".env is private" test -z "$(find "$HERE/.env" -perm -044)"
if run deploy/compose/setup.sh --yes --public-url "$URL" 2>/dev/null; then die "a second setup went through"; fi
ok "a second setup changes nothing" curl -fsS "$URL/ready"
first="$(share)"
ok "something is stored" kept "$first"
run deploy/compose/healthcheck.sh

case_ "2. Change settings"
run deploy/compose/settings.sh --set ROUTE_PLANNER_CACHE_MB=512 --apply
ok "the new value is in use" test "$(env_of ROUTE_PLANNER_CACHE_MB)" = 512
ok "a wrong port is refused" refused deploy/compose/settings.sh --set ROUTE_PLANNER_PORT=abc
ok "an address without https is refused" refused deploy/compose/settings.sh --set ROUTE_PLANNER_PUBLIC_URL=http://routes.example.org
ok "wrong values change nothing" grep -qx "ROUTE_PLANNER_PORT=8080" "$HERE/.env"
ok "the data is still there" kept "$first"

case_ "3. Update to a newer version, with newer operating files"
publish "$B" latest
ok "without a terminal it does not switch unasked" refused deploy/compose/update.sh </dev/null
ok "and the old version stays" runs "$A"
run deploy/compose/update.sh --dry-run
ok "a dry run changes nothing" runs "$A"
next_operating_files deploy/compose/update.sh
out="$(run deploy/compose/update.sh --yes 2>&1)" || { echo "$out"; die "update.sh"; }
echo "$out"
ok "it fetched the newer operating files itself" grep -q "Skript startet neu" <<<"$out"
ok "the checkout is at the newest state" test "$(git -C "$HERE" rev-parse HEAD)" = "$(git -C "$WORK/export" rev-parse HEAD)"
ok "the new version runs" runs "$B"
ok "the data is still there" kept "$first"
backups=("$HERE"/backups/*.sql.gz)
ok "there is a backup from before" gzip -t "${backups[0]}"
second="$(share)"

case_ "4. Versions that must not go live"
publish "$C" quiet "ENV ROUTE_PLANNER_LISTEN=nonsense"
ok "a version that fails its check is refused" refused deploy/compose/update.sh --tag "${C:0:7}" --yes
ok "the old one keeps running" runs "$B"
publish "$D" quiet "ENV ROUTE_PLANNER_LISTEN=192.0.2.1:8080"
ok "a version that never gets ready is taken back" refused deploy/compose/update.sh --tag "${D:0:7}" --yes
ok "the version before runs again" runs "$B"
ok ".env still names it" grep -qx "ROUTE_PLANNER_TAG=${B:0:7}" "$HERE/.env"
ok "the data is still there" kept "$second"

case_ "4b. An installation that built its image itself, from a clone of main"
# Its running version exists on this server only, as route-planner:STAND, in no registry.
container="$(docker create "$IMAGE")"
docker commit --change "LABEL org.opencontainers.image.revision=$E" "$container" "route-planner:${E:0:7}" >/dev/null
docker rm "$container" >/dev/null
sed "s/^ROUTE_PLANNER_TAG=.*/ROUTE_PLANNER_TAG=${E:0:7}/" "$HERE/.env" >"$HERE/.env.next" && cat "$HERE/.env.next" >"$HERE/.env" && rm "$HERE/.env.next"
ok "a version that never gets ready is taken back" refused deploy/compose/update.sh --tag "${D:0:7}" --yes
ok "back to the self-built version" runs "$E"
ok "the data is still there" kept "$second"

case_ "5. Way back"
run deploy/compose/update.sh --rollback --yes
ok "the version before runs again" runs "$A"
ok "nothing is lost, neither from before nor from after the update" kept "$first"
ok "and it still works" kept "$second"

case_ "6. Restore the backup from before the update"
run deploy/compose/restore.sh "${backups[0]}" --yes
ok "the state of the backup is back" kept "$first"
ok "later things are gone" gone "$second"
run deploy/compose/healthcheck.sh

case_ "7. Stable or rolling"
# Runs A, latest is B. A release makes A the stable one.
release "$A"
ok "an unknown channel is refused" refused deploy/compose/settings.sh --set ROUTE_PLANNER_CHANNEL=nightly
run deploy/compose/settings.sh --set ROUTE_PLANNER_CHANNEL=stable
run deploy/compose/update.sh --yes
ok "stable stays with the release, not with the newest state" runs "$A"
release "$B"
run deploy/compose/update.sh --yes
ok "a new release arrives" runs "$B"
release "$A"
out="$(run deploy/compose/update.sh --yes 2>&1)" || { echo "$out"; die "update.sh"; }
ok "stable never goes back to an older release by itself" runs "$B"
ok "and says so" grep -q "älter als die laufende" <<<"$out"
run deploy/compose/update.sh --tag "${A:0:7}" --yes
ok "a chosen version still works" runs "$A"
run deploy/compose/settings.sh --set ROUTE_PLANNER_CHANNEL=rolling
run deploy/compose/update.sh --yes
ok "rolling takes the newest state again" runs "$B"

case_ "8. New installation on the stable channel"
ROUTE_PLANNER_TAG=x docker compose --env-file "$HERE/.env" -f "$HERE/deploy/compose/compose.yaml" down -v >/dev/null 2>&1
rm -rf "$HERE"
git clone -q --depth 1 --single-branch -b deploy "file://$WORK/origin.git" "$HERE"
ROUTE_PLANNER_IMAGE="$PUSH" run deploy/compose/setup.sh --yes --public-url "$URL" --channel stable
ok "the release runs, not the newest state" runs "$A"
ok "the choice is kept" grep -qx "ROUTE_PLANNER_CHANNEL=stable" "$HERE/.env"

printf '\nAll Compose cases passed.\n'
