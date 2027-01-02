# shellcheck shell=bash
# Helpers of the Swarm way. Sourced, not executed.
# shellcheck source=deploy/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/../lib.sh"
DB_CLIENT_IMAGE=mariadb:lts
# What stack.yaml and the one-off services read from .env.
STACK_KEYS="ROUTE_PLANNER_IMAGE ROUTE_PLANNER_PUBLIC_URL ROUTE_PLANNER_PORT ROUTE_PLANNER_MAP_DIR ROUTE_PLANNER_CACHE_MB
  ROUTE_PLANNER_ACCOUNT_MB ROUTE_PLANNER_TRUSTED_PROXIES ROUTE_PLANNER_NODE DB_HOST DB_PORT DB_NAME DB_USER
  DB_PASSWORD_SECRET DATA_KEY_SECRET ROUTE_PLANNER_AI_KEY ROUTE_PLANNER_AI_MODEL"

need_manager() {
  command -v docker >/dev/null || fail "Docker fehlt."
  docker info >/dev/null 2>&1 || fail "Docker läuft nicht oder du darfst es nicht benutzen."
  [ "$(docker info --format '{{.Swarm.ControlAvailable}}')" = true ] ||
    fail "Das ist kein Swarm-Manager. Auf einem Manager ausführen (neuer Swarm: docker swarm init)."
}
need_env() { [ -r "$ENV_FILE" ] || fail "$ENV_FILE fehlt. Richte zuerst mit deploy/swarm/setup.sh ein."; }
this_node() { docker info --format '{{.Swarm.NodeID}}'; }
stack_name() { local name; name="$(env_value STACK)"; echo "${name:-route-planner}"; }

