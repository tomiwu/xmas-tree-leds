import assert from "node:assert/strict";
import test from "node:test";
import { ALLOWED, assertAllowed } from "../src/logic/allow.ts";
import { hmacHex, macInput, parseKey, seal, sealWith } from "../src/logic/envelope.ts";

test("test vector 1: key 0x0b, effect solid", () => {
  const key = new Uint8Array(32).fill(0x0b);
  assert.equal(hmacHex(key, "v1\n1\n1\neffect solid"), "bc663e18e821a90b2aef6e9e4199b6951a3f88c80e6765bb08f32a99b8cc37e6");
});

test("test vector 2: key 0xaa, brightness 60", () => {
  const key = new Uint8Array(32).fill(0xaa);
  assert.equal(hmacHex(key, macInput(1, 42, "brightness 60")), "46f6e4f70d4e204ff4028d53edc618a7867a395543da7e83af7cf3a682463647");
});

test("test vector 3: RFC 4231 case 2", () => {
  const key = new TextEncoder().encode("Jefe");
  assert.equal(hmacHex(key, "what do ya want for nothing?"), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
});

test("seal makes the envelope line", () => {
  const key = new Uint8Array(32).fill(0x0b);
  const line = seal(key, 1, 1, "effect solid");
  assert.equal(line, "v1 1 1 bc663e18e821a90b2aef6e9e4199b6951a3f88c80e6765bb08f32a99b8cc37e6 effect solid");
});

test("seal refuses a bad key id and a bad counter", () => {
  const key = new Uint8Array(32);
  assert.throws(() => seal(key, 100, 1, "on"), { code: "bad_key_id" });
  assert.throws(() => seal(key, 1, 0, "on"), { code: "bad_counter" });
  assert.throws(() => seal(key, 1, 1.5, "on"), { code: "bad_counter" });
});

test("parseKey reads 64 hex characters and hides a bad value", () => {
  assert.equal(parseKey("0b".repeat(32)).length, 32);
  assert.throws(() => parseKey("short-secret-value"), (e: Error) => !e.message.includes("short-secret-value"));
  assert.throws(() => parseKey(undefined), { code: "bad_key" });
});

test("the allow list takes the 19 commands", () => {
  assert.equal(ALLOWED.length, 19);
  for (const command of ["on", "off", "effect fire", "brightness 60", "speed 5", "color a ff0000", "scale 900", "seed 7", "palette warm", "auto 30", "status", "prog clear", "text Merry Xmas", "textmode scroll", "textsurface around", "textspin on", "textpos -100 200", "textdir 90", "textfront 180"]) {
    assertAllowed(command);
  }
});

test("the allow list refuses other commands", () => {
  for (const command of ["pixels 10", "forget wifi", "scan start", "data 800", ""]) {
    assert.throws(() => assertAllowed(command), { name: "RelayError" });
  }
});

test("the allow list refuses a bad text or a long command", () => {
  assert.throws(() => assertAllowed("on\npixels 10"), { code: "bad_command" });
  assert.throws(() => assertAllowed(" on"), { code: "bad_command" });
  assert.throws(() => assertAllowed(`effect ${"a".repeat(2060)}`), { code: "bad_command" });
  assert.throws(() => assertAllowed(5 as unknown as string), { code: "bad_command" });
});

test("sealWith gives the same line as seal", async () => {
  const key = new Uint8Array(32).fill(0x0b);
  const line = await sealWith(async (message) => hmacHex(key, message), 1, 1, "effect solid");
  assert.equal(line, seal(key, 1, 1, "effect solid"));
});

test("sealWith refuses a bad key id, a bad counter and a bad MAC", async () => {
  const sign = async () => "ab".repeat(32);
  await assert.rejects(sealWith(sign, 100, 1, "on"), { code: "bad_key_id" });
  await assert.rejects(sealWith(sign, 1, 0, "on"), { code: "bad_counter" });
  await assert.rejects(sealWith(async () => "not-a-mac", 1, 1, "on"), { code: "bad_key" });
});
