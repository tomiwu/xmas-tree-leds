"use strict";

const $ = (id) => document.getElementById(id);
const POLL_MS = 3000;
/** The page asks for the state this often while a game runs. */
const GAME_POLL_MS = 500;
/** Keep an error on the screen for this time. The next poll does not hide it at once. */
const ERROR_HOLD_MS = 6000;
let errorUntil = 0;
let pixelCount = 0;
let lastGame = "off";

const TOKEN_NAME = "choinka-token";

/** Return the request headers. The saved API token goes in the header `Authorization`. */
function authHeaders() {
  const token = localStorage.getItem(TOKEN_NAME);
  return token ? { Authorization: "Bearer " + token } : {};
}

/** Send one text command. Return the new state, or throw an Error with the reason. */
async function send(line) {
  const reply = await fetch("/api/cmd", { method: "POST", body: line, headers: authHeaders() });
  const data = await reply.json();
  if (!reply.ok) {
    throw new Error(data.error || "error " + reply.status);
  }
  return data;
}

function setStatus(text, isError) {
  const node = $("status");
  node.textContent = text;
  node.classList.toggle("error", Boolean(isError));
}

function describe(state) {
  const power = state.on ? "On" : "Off";
  const scan = state.scanning ? ", scan runs" : "";
  return power + ", effect " + state.effect + ", " + state.pixels + " pixels" + scan;
}

/** Return the text of the score. It is empty when no game runs. Breakout also shows the lives. */
function scoreText(state) {
  const names = { playing: "score ", over: "game over, score ", won: "you win, score " };
  if (!(state.game in names)) {
    return "";
  }
  const lives = state.game === "playing" && state.play === "breakout" ? ", lives " + state.lives : "";
  return names[state.game] + state.score + lives;
}

/** Return the text of the score for one game. The other game shows nothing. */
function scoreOf(state, play) {
  return state.play === play ? scoreText(state) : "";
}

/** Return the label of a start button. A finished game offers a new game. */
function startLabel(state, play, name) {
  const finished = state.play === play && (state.game === "over" || state.game === "won");
  return finished ? "Play again" : "Start " + name;
}

/** Return the command line of the Walls switch. */
function wallsLine(on) {
  return gameLine("snake", "walls " + (on ? "on" : "off"));
}

/** Return true when the saved state has the Snake walls on. */
function wallsOn(state) {
  return state.walls === "on";
}

function showGame(state) {
  $("snake-walls").checked = wallsOn(state);
  $("score-out").textContent = scoreOf(state, "snake");
  $("snake-start").textContent = startLabel(state, "snake", "Snake");
  $("breakout-out").textContent = scoreOf(state, "breakout");
  $("breakout-start").textContent = startLabel(state, "breakout", "Breakout");
}

/** Return the command line of a game. The action is `start`, `stop`, a direction or `release`. */
function gameLine(game, action) {
  return "game " + game + " " + action;
}

/** Return the paddle action of a pointer event, or null when the event needs no command. */
function holdAction(type, dir) {
  if (type === "pointerdown") {
    return dir || null;
  }
  return ["pointerup", "pointercancel", "blur"].includes(type) ? "release" : null;
}

/** Return the command of the scan button. It stops a running scan. */
function scanLine(scanning) {
  return scanning ? "scan stop" : "scan start";
}

function showScan(state) {
  const button = $("scan-toggle");
  button.textContent = state.scanning ? "Stop scan" : "Start scan";
  button.dataset.scanning = String(state.scanning);
}

function showPower(state) {
  const button = $("power");
  button.textContent = state.on ? "ON" : "OFF";
  button.classList.toggle("on", state.on);
  button.setAttribute("aria-pressed", String(state.on));
}

function effectButton(name, state) {
  const button = document.createElement("button");
  button.type = "button";
  button.textContent = name.replace(/_/g, " ");
  button.dataset.name = name;
  button.setAttribute("aria-pressed", String(name === state.effect));
  return button;
}

/** Build the effect buttons again only when the list changes. */
function showEffects(state) {
  const box = $("effects");
  const key = state.effects.join(",");
  if (box.dataset.key !== key) {
    box.dataset.key = key;
    box.replaceChildren(...state.effects.map((name) => effectButton(name, state)));
  }
  for (const button of box.children) {
    button.setAttribute("aria-pressed", String(button.dataset.name === state.effect));
  }
}

