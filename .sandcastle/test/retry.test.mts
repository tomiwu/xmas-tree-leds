import { test } from "node:test";
import assert from "node:assert/strict";
import { isTransient, backoffMs, retrySync, failureText, isTransientOutcome } from "../lib/retry.mts";

test("isTransient knows network and server errors", () => {
  assert.ok(isTransient("HTTP 502: Bad Gateway"));
  assert.ok(isTransient("error: RPC failed; curl 56"));
  assert.ok(isTransient("dial tcp: i/o timeout"));
  assert.ok(!isTransient("HTTP 404: Not Found"));
  assert.ok(!isTransient("pull request is not mergeable"));
});

test("backoff doubles and has a cap", () => {
  assert.deepEqual([0, 1, 2, 3].map((n) => backoffMs(n)), [2000, 4000, 8000, 16000]);
  assert.equal(backoffMs(10), 60_000);
});

test("retrySync retries transient errors with backoff and stops on success", () => {
  const sleeps: number[] = [];
  let calls = 0;
  const r = retrySync(() => (++calls < 3 ? { status: 1, stderr: "HTTP 503" } : { status: 0, stderr: "" }), (ms) => sleeps.push(ms));
  assert.equal(r.status, 0);
  assert.equal(calls, 3);
  assert.deepEqual(sleeps, [2000, 4000]);
});

test("retrySync does not retry a permanent error and gives up after 4 tries", () => {
  let calls = 0;
  retrySync(() => { calls++; return { status: 1, stderr: "HTTP 404" }; }, () => {});
  assert.equal(calls, 1);
  calls = 0;
  const r = retrySync(() => { calls++; return { status: 1, stderr: "HTTP 500" }; }, () => {});
  assert.equal(calls, 4);
  assert.equal(r.status, 1);
});

test("failureText adds the signal or the spawn error when the process has no exit status", () => {
  assert.equal(failureText({ status: null, stderr: "", signal: "SIGKILL" }), "killed by signal SIGKILL");
  assert.equal(failureText({ status: null, stderr: "", signal: "SIGTERM", error: { code: "ETIMEDOUT" } }),
    "killed by signal SIGTERM; spawn error ETIMEDOUT");
  assert.equal(failureText({ status: 1, stderr: "HTTP 404\n", signal: null }), "HTTP 404");
});

test("a gh call killed by a signal or not started is transient and is retried", () => {
  assert.ok(isTransientOutcome({ status: null, stderr: "", signal: "SIGKILL" }));
  assert.ok(isTransientOutcome({ status: null, stderr: "", signal: null, error: { code: "EAGAIN" } }));
  assert.ok(!isTransientOutcome({ status: null, stderr: "", signal: null, error: { code: "ENOENT" } }));
  assert.ok(!isTransientOutcome({ status: 0, stderr: "", signal: null }));
  const sleeps: number[] = [];
  let calls = 0;
  const r = retrySync<{ status: number | null; stderr: string; signal: string | null }>(
    () => (++calls < 2 ? { status: null, stderr: "", signal: "SIGKILL" } : { status: 0, stderr: "", signal: null }),
    (ms) => sleeps.push(ms));
  assert.equal(r.status, 0);
  assert.equal(calls, 2);
  assert.deepEqual(sleeps, [2000]);
});
