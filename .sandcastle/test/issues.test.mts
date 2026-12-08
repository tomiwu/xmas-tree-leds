import { test } from "node:test";
import assert from "node:assert/strict";
import { priority, blockers, staleBlocked, orderReady, shouldStopForCap } from "../lib/issues.mts";
import type { Issue } from "../lib/issues.mts";

const issue = (number: number, labels: string[], body = ""): Issue => ({ number, title: `t${number}`, body, labels: labels.map((name) => ({ name })) });

test("priority order and default", () => {
  assert.equal(priority(issue(1, ["priority: critical"])), 0);
  assert.equal(priority(issue(1, ["priority: low", "priority: high"])), 1);
  assert.equal(priority(issue(1, [])), 2);
});

test("blockers parse several forms", () => {
  assert.deepEqual(blockers(issue(1, [], "Blocked by #3, #4 and #5")), [3, 4, 5]);
  assert.deepEqual(blockers(issue(1, [], "Blocked by: **#7**")), [7]);
  assert.deepEqual(blockers(issue(1, [], "no blockers")), []);
});

test("stale blocked label: every blocker is closed", () => {
  const open = [issue(2, ["blocked"], "Blocked by #1"), issue(3, ["blocked"], "Blocked by #2"), issue(4, [], "Blocked by #1")];
  const isOpen = (n: number) => n === 2;
  assert.deepEqual(staleBlocked(open, isOpen).map((i) => i.number), [2]);
  assert.deepEqual(staleBlocked(open, (n) => n === 3).map((i) => i.number), [2, 3]);
  assert.deepEqual(staleBlocked(open, (n) => n === 1).map((i) => i.number), [3]);
});

test("orderReady: highest priority first, then lowest number; skips blocked, failed, finished", () => {
  const open = [
    issue(10, ["priority: medium"]), issue(11, ["priority: high"], "Blocked by #20"), issue(12, ["priority: high"]),
    issue(13, ["priority: high"]), issue(14, ["priority: critical", "loop-failed"]), issue(15, ["priority: high"]),
  ];
  const ready = orderReady(open, new Set([13]), new Set([15]), (n) => n === 20);
  assert.deepEqual(ready.map((i) => i.number), [12, 10]);
});

test("an idle poll never reaches the cap; a ready issue always continues", () => {
  assert.equal(shouldStopForCap(5, 5, 1), false);
  assert.equal(shouldStopForCap(5, 5, 0), true);
  assert.equal(shouldStopForCap(1000, 0, 0), false);
  assert.equal(shouldStopForCap(2, 5, 0), false);
});