/** Do not move a control that the user holds. */
function setValue(id, value) {
  const node = $(id);
  if (document.activeElement !== node) {
    node.value = value;
  }
}

function showSliders(state) {
  setValue("brightness", state.brightness);
  setValue("speed", state.speed);
  $("brightness-out").textContent = state.brightness + " %";
  $("speed-out").textContent = state.speed + " %";
}

const REMOTE_STATES = ["off", "connecting", "connected", "offline"];

/** Return the line for the state of the remote link. An unknown value gives `offline`. */
function remoteLine(value) {
  return "Remote: " + (REMOTE_STATES.includes(value) ? value : "offline");
}

/** The number controls of the text layout: the id, the field of the state and the unit. */
const LAYOUT_NUMBERS = [
  ["scale", "scale_mm", " mm"],
  ["textx", "textx", " mm"],
  ["textz", "textz", " mm"],
  ["textdir", "textdir", "\u00b0"],
  ["textfront", "textfront", "\u00b0"],
];

/** Return the command for a control of the text layout. `read` gives the value of a control. */
function layoutLine(id, read) {
  if (id === "textx" || id === "textz") {
    return "textpos " + read("textx") + " " + read("textz");
  }
  if (id === "textspin") {
    return "textspin " + (read(id) ? "on" : "off");
  }
  return id + " " + read(id);
}

function showLayout(state) {
  setValue("textmode", state.textmode);
  setValue("textsurface", state.textsurface);
  $("textspin").checked = state.textspin;
  for (const [id, field, unit] of LAYOUT_NUMBERS) {
    setValue(id, state[field]);
    $(id + "-out").textContent = state[field] + unit;
  }
}

function showText(state) {
  setValue("text", state.text);
  showLayout(state);
}

function showSettings(state) {
  setValue("color-a", "#" + state.color_a);
  setValue("color-b", "#" + state.color_b);
  setValue("pixel-count", state.pixels);
  setValue("order", state.order);
  setValue("data", state.data_khz);
  setValue("current", state.current_ma);
  pixelCount = state.pixels;
  const word = (flag) => (flag ? "set" : "not set");
  $("remote-link").textContent = remoteLine(state.remote);
  $("remote-state").textContent = "URL " + word(state.remote_url_set) + ", key " + word(state.remote_key_set) + ".";
}

function show(state) {
  showPower(state);
  showEffects(state);
  showSliders(state);
  showText(state);
  showSettings(state);
  showGame(state);
  showScan(state);
  lastGame = state.game;
  if (Date.now() >= errorUntil) {
    setStatus(describe(state), false);
  }
  return state;
}

function fail(error) {
  setStatus(error.message, true);
  errorUntil = Date.now() + ERROR_HOLD_MS;
}

/** A command that works removes the old error at once. */
function done(state) {
  errorUntil = 0;
  return show(state);
}

/** Run a command and show the result. A failure shows the reason. */
function command(line) {
  return send(line).then(done).catch(fail);
}

function refresh() {
  return fetch("/api/state")
    .then((reply) => reply.json())
    .then(show)
    .catch(() => setStatus("No answer from the tree", true));
}

function onPower() {
  command($("power").classList.contains("on") ? "off" : "on");
}

function onScan() {
  command(scanLine($("scan-toggle").dataset.scanning === "true"));
}

function onEffect(event) {
  const name = event.target.dataset.name;
  if (name) {
    command("effect " + name);
  }
}

function onGame(game, action) {
  return () => command(gameLine(game, action));
}

function onWalls(event) {
  command(wallsLine(event.target.checked));
}

function onSnakePad(event) {
  const dir = event.target.dataset.dir;
  if (dir) {
    command("game snake " + dir);
  }
}

let held = false;
/** The paddle commands go one after the other. A release must not arrive before its hold. */
let paddleQueue = Promise.resolve();

/** Send one paddle command after the previous paddle command is done. */
function sendPaddle(action) {
  held = action !== "release";
  paddleQueue = paddleQueue.then(() => command(gameLine("breakout", action)));
}

/** Send the hold of a Breakout button, or the release of it. */
function onHold(event) {
  const action = holdAction(event.type, event.currentTarget.dataset.dir);
  if (action) {
    sendPaddle(action);
  }
}

