#!/usr/bin/env bash
# File set of the branch `deploy`, the only list: .github/workflows/deploy-branch.yml transfers with it and
# tests/test_deploy_branch.py starts the scripts from exactly these files. Never source code, .env or backups.
#   deploy/branch/export.sh TARGET
set -euo pipefail
target="$(mkdir -p "${1:?target folder missing}" && cd "$1" && pwd)"
cd "$(dirname "$0")/../.."
mkdir -p "$target/deploy/common" "$target/deploy/compose" "$target/deploy/swarm" "$target/deploy/proxy" \
  "$target/docs" "$target/scripts"
cp -p .env.example LICENSE "$target/"
cp -p deploy/lib.sh "$target/deploy/"
cp -p deploy/common/* "$target/deploy/common/"
cp -p deploy/compose/compose.yaml deploy/compose/lib.sh deploy/compose/setup.sh deploy/compose/update.sh \
  deploy/compose/settings.sh deploy/compose/admin.sh deploy/compose/healthcheck.sh deploy/compose/backup.sh \
  deploy/compose/restore.sh "$target/deploy/compose/"
cp -p deploy/swarm/stack.yaml deploy/swarm/lib.sh deploy/swarm/setup.sh deploy/swarm/update.sh \
  deploy/swarm/settings.sh deploy/swarm/admin.sh deploy/swarm/healthcheck.sh "$target/deploy/swarm/"
cp -p deploy/proxy/* "$target/deploy/proxy/"
cp -p scripts/backup-db.sh scripts/restore-db.sh "$target/scripts/"
cp -p docs/BETRIEB.md "$target/docs/"
cp deploy/branch/README.md "$target/README.md"
cp deploy/branch/gitignore "$target/.gitignore"
