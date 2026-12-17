#!/usr/bin/env bash
# Start the Sandcastle loop of xmas-tree-leds one time. Safe to call many times at the same moment.
# Project blueprint v0.3, rules A4.2 and A4.3. Details: docs/loop-policy.md.
# Fixed paths (the loop-health routine reads them):
#   state folder  /workspace/xmas-tree-leds-state/   (not /tmp: a box restore clears /tmp)
#   pid           xmas-tree-leds-loop.pid
#   status        xmas-tree-leds-loop.status.json  (state, last_progress_at, idle_seconds, resume_at ...)
#   lock          xmas-tree-leds-loop.lock
#   limit         xmas-tree-leds-limit.json        (planned resume after a Claude limit)
#   log           <repo>/.sandcastle/logs/loop.log (own log; agent logs are in the same folder; secrets are redacted)
# Podman: own store /workspace/xmas-tree-leds-podman with its own XDG_RUNTIME_DIR, storage.conf and containers.conf
# (cgroup_manager cgroupfs, events_logger file). This script never runs podman reset or a system repair.
#
# Secrets (folder /workspace/xmas-tree-leds-secrets, mode 700, never in git):
#   gh-pat             fine-grained PAT; written to GH_TOKEN for the host and the containers
#   loop-webhook-url   LOOP_WEBHOOK_URL, orchestrator process only
#   loop-webhook-key   LOOP_WEBHOOK_KEY, orchestrator process only (never in .sandcastle/.env, never in the container)
set -euo pipefail
unset GH_TOKEN  # the box GH_TOKEN is not valid for this repo; the project PAT is loaded below
NAME=xmas-tree-leds
DIR="$(cd "$(dirname "$0")/.." && pwd)"
SECRETS="${SECRETS:-/workspace/${NAME}-secrets}"
STATE="${STATE_DIR:-/workspace/${NAME}-state}"
PODMAN_HOME="${PODMAN_STORE:-/workspace/${NAME}-podman}"
IMAGE="${SANDCASTLE_IMAGE:-localhost/sandcastle:${NAME}}"

# One worker only. A higher value needs a dated owner rule in docs/loop-policy.md.
WORKERS="${LOOP_WORKERS:-1}"
if [ "$WORKERS" != "1" ]; then
  grep -Eq '^LOOP_WORKERS_OWNER_RULE: [0-9]{4}-[0-9]{2}-[0-9]{2} ' "$DIR/docs/loop-policy.md" \
    || { echo "LOOP_WORKERS=$WORKERS refused: no dated owner rule in docs/loop-policy.md" >&2; exit 1; }
  echo "LOOP_WORKERS=$WORKERS has an owner rule, but this loop code runs one worker" >&2; exit 1
fi