/** The page loses the focus. Release the paddle when a button is held. */
function onBlur() {
  if (held) {
    sendPaddle(holdAction("blur"));
  }
}

/** Keep the pointer on the button. Then `pointerup` also comes when the finger leaves it. */
function onHoldStart(event) {
  event.currentTarget.setPointerCapture(event.pointerId);
  onHold(event);
}

function bindHold(button) {
  button.addEventListener("pointerdown", onHoldStart);
  button.addEventListener("pointerup", onHold);
  button.addEventListener("pointercancel", onHold);
  button.addEventListener("contextmenu", (event) => event.preventDefault());
}

/** Show one panel of a group. The others hide. The buttons of the group show the choice. */
function choose(group, name) {
  for (const button of document.querySelectorAll("[data-" + group + "-tab]")) {
    button.setAttribute("aria-pressed", String(button.dataset[group + "Tab"] === name));
  }
  for (const panel of document.querySelectorAll("[data-" + group + "-panel]")) {
    panel.hidden = panel.dataset[group + "Panel"] !== name;
  }
}

function onChoose(group) {
  return (event) => {
    const name = event.target.dataset[group + "Tab"];
    if (name) {
      choose(group, name);
    }
  };
}

function onSlider(id) {
  return () => command(id + " " + $(id).value);
}

function onColor(slot) {
  return () => command("color " + slot + " " + $("color-" + slot).value.slice(1));
}

/** Remove the characters that would split a command line. */
function oneLine(text) {
  return text.replace(/[\r\n]+/g, " ").trim();
}

function wifiLine() {
  return "wifi " + oneLine($("ssid").value) + " " + $("password").value;
}

function onSubmit(build, after) {
  return (event) => {
    event.preventDefault();
    command(build()).then((state) => state && after());
  };
}

const LAYOUT_IDS = ["textmode", "textsurface", "textspin", ...LAYOUT_NUMBERS.map((entry) => entry[0])];

function readControl(id) {
  return id === "textspin" ? $(id).checked : $(id).value;
}

function onLayout(id) {
  return () => command(layoutLine(id, readControl));
}

const TEXT_MAX_BYTES = 64;

/** Return the command for the words of the text effects. Throw an Error when the tree would refuse them. */
function textLine(value) {
  const words = oneLine(value);
  if (words === "") {
    throw new Error("The text is empty.");
  }
  if (new TextEncoder().encode(words).length > TEXT_MAX_BYTES) {
    throw new Error("The text has more than " + TEXT_MAX_BYTES + " bytes.");
  }
  return "text " + words;
}

/** Send the words. Then show them, unless a text effect already runs. */
function onText(event) {
  event.preventDefault();
  let line;
  try {
    line = textLine($("text").value);
  } catch (error) {
    fail(error);
    return;
  }
  command(line).then((state) => state && !state.effect.startsWith("text") && command("effect text"));
}

function clearPassword() {
  $("password").value = "";
}

const OTA_RESTART_MS = 15000;
const OTA_POLL_MS = 2000;

/** Send the firmware file. The tree restarts after an answer with status 200. */
async function sendFirmware(file) {
  const reply = await fetch("/api/ota", { method: "POST", body: file, headers: authHeaders() });
  const data = await reply.json();
  if (!reply.ok) {
    throw new Error(data.error || "error " + reply.status);
  }
}

/** Wait for the tree to answer again. Then load the page of the new firmware. */
function waitForTree() {
  setTimeout(function poll() {
    fetch("/api/state").then(() => location.reload()).catch(() => setTimeout(poll, OTA_POLL_MS));
  }, OTA_RESTART_MS);
}

function onFirmware(event) {
  event.preventDefault();
  const file = $("ota-file").files[0];
  $("ota-out").textContent = "Sending " + file.name + ". Do not close the page.";
  sendFirmware(file)
    .then(() => {
      $("ota-out").textContent = "Done. The tree restarts.";
      waitForTree();
    })
    .catch((error) => {
      $("ota-out").textContent = "Update failed: " + error.message;
    });
}

/** Keep the token in this browser. An empty text deletes the copy. */
function keepToken(token) {
  if (token) {
    localStorage.setItem(TOKEN_NAME, token);
  } else {
    localStorage.removeItem(TOKEN_NAME);
  }
}

