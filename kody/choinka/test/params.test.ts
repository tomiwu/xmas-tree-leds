import assert from "node:assert/strict";
import test from "node:test";
import { commandsFor } from "../src/logic/params.ts";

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
