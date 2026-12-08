#!/usr/bin/env bash
# Stop the xmas-tree-leds loop and its whole process tree (tsx, agents, keepalive, containers of the own podman store).
set -uo pipefail
NAME=xmas-tree-leds
STATE="${STATE_DIR:-/workspace/${NAME}-state}"
PODMAN_HOME="${PODMAN_STORE:-/workspace/${NAME}-podman}"
PIDFILE="$STATE/${NAME}-loop.pid"
tree() { # all descendants of $1, deepest first
  local kids; kids="$(pgrep -P "$1" || true)"
  for k in $kids; do tree "$k"; done
  echo "$1"
}
if [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
  PID="$(cat "$PIDFILE")"
  PIDS="$(tree "$PID")"
  kill -TERM "$PID" 2>/dev/null   # the loop kills its own tree and removes the containers
  for _ in 1 2 3 4 5 6 7 8 9 10; do kill -0 "$PID" 2>/dev/null || break; sleep 1; done
  # shellcheck disable=SC2086
  kill -KILL $PIDS 2>/dev/null
fi
# Only the own store: every container in it belongs to this loop.
PODMAN_BIN="$PODMAN_HOME/bin/podman"
[ -x "$PODMAN_BIN" ] && "$PODMAN_BIN" rm -f -a >/dev/null 2>&1
rm -f "$PIDFILE"
echo "stopped"