# The values of .env as environment, without executing the file.
load_env() {
  local key
  for key in $STACK_KEYS; do export "$key=$(env_value "$key")"; done
  # Relative folders are meant as in compose.yaml: from deploy/compose.
  [[ $ROUTE_PLANNER_MAP_DIR == /* ]] ||
    ROUTE_PLANNER_MAP_DIR="$(cd "$ROOT/deploy/compose" && cd "${ROUTE_PLANNER_MAP_DIR:-../../data}" 2>/dev/null && pwd)" ||
    fail "Den Kartenordner aus $ENV_FILE gibt es nicht."
}

# Runs one container as a swarm service (only there the secrets exist), waits for its end and collects its output.
one_off() { # NAME [options of docker service create...] IMAGE [ARGS...] -> ONE_OFF_OUT
  local name="$1" state=""
  shift
  ONE_OFF_OUT=""
  docker service rm "$name" >/dev/null 2>&1 || true
  ONE_OFF_OUT="$(docker service create --detach --quiet --name "$name" --restart-condition none --no-healthcheck \
    --with-registry-auth "$@" 2>&1)" || return 1
  # What runs may take as long as it needs (a large import); what does not start is given up after five minutes.
  local waited=0
  while [ "$waited" -lt 300 ]; do
    state="$(docker service ps "$name" --no-trunc --format '{{.CurrentState}}: {{.Error}}' | head -1)"
    case "$state" in
      Complete*|Failed*|Rejected*) break ;;
      Running*) ;;
      *) waited=$((waited + 1)) ;;
    esac
    sleep 1
  done
  ONE_OFF_OUT="$(docker service logs --raw "$name" 2>&1)" || true
  docker service rm "$name" >/dev/null 2>&1 || true
  [[ $state == Complete* ]] || { ONE_OFF_OUT+="${ONE_OFF_OUT:+$'\n'}$state"; return 1; }
}

# The route planner itself as a one-off: the settings of the stack, on the node where it runs.
planner_once() { # NAME TAG COMMAND...; needs load_env
  local name="$1" tag="$2"
  shift 2
  one_off "$(stack_name)_$name" --constraint "node.id==$ROUTE_PLANNER_NODE" \
    --secret "source=$DB_PASSWORD_SECRET,target=db_password" --secret "source=$DATA_KEY_SECRET,target=data_key" \
    --mount "type=bind,source=$ROUTE_PLANNER_MAP_DIR,target=/data,readonly" \
    --env "DB_HOST=$DB_HOST" --env "DB_PORT=${DB_PORT:-3306}" --env "DB_NAME=${DB_NAME:-route_planner}" \
    --env "DB_USER=${DB_USER:-route_planner}" --env DB_PASSWORD_FILE=/run/secrets/db_password \
    --env ROUTE_PLANNER_DATA_KEY_FILE=/run/secrets/data_key \
    --env "ROUTE_PLANNER_PUBLIC_URL=$ROUTE_PLANNER_PUBLIC_URL" \
    --env "ROUTE_PLANNER_TRUSTED_PROXIES=$ROUTE_PLANNER_TRUSTED_PROXIES" \
    --env "ROUTE_PLANNER_CACHE_MB=${ROUTE_PLANNER_CACHE_MB:-2048}" \
    --env "ROUTE_PLANNER_ACCOUNT_MB=${ROUTE_PLANNER_ACCOUNT_MB:-1024}" \
    "$(image_name):$tag" "$@"
}

# A MariaDB client on this node, with a folder of this node mounted under /work. The script finds the connection
# options in ${server[@]} and the database in $DB_NAME.
db_client() { # NAME FOLDER BASH_SCRIPT; needs load_env
  one_off "$(stack_name)_$1" --constraint "node.id==$(this_node)" --user "$(id -u):$(id -g)" \
    --secret "source=$DB_PASSWORD_SECRET,target=db_password" --mount "type=bind,source=$2,target=/work" \
    --env "DB_HOST=$DB_HOST" --env "DB_PORT=${DB_PORT:-3306}" --env "DB_NAME=${DB_NAME:-route_planner}" \
    --env "DB_USER=${DB_USER:-route_planner}" --entrypoint bash "$DB_CLIENT_IMAGE" -c \
    'set -euo pipefail; umask 077; MYSQL_PWD="$(cat /run/secrets/db_password)"; export MYSQL_PWD
# TLS if the server offers it; newer clients would otherwise refuse a server without a certificate they can check.
server=(-h "$DB_HOST" -P "$DB_PORT" -u "$DB_USER" --skip-ssl-verify-server-cert)
'"$3"
}

app_running() { # IMAGE_REF: whether a healthy task with this image runs
  docker service ps "$(stack_name)_app" --filter desired-state=running --format '{{.CurrentState}}|{{.Image}}' |
    grep -E "^Running [^|]*\|$1(@|$)" >/dev/null
}

# Rolls out TAG and waits until swarm says it runs. Swarm itself goes back if the new task does not get healthy.
deploy_stack() { # TAG; needs load_env
  local service before state
  service="$(stack_name)_app"
  before="$(docker service inspect --format '{{if .UpdateStatus}}{{.UpdateStatus.StartedAt}}{{end}}' "$service" 2>/dev/null)" ||
    before=new
  ROUTE_PLANNER_TAG="$1" DEPLOYED_AT="$(date +%s)" docker stack deploy --detach=true --with-registry-auth \
    -c "$ROOT/deploy/swarm/stack.yaml" "$(stack_name)" >/dev/null || return 1
  for _ in $(seq 1 150); do
    sleep 2
    if [ "$before" != new ]; then
      state="$(docker service inspect --format '{{if .UpdateStatus}}{{.UpdateStatus.StartedAt}}|{{.UpdateStatus.State}}{{end}}' "$service")"
      [ "${state%|*}" != "$before" ] || continue
      case "${state##*|}" in completed) ;; updating|rollback_started) continue ;; *) return 1 ;; esac
    fi
    ! app_running "$(image_name):$1" || return 0
  done
  return 1
}

show_service() {
  docker service ps --no-trunc "$(stack_name)_app" 2>/dev/null | head -5 >&2 || true
  docker service logs --tail 30 "$(stack_name)_app" >&2 || true
}
