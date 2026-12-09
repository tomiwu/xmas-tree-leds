import assert from "node:assert/strict";
import test from "node:test";
import { MAX_VERSIONS } from "../src/logic/store.ts";
import { FAKE_KEY_HEX, fakeRelay } from "./fakes.ts";

const counters = (sent: string[]) => sent.map((line) => Number(line.split(" ")[2]));
const commands = (sent: string[]) => sent.map((line) => line.split(" ").slice(4).join(" "));

test("setEffect signs one envelope for each command and saves a version", async () => {
  const { relay, sent, storage } = fakeRelay();
  const id = await relay.setEffect({ effect: "fire", brightness: 60 }, "warm fire");
  assert.deepEqual(commands(sent), ["effect fire", "brightness 60"]);
  assert.deepEqual(counters(sent), [1, 2]);
  assert.equal(storage.map.get("counter"), "2");
  assert.equal(storage.map.get("effect:active"), id);
  assert.equal(JSON.parse(storage.map.get(`effect:${id}`) as string).note, "warm fire");
});

test("the counter grows over calls", async () => {
  const { relay, sent } = fakeRelay();
  await relay.setEffect({ effect: "fire" });
  await relay.setEffect({ speed: 10, seed: 3 });
  assert.deepEqual(counters(sent), [1, 2, 3]);
});

test("a bad parameter sends nothing and saves nothing", async () => {
  const { relay, sent, storage } = fakeRelay();
  await assert.rejects(relay.setEffect({ speed: 500 }), { code: "bad_param" });
  assert.equal(sent.length, 0);
  assert.equal(storage.map.size, 0);
});

test("a bad key sends nothing", async () => {
  const { relay, sent } = fakeRelay(1, "");
  await assert.rejects(relay.setEffect({ effect: "fire" }), { code: "bad_key" });
  assert.equal(sent.length, 0);
});

test("rollback sends the old commands with a new counter", async () => {
  const { relay, sent, clock } = fakeRelay();
  const first = await relay.setEffect({ effect: "solid" });
  clock.now += 1000;
  await relay.setEffect({ effect: "fire" });
  sent.length = 0;
  assert.equal(await relay.rollback(), first);
  assert.deepEqual(commands(sent), ["effect solid"]);
  assert.deepEqual(counters(sent), [3]);
  assert.equal((await relay.status()).active?.id, first);
});

test("rollback with an id, and a second rollback has no previous version", async () => {
  const { relay, clock } = fakeRelay();
  const first = await relay.setEffect({ effect: "solid" });
  clock.now += 1000;
  await relay.setEffect({ effect: "fire" });
  assert.equal(await relay.rollback(first), first);
  await assert.rejects(relay.rollback(), { code: "no_previous" });
  await assert.rejects(relay.rollback("zzz"), { code: "no_version" });
});

test("rollback refuses a stored version with a command that is not allowed", async () => {
  const { relay, sent, storage } = fakeRelay();
  storage.map.set("effect:forged", JSON.stringify({ id: "forged", time: "", note: "", commands: ["forget wifi"] }));
  await assert.rejects(relay.rollback("forged"), { code: "not_allowed" });
  assert.equal(sent.length, 0);
});

test("listEffects gives id, time and note", async () => {
  const { relay, clock } = fakeRelay();
  const a = await relay.setEffect({ effect: "solid" }, "first");
  clock.now += 1000;
  const b = await relay.setEffect({ effect: "fire" }, "second");
  const list = await relay.listEffects();
  assert.deepEqual(list.map((v) => [v.id, v.note]), [[a, "first"], [b, "second"]]);
  assert.deepEqual(Object.keys(list[0]!).sort(), ["id", "note", "time"]);
});

test("two versions in the same millisecond get two ids", async () => {
  const { relay } = fakeRelay();
  const a = await relay.setEffect({ effect: "solid" });
  const b = await relay.setEffect({ effect: "fire" });
  assert.notEqual(a, b);
});

test("the store keeps at most 50 versions and deletes the oldest", async () => {
  const { relay, clock } = fakeRelay();
  const ids: string[] = [];
  for (let i = 0; i < MAX_VERSIONS + 3; i++) {
    clock.now += 1000;
    ids.push(await relay.setEffect({ seed: i }));
  }
  const list = await relay.listEffects();
  assert.equal(list.length, MAX_VERSIONS);
  assert.deepEqual(list.map((v) => v.id), ids.slice(3));
});

test("status shows the age of the last board frame", async () => {
  const { relay, clock } = fakeRelay();
  assert.deepEqual(await relay.status(), { board: null, age_s: null, remote: "unknown", active: null });
  await relay.onBoardMessage('{"t":"status","seq":4,"result":"ok","effect":"fire","prog":"good:1a2b3c4d","on":true}');
  clock.now += 30_000;
  const online = await relay.status();
  assert.equal(online.age_s, 30);
  assert.equal(online.remote, "online");
  assert.equal(online.board?.effect, "fire");
  assert.equal(online.board?.prog, "good:1a2b3c4d");
  clock.now += 200_000;
  assert.equal((await relay.status()).remote, "offline");
});

test("a board frame keeps only known small fields and ignores other text", async () => {
  const { relay } = fakeRelay();
  await relay.onBoardMessage("not json");
  await relay.onBoardMessage('{"t":"other"}');
  await relay.onBoardMessage("[1]");
  assert.equal((await relay.status()).board, null);
  await relay.onBoardMessage(JSON.stringify({ t: "status", seq: 1, evil: "x", fw: "y".repeat(100), nested: { a: 1 } }));
  assert.deepEqual((await relay.status()).board, { t: "status", seq: 1 });
});