/** Save the token in the tree and in this browser. An empty field deletes the token. */
async function saveToken(token) {
  const reply = await fetch("/api/token", { method: "POST", body: token, headers: authHeaders() });
  const data = await reply.json();
  if (!reply.ok) {
    throw new Error(data.error || "error " + reply.status);
  }
  keepToken(token);
}

function onToken(event) {
  event.preventDefault();
  saveToken($("token").value)
    .then(() => {
      $("token").value = "";
      $("token-out").textContent = "Saved.";
    })
    .catch((error) => {
      $("token-out").textContent = "Token failed: " + error.message;
    });
}

/** Use a token that the tree has already (for example from the build) in this browser only. */
function onUseToken() {
  keepToken($("token").value);
  $("token").value = "";
  $("token-out").textContent = "This browser uses the token.";
}

/** Send one remote setting. An empty text deletes it. */
async function postRemote(path, text) {
  const reply = await fetch(path, { method: "POST", body: text, headers: authHeaders() });
  const data = await reply.json();
  if (!reply.ok) {
    throw new Error(data.error || "error " + reply.status);
  }
}

/** Return the writes for the filled fields. An empty field keeps the old value. */
function remoteWrites(url, key) {
  return [["/api/remote-url", url], ["/api/remote-key", key]].filter(([, text]) => text);
}

/** Run the writes. The page never shows the key and does not read it back. */
function writeRemote(writes, done) {
  Promise.all(writes.map(([path, text]) => postRemote(path, text)))
    .then(() => {
      $("remote-url").value = "";
      $("remote-key").value = "";
      $("remote-out").textContent = done;
      return refresh();
    })
    .catch((error) => {
      $("remote-out").textContent = "Remote failed: " + error.message;
    });
}

function onRemote(event) {
  event.preventDefault();
  writeRemote(remoteWrites($("remote-url").value.trim(), $("remote-key").value.trim()), "Saved.");
}

function onRemoteDelete() {
  writeRemote([["/api/remote-url", ""], ["/api/remote-key", ""]], "Deleted.");
}

const MAP_FORMAT = "choinka-map";
const MAP_MAGIC = 0xd0;
const MAP_VERSION = 1;
const I16_MIN = -32768;
const I16_MAX = 32767;
const RECORD_FRAME = 8;
const POSITION_BYTES = 6;

/** Return the CRC-32 (IEEE) of the bytes. The tree uses the same CRC. */
function crc32(bytes) {
  let crc = 0xffffffff;
  for (const byte of bytes) {
    crc ^= byte;
    for (let i = 0; i < 8; i++) {
      crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1));
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

/** Return the JSON text of the map record that `GET /api/map` gives. Positions are in mm. */
function mapToJson(buffer) {
  const view = new DataView(buffer);
  const count = buffer.byteLength >= RECORD_FRAME ? view.getUint16(2, true) : -1;
  if (count < 0 || view.getUint8(0) !== MAP_MAGIC || buffer.byteLength !== RECORD_FRAME + count * POSITION_BYTES) {
    throw new Error("The tree sent a map that is not valid.");
  }
  const positions = [];
  for (let i = 0; i < count; i++) {
    const at = 4 + i * POSITION_BYTES;
    positions.push([view.getInt16(at, true), view.getInt16(at + 2, true), view.getInt16(at + 4, true)]);
  }
  return JSON.stringify({ format: MAP_FORMAT, version: MAP_VERSION, unit: "mm", pixels: count, positions });
}

/** Return the list of positions in the text of a map file. */
function readMapFile(text) {
  let file = null;
  try {
    file = JSON.parse(text);
  } catch (error) {
    throw new Error("The file is not JSON.");
  }
  if (!file || file.format !== MAP_FORMAT || file.version !== MAP_VERSION || !Array.isArray(file.positions)) {
    throw new Error("The file is not a Choinka map.");
  }
  return file.positions;
}

/** The tree stores a map for this number of pixels at most. It is `MAX_PIXELS` in `tree-core`. */
const MAP_PIXELS_MAX = 1024;

function checkPosition(position, index) {
  const good = (v) => Number.isInteger(v) && v >= I16_MIN && v <= I16_MAX;
  if (!Array.isArray(position) || position.length !== 3 || !position.every(good)) {
    throw new Error(
      "Position " + (index + 1) + " is not valid: each position is three whole numbers from -32768 to 32767."
    );
  }
}

/** Return the map record for `POST /api/map`. Throw an Error when the file is not good. */
function jsonToMap(text, pixels) {
  const positions = readMapFile(text);
  if (positions.length > MAP_PIXELS_MAX) {
    throw new Error("The file has " + positions.length + " positions. The tree stores at most " + MAP_PIXELS_MAX + ".");
  }
  if (positions.length !== pixels) {
    throw new Error(
      "The file has " + positions.length + " positions. The tree has " + pixels + " pixels. Set the pixel count to " +
        positions.length + " in Settings, Pixels, then import again. A new count deletes the saved map."
    );
  }
  positions.forEach(checkPosition);
  const bytes = new Uint8Array(RECORD_FRAME + positions.length * POSITION_BYTES);
  const view = new DataView(bytes.buffer);
  view.setUint8(0, MAP_MAGIC);
  view.setUint8(1, MAP_VERSION);
  view.setUint16(2, positions.length, true);
  positions.forEach((p, i) => p.forEach((v, k) => view.setInt16(4 + i * POSITION_BYTES + k * 2, v, true)));
  view.setUint32(bytes.length - 4, crc32(bytes.subarray(0, bytes.length - 4)), true);
  return bytes;
}

function download(name, text) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([text], { type: "application/json" }));
  link.download = name;
  link.click();
  URL.revokeObjectURL(link.href);
}

