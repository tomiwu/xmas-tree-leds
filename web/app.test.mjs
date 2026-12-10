// Tests for the map file functions of `app.js`. Run: node --test web/app.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";

// A stand-in for any object of the browser. All calls and reads give it back.
const stub = new Proxy(function () {}, { get: () => stub, apply: () => stub, set: () => true });
const page = {
  document: { getElementById: () => stub, createElement: () => stub, querySelectorAll: () => [] },
  fetch: () => stub,
  setInterval: () => 0,
  setTimeout: () => 0,
  localStorage: { getItem: () => null },
  window: stub,
  TextEncoder,
};
vm.createContext(page);
vm.runInContext(readFileSync(new URL("./app.js", import.meta.url), "utf8"), page);
const { crc32, mapToJson, jsonToMap, fetchMap, scoreText, scanLine, gameLine, wallsLine, wallsOn, holdAction, sendPaddle, remoteWrites, remoteLine, textLine, layoutLine } = page;

/** The record that `encode_positions` of `tree-core` gives for these positions. Same bytes as in `map.rs`. */
const RECORD_HEX = "d00102000100feff03002c0170fef401f98cd6ec";
const POSITIONS = [[1, -2, 3], [300, -400, 500]];

const bytesOf = (hex) => Uint8Array.from(Buffer.from(hex, "hex"));
const fileOf = (fields) => JSON.stringify({ format: "choinka-map", version: 1, positions: POSITIONS, ...fields });

test("crc32 gives the standard check value", () => {
  assert.equal(crc32(new TextEncoder().encode("123456789")), 0xcbf43926);
});

test("export gives the positions of the record from the tree", () => {
  const file = JSON.parse(mapToJson(bytesOf(RECORD_HEX).buffer));
  assert.deepEqual(file.positions, POSITIONS);
  assert.deepEqual([file.format, file.version, file.pixels], ["choinka-map", 1, 2]);
});

test("import gives the record that the tree accepts", () => {
  assert.equal(Buffer.from(jsonToMap(fileOf({}), 2)).toString("hex"), RECORD_HEX);
});

test("export then import is a round trip", () => {
  const positions = Array.from({ length: 300 }, (_, i) => [i - 150, 1000 - i * 7, 32767 - i]);
  const record = jsonToMap(fileOf({ positions }), 300);
  assert.deepEqual(JSON.parse(mapToJson(record.buffer)).positions, positions);
});

test("import refuses a bad file", () => {
  const cases = [
    ["not json {", /not JSON/],
    ["null", /not a Choinka map/],
    [fileOf({ format: "other" }), /not a Choinka map/],
    [fileOf({ version: 2 }), /not a Choinka map/],
    [fileOf({ positions: "none" }), /not a Choinka map/],
    [fileOf({ positions: [[1, 2, 3]] }), /has 1 positions. The tree has 2 pixels/],
    [fileOf({ positions: [[1, 2, 3], [1, 2]] }), /Position 2 is not valid/],
    [fileOf({ positions: [[1, 2, 3], [1, 2.5, 3]] }), /Position 2 is not valid/],
    [fileOf({ positions: [[1, 2, 3], [1, 2, 32768]] }), /Position 2 is not valid/],
    [fileOf({ positions: [[1, 2, 3], "x"] }), /Position 2 is not valid/],
  ];
  for (const [text, message] of cases) {
    assert.throws(() => jsonToMap(text, 2), message, text);
  }
});

test("import refuses a file with more positions than the tree can store", () => {
  const positions = Array.from({ length: 1025 }, () => [1, 2, 3]);
  assert.throws(() => jsonToMap(fileOf({ positions }), 1025), /has 1025 positions. The tree stores at most 1024/);
  assert.throws(() => jsonToMap(fileOf({ positions }), 750), /stores at most 1024/);
});

test("import accepts a file with 1024 positions", () => {
  const positions = Array.from({ length: 1024 }, () => [1, 2, 3]);
  assert.equal(jsonToMap(fileOf({ positions }), 1024).length, 6152);
});

test("export refuses a record that is not valid", () => {
  const cases = [new ArrayBuffer(0), new ArrayBuffer(8), bytesOf(RECORD_HEX.slice(0, -2)).buffer, bytesOf("ff" + RECORD_HEX.slice(2)).buffer];
  for (const buffer of cases) {
    assert.throws(() => mapToJson(buffer), /not valid/);
  }
});

test("export reports the error of the tree", async () => {
  page.fetch = async () => ({ ok: false, status: 500, json: async () => ({ error: "buffer full" }) });
  await assert.rejects(fetchMap(), /buffer full/);
  page.fetch = async () => ({ ok: false, status: 404, json: async () => Promise.reject(new Error("no JSON")) });
  await assert.rejects(fetchMap(), /error 404/);
  const buffer = bytesOf(RECORD_HEX).buffer;
  page.fetch = async () => ({ ok: true, arrayBuffer: async () => buffer });
  assert.equal(await fetchMap(), buffer);
});

