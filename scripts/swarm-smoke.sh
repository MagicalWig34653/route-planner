#!/usr/bin/env bash
# The same life as deploy-smoke.sh, for Docker Swarm: a throwaway swarm (Docker in Docker) with an external MariaDB
# next to it. The scripts run inside the swarm manager, as on a server, from a checkout of the branch deploy. Needs
# docker (privileged containers), git and curl. Nothing on this machine's Docker is changed beyond containers that are
# removed at the end.
#
# Usage: scripts/swarm-smoke.sh [IMAGE]   (without one, the image is built from this folder)
set -euo pipefail
# shellcheck source=scripts/smoke-lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/smoke-lib.sh"
IMAGE="${1:-}" URL=http://localhost:8080 HERE=/srv/route-planner
NET="rp-smoke-$$" NODE="rp-smoke-swarm-$$" DB="rp-smoke-db-$$"

cleanup() {
  status=$?
  if [ "$status" != 0 ]; then
    docker exec "$NODE" sh -c 'docker service ps --no-trunc route-planner_app; docker service logs --tail 40 route-planner_app' >&2 2>/dev/null || true
  fi
  docker rm -fv "$NODE" "$DB" "$REGISTRY_NAME" >/dev/null 2>&1 || true
  docker network rm "$NET" >/dev/null 2>&1 || true
  [ -z "${PUSH:-}" ] || for tag in "${A:0:7}" "${B:0:7}" "${C:0:7}" "${D:0:7}" "${E:0:7}" latest stable; do docker image rm "$PUSH:$tag" >/dev/null 2>&1 || true; done
  rm -rf "$WORK"
}
trap cleanup EXIT

address() { docker inspect -f "{{(index .NetworkSettings.Networks \"$NET\").IPAddress}}" "$1"; }
server() { docker exec -w "$HERE" "$NODE" "$@"; }
run() { echo "\$ $*"; server "./$1" "${@:2}"; }
refused() { if server "./$1" "${@:2}"; then return 1; fi; }
env_has() { server grep -qx "$1" .env; }
running_image() { server docker service ps route-planner_app --filter desired-state=running --format '{{.CurrentState}} {{.Image}}'; }
runs() { [[ "$(running_image)" == Running*":${1:0:7}"* ]]; }
env_of() {
  server docker service inspect route-planner_app --format '{{range .Spec.TaskTemplate.ContainerSpec.Env}}{{println .}}{{end}}' |
    sed -n "s/^$1=//p"
}
web() { server curl -fsS "$@"; }
share() {
  web "$URL/api/shared-links" -H "origin: $URL" -H 'content-type: application/gpx+xml' \
    -d '<gpx><trk><trkseg><trkpt lat="52" lon="9"/><trkpt lat="52.1" lon="9"/></trkseg></trk></gpx>' | sed 's/.*"url":"\([^"]*\)".*/\1/'
}
kept() { [[ "$(web "$1")" == *trkpt* ]]; }
gone() { [ "$(server curl -s -o /dev/null -w '%{http_code}' "$1")" = 404 ]; }

[ -n "$IMAGE" ] || { IMAGE=route-planner:smoke; docker build -q -t "$IMAGE" "$SOURCE" >/dev/null; }
docker network create "$NET" >/dev/null
start_registry --network "$NET"
REPO="$(address "$REGISTRY_NAME"):5000/route-planner"

echo "==> a MariaDB outside of the swarm"
db_password="$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
docker run -d --name "$DB" --network "$NET" -e MARIADB_DATABASE=route_planner -e MARIADB_USER=route_planner \
  -e MARIADB_PASSWORD="$db_password" -e MARIADB_RANDOM_ROOT_PASSWORD=1 mariadb:lts --max-allowed-packet=64M \
  --character-set-server=utf8mb4 --collation-server=utf8mb4_unicode_ci >/dev/null

echo "==> a swarm of its own"
docker run -d --privileged --name "$NODE" --network "$NET" -e DOCKER_TLS_CERTDIR= docker:29-dind \
  --insecure-registry "${REPO%/*}" >/dev/null
for _ in $(seq 1 60); do docker exec "$NODE" docker info >/dev/null 2>&1 && break; sleep 1; done
docker exec "$NODE" apk add --no-cache -q bash git curl
docker exec "$NODE" docker swarm init --advertise-addr "$(address "$NODE")" >/dev/null
docker image inspect mariadb:lts >/dev/null 2>&1 || docker pull -q mariadb:lts >/dev/null
docker save mariadb:lts | docker exec -i "$NODE" docker load -q >/dev/null
for _ in $(seq 1 60); do docker exec "$DB" healthcheck.sh --connect --innodb_initialized >/dev/null 2>&1 && break; sleep 2; done

publish "$A" latest
make_origin
docker cp "$WORK/origin.git" "$NODE:/srv/origin.git"
docker exec "$NODE" sh -c 'chown -R root:root /srv/origin.git'
docker exec "$NODE" git clone -q --depth 1 --single-branch -b deploy file:///srv/origin.git "$HERE"
printf '%s' "$db_password" | docker exec -i "$NODE" sh -c 'umask 077; cat >/root/db-password'
printf '%s' "not the password" | docker exec -i "$NODE" sh -c 'umask 077; cat >/root/wrong-password'
newer_operating_files() {
  next_operating_files deploy/swarm/update.sh
  docker cp "$WORK/origin.git/." "$NODE:/srv/origin.git"
  docker exec "$NODE" sh -c 'chown -R root:root /srv/origin.git'
}
setup() { docker exec -w "$HERE" -e "ROUTE_PLANNER_IMAGE=$REPO" "$NODE" ./deploy/swarm/setup.sh "$@"; }