function say(id, text) {
  $(id).textContent = text;
}

/** Return the map record from the tree. An answer with an error status throws an Error. */
async function fetchMap() {
  const reply = await fetch("/api/map");
  if (!reply.ok) {
    const data = await reply.json().catch(() => ({}));
    throw new Error(data.error || "error " + reply.status);
  }
  return reply.arrayBuffer();
}

function onExportMap() {
  fetchMap()
    .then((buffer) => download("choinka-map.json", mapToJson(buffer)))
    .then(() => say("map-out", "The map is saved in a file."))
    .catch((error) => say("map-out", "Export failed: " + error.message));
}

/** The text for each error code of the tree on a map upload. */
const MAP_ERRORS = {
  Unauthorized: "The tree needs the API token. Enter it in Settings, API token.",
  WrongCount: "The file has another number of positions than the tree has pixels.",
  BadMap: "The tree refused the map. The file is damaged.",
  TooLong: "The map is too large for the tree.",
  StoreFailed: "The tree could not save the map.",
};
const NO_ANSWER = "No answer from the tree.";
const NOT_VALID_ANSWER = "The tree sent an answer that is not valid.";

/** Return the JSON of the answer. Throw a plain Error when the answer is not JSON. */
async function answerJson(reply) {
  try {
    return await reply.json();
  } catch (error) {
    throw new Error(NOT_VALID_ANSWER);
  }
}

/** Send the map record. Throw an Error with a plain reason when the tree refuses it. */
async function sendMap(bytes) {
  let reply;
  try {
    reply = await fetch("/api/map", { method: "POST", body: bytes, headers: authHeaders() });
  } catch (error) {
    throw new Error(NO_ANSWER + " Check that the phone is on the Wi-Fi of the tree.");
  }
  const data = await answerJson(reply);
  if (!reply.ok) {
    throw new Error(MAP_ERRORS[data?.error] || data?.error || "error " + reply.status);
  }
}

/** Return the pixel count of the tree now. Do not use the count of the last poll: it can be old. */
async function readPixelCount() {
  let reply;
  try {
    reply = await fetch("/api/state");
  } catch (error) {
    throw new Error(NO_ANSWER);
  }
  const state = await answerJson(reply);
  if (!reply.ok || !state || !Number.isInteger(state.pixels)) {
    throw new Error(NO_ANSWER);
  }
  return state.pixels;
}

/** Return the text of the chosen map file. Throw when the user chose the binary map. */
async function readMapText(file) {
  if (!file) {
    throw new Error("Choose a map file.");
  }
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (bytes[0] === MAP_MAGIC) {
    throw new Error("This is the binary map. Choose the JSON map file (choinka-map.json).");
  }
  return new TextDecoder().decode(bytes);
}

/** Return true when the two byte arrays are equal. */
function sameBytes(a, b) {
  const left = new Uint8Array(a);
  const right = new Uint8Array(b);
  return left.length === right.length && left.every((value, i) => value === right[i]);
}