test("the score text names the game state", () => {
  assert.equal(scoreText({ game: "playing", score: 4 }), "score 4");
  assert.equal(scoreText({ game: "over", score: 7 }), "game over, score 7");
  assert.equal(scoreText({ game: "off", score: 0 }), "");
});

test("the score text shows the score and the lives of Breakout", () => {
  const state = (game, score, lives) => ({ play: "breakout", game, score, lives });
  assert.equal(scoreText(state("playing", 4, 2)), "score 4, lives 2");
  assert.equal(scoreText(state("over", 9, 0)), "game over, score 9");
  assert.equal(scoreText(state("won", 4, 1)), "you win, score 4");
  assert.equal(scoreText(state("off", 0, 0)), "");
});

test("the score text of Snake has no lives", () => {
  assert.equal(scoreText({ play: "snake", game: "playing", score: 3, lives: 0 }), "score 3");
});

test("the game buttons send the commands of Breakout and Snake", () => {
  assert.equal(gameLine("breakout", "start"), "game breakout start");
  assert.equal(gameLine("breakout", "stop"), "game breakout stop");
  assert.equal(gameLine("breakout", "left"), "game breakout left");
  assert.equal(gameLine("breakout", "right"), "game breakout right");
  assert.equal(gameLine("breakout", "release"), "game breakout release");
  assert.equal(gameLine("snake", "start"), "game snake start");
});

test("a press holds the paddle and the other events release it", () => {
  assert.equal(holdAction("pointerdown", "left"), "left");
  assert.equal(holdAction("pointerdown", "right"), "right");
  for (const type of ["pointerup", "pointercancel", "blur"]) {
    assert.equal(holdAction(type, "left"), "release", type);
  }
  assert.equal(holdAction("pointerdown", undefined), null);
  assert.equal(holdAction("pointermove", "left"), null);
});

test("a release goes to the tree only after the hold is done", async () => {
  const sent = [];
  const replies = [];
  page.fetch = (url, init) => {
    sent.push(init.body);
    return new Promise((resolve) => replies.push(resolve));
  };
  const reply = { ok: true, json: async () => ({ game: "playing", play: "breakout", score: 0, lives: 3 }) };
  sendPaddle("left");
  sendPaddle("release");
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(sent, ["game breakout left"]);
  replies[0](reply);
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(sent, ["game breakout left", "game breakout release"]);
  replies[1](reply);
  page.fetch = () => stub;
});

test("the scan button starts a scan, or stops a scan that runs", () => {
  assert.equal(scanLine(false), "scan start");
  assert.equal(scanLine(true), "scan stop");
});

test("the Walls switch sends the walls command", () => {
  assert.equal(wallsLine(true), "game snake walls on");
  assert.equal(wallsLine(false), "game snake walls off");
});

test("the Walls switch reads the saved state", () => {
  assert.equal(wallsOn({ walls: "on" }), true);
  assert.equal(wallsOn({ walls: "off" }), false);
  assert.equal(wallsOn({}), false);
});

test("remote writes keep only the filled fields", () => {
  const writes = (url, key) => JSON.stringify(remoteWrites(url, key));
  assert.equal(writes("wss://a.test", ""), '[["/api/remote-url","wss://a.test"]]');
  assert.equal(writes("", "ab"), '[["/api/remote-key","ab"]]');
  assert.equal(writes("", ""), "[]");
});

test("the remote line shows each of the four states", () => {
  for (const value of ["off", "connecting", "connected", "offline"]) {
    assert.equal(remoteLine(value), "Remote: " + value);
  }
});

test("an unknown or missing remote value shows offline", () => {
  assert.equal(remoteLine("broken"), "Remote: offline");
  assert.equal(remoteLine(undefined), "Remote: offline");
});

// ---------------------------------------------------------------------------
// Map import on the page (issues 122 and 123). The tests use a small page
// stand-in with elements, a confirm dialog and a fake tree.

const SCAN2_JSON = fileOf({ positions: Array.from({ length: 800 }, (_, i) => [i - 400, 0, i]) });

/** A fake tree. `pixels` is its count, `routes` can replace the answer of one request. */
function fakeTree(pixels, routes = {}) {
  const tree = { pixels, map: null, posts: 0 };
  tree.fetch = async (path, options = {}) => {
    const method = options.method || "GET";
    const key = method + " " + path;
    if (routes[key]) return routes[key](options);
    if (key === "GET /api/state") return jsonReply(200, { pixels: tree.pixels });
    if (key === "POST /api/map") {
      tree.posts += 1;
      tree.map = new Uint8Array(options.body);
      return jsonReply(200, { ok: true });
    }
    if (key === "GET /api/map") return { ok: true, status: 200, arrayBuffer: async () => tree.map.buffer.slice(0) };
    return jsonReply(404, { error: "not found" });
  };
  return tree;
}

