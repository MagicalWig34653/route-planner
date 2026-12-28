#!/usr/bin/env bash
# Holt die neueste Fassung, baut sie auf diesem Server und startet sie. Vorher prüft die neue Fassung, ob sie mit
# deinen Einstellungen läuft, und die Datenbank wird gesichert. Klappt etwas nicht, läuft die alte Fassung weiter.
#
# Aufruf: deploy/compose/update.sh [Optionen]
#   ohne Option     neueste Fassung (git pull)
#   --tag STAND     bestimmte Fassung (Commit, zum Beispiel 1a2b3c4)
#   --rollback      zurück zur vorherigen Fassung; die Daten bleiben, wie sie sind
#   --redeploy      vorhandene Fassung mit den Werten aus .env neu starten (nach settings.sh)
#   --dry-run       bauen und prüfen, aber nichts umstellen
#   --skip-backup   Datenbank vorher nicht sichern
#   --yes           nicht nachfragen
set -euo pipefail
# shellcheck source=deploy/compose/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

ARGS=("$@") MODE=latest TAG="" DRY=0 BACKUP=1 YES=0
while [ $# -gt 0 ]; do
  case "$1" in
    --tag) [ $# -ge 2 ] || fail "Nach --tag fehlt der Stand."; MODE=tag; TAG="$2"; shift ;;
    --rollback) MODE=rollback ;;
    --redeploy) MODE=redeploy ;;
    --dry-run) DRY=1 ;;
    --skip-backup) BACKUP=0 ;;
    --yes) YES=1 ;;
    -h|--help) usage ;;
    *) fail "Diese Option gibt es nicht: $1 (Hilfe: --help)" ;;
  esac
  shift
done
need_docker
need_env
git -C "$ROOT" rev-parse --git-dir >/dev/null 2>&1 || fail "$ROOT ist kein Git-Ordner. Hole den Routenplaner mit git clone."

CURRENT="$(env_value ROUTE_PLANNER_TAG)"
commit() { git -C "$ROOT" rev-parse -q --verify "$1^{commit}" 2>/dev/null; }
short() { git -C "$ROOT" rev-parse --short=7 "$1"; }

case "$MODE" in
  latest)
    if [ -z "${ROUTE_PLANNER_PULLED:-}" ]; then
      [ -z "$(git -C "$ROOT" status --porcelain --untracked-files=no)" ] ||
        fail "In $ROOT hast du Dateien des Projekts geändert (git status). Nimm das zurück, dann noch einmal."
      step "Neueste Fassung holen"
      git -C "$ROOT" pull -q --ff-only || fail "Die neueste Fassung ließ sich nicht holen. Es wurde nichts geändert."
      # The new version may bring a new update.sh.
      ROUTE_PLANNER_PULLED=1 exec "$BASH" "$ROOT/deploy/compose/update.sh" ${ARGS[@]+"${ARGS[@]}"}
    fi
    TAG="$(short HEAD)" ;;
  tag)
    commit "$TAG" >/dev/null || git -C "$ROOT" fetch -q origin || true
    commit "$TAG" >/dev/null || fail "Die Fassung $TAG gibt es nicht. Es wurde nichts geändert."
    TAG="$(short "$TAG")" ;;
  rollback)
    TAG="$(env_value ROUTE_PLANNER_PREVIOUS_TAG)"
    [ -n "$TAG" ] || fail "Es gibt noch keine vorherige Fassung." ;;
  redeploy)
    # During setup nothing runs yet: then it is the version in this folder.
    TAG="${CURRENT:-$(short HEAD)}" ;;
esac

if ! docker image inspect "route-planner:$TAG" >/dev/null 2>&1; then
  commit "$TAG" >/dev/null || fail "Die Fassung $TAG gibt es hier nicht mehr. Es wurde nichts geändert."
  step "Fassung $TAG bauen (beim ersten Mal dauert das einige Minuten)"
  git -C "$ROOT" archive --format=tar "$TAG" |
    docker build -q --build-arg "REVISION=$(commit "$TAG")" -t "route-planner:$TAG" - >/dev/null ||
    fail "Die Fassung ließ sich nicht bauen. Es wurde nichts geändert."
fi

step "Prüfen, ob die Fassung $TAG mit deinen Einstellungen läuft"
ROUTE_PLANNER_TAG="$TAG" compose up -d --wait db >/dev/null 2>&1 || fail "Die Datenbank startet nicht. Siehe: docker compose logs"
if ! out="$(ROUTE_PLANNER_TAG="$TAG" compose run --rm --no-deps -T app check 2>&1)"; then
  echo "$out" >&2
  fail "Mit diesen Einstellungen startet die Fassung $TAG nicht. Es wurde nichts umgestellt."
fi
if [ "$DRY" = 1 ]; then
  step "Alles in Ordnung. Es wurde nichts umgestellt (--dry-run)."
  exit 0
fi

if [ -n "$CURRENT" ] && [ "$CURRENT" != "$TAG" ]; then
  if [ "$YES" = 0 ] && [ -t 0 ]; then
    read -r -p "Von $CURRENT auf $TAG umstellen? [J/n] " answer
    [[ ${answer:-j} =~ ^[JjYy] ]] || fail "Abgebrochen, es wurde nichts umgestellt."
  fi
  if [ "$BACKUP" = 1 ]; then
    step "Datenbank sichern"
    "$ROOT/deploy/compose/backup.sh"
  fi
fi

start() { ROUTE_PLANNER_TAG="$1" compose up -d && ROUTE_PLANNER_TAG="$1" wait_ready; }
step "Fassung $TAG starten"
if ! start "$TAG"; then
  if [ -n "$CURRENT" ] && [ "$CURRENT" != "$TAG" ]; then
    step "Die Fassung $TAG wird nicht bereit. Zurück zu $CURRENT"
    start "$CURRENT" || true
  fi
  fail "Die Fassung $TAG ist nicht gestartet (Meldungen oben)."
fi
set_env ROUTE_PLANNER_TAG "$TAG"
if [ -n "$CURRENT" ] && [ "$CURRENT" != "$TAG" ]; then set_env ROUTE_PLANNER_PREVIOUS_TAG "$CURRENT"; fi

# Two versions stay for the way back, older ones only take up space.
keep="$TAG $(env_value ROUTE_PLANNER_PREVIOUS_TAG)"
for old in $(docker image ls route-planner --format '{{.Tag}}'); do
  [[ " $keep " == *" $old "* ]] || docker image rm "route-planner:$old" >/dev/null 2>&1 || true
done
step "Der Routenplaner läuft mit der Fassung $TAG"
