#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

faults_compose() {
  docker compose -f compose.yml -f compose.faults.yml --profile faults "$@"
}

case "${1:-start}" in
  start)
    faults_compose up -d toxiproxy
    ready=0
    for _ in $(seq 1 30); do
      if curl --fail --silent http://127.0.0.1:8474/version >/dev/null; then
        ready=1
        break
      fi
      sleep 1
    done
    if [ "$ready" -ne 1 ]; then
      echo "Toxiproxy did not become ready on port 8474." >&2
      exit 1
    fi
    if ! curl --fail --silent http://127.0.0.1:8474/proxies/central >/dev/null; then
      curl --fail --silent --show-error \
        -H 'content-type: application/json' \
        -d '{"name":"central","listen":"0.0.0.0:8666","upstream":"central:8000","enabled":true}' \
        http://127.0.0.1:8474/proxies >/dev/null
    fi
    faults_compose up -d --force-recreate agent-1 agent-2 agent-3 frontend nginx
    echo "Fault controls enabled at /admin/sync. All three development branches now use Toxiproxy."
    ;;
  stop)
    faults_compose stop agent-1 agent-2 agent-3 frontend nginx toxiproxy || true
    docker compose -f compose.yml up -d --force-recreate agent-1 agent-2 agent-3 frontend nginx
    echo "Fault controls disabled; development branches connect directly to central."
    ;;
  *)
    echo "Usage: $0 [start|stop]" >&2
    exit 2
    ;;
esac