function jsonReply(status, data) {
  return { ok: status < 400, status, json: async () => data };
}

function textReply(status, text) {
  return {
    ok: status < 400,
    status,
    json: async () => JSON.parse(text),
  };
}

/** Load a new copy of the page. `answer` is the answer of the confirm dialog. */
function loadPage(tree, answer = true) {
  const nodes = {};
  const node = (id) => (nodes[id] ||= { textContent: "", value: "", dataset: {}, classList: { toggle() {} }, setAttribute() {}, addEventListener() {} });
  const confirms = [];
  const context = {
    document: { getElementById: node, createElement: () => stub, querySelectorAll: () => [] },
    fetch: (...args) => tree.fetch(...args),
    setInterval: () => 0,
    setTimeout: () => 0,
    localStorage: { getItem: () => null },
    window: stub,
    TextDecoder,
    confirm: (text) => {
      confirms.push(text);
      return answer;
    },
  };
  vm.createContext(context);
  vm.runInContext(readFileSync(new URL("./app.js", import.meta.url), "utf8"), context);
  return { context, confirms, out: () => node("map-out").textContent };
}

const mapFile = (text, name = "choinka-map.json") => ({
  name,
  arrayBuffer: async () => new TextEncoder().encode(text).buffer,
});

/** Import a file and give the result line of the page. */
async function importOn(loaded, file) {
  await loaded.context.importMap(file);
  return loaded.out();
}

/** Import a file. Show the error in the result line, as `onImportMap` does. Return the result line. */
async function failed(loaded, file) {
  try {
    await loaded.context.importMap(file);
  } catch (error) {
    loaded.context.say("map-out", "Import failed: " + error.message);
  }
  return loaded.out();
}

test("import uses the pixel count of the tree now, not the old count of the page", async () => {
  const tree = fakeTree(800);
  const loaded = loadPage(tree);
  vm.runInContext("pixelCount = 750", loaded.context);
  assert.equal(await importOn(loaded, mapFile(SCAN2_JSON)), "The map is replaced (800 positions).");
  assert.equal(tree.posts, 1);
});

test("import works when the page has no state yet", async () => {
  const tree = fakeTree(800);
  const loaded = loadPage(tree);
  vm.runInContext("pixelCount = 0", loaded.context);
  assert.equal(await importOn(loaded, mapFile(SCAN2_JSON)), "The map is replaced (800 positions).");
  assert.equal(tree.posts, 1);
});

test("import stops when the tree does not answer the state request", async () => {
  const tree = fakeTree(800, { "GET /api/state": () => Promise.reject(new TypeError("Failed to fetch")) });
  const loaded = loadPage(tree);
  assert.equal(await failed(loaded, mapFile(SCAN2_JSON)), "Import failed: No answer from the tree.");
  assert.equal(tree.posts, 0);
});

test("a file with another count tells the user to set the pixel count first", async () => {
  const tree = fakeTree(750);
  const loaded = loadPage(tree);
  assert.equal(
    await failed(loaded, mapFile(SCAN2_JSON)),
    "Import failed: The file has 800 positions. The tree has 750 pixels. Set the pixel count to 800 in Settings, Pixels, then import again. A new count deletes the saved map."
  );
  assert.equal(tree.posts, 0);
});

test("cancel in the confirm dialog shows that the map is not changed", async () => {
  const tree = fakeTree(800);
  const loaded = loadPage(tree, false);
  assert.equal(await importOn(loaded, mapFile(SCAN2_JSON)), "Import cancelled. The map of the tree is not changed.");
  assert.equal(tree.posts, 0);
  assert.equal(loaded.confirms.length, 1);
});

test("a 401 on the upload asks for the API token", async () => {
  const tree = fakeTree(800, { "POST /api/map": () => jsonReply(401, { error: "Unauthorized" }) });
  const loaded = loadPage(tree);
  assert.equal(await failed(loaded, mapFile(SCAN2_JSON)), "Import failed: The tree needs the API token. Enter it in Settings, API token.");
});

test("a network error on the upload says to check the Wi-Fi of the tree", async () => {
  const tree = fakeTree(800, { "POST /api/map": () => Promise.reject(new TypeError("Failed to fetch")) });
  const loaded = loadPage(tree);
  assert.equal(
    await failed(loaded, mapFile(SCAN2_JSON)),
    "Import failed: No answer from the tree. Check that the phone is on the Wi-Fi of the tree."
  );
});