case_ "1. New installation"
echo "\$ deploy/swarm/setup.sh --yes --public-url $URL --db-host $(address "$DB") --db-password-file /root/db-password"
out="$(setup --yes --public-url "$URL" --db-host "$(address "$DB")" --db-password-file /root/db-password 2>&1)" || { echo "$out"; die "setup.sh"; }
echo "$out"
link="$(grep -E "^$URL/setup#" <<<"$out")" || die "no link for the first admin"
ok "the newest version runs" runs "$A"
ok "the app opens" web "$URL/"
ok "the link is good for the first admin" grep -q first_admin <<<"$(web "$URL/api/links/check" -H "origin: $URL" -H 'content-type: application/json' -d "{\"token\":\"${link#*#}\"}")"
ok ".env is private" test "$(server stat -c %a .env)" = 600
ok "no password and no data key in .env" test -z "$(server grep -E "$db_password|^ROUTE_PLANNER_DATA_KEY=." .env || true)"
ok "the data key is written down once" server test -s data-key.txt
if setup --yes --public-url "$URL" --db-host x --db-password-file /root/db-password 2>/dev/null; then die "a second setup went through"; fi
ok "a second setup changes nothing" web "$URL/ready"
first="$(share)"
ok "something is stored" kept "$first"
run deploy/swarm/healthcheck.sh

case_ "2. Change settings"
run deploy/swarm/settings.sh --set ROUTE_PLANNER_CACHE_MB=512 --apply
ok "the new value is in use" test "$(env_of ROUTE_PLANNER_CACHE_MB)" = 512
ok "a wrong port is refused" refused deploy/swarm/settings.sh --set ROUTE_PLANNER_PORT=abc
ok "a node that does not exist is refused" refused deploy/swarm/settings.sh --set ROUTE_PLANNER_NODE=nothing
ok "wrong values change nothing" env_has "ROUTE_PLANNER_PORT=8080"
run deploy/swarm/settings.sh --db-password-file /root/wrong-password
ok "a wrong database password is caught before anything changes" refused deploy/swarm/update.sh --redeploy
ok "and the service keeps running" web "$URL/ready"
run deploy/swarm/settings.sh --db-password-file /root/db-password --apply
ok "the right one is in use again" web "$URL/ready"
ok "the data is still there" kept "$first"

case_ "3. Update to a newer version, with newer operating files"
publish "$B" latest
ok "without a terminal it does not switch unasked" refused deploy/swarm/update.sh
ok "and the old version stays" runs "$A"
run deploy/swarm/update.sh --dry-run
ok "a dry run changes nothing" runs "$A"
newer_operating_files
out="$(run deploy/swarm/update.sh --yes 2>&1)" || { echo "$out"; die "update.sh"; }
echo "$out"
ok "it fetched the newer operating files itself" grep -q "Skript startet neu" <<<"$out"
ok "the new version runs" runs "$B"
ok "the checkout is at the newest state" test "$(server git rev-parse HEAD)" = "$(git -C "$WORK/export" rev-parse HEAD)"
ok "the data is still there" kept "$first"
backup="$(server sh -c 'ls backups/*.sql.gz | head -1')"
ok "there is a backup from before" server gzip -t "$backup"
second="$(share)"

case_ "4. Versions that must not go live"
publish "$C" quiet "ENV ROUTE_PLANNER_LISTEN=nonsense"
ok "a version that fails its check is refused" refused deploy/swarm/update.sh --tag "${C:0:7}" --yes
ok "the old one keeps running" runs "$B"
publish "$D" quiet "ENV ROUTE_PLANNER_LISTEN=192.0.2.1:8080"
ok "a version that never gets ready is taken back" refused deploy/swarm/update.sh --tag "${D:0:7}" --yes
ok "the version before runs again" runs "$B"
ok ".env still names it" env_has "ROUTE_PLANNER_TAG=${B:0:7}"
ok "the data is still there" kept "$second"

case_ "5. Way back"
run deploy/swarm/update.sh --rollback --yes
ok "the version before runs again" runs "$A"
ok "nothing is lost, neither from before nor from after the update" kept "$first"
ok "and it still works" kept "$second"

case_ "6. Restore the backup from before the update"
run scripts/restore-db.sh "$backup" --yes
ok "the state of the backup is back" kept "$first"
ok "later things are gone" gone "$second"
run deploy/swarm/healthcheck.sh

case_ "6b. A restore that fails leaves the route planner stopped"
replicas() { server docker service inspect route-planner_app --format '{{.Spec.Mode.Replicated.Replicas}}'; }
server sh -c 'echo "THIS IS NOT SQL;" | gzip >backups/broken.sql.gz'
ok "a broken backup is reported" refused scripts/restore-db.sh backups/broken.sql.gz --yes
ok "nothing runs on the half restored database" test "$(replicas)" = 0
run scripts/restore-db.sh "$backup" --yes --skip-backup
ok "a good backup brings it back" kept "$first"

case_ "7. A new link for the first admin"
out="$(run deploy/swarm/admin.sh)" || { echo "$out"; die "admin.sh"; }
ok "admin.sh shows a link" grep -qE "^$URL/setup#" <<<"$out"

case_ "8. Stable or rolling"
# Runs A. B is the release, E the newest tested state.
release "$B"
publish "$E" latest
run deploy/swarm/settings.sh --set ROUTE_PLANNER_CHANNEL=stable
run deploy/swarm/update.sh --yes
ok "stable takes the release, not the newest state" runs "$B"
run deploy/swarm/settings.sh --set ROUTE_PLANNER_CHANNEL=rolling
run deploy/swarm/update.sh --yes
ok "rolling takes the newest state" runs "$E"
ok "the data is still there" kept "$first"

printf '\nAll Swarm cases passed.\n'
