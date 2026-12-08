import { test } from "node:test";
import assert from "node:assert/strict";
import { IdleWatch, PHASE_IDLE_MS, descendants, MIN } from "../lib/watch.mts";

test("idle time follows the injected monotonic clock and mark resets it", () => {
  let t = 1_000;
  const w = new IdleWatch(() => t);
  t += 5 * MIN;
  assert.equal(w.idleMs(), 5 * MIN);
  w.mark();
  assert.equal(w.idleMs(), 0);
});

test("a phase stalls after its limit; a waiting phase never stalls", () => {
  let t = 0;
  const w = new IdleWatch(() => t);
  t = PHASE_IDLE_MS.implementing + 1;
  assert.equal(w.stalled("implementing"), true);
  assert.equal(w.stalled("waiting"), false);
  assert.equal(w.stalled("limit_wait"), false);
  w.mark();
  t += PHASE_IDLE_MS.implementing - 1;
  assert.equal(w.stalled("implementing"), false);
});

test("descendants finds children at every depth", () => {
  const ps = "  10   1\n  11  10\n  12  11\n  13  10\n  99   1\n";
  assert.deepEqual(descendants(ps, 10).sort(), [11, 12, 13]);
  assert.deepEqual(descendants(ps, 12), []);
});
