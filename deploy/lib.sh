# shellcheck shell=bash
# Helpers shared by the Compose and the Swarm way. Sourced, not executed.
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ENV_FILE="$ROOT/.env"
DEFAULT_IMAGE=ghcr.io/magicalwig34653/route-planner
# shellcheck source=deploy/common/deploy-common.sh
source "$ROOT/deploy/common/deploy-common.sh"

fail() { dc_fail "$*"; }
step() { dc_step "$*"; }
usage() { sed -n '2,/^set -euo/{/^#/p;}' "$0" | sed 's/^# \{0,1\}//'; exit 0; }
random_hex() { od -An -N"$1" -tx1 /dev/urandom | tr -d ' \n'; }
port_taken() { (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null; }

env_value() { sed -n "s/^$1=//p" "$ENV_FILE" | tail -1; }
set_env() { # KEY VALUE, keeps mode and order
  local tmp
  tmp="$(mktemp "$ENV_FILE.XXXXXX")"
  K="$1" V="$2" awk 'BEGIN{k=ENVIRON["K"]; v=ENVIRON["V"]} index($0,k"=")==1{print k"="v; f=1; next} {print} END{if(!f) print k"="v}' "$ENV_FILE" >"$tmp"
  chmod 600 "$tmp"
  mv "$tmp" "$ENV_FILE"
}

# The rules for the values in .env, used by setup.sh and settings.sh. The service checks them again.
valid() { # KEY VALUE
  case "$1" in
    ROUTE_PLANNER_PUBLIC_URL)
      [[ $2 =~ ^https://[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+(:[0-9]+)?$ ]] ||
        [[ $2 =~ ^http://([A-Za-z0-9-]+\.)*localhost(:[0-9]+)?$ ]] ||
        { echo "Die Adresse muss mit https:// beginnen und einen Namen haben, zum Beispiel https://routen.example.org."; return 1; } ;;
    ROUTE_PLANNER_PORT|DB_PORT)
      { [[ $2 =~ ^[0-9]{1,5}$ ]] && [ "$2" -ge 1 ] && [ "$2" -le 65535 ]; } || { echo "Der Port muss eine Zahl von 1 bis 65535 sein."; return 1; } ;;
    ROUTE_PLANNER_CACHE_MB)
      [[ $2 =~ ^[0-9]{1,7}$ ]] || { echo "Der Zwischenspeicher ist eine Zahl in Megabyte."; return 1; } ;;
    ROUTE_PLANNER_ACCOUNT_MB)
      # Installations from before this setting have none.
      [[ $2 =~ ^([1-9][0-9]{0,6})?$ ]] || { echo "Der Platz je Konto ist eine Zahl in Megabyte, mindestens 1."; return 1; } ;;
    ROUTE_PLANNER_MAP_DIR)
      [[ $2 =~ ^[^:\$\"\'\#\ ]+$ ]] || { echo "Trage einen Ordner ohne Leerzeichen und Sonderzeichen ein."; return 1; } ;;
    ROUTE_PLANNER_TRUSTED_PROXIES)
      [[ $2 =~ ^[0-9A-Fa-f:.,\ ]*$ ]] || { echo "Trage einzelne IP-Adressen ein, durch Komma getrennt."; return 1; } ;;
    ROUTE_PLANNER_AI_KEY)
      # Empty: the stand-in answers. The value is a secret and never part of a message.
      { [[ $2 =~ ^[A-Za-z0-9_-]*$ ]] && { [ -z "$2" ] || { [ "${#2}" -ge 8 ] && [ "${#2}" -le 300 ]; }; }; } || { echo "Das sieht nicht nach einem Schlüssel der Claude API aus: nur Buchstaben, Ziffern, _ und -."; return 1; } ;;
    ROUTE_PLANNER_AI_MODEL)
      [[ $2 =~ ^([a-z0-9][a-z0-9.-]{0,59})?$ ]] || { echo "Das Modell ist ein Name wie claude-opus-5-6, oder leer für die Voreinstellung."; return 1; } ;;
    ROUTE_PLANNER_CHANNEL)
      # Installations from before this setting have none and stay rolling.
      [[ $2 =~ ^(stable|rolling)?$ ]] || { echo "Der Stand ist stable (stabil) oder rolling (fortlaufend)."; return 1; } ;;
    ROUTE_PLANNER_NODE)
      docker node inspect "$2" >/dev/null 2>&1 || { echo "Diesen Node gibt es im Swarm nicht: $2 (Liste: docker node ls)"; return 1; } ;;
    DB_HOST)
      [[ $2 =~ ^[A-Za-z0-9._-]+$ ]] || { echo "Trage als Datenbank-Server einen Namen oder eine IPv4-Adresse ein."; return 1; } ;;
    DB_NAME|DB_USER)
      [[ $2 =~ ^[A-Za-z0-9_-]{1,64}$ ]] || { echo "Datenbank und Benutzer: nur Buchstaben, Ziffern, _ und -."; return 1; } ;;
    *) echo "Diesen Wert gibt es nicht: $1"; return 1 ;;
  esac
}

