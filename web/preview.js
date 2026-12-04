import init, { Preview } from "/pkg/tree_web.js";

const POLL_MS = 3000;
const PINCH_MIN_PX = 1;
const canvas = document.getElementById("view");
const ctx = canvas.getContext("2d");
const status = document.getElementById("status");
const pointers = new Map();
let preview = null;
let clockOffset = 0;
let pinchDistance = 0;

/** Return the saved positions, or an empty array when the tree has no map. */
async function loadMap() {
  const reply = await fetch("/api/map");
  return reply.ok ? new Uint8Array(await reply.arrayBuffer()) : new Uint8Array(0);
}

async function loadState() {
  const reply = await fetch("/api/state");
  if (!reply.ok) {
    throw new Error("state error " + reply.status);
  }
  return reply.json();
}

/** Copy the state of the real tree to the preview. */
function applyState(state) {
  const lines = [
    "effect " + state.effect,
    "brightness " + state.brightness,
    "speed " + state.speed,
    "color a " + state.color_a,
    "color b " + state.color_b,
    state.on ? "on" : "off",
  ];
  lines.forEach((line) => preview.run(line));
  clockOffset = state.time_ms - performance.now();
  status.textContent = (state.on ? "On" : "Off") + ", effect " + state.effect +
    ", time " + Math.round(state.time_ms / 1000) + " s";
}

async function poll() {
  try {
    applyState(await loadState());
  } catch (error) {
    status.textContent = error.message;
  }
}

function resize() {
  const ratio = window.devicePixelRatio || 1;
  canvas.width = Math.round(canvas.clientWidth * ratio);
  canvas.height = Math.round(canvas.clientHeight * ratio);
}

function draw() {
  preview.tick(performance.now() + clockOffset);
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  const dots = preview.dots(canvas.width, canvas.height);
  for (let i = 0; i < dots.length; i += 6) {
    const lit = dots[i + 3] + dots[i + 4] + dots[i + 5] > 0;
    ctx.fillStyle = lit
      ? "rgb(" + dots[i + 3] + "," + dots[i + 4] + "," + dots[i + 5] + ")"
      : "#1c2230";
    ctx.beginPath();
    ctx.arc(dots[i], dots[i + 1], dots[i + 2] / 2, 0, 2 * Math.PI);
    ctx.fill();
  }
  requestAnimationFrame(draw);
}

function spread() {
  const [a, b] = [...pointers.values()];
  return Math.hypot(a.x - b.x, a.y - b.y);
}

function onMove(event) {
  const last = pointers.get(event.pointerId);
  if (!last) {
    return;
  }
  const ratio = canvas.width / canvas.clientWidth;
  pointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
  if (pointers.size === 1) {
    preview.drag((event.clientX - last.x) * ratio, (event.clientY - last.y) * ratio);
  } else if (pointers.size === 2 && pinchDistance > PINCH_MIN_PX) {
    const now = spread();
    preview.zoom(now / pinchDistance);
    pinchDistance = now;
  }
}

function onDown(event) {
  canvas.setPointerCapture(event.pointerId);
  pointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
  pinchDistance = pointers.size === 2 ? spread() : 0;
}

function onUp(event) {
  pointers.delete(event.pointerId);
  pinchDistance = 0;
}

async function start() {
  await init();
  const state = await loadState();
  preview = new Preview(await loadMap(), state.pixels);
  applyState(state);
  resize();
  window.addEventListener("resize", resize);
  canvas.addEventListener("pointerdown", onDown);
  canvas.addEventListener("pointermove", onMove);
  canvas.addEventListener("pointerup", onUp);
  canvas.addEventListener("pointercancel", onUp);
  canvas.addEventListener("wheel", (event) => {
    event.preventDefault();
    preview.zoom(Math.exp(-event.deltaY / 500));
  }, { passive: false });
  setInterval(poll, POLL_MS);
  draw();
}

start().catch((error) => {
  status.textContent = "Preview error: " + error.message;
});
