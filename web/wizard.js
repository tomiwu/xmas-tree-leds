import init, { Wizard, Preview } from "/pkg/tree_web.js";
import { readVideo, startLive, countFound } from "/mapping.js";

const SLOT_MS = 120;
const STEPS = ["setup", "scan", "compute", "result", "done"];
const TURNS = ["", "a quarter turn", "a half turn", "three quarters of a turn"];
const $ = (id) => document.getElementById(id);
let wizard = null;
let pixels = 500;
let points = null;
let preview = null;
let drawing = false;
let live = null;

function say(text, isError = false) {
  $("status").textContent = text;
  $("status").classList.toggle("error", isError);
}

/** Run `work`. Show the error text when it fails. */
async function guard(work) {
  try {
    await work();
  } catch (error) {
    say(error.message ?? String(error), true);
  }
}

function listViews() {
  const rows = [];
  for (let i = 0; i < 4; i++) {
    const found = wizard.found(i);
    const text = found < 0 ? "View " + (i + 1) + ": not scanned" : "View " + (i + 1) + ": " + found + " of " + pixels + " pixels";
    rows.push('<p><span>' + text + '</span><button type="button" data-view="' + i + '">' + (found < 0 ? "Scan" : "Retake") + "</button></p>");
  }
  $("list").innerHTML = rows.join("");
}

function showScan() {
  const view = wizard.view();
  $("scan-title").textContent = "2. Scan view " + (view + 1) + " of 4";
  $("top").style.setProperty("--angle", "-" + wizard.angle() + "deg");
  $("where").textContent = view === 0
    ? "Stand in front of the tree. The tree must fill most of the picture."
    : "Walk around the tree to your right. Stop at " + TURNS[view] + " from view 1. Keep the same distance.";
  $("skip").hidden = wizard.taken() < 2;
  $("use").hidden = true;
  $("again").hidden = true;
  $("video").value = "";
  $("progress").value = 0;
  $("found").textContent = "0";
  points = null;
  stopLive();
}

/** Show only the section of the current step. */
function render() {
  const step = wizard.step();
  STEPS.forEach((name) => { $(name).hidden = name !== step; });
  document.querySelectorAll("#steps li").forEach((li, i) => li.classList.toggle("on", i <= STEPS.indexOf(step)));
  if (step === "scan") showScan();
  if (step === "compute") listViews();
  if (step === "result") showResult();
}

function showResult() {
  const [seen, filled, error, total] = wizard.report();
  $("quality").textContent = "Pixels seen: " + seen + " of " + total + ". Pixels filled in: " + filled +
    ". Mean error of the wire steps: " + Math.round(error) + " mm.";
  preview?.free();
  preview = new Preview(wizard.map_bytes(), total);
  preview.run("on");
  preview.run("effect rainbow_height");
  resize();
  if (!drawing) {
    drawing = true;
    requestAnimationFrame(draw);
  }
}

function resize() {
  const canvas = $("view");
  const ratio = window.devicePixelRatio || 1;
  canvas.width = Math.round(canvas.clientWidth * ratio);
  canvas.height = Math.round(canvas.clientHeight * ratio);
}

function draw(now) {
  const canvas = $("view");
  const ctx = canvas.getContext("2d");
  preview.tick(now);
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  const dots = preview.dots(canvas.width, canvas.height);
  for (let i = 0; i < dots.length; i += 6) {
    ctx.fillStyle = "rgb(" + dots[i + 3] + "," + dots[i + 4] + "," + dots[i + 5] + ")";
    ctx.beginPath();
    ctx.arc(dots[i], dots[i + 1], dots[i + 2] / 2, 0, 2 * Math.PI);
    ctx.fill();
  }
  drawing = wizard.step() === "result";
  if (drawing) requestAnimationFrame(draw);
}

/** Return the request headers. The control page keeps the API token in `localStorage`. */
function authHeaders() {
  const token = localStorage.getItem("choinka-token");
  return token ? { Authorization: "Bearer " + token } : {};
}

async function post(path, body, what) {
  const reply = await fetch(path, { method: "POST", body, headers: authHeaders() });
  if (!reply.ok) throw new Error(what + " failed (error " + reply.status + ").");
}

async function startScan() {
  const delay = Math.max(0, Number($("delay").value) || 0) * 1000;
  say(delay > 0 ? "The scan starts in " + delay / 1000 + " s. Open the camera and record." : "The scan runs.");
  await new Promise((resolve) => setTimeout(resolve, delay));
  await post("/api/cmd", "scan start " + SLOT_MS, "The scan command");
  say("The scan runs. Stop the video after the second flash.");
}

async function readFile(event) {
  const file = event.target.files[0];
  if (!file) return;
  say("Reading the video...");
  showPoints(await readVideo(file, { pixels, slotMs: SLOT_MS }, (part) => { $("progress").value = part; }, $("frame")));
}

function showPoints(read) {
  points = read;
  const found = countFound(points);
  $("found").textContent = found + " of " + pixels;
  $("use").hidden = false;
  $("again").hidden = false;
  say(found + " of " + pixels + " pixels found. Use this view or retake it.");
}

/** Stop the live camera without a result. */
function stopLive() {
  if (!live) return;
  live.stop().catch(() => {});
  live = null;
  $("live").textContent = "Use the live camera";
}

async function toggleLive() {
  if (live) {
    const running = live;
    live = null;
    $("live").textContent = "Use the live camera";
    showPoints(await running.stop());
    return;
  }
  live = await startLive({ pixels, slotMs: SLOT_MS }, (_part, frames) => say("Reading the camera: " + frames + " frames."), $("frame"));
  $("live").textContent = "Stop and read";
}

function useView() {
  const canvas = $("frame");
  wizard.add_view(Float32Array.from(points), canvas.width, canvas.height);
  say("View stored.");
  render();
}

async function save() {
  await post("/api/map", wizard.map_bytes(), "The save");
  wizard.saved();
  say("Saved.");
  render();
}

function onClick(id, work) {
  $(id).addEventListener("click", () => guard(async () => { await work(); }));
}

function bind() {
  onClick("plan", () => { wizard.set_plan(Number($("height").value), Number($("distance").value)); say("Set up the first view."); render(); });
  onClick("start", startScan);
  onClick("use", useView);
  onClick("live", toggleLive);
  $("live").hidden = !(window.isSecureContext && navigator.mediaDevices);
  onClick("again", () => { say("Scan the view again."); render(); });
  onClick("skip", () => { wizard.skip(); render(); });
  onClick("calc", () => { wizard.compute(); say("The map is ready."); render(); });
  onClick("save", save);
  onClick("discard", () => { wizard.discard(); say("The map is thrown away."); render(); });
  onClick("restart", () => { wizard.discard(); render(); });
  $("video").addEventListener("change", (event) => guard(() => readFile(event)));
  $("list").addEventListener("click", (event) => {
    const view = event.target.dataset?.view;
    if (view !== undefined) { wizard.retake(Number(view)); render(); }
  });
  $("view").addEventListener("pointermove", (event) => {
    if (event.buttons) preview.drag(event.movementX, event.movementY);
  });
  $("view").addEventListener("wheel", (event) => {
    event.preventDefault();
    preview.zoom(Math.exp(-event.deltaY / 500));
  }, { passive: false });
}

async function start() {
  await init();
  const reply = await fetch("/api/state");
  pixels = (await reply.json()).pixels;
  wizard = new Wizard();
  bind();
  say("Enter the size of the tree.");
  render();
}

start().catch((error) => say("Mapping error: " + error.message, true));
