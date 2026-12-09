import assert from "node:assert/strict";
import test from "node:test";
import { PROGRAM_MAX, commandsFor, oneLine } from "../src/logic/params.ts";

test("all parameters give the lines in a fixed order", () => {
  const lines = commandsFor({
    brightness: 60, seed: 7, speed: 40, scale_mm: 900, color_b: "#00FF00", color_a: "ff0000", palette: "warm", effect: "fire",
  });
  assert.deepEqual(lines, ["effect fire", "palette warm", "color a ff0000", "color b 00ff00", "scale 900", "seed 7", "speed 40", "brightness 60"]);
});

test("an empty object is an error", () => {
  assert.throws(() => commandsFor({}), { code: "empty" });
});

test("an unknown parameter is an error", () => {
  assert.throws(() => commandsFor({ pixels: 10 } as never), { code: "unknown_param" });
});

test("bad values are errors", () => {
  for (const params of [{ effect: "Fire Now" }, { color_a: "red" }, { scale_mm: 10 }, { seed: -1 }, { speed: 101 }, { brightness: 1.5 }, { palette: 3 }]) {
    assert.throws(() => commandsFor(params as never), { code: "bad_param" });
  }
});

test("a program becomes one prog set line after the other lines", () => {
  const program = "var t // time\nfunction render3D(i, x, y, z) {\n  /* a // b */ hsv(z + t, 1, 1)\n}\n";
  assert.deepEqual(commandsFor({ program, effect: "fire" }), [
    "effect fire",
    "prog set var t function render3D(i, x, y, z) { hsv(z + t, 1, 1) }",
  ]);
  assert.deepEqual(commandsFor({ programAction: "clear" }), ["prog clear"]);
});

test("a bad or a long program is an error", () => {
  const long = `function render3D() { ${"1;".repeat(PROGRAM_MAX / 2)} }`;
  for (const params of [{ program: "" }, { program: "// only a comment" }, { program: "hsv(1, 1, 1) \u00e9" }, { program: long }, { program: 5 }, { programAction: "stop" }]) {
    assert.throws(() => commandsFor(params as never), { code: "bad_param" });
  }
  assert.equal(oneLine("a\t\r\n  b"), "a b");
});
