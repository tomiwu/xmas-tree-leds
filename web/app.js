"use strict";

const $ = (id) => document.getElementById(id);
const POLL_MS = 3000;
/** Keep an error on the screen for this time. The next poll does not hide it at once. */
const ERROR_HOLD_MS = 6000;
let errorUntil = 0;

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

function showSettings(state) {
  setValue("color-a", "#" + state.color_a);
  setValue("color-b", "#" + state.color_b);
  setValue("pixel-count", state.pixels);
}

function show(state) {
  showPower(state);
  showEffects(state);
  showSliders(state);
  showSettings(state);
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

function onEffect(event) {
  const name = event.target.dataset.name;
  if (name) {
    command("effect " + name);
  }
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

function clearPassword() {
  $("password").value = "";
}

function noop() {}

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

function bind() {
  $("power").addEventListener("click", onPower);
  $("effects").addEventListener("click", onEffect);
  for (const id of ["brightness", "speed"]) {
    $(id).addEventListener("change", onSlider(id));
  }
  for (const slot of ["a", "b"]) {
    $("color-" + slot).addEventListener("change", onColor(slot));
  }
  $("wifi-form").addEventListener("submit", onSubmit(wifiLine, clearPassword));
  $("pixels-form").addEventListener("submit", onSubmit(() => "pixels " + $("pixel-count").value, noop));
  $("order-form").addEventListener("submit", onSubmit(() => "order " + $("order").value, noop));
  $("ota-form").addEventListener("submit", onFirmware);
  $("token-form").addEventListener("submit", onToken);
  $("token-use").addEventListener("click", onUseToken);
}

function start() {
  bind();
  refresh();
  setInterval(refresh, POLL_MS);
}

start();