test("an answer that is not JSON gives a plain message", async () => {
  const tree = fakeTree(800, { "POST /api/map": () => textReply(200, "<html>portal</html>") });
  const loaded = loadPage(tree);
  assert.equal(await failed(loaded, mapFile(SCAN2_JSON)), "Import failed: The tree sent an answer that is not valid.");
});

test("the binary map file tells the user to choose the JSON file", async () => {
  const tree = fakeTree(2);
  const loaded = loadPage(tree);
  const binary = { name: "choinka-map.bin", arrayBuffer: async () => bytesOf(RECORD_HEX).buffer };
  assert.equal(await failed(loaded, binary), "Import failed: This is the binary map. Choose the JSON map file (choinka-map.json).");
  assert.equal(tree.posts, 0);
});

test("a bad position gives the reason", async () => {
  const loaded = loadPage(fakeTree(2));
  const bad = fileOf({ positions: [[1, -2, 3], [1, 2.5, 3]] });
  assert.equal(
    await failed(loaded, mapFile(bad)),
    "Import failed: Position 2 is not valid: each position is three whole numbers from -32768 to 32767."
  );
});

for (const [code, status, text] of [
  ["WrongCount", 400, "The file has another number of positions than the tree has pixels."],
  ["BadMap", 400, "The tree refused the map. The file is damaged."],
  ["TooLong", 413, "The map is too large for the tree."],
  ["StoreFailed", 500, "The tree could not save the map."],
]) {
  test("the tree error " + code + " gives a plain message", async () => {
    const tree = fakeTree(800, { "POST /api/map": () => jsonReply(status, { error: code }) });
    const loaded = loadPage(tree);
    assert.equal(await failed(loaded, mapFile(SCAN2_JSON)), "Import failed: " + text);
  });
}

test("the page does not say replaced when the tree has another map after the upload", async () => {
  const other = bytesOf("d0010200090009000900" + "00000000");
  const tree = fakeTree(800, { "GET /api/map": () => ({ ok: true, status: 200, arrayBuffer: async () => other.buffer }) });
  const loaded = loadPage(tree);
  const result = await failed(loaded, mapFile(SCAN2_JSON));
  assert.doesNotMatch(result, /replaced/);
  assert.equal(result, "Import failed: The tree did not keep the map that was sent. Import the file again.");
});

test("no file chosen asks the user to choose a map file", async () => {
  const tree = fakeTree(800);
  const loaded = loadPage(tree);
  assert.equal(await failed(loaded, undefined), "Import failed: Choose a map file.");
  assert.equal(tree.posts, 0);
});

test("the state answer that is not JSON gives a plain message", async () => {
  const tree = fakeTree(800, { "GET /api/state": () => textReply(200, "<html>") });
  const loaded = loadPage(tree);
  assert.equal(await failed(loaded, mapFile(SCAN2_JSON)), "Import failed: The tree sent an answer that is not valid.");
});

test("textLine gives the command with the words, also with Polish letters", () => {
  assert.equal(textLine("Wesołych Świąt"), "text Wesołych Świąt");
  assert.equal(textLine("  two   words \n"), "text two   words");
  assert.equal(textLine("line one\nline two"), "text line one line two");
});

test("textLine refuses an empty text and a text of more than 64 bytes", () => {
  assert.throws(() => textLine(""), /empty/);
  assert.throws(() => textLine(" \n "), /empty/);
  assert.equal(textLine("x".repeat(64)), "text " + "x".repeat(64));
  assert.throws(() => textLine("x".repeat(65)), /64 bytes/);
  // 33 letters of 2 bytes are 66 bytes, but only 33 characters.
  assert.throws(() => textLine("ł".repeat(33)), /64 bytes/);
  assert.equal(textLine("ł".repeat(32)), "text " + "ł".repeat(32));
});

test("layoutLine gives the command of each text layout control", () => {
  const values = { textmode: "scroll", textsurface: "around", scale: "700", textx: "-100", textz: "250", textdir: "90", textfront: "45", textspin: true };
  const read = (id) => values[id];
  assert.equal(layoutLine("textmode", read), "textmode scroll");
  assert.equal(layoutLine("textsurface", read), "textsurface around");
  assert.equal(layoutLine("scale", read), "scale 700");
  assert.equal(layoutLine("textdir", read), "textdir 90");
  assert.equal(layoutLine("textfront", read), "textfront 45");
  assert.equal(layoutLine("textspin", read), "textspin on");
  assert.equal(layoutLine("textspin", () => false), "textspin off");
});

test("both position controls send one textpos command with both values", () => {
  const read = (id) => ({ textx: "-100", textz: "250" })[id];
  assert.equal(layoutLine("textx", read), "textpos -100 250");
  assert.equal(layoutLine("textz", read), "textpos -100 250");
});

