import { test } from "node:test";
import assert from "node:assert/strict";
import { evaluateChecks, blockerReason } from "../lib/checks.mts";
import type { CheckRun } from "../lib/checks.mts";

const REQ = ["fmt", "test", "crap"];
const run = (id: number, name: string, conclusion: string | null, status = "completed"): CheckRun => ({ id, name, status, conclusion });

test("all required jobs success: pass. A skipped job is allowed", () => {
  assert.equal(evaluateChecks(REQ, [run(1, "fmt", "success"), run(2, "test", "skipped"), run(3, "crap", "success")]), "pass");
});

test("a missing required job or a running job: pending", () => {
  assert.equal(evaluateChecks(REQ, [run(1, "fmt", "success"), run(3, "crap", "success")]), "pending");
  assert.equal(evaluateChecks(REQ, [run(1, "fmt", "success"), run(2, "test", null, "in_progress"), run(3, "crap", "success")]), "pending");
});

test("failure, cancelled, neutral and timed out are fail, also with pending jobs", () => {
  for (const c of ["failure", "cancelled", "neutral", "timed_out", "action_required"]) {
    assert.equal(evaluateChecks(REQ, [run(1, "fmt", c), run(3, "crap", "success")]), "fail", c);
  }
});

test("the newest run of a job counts (a re-run replaces a failure)", () => {
  assert.equal(evaluateChecks(REQ, [run(1, "fmt", "failure"), run(9, "fmt", "success"), run(2, "test", "success"), run(3, "crap", "success")]), "pass");
});

test("a job that is not required does not block", () => {
  assert.equal(evaluateChecks(REQ, [run(1, "fmt", "success"), run(2, "test", "success"), run(3, "crap", "success"), run(4, "extra", "failure")]), "pass");
});

test("no runs at all: none", () => {
  assert.equal(evaluateChecks(REQ, []), "none");
});

test("blockerReason: no job started, or a billing annotation", () => {
  assert.match(blockerReason([], []) ?? "", /no check job started/);
  assert.match(blockerReason([run(1, "fmt", "failure")], ["The job was not started because recent account payments have failed"]) ?? "", /billing or plan/);
  assert.equal(blockerReason([run(1, "fmt", "failure")], ["error[E0308]: mismatched types"]), undefined);
});
