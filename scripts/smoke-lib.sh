# shellcheck shell=bash
# Shared by deploy-smoke.sh (Compose) and swarm-smoke.sh. Sourced, not executed.
SOURCE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# Under $HOME: Docker in a VM (colima on a Mac) sees the home folder only.
mkdir -p "$HOME/.cache"
WORK="$(mktemp -d "$HOME/.cache/route-planner-smoke.XXXXXX")"
REGISTRY_NAME="rp-smoke-registry-$$"
# The versions of a smoke: the same program, told apart by the revision of the image.
# shellcheck disable=SC2034
A=aaaaaaa111111111111111111111111111111111
# shellcheck disable=SC2034
B=bbbbbbb222222222222222222222222222222222
# shellcheck disable=SC2034
C=ccccccc333333333333333333333333333333333
# shellcheck disable=SC2034
E=eeeeeee555555555555555555555555555555555
# shellcheck disable=SC2034
D=ddddddd444444444444444444444444444444444

die() { echo "FAIL: $*" >&2; exit 1; }
case_() { printf '\n### %s\n' "$*"; }
ok() { # description command...
  local what="$1"; shift
  "$@" >/dev/null || die "$what"
  echo "ok: $what"
}

start_registry() { # [docker run options] -> PUSH: where the host pushes to
  local port
  docker run -d --name "$REGISTRY_NAME" -p 127.0.0.1::5000 "$@" registry:3 >/dev/null
  port="$(docker port "$REGISTRY_NAME" 5000/tcp | head -1 | sed 's/.*://')"
  PUSH="127.0.0.1:$port/route-planner"
  for _ in $(seq 1 30); do
    curl -fsS "http://127.0.0.1:$port/v2/" >/dev/null 2>&1 && return 0
    sleep 1
  done
  die "the throwaway registry does not answer"
}

publish() { # REVISION latest|quiet [Dockerfile change...]: IMAGE with this revision, pushed under its short tag
  local revision="$1" latest="$2" container change
  shift 2
  local changes=(--change "LABEL org.opencontainers.image.revision=$revision")
  for change in "$@"; do changes+=(--change "$change"); done
  container="$(docker create "$IMAGE")"
  docker commit "${changes[@]}" "$container" "$PUSH:${revision:0:7}" >/dev/null
  docker rm "$container" >/dev/null
  docker push -q "$PUSH:${revision:0:7}" >/dev/null
  [ "$latest" != latest ] || { docker tag "$PUSH:${revision:0:7}" "$PUSH:latest"; docker push -q "$PUSH:latest" >/dev/null; }
  docker image rm "$PUSH:${revision:0:7}" >/dev/null
  [ "$latest" != latest ] || docker image rm "$PUSH:latest" >/dev/null
}

# What publishing a release does (.github/workflows/stable.yml): the image of that commit also gets the tag `stable`.
release() { # REVISION
  docker pull -q "$PUSH:${1:0:7}" >/dev/null
  docker tag "$PUSH:${1:0:7}" "$PUSH:stable"
  docker push -q "$PUSH:stable" >/dev/null
  docker image rm "$PUSH:${1:0:7}" "$PUSH:stable" >/dev/null 2>&1 || true # a running one stays
}

# A repository with the branch deploy as main would mirror it.
make_origin() {
  git init -q -b deploy "$WORK/export"
  "$SOURCE/deploy/branch/export.sh" "$WORK/export"
  git -C "$WORK/export" add -A
  git -C "$WORK/export" -c user.name=test -c user.email=test@example.org commit -qm "deploy: first state"
  git clone -q --bare "$WORK/export" "$WORK/origin.git"
  git -C "$WORK/export" remote add origin "$WORK/origin.git"
}
next_operating_files() { # a newer state of the branch deploy, as after a change on main
  echo "# newer operating files" >>"$WORK/export/$1"
  git -C "$WORK/export" -c user.name=test -c user.email=test@example.org commit -qam "deploy: next state"
  git -C "$WORK/export" push -q origin deploy
}