# --- the built-in AI ---

read_key_file() { # FILE -> the key in it
  [ -r "$1" ] || fail "$1 ist nicht lesbar."
  tr -d ' \r\n' <"$1"
}

# For setup.sh, before anything is written: sets AI_KEY from AI_KEY_FILE or asks for it in a terminal, and checks
# both values.
choose_ai() { # YES
  AI_KEY=""
  if [ -n "$AI_KEY_FILE" ]; then
    AI_KEY="$(read_key_file "$AI_KEY_FILE")"
  elif [ "$1" = 0 ] && [ -t 0 ]; then
    read -r -s -p "Schlüssel der Claude API (leer lassen: eine Probe-KI antwortet, ohne Kosten): " AI_KEY
    echo
  fi
  valid ROUTE_PLANNER_AI_KEY "$AI_KEY" || fail "Es wurde nichts geändert."
  valid ROUTE_PLANNER_AI_MODEL "$AI_MODEL" || fail "Es wurde nichts geändert."
}

# --- versions: an image tag is the short commit of main it was built from ---

image_name() { local name; name="$(env_value ROUTE_PLANNER_IMAGE)"; echo "${name:-$DEFAULT_IMAGE}"; }

# Channels: `stable` follows the image tag a release sets, `rolling` every tested state of main (`latest`).
# shortcut: both channels take the newest operating files of the branch deploy; if a release must pin them, tag
# the branch per release as newsletter-rs does.
channel_tag() { [ "$(env_value ROUTE_PLANNER_CHANNEL)" = stable ] && echo stable || echo latest; }

# For setup.sh, before anything is written: asks in a terminal, sets CHANNEL, refuses stable without a release.
choose_channel() { # YES
  local image="${ROUTE_PLANNER_IMAGE:-$DEFAULT_IMAGE}"
  if [ -z "$CHANNEL" ] && [ "$1" = 0 ] && [ -t 0 ]; then
    echo "Welcher Stand? fortlaufend: jede geprüfte Neuerung. stabil: nur Veröffentlichungen."
    read -r -p "Stand (fortlaufend/stabil) [fortlaufend]: " CHANNEL
  fi
  case "$CHANNEL" in
    ''|rolling|fortlaufend) CHANNEL=rolling ;;
    stable|stabil) CHANNEL=stable ;;
    *) fail "Diesen Stand gibt es nicht ($CHANNEL): stable (stabil) oder rolling (fortlaufend). Es wurde nichts geändert." ;;
  esac
  [ "$CHANNEL" != stable ] || docker pull -q "$image:stable" >/dev/null 2>&1 ||
    fail "Es gibt noch keine stabile Fassung ($image:stable). Nimm --channel rolling. Es wurde nichts geändert."
}

newest_tag() { # IMAGE_TAG (latest or stable)
  local ref revision
  ref="$(image_name):$1"
  docker pull -q "$ref" >/dev/null || fail "Die neueste Fassung ($ref) ließ sich nicht holen. Es wurde nichts geändert."
  revision="$(docker image inspect --format '{{index .Config.Labels "org.opencontainers.image.revision"}}' "$ref")"
  [[ $revision =~ ^[0-9a-f]{7,40}$ ]] || fail "$ref nennt keine Fassung. Es wurde nichts geändert."
  echo "${revision:0:7}"
}

built_at() { docker image inspect --format '{{.Created}}' "$(image_name):$1" 2>/dev/null; }
# A change to stable, or a release moved back, never downgrades unasked (--tag and --rollback do).
keep_newer_than_release() {
  local running
  [ "$(channel_tag)" = stable ] && switching || return 0
  running="$(built_at "$CURRENT")" || return 0
  [[ $(built_at stable) < $running ]] || return 0
  dc_note "Die stabile Fassung $TAG ist älter als die laufende $CURRENT. Es bleibt bei $CURRENT, bis eine neuere erscheint."
  TAG="$CURRENT"
}

# A version this server built itself, before there were published images, gets the name compose asks for.
name_local_build() { # TAG
  docker tag "route-planner:$1" "$(image_name):$1" 2>/dev/null
}
fetch_image() { # TAG
  local ref
  ref="$(image_name):$1"
  docker image inspect "$ref" >/dev/null 2>&1 && return 0
  step "Fassung $1 holen"
  docker pull -q "$ref" >/dev/null 2>&1 && return 0
  name_local_build "$1" && return 0
  fail "Die Fassung $1 gibt es nicht ($ref). Es wurde nichts geändert."
}