/** Read the map back from the tree. Throw when the tree has another map. */
async function checkSavedMap(bytes) {
  let saved;
  try {
    saved = await fetchMap();
  } catch (error) {
    throw new Error("The map was sent, but the page could not read it back. Export the map to check it.");
  }
  if (!sameBytes(saved, bytes)) {
    throw new Error("The tree did not keep the map that was sent. Import the file again.");
  }
}

async function importMap(file) {
  const pixels = await readPixelCount();
  const bytes = jsonToMap(await readMapText(file), pixels);
  if (!confirm("Replace the map of the tree with the file " + file.name + "?")) {
    say("map-out", "Import cancelled. The map of the tree is not changed.");
    return;
  }
  await sendMap(bytes);
  await checkSavedMap(bytes);
  say("map-out", "The map is replaced (" + pixels + " positions).");
}

function onImportMap(event) {
  event.preventDefault();
  importMap($("map-file").files[0]).catch((error) => say("map-out", "Import failed: " + error.message));
}

/** Return a submit handler. It runs the command when the user agrees. */
function onSetting(ask, build) {
  return (event) => {
    event.preventDefault();
    if (confirm(ask())) {
      command(build());
    }
  };
}

function askPixels() {
  const count = $("pixel-count").value;
  const warning = Number(count) === pixelCount ? "" : " The saved map is deleted. Map the tree again.";
  return "Set the pixel count to " + count + "?" + warning;
}

function onForgetMap() {
  if (confirm("Delete the map? The tree uses the computed spiral.")) {
    command("forget map");
  }
}

function onForgetWifi() {
  if (!confirm("Forget the Wi-Fi? The tree restarts and makes the hotspot Choinka.")) {
    return;
  }
  // `command` gives no state when the tree refuses the command.
  command("forget wifi").then((state) => state && say("map-out", "The tree restarts. Join the Wi-Fi Choinka. Open the page at 192.168.4.1"));
}

function bind() {
  $("power").addEventListener("click", onPower);
  $("effects").addEventListener("click", onEffect);
  $("scan-toggle").addEventListener("click", onScan);
  $("tabs").addEventListener("click", onChoose("page"));
  $("games").addEventListener("click", onChoose("game"));
  $("snake-start").addEventListener("click", onGame("snake", "start"));
  $("snake-stop").addEventListener("click", onGame("snake", "stop"));
  $("breakout-start").addEventListener("click", onGame("breakout", "start"));
  $("breakout-stop").addEventListener("click", onGame("breakout", "stop"));
  document.querySelectorAll("#breakout-pad button").forEach(bindHold);
  window.addEventListener("blur", onBlur);
  $("snake-pad").addEventListener("click", onSnakePad);
  $("snake-walls").addEventListener("change", onWalls);
  for (const id of ["brightness", "speed"]) {
    $(id).addEventListener("change", onSlider(id));
  }
  for (const slot of ["a", "b"]) {
    $("color-" + slot).addEventListener("change", onColor(slot));
  }
  $("text-form").addEventListener("submit", onText);
  for (const id of LAYOUT_IDS) {
    $(id).addEventListener("change", onLayout(id));
  }
  $("wifi-form").addEventListener("submit", onSubmit(wifiLine, clearPassword));
  $("pixels-form").addEventListener("submit", onSetting(askPixels, () => "pixels " + $("pixel-count").value));
  for (const name of ["order", "data", "current"]) {
    const ask = () => "Set " + name + " to " + $(name).value + "?";
    $(name + "-form").addEventListener("submit", onSetting(ask, () => name + " " + $(name).value));
  }
  $("export-map").addEventListener("click", onExportMap);
  $("import-form").addEventListener("submit", onImportMap);
  $("forget-map").addEventListener("click", onForgetMap);
  $("forget-wifi").addEventListener("click", onForgetWifi);
  $("ota-form").addEventListener("submit", onFirmware);
  $("token-form").addEventListener("submit", onToken);
  $("token-use").addEventListener("click", onUseToken);
  $("remote-form").addEventListener("submit", onRemote);
  $("remote-delete").addEventListener("click", onRemoteDelete);
}

/** Ask for the state again. A running game needs a fast poll for the score. */
function schedule() {
  const wait = lastGame === "playing" ? GAME_POLL_MS : POLL_MS;
  setTimeout(() => refresh().then(schedule), wait);
}

function start() {
  bind();
  refresh().then(schedule);
}

start();
