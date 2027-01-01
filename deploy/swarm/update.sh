#!/usr/bin/env bash
# Holt die neuen Betriebsdateien und die neueste Fassung und rollt sie im Swarm aus. Vorher prüft die neue Fassung mit
# deinen Einstellungen und Secrets, ob sie starten kann, und die Datenbank wird gesichert. Wird die neue Fassung nicht
# bereit, geht Swarm selbst zur alten zurück.
#
# Aufruf (auf einem Swarm-Manager): deploy/swarm/update.sh [Optionen]
#   ohne Option     neueste Fassung des gewählten Stands (ROUTE_PLANNER_CHANNEL, siehe settings.sh)
#   --tag STAND     bestimmte Fassung (Commit, zum Beispiel 1a2b3c4)
#   --rollback      zurück zur vorherigen Fassung; die Daten bleiben, wie sie sind
#   --redeploy      vorhandene Fassung mit den Werten aus .env neu ausrollen (nach settings.sh)
#   --dry-run       holen und prüfen, aber nichts umstellen
#   --skip-backup   Datenbank vorher nicht sichern
#   --yes           nicht nachfragen (ohne Terminal nötig)
set -euo pipefail
# shellcheck source=deploy/swarm/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

main() {
  parse_update "$@"
  need_manager
  need_env
  dc_refresh "$ROOT"
  dc_restart_if_changed "$0" "$@"
  load_env
  choose_version
  fetch_image "$TAG"

  step "Prüfen, ob die Fassung $TAG mit deinen Einstellungen läuft"
  if ! planner_once preflight "$TAG" check; then
    echo "$ONE_OFF_OUT" >&2
    fail "Mit diesen Einstellungen startet die Fassung $TAG nicht (Grund oben). Es wurde nichts umgestellt.
Werte ändern: deploy/swarm/settings.sh, dann erneut."
  fi
  if [ "$DC_DRY" = 1 ]; then
    step "Alles in Ordnung. Es wurde nichts umgestellt (--dry-run)."
    return 0
  fi

  if switching; then
    dc_confirm "Von $CURRENT auf $TAG umstellen?"
    if [ "$DC_SKIP_BACKUP" = 0 ]; then
      step "Datenbank sichern"
      "$ROOT/scripts/backup-db.sh" || fail "Die Sicherung ging nicht. Es wurde nichts umgestellt."
    fi
  fi

  step "Fassung $TAG ausrollen"
  if ! deploy_stack "$TAG"; then
    show_service
    if switching; then
      app_running "$(image_name):$CURRENT" || deploy_stack "$CURRENT" || true
      fail "Die Fassung $TAG wird nicht bereit (Meldungen oben). Es läuft weiter die Fassung $CURRENT."
    fi
    fail "Die Fassung $TAG ist nicht gestartet (Meldungen oben)."
  fi
  record_version
  step "Der Routenplaner läuft mit der Fassung $TAG"
}
main "$@"
