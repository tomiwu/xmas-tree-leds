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
};
vm.createContext(page);
vm.runInContext(readFileSync(new URL("./app.js", import.meta.url), "utf8"), page);
const { crc32, mapToJson, jsonToMap, fetchMap, scoreText, scanLine, gameLine, wallsLine, wallsOn, holdAction, sendPaddle, remoteWrites, remoteLine } = page;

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
