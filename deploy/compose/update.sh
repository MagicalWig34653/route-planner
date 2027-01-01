#!/usr/bin/env bash
# Holt die neuen Betriebsdateien und die neueste Fassung und startet sie. Vorher prüft die neue Fassung, ob sie mit
# deinen Einstellungen läuft, und die Datenbank wird gesichert. Klappt etwas nicht, läuft die alte Fassung weiter.
#
# Aufruf: deploy/compose/update.sh [Optionen]
#   ohne Option     neueste Fassung des gewählten Stands (ROUTE_PLANNER_CHANNEL, siehe settings.sh)
#   --tag STAND     bestimmte Fassung (Commit, zum Beispiel 1a2b3c4)
#   --rollback      zurück zur vorherigen Fassung; die Daten bleiben, wie sie sind
#   --redeploy      vorhandene Fassung mit den Werten aus .env neu starten (nach settings.sh)
#   --dry-run       holen und prüfen, aber nichts umstellen
#   --skip-backup   Datenbank vorher nicht sichern
#   --yes           nicht nachfragen (ohne Terminal nötig)
set -euo pipefail
# shellcheck source=deploy/compose/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

start() { ROUTE_PLANNER_TAG="$1" compose up -d && ROUTE_PLANNER_TAG="$1" wait_ready; }

main() {
  parse_update "$@"
  need_docker
  need_env
  dc_refresh "$ROOT"
  dc_restart_if_changed "$0" "$@"
  choose_version
  fetch_image "$TAG"

  step "Prüfen, ob die Fassung $TAG mit deinen Einstellungen läuft"
  ROUTE_PLANNER_TAG="$TAG" compose up -d --wait db >/dev/null 2>&1 || fail "Die Datenbank startet nicht. Siehe: docker compose logs"
  if ! out="$(ROUTE_PLANNER_TAG="$TAG" compose run --rm --no-deps -T app check 2>&1)"; then
    echo "$out" >&2
    fail "Mit diesen Einstellungen startet die Fassung $TAG nicht (Grund oben). Es wurde nichts umgestellt."
  fi
  if [ "$DC_DRY" = 1 ]; then
    step "Alles in Ordnung. Es wurde nichts umgestellt (--dry-run)."
    return 0
  fi

  if switching; then
    # The way back needs the running version under the name of the published ones.
    docker image inspect "$(image_name):$CURRENT" >/dev/null 2>&1 || name_local_build "$CURRENT" || true
    dc_confirm "Von $CURRENT auf $TAG umstellen?"
    if [ "$DC_SKIP_BACKUP" = 0 ]; then
      step "Datenbank sichern"
      "$ROOT/deploy/compose/backup.sh" || fail "Die Sicherung ging nicht. Es wurde nichts umgestellt."
    fi
  fi

  step "Fassung $TAG starten"
  if ! start "$TAG"; then
    if switching; then
      step "Die Fassung $TAG wird nicht bereit. Zurück zu $CURRENT"
      start "$CURRENT" ||
        fail "Auch die Fassung $CURRENT startet nicht (Meldungen oben). Der Routenplaner läuft gerade nicht.
Prüfen: deploy/compose/healthcheck.sh, danach deploy/compose/update.sh --redeploy"
    fi
    fail "Die Fassung $TAG ist nicht gestartet (Meldungen oben)."
  fi
  record_version
  step "Der Routenplaner läuft mit der Fassung $TAG"
}
main "$@"
