#!/usr/bin/env bash
# Start the Sandcastle loop of xmas-tree-leds one time. Safe to call many times at the same moment.
# Fixed paths (the loop-health routine reads them):
#   pid    /tmp/xmas-tree-leds-loop.pid
#   status /tmp/xmas-tree-leds-loop.status.json (state, lastOutputAt)
#   log    <repo>/.sandcastle/logs/loop.log (appended; agent logs are in the same folder)
# Image: localhost/sandcastle:xmas-tree-leds in an own podman store (other projects cannot break it,
# and this script never touches their images). It never runs podman reset or system repair.
#
# Secrets (folder /workspace/xmas-tree-leds-secrets, mode 700, never in git):
#   gh-pat             fine-grained PAT; written to GH_TOKEN for the host and the containers
#   loop-webhook-url   LOOP_WEBHOOK_URL, orchestrator process only
#   loop-webhook-key   LOOP_WEBHOOK_KEY, orchestrator process only
set -euo pipefail
NAME=xmas-tree-leds
DIR="$(cd "$(dirname "$0")/.." && pwd)"
SECRETS="${SECRETS:-/workspace/${NAME}-secrets}"
IMAGE="${SANDCASTLE_IMAGE:-localhost/sandcastle:${NAME}}"
exec 9>"/tmp/${NAME}-loop.lock"
flock -n 9 || { echo "locked: another start is in progress"; exit 0; }
PIDFILE="/tmp/${NAME}-loop.pid"
if [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
  echo "running: pid $(cat "$PIDFILE")"; exit 0
fi
if pgrep -f "${DIR}/.sandcastle/node_modules/.bin/tsx .sandcastle/main.mts" >/dev/null; then
  echo "running: a loop process exists without a pid file"; exit 0
fi

# Own podman store and runtime dir. A wrapper on PATH adds them to every podman call of this loop.
PODMAN_STORE="${PODMAN_STORE:-/workspace/${NAME}-podman}"
mkdir -p "$PODMAN_STORE/graph" "$PODMAN_STORE/bin"
cat > "$PODMAN_STORE/bin/podman" <<WRAP
#!/usr/bin/env bash
# ${NAME} only: own podman store (written by scripts/start-loop.sh).
export XDG_RUNTIME_DIR=/tmp/${NAME}-podman/xdg
mkdir -p "\$XDG_RUNTIME_DIR/libpod/tmp" && chmod 700 "\$XDG_RUNTIME_DIR"
case "\$1" in
  run|create)
    exec /usr/bin/podman --cgroup-manager=cgroupfs --root "$PODMAN_STORE/graph" --runroot /tmp/${NAME}-podman/run --tmpdir /tmp/${NAME}-podman/tmp "\$1" --tmpfs /tmp:rw,mode=1777 "\${@:2}"
    ;;
  *)
    exec /usr/bin/podman --cgroup-manager=cgroupfs --root "$PODMAN_STORE/graph" --runroot /tmp/${NAME}-podman/run --tmpdir /tmp/${NAME}-podman/tmp "\$@"
    ;;
esac
WRAP
chmod 755 "$PODMAN_STORE/bin/podman"
export PATH="$PODMAN_STORE/bin:$PATH"

cd "$DIR"
mkdir -p .sandcastle/logs
image_runnable() {
  podman image inspect "$IMAGE" >/dev/null 2>&1 &&
    podman run --rm --entrypoint sh "$IMAGE" -c "command -v claude && command -v cargo-llvm-cov && command -v wasm-bindgen && command -v cargo-crap" >/dev/null 2>&1
}
if ! image_runnable; then
  free_gb=$(df -BG --output=avail "$DIR" | tail -1 | tr -dc '0-9')
  [ "${free_gb:-0}" -ge 8 ] || { echo "image build needed: $IMAGE and only ${free_gb} GB free" >&2; exit 1; }
  echo "image missing or not runnable: build $IMAGE in our store only (${free_gb} GB free)"
  podman build -t "$IMAGE" -f .sandcastle/Containerfile .sandcastle >> .sandcastle/logs/image-build.log 2>&1 \
    || { echo "image build failed: see .sandcastle/logs/image-build.log" >&2; exit 1; }
  image_runnable || { echo "image still not runnable after build: $IMAGE" >&2; exit 1; }
fi

[ -x .sandcastle/node_modules/.bin/tsx ] || (cd .sandcastle && npm install --no-audit --no-fund >/dev/null)
unset GH_TOKEN  # the box GH_TOKEN is not valid for this repo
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
export PROJECT="$NAME" STATUS_FILE="/tmp/${NAME}-loop.status.json" SANDCASTLE_IMAGE="$IMAGE"
# git on the host uses the PAT from GH_TOKEN (no token in git config).
git config --local credential.helper '!f() { echo username=x-access-token; echo "password=$GH_TOKEN"; }; f'
LOG="$DIR/.sandcastle/logs/loop.log"
echo "=== start $(date -Is) ===" >>"$LOG"
setsid nohup bash -c "cd '$DIR' && exec '$DIR/.sandcastle/node_modules/.bin/tsx' .sandcastle/main.mts" >>"$LOG" 2>&1 9>&- &
echo $! >"$PIDFILE"
sleep 5
kill -0 "$(cat "$PIDFILE")" 2>/dev/null || { echo "the loop stopped at once; read $LOG" >&2; exit 1; }
echo "started: pid $(cat "$PIDFILE") log $LOG"