parse_update() {
  while [ $# -gt 0 ]; do
    case "$1" in -h|--help) usage ;; esac
    dc_option "$@"
    [ "$DC_SHIFT" != 0 ] || fail "Diese Option gibt es nicht: $1 (Hilfe: --help)"
    shift "$DC_SHIFT"
  done
  dc_check_options
}

# Sets CURRENT and TAG from the options.
choose_version() {
  CURRENT="$(env_value ROUTE_PLANNER_TAG)"
  if [ "$DC_ROLLBACK" = 1 ]; then
    TAG="$(env_value ROUTE_PLANNER_PREVIOUS_TAG)"
    [ -n "$TAG" ] || fail "Es gibt noch keine vorherige Fassung."
  elif [ "$DC_REDEPLOY" = 1 ] && [ -n "$CURRENT" ]; then
    TAG="$CURRENT"
  elif [ -n "$DC_TAG" ] && [ "$DC_TAG" != latest ]; then
    TAG="$DC_TAG"
    [[ ! $TAG =~ ^[0-9a-f]{8,40}$ ]] || TAG="${TAG:0:7}"
  elif [ "$DC_TAG" = latest ]; then
    TAG="$(newest_tag latest)"
  else
    TAG="$(newest_tag "$(channel_tag)")"
    keep_newer_than_release
  fi
}
switching() { [ -n "$CURRENT" ] && [ "$CURRENT" != "$TAG" ]; }

# After the new version runs: remember it and the one before, drop older images.
record_version() {
  local image keep old
  set_env ROUTE_PLANNER_TAG "$TAG"
  if switching; then set_env ROUTE_PLANNER_PREVIOUS_TAG "$CURRENT"; fi
  image="$(image_name)"
  keep="$TAG $(env_value ROUTE_PLANNER_PREVIOUS_TAG)"
  for old in $(docker image ls "$image" --format '{{.Tag}}'); do
    [[ " $keep " == *" $old "* ]] || docker image rm "$image:$old" >/dev/null 2>&1 || true
  done
}

# --- settings.sh ---

# KEYS and UPDATE_SCRIPT are set by the caller.
apply_settings() { # CHECK APPLY CHANGE...
  local check="$1" apply="$2" change key backup
  shift 2
  # Everything is checked before anything is written.
  for change in "$@"; do
    [[ " $KEYS " == *" ${change%%=*} "* ]] || fail "Diesen Wert gibt es hier nicht: ${change%%=*} (Hilfe: --help). Es wurde nichts geändert."
    valid "${change%%=*}" "${change#*=}" || fail "Es wurde nichts geändert."
  done
  if [ $# -gt 0 ]; then
    backup="$(mktemp "$ENV_FILE.bak.$(date +%Y%m%d-%H%M%S).XXXXXX")"
    cp "$ENV_FILE" "$backup"
    for change in "$@"; do set_env "${change%%=*}" "${change#*=}"; done
    echo "Gespeichert. Die bisherigen Werte stehen in $backup."
    if [[ "$*" == ROUTE_PLANNER_CHANNEL=* && $# = 1 ]]; then
      echo "Der gewählte Stand gilt ab dem nächsten $UPDATE_SCRIPT."
    else
      [ "$apply" = 1 ] || echo "Damit es gilt: $UPDATE_SCRIPT --redeploy"
    fi
  elif [ "$check$apply" = 00 ]; then
    for key in $KEYS; do
      if [ "$key" = ROUTE_PLANNER_AI_KEY ] && [ -n "$(env_value "$key")" ]; then echo "$key=(gesetzt)"; else echo "$key=$(env_value "$key")"; fi
    done
  fi
  if [ "$check" = 1 ]; then
    for key in $KEYS; do valid "$key" "$(env_value "$key")" || fail "$key in $ENV_FILE stimmt nicht."; done
    echo "Die Werte sind in Ordnung."
  fi
}

# --- admin.sh ---

show_admin_link() { # OUTPUT_OF_ADMIN_LINK EXIT_CODE SCRIPT [--email ADDRESS]
  local out="$1" code="$2" script="$3"
  shift 3
  if [ "$code" != 0 ]; then
    case "$out" in
      *"already an admin"*) fail "Es gibt schon einen Admin. Neue Anmeldung für ihn: $script --email ADRESSE" ;;
      *"no admin has this address"*) fail "Es gibt keinen Admin mit dieser Adresse." ;;
      *"not an e-mail address"*) fail "Das ist keine E-Mail-Adresse: $2" ;;
      *) echo "$out" >&2; fail "Der Link konnte nicht erstellt werden. Läuft der Routenplaner? ${script%/*}/healthcheck.sh" ;;
    esac
  fi
  echo "Öffne diesen Link in deinem Browser. Er gilt einmal und 60 Minuten:"
  echo
  grep -E '^https?://' <<<"$out"
}