test("after a replay frame the relay raises the counter and sends the active version again", async () => {
  const { relay, sent, storage, clock } = fakeRelay();
  await relay.setEffect({ effect: "fire" });
  sent.length = 0;
  clock.now += 20_000;
  await relay.onBoardMessage('{"t":"status","seq":5,"result":"replay"}');
  assert.deepEqual(counters(sent), [6]);
  assert.deepEqual(commands(sent), ["effect fire"]);
  assert.equal(storage.map.get("counter"), "6");
});

test("the replay retry ignores far or bad counters and quick repeats", async () => {
  const { relay, sent, clock } = fakeRelay();
  await relay.onBoardMessage('{"t":"status","seq":5,"result":"replay"}');
  await relay.setEffect({ effect: "fire" });
  sent.length = 0;
  clock.now += 20_000;
  await relay.onBoardMessage('{"t":"status","seq":900000,"result":"replay"}');
  await relay.onBoardMessage('{"t":"status","seq":-1,"result":"replay"}');
  await relay.onBoardMessage('{"t":"status","seq":2.5,"result":"replay"}');
  await relay.onBoardMessage('{"t":"status","seq":"2","result":"replay"}');
  assert.equal(sent.length, 0);
  await relay.onBoardMessage('{"t":"status","seq":3,"result":"replay"}');
  assert.equal(sent.length, 1);
  clock.now += 1000;
  await relay.onBoardMessage('{"t":"status","seq":5,"result":"replay"}');
  assert.equal(sent.length, 1);
});

test("a replay frame with a seq below the counter also sends the active version again", async () => {
  const { relay, sent, storage, clock } = fakeRelay();
  await relay.setEffect({ effect: "fire", brightness: 60 });
  sent.length = 0;
  clock.now += 20_000;
  await relay.onBoardMessage('{"t":"status","seq":1,"result":"replay"}');
  assert.deepEqual(counters(sent), [3, 4]);
  assert.equal(storage.map.get("counter"), "4");
});

test("a fraction as seq does not damage the counter", async () => {
  const { relay, sent, storage, clock } = fakeRelay();
  await relay.setEffect({ effect: "fire" });
  clock.now += 20_000;
  await relay.onBoardMessage('{"t":"status","seq":1.5,"result":"replay"}');
  assert.equal(storage.map.get("counter"), "1");
  await relay.setEffect({ effect: "solid" });
  assert.deepEqual(counters(sent), [1, 2]);
});

test("an error in a board frame goes to the log and not to the caller", async () => {
  const { relay, storage, logs, clock } = fakeRelay();
  await relay.setEffect({ effect: "fire" });
  storage.map.set("counter", "damaged");
  clock.now += 20_000;
  await relay.onBoardMessage('{"t":"status","seq":1,"result":"replay"}');
  assert.equal(logs.at(-1), "board frame: bad_counter");
});

test("rollback refuses an id that is not a version id", async () => {
  const { relay } = fakeRelay();
  await relay.setEffect({ effect: "fire" });
  for (const id of ["active", "a:b", "", "x".repeat(17)]) {
    await assert.rejects(relay.rollback(id), { code: "no_version" });
  }
});

test("a new version comes after the newest one when the clock goes back", async () => {
  const { relay, clock } = fakeRelay();
  for (let i = 0; i < MAX_VERSIONS; i++) {
    clock.now += 1000;
    await relay.setEffect({ seed: i });
  }
  clock.now -= 60_000;
  const id = await relay.setEffect({ seed: 99 });
  const list = await relay.listEffects();
  assert.equal(list.length, MAX_VERSIONS);
  assert.equal(list.at(-1)?.id, id);
  assert.equal((await relay.status()).active?.id, id);
});

test("setEffect refuses a bad note and no parameters", async () => {
  const { relay, sent } = fakeRelay();
  await assert.rejects(relay.setEffect({ effect: "fire" }, "n".repeat(201)), { code: "bad_param" });
  await assert.rejects(relay.setEffect({ effect: "fire" }, 5 as unknown as string), { code: "bad_param" });
  await assert.rejects(relay.setEffect(undefined as never), { code: "empty" });
  assert.equal(sent.length, 0);
});

test("no log line and no stored value holds the key", async () => {
  const { relay, storage, logs, sent } = fakeRelay();
  await relay.setEffect({ effect: "fire", brightness: 40 });
  await relay.rollback(await relay.setEffect({ speed: 3 }));
  await relay.onBoardMessage('{"t":"status","seq":1,"result":"ok"}');
  assert.ok(logs.length > 0);
  for (const text of [...logs, ...storage.map.values(), ...sent]) {
    assert.equal(text.includes(FAKE_KEY_HEX), false);
  }
});

test("planEffect and planRollback list the commands and send nothing", async () => {
  const { relay, sent, storage, clock } = fakeRelay();
  assert.deepEqual(relay.planEffect({ effect: "fire", speed: 5 }), ["effect fire", "speed 5"]);
  const first = await relay.setEffect({ effect: "fire" });
  clock.now += 1000;
  await relay.setEffect({ effect: "snow" });
  const before = { sent: sent.length, counter: storage.map.get("counter") };
  assert.deepEqual(await relay.planRollback(), ["effect fire"]);
  assert.deepEqual(await relay.planRollback(first), ["effect fire"]);
  assert.deepEqual({ sent: sent.length, counter: storage.map.get("counter") }, before);
  assert.throws(() => relay.planEffect({ speed: 500 }), { code: "bad_param" });
  await assert.rejects(relay.planRollback("00000000-nope"), { code: "no_version" });
});