mkdir -p "$STATE"
exec 9>"$STATE/${NAME}-loop.lock"
flock -n 9 || { echo "locked: another start is in progress"; exit 0; }
PIDFILE="$STATE/${NAME}-loop.pid"
if [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
  echo "running: pid $(cat "$PIDFILE")"; exit 0
fi
if pgrep -f "${DIR}/.sandcastle/node_modules/.bin/tsx .sandcastle/main.mts" >/dev/null; then
  echo "running: a loop process exists without a pid file"; exit 0
fi

# ---- own podman store, runtime dir and config (all under $PODMAN_HOME) ----
XDG="$PODMAN_HOME/xdg"
case "$XDG" in
  /tmp/xdg-runtime-*|/run/user/*) echo "XDG_RUNTIME_DIR $XDG points at a desktop session" >&2; exit 1 ;;
esac
mkdir -p "$PODMAN_HOME/graph" "$PODMAN_HOME/bin" "$XDG"
chmod 700 "$XDG"
# After a box restart the runtime files in $XDG are stale. Clear only this project's runtime dir.
BOOT_ID="$(cat /proc/sys/kernel/random/boot_id)"
if [ "$(cat "$XDG/boot_id" 2>/dev/null || true)" != "$BOOT_ID" ]; then
  find "$XDG" -mindepth 1 -delete
  echo "$BOOT_ID" > "$XDG/boot_id"
fi
cat > "$PODMAN_HOME/containers.conf" <<CONF
[engine]
cgroup_manager = "cgroupfs"
events_logger = "file"
CONF
cat > "$PODMAN_HOME/storage.conf" <<CONF
[storage]
driver = "overlay"
graphroot = "$PODMAN_HOME/graph"
rootless_storage_path = "$PODMAN_HOME/graph"
runroot = "/tmp/${NAME}-podman/run"
CONF
# A wrapper on PATH adds the project paths to every podman call of this loop (Sandcastle calls plain `podman`).
cat > "$PODMAN_HOME/bin/podman" <<WRAP
#!/usr/bin/env bash
# ${NAME} only: own podman store (written by scripts/start-loop.sh).
export XDG_RUNTIME_DIR="$XDG"
export CONTAINERS_STORAGE_CONF="$PODMAN_HOME/storage.conf"
export CONTAINERS_CONF="$PODMAN_HOME/containers.conf"
case "\$1" in
  run|create) exec /usr/bin/podman "\$1" --tmpfs /tmp:rw,mode=1777 "\${@:2}" ;;
  *) exec /usr/bin/podman "\$@" ;;
esac
WRAP
chmod 755 "$PODMAN_HOME/bin/podman"
export XDG_RUNTIME_DIR="$XDG" CONTAINERS_STORAGE_CONF="$PODMAN_HOME/storage.conf" CONTAINERS_CONF="$PODMAN_HOME/containers.conf"
export PATH="$PODMAN_HOME/bin:$PATH"

cd "$DIR"
mkdir -p .sandcastle/logs

# ---- preflight: podman works, the image runs, node_modules exist ----
image_runnable() {
  podman info >/dev/null 2>&1 &&
    podman image inspect "$IMAGE" >/dev/null 2>&1 &&
    podman run --rm --entrypoint sh "$IMAGE" -c "touch /tmp/smoke && command -v claude && command -v cargo-llvm-cov && command -v wasm-bindgen && command -v cargo-crap" >/dev/null 2>&1
}
if ! image_runnable; then
  free_gb=$(df -BG --output=avail "$PODMAN_HOME" | tail -1 | tr -dc '0-9')
  [ "${free_gb:-0}" -ge 8 ] || { echo "image build needed: $IMAGE and only ${free_gb} GB free (need 8)" >&2; exit 1; }
  echo "image missing or not runnable: build $IMAGE in our store only (${free_gb} GB free)"
  podman build -t "$IMAGE" -f .sandcastle/Containerfile .sandcastle >> .sandcastle/logs/image-build.log 2>&1 \
    || { echo "image build failed: see .sandcastle/logs/image-build.log" >&2; exit 1; }
  image_runnable || { echo "image still not runnable after build: $IMAGE" >&2; exit 1; }
fi
[ -x .sandcastle/node_modules/.bin/tsx ] || (cd .sandcastle && npm ci --no-audit --no-fund >/dev/null)
[ -x .sandcastle/node_modules/.bin/tsx ] || { echo "node_modules missing after npm ci" >&2; exit 1; }

# ---- secrets ----
[ -f .sandcastle/.env ] || { echo ".sandcastle/.env is missing" >&2; exit 1; }
if grep -qE '^[[:space:]]*LOOP_WEBHOOK_(URL|KEY)=' .sandcastle/.env; then
  echo "LOOP_WEBHOOK_* must not be in .sandcastle/.env (it would enter containers)" >&2; exit 1
fi
chmod 700 "$SECRETS" 2>/dev/null || true
for f in gh-pat loop-webhook-url loop-webhook-key; do
  [ -s "$SECRETS/$f" ] || { echo "secret file missing or empty: $SECRETS/$f" >&2; exit 1; }
done
# Keep GH_TOKEN in .sandcastle/.env equal to the PAT file (containers read that file). Never print it.
python3 - "$SECRETS/gh-pat" .sandcastle/.env <<'PY'
import os, pathlib, sys, tempfile
pat = pathlib.Path(sys.argv[1]).read_text().strip()
path = pathlib.Path(sys.argv[2])
lines = [l for l in path.read_text().splitlines() if not l.startswith("GH_TOKEN=")]
lines.insert(0, "GH_TOKEN=" + pat)
fd, tmp = tempfile.mkstemp(dir=str(path.parent), prefix=".env.")
with os.fdopen(fd, "w") as fh:
    fh.write("\n".join(lines) + "\n")
os.chmod(tmp, 0o600)
os.replace(tmp, path)
PY
set -a
# shellcheck disable=SC1091
source .sandcastle/.env
set +a
GH_TOKEN="$(tr -d '\n\r' < "$SECRETS/gh-pat")"
LOOP_WEBHOOK_URL="$(tr -d '\n\r' < "$SECRETS/loop-webhook-url")"
LOOP_WEBHOOK_KEY="$(tr -d '\n\r' < "$SECRETS/loop-webhook-key")"
export GH_TOKEN LOOP_WEBHOOK_URL LOOP_WEBHOOK_KEY
# Model selection (project-blueprint v0.4): Claude Code stays the primary agent; the Cursor CLI fallback chain is on
# when .sandcastle/.env has CURSOR_API_KEY. The fallback model ids are in .sandcastle/lib/chain.mts.
export AGENT_PRIMARY="${AGENT_PRIMARY:-claude}"
export CURSOR_FALLBACK="${CURSOR_FALLBACK:-1}"
export PROJECT="$NAME" STATE_DIR="$STATE" STATUS_FILE="$STATE/${NAME}-loop.status.json" SANDCASTLE_IMAGE="$IMAGE" LOOP_WORKERS=1
# git on the host uses the PAT from GH_TOKEN (no token in git config).
git config --local credential.helper '!f() { echo username=x-access-token; echo "password=$GH_TOKEN"; }; f'
LOG="$DIR/.sandcastle/logs/loop.log"
echo "=== start $(date -Is) ===" >>"$LOG"
setsid nohup bash -c "cd '$DIR' && exec '$DIR/.sandcastle/node_modules/.bin/tsx' .sandcastle/main.mts" >>"$LOG" 2>&1 9>&- &
echo $! >"$PIDFILE"
sleep 5
kill -0 "$(cat "$PIDFILE")" 2>/dev/null || { echo "the loop stopped at once; read $LOG" >&2; exit 1; }
echo "started: pid $(cat "$PIDFILE") log $LOG state $STATE"
