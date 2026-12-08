import { test } from "node:test";
import assert from "node:assert/strict";
import { classifyFailure, parseResetTime, wallToUtc, formatWarsaw } from "../lib/limit.mts";

const NOW = new Date("2026-12-08T10:00:00Z");

test("the real weekly limit text is a limit", () => {
  assert.equal(classifyFailure("AgentError: claude-code exited with code 1:\nYou've hit your weekly limit · resets 5am (UTC)"), "limit");
  assert.equal(classifyFailure("You've hit your 5-hour limit"), "limit");
  assert.equal(classifyFailure("Claude usage limit reached"), "limit");
});

test("a container fault is not a limit, even with an old limit text near it", () => {
  assert.equal(classifyFailure("crun: error opening file /run/crun/x/status\nYou've hit your weekly limit"), "runtime");
  assert.equal(classifyFailure("Error: OCI runtime error"), "runtime");
  assert.equal(classifyFailure("claude-code exited with code 127"), "runtime");
});

test("other errors are other", () => {
  assert.equal(classifyFailure("TypeError: x is undefined"), "other");
});

test("reset time without a date: next 5am UTC", () => {
  assert.equal(parseResetTime("resets 5am (UTC)", NOW)?.toISOString(), "2026-12-09T05:00:00.000Z");
  assert.equal(parseResetTime("resets 5am (UTC)", new Date("2026-12-08T03:00:00Z"))?.toISOString(), "2026-12-08T05:00:00.000Z");
});

test("reset time with minutes, pm and a zone name", () => {
  assert.equal(parseResetTime("resets 3:30pm (Europe/Warsaw)", NOW)?.toISOString(), "2026-12-08T14:30:00.000Z");
  assert.equal(parseResetTime("resets 12am (UTC)", NOW)?.toISOString(), "2026-12-09T00:00:00.000Z");
});

test("reset time with a date, also across the year end", () => {
  assert.equal(parseResetTime("resets Dec 12, 5am (UTC)", NOW)?.toISOString(), "2026-12-12T05:00:00.000Z");
  assert.equal(parseResetTime("resets Jan 2, 5am (UTC)", NOW)?.toISOString(), "2027-01-02T05:00:00.000Z");
});

test("no zone means UTC and bad input gives undefined", () => {
  assert.equal(parseResetTime("resets 6pm", NOW)?.toISOString(), "2026-12-08T18:00:00.000Z");
  assert.equal(parseResetTime("no time here", NOW), undefined);
  assert.equal(parseResetTime("resets 5am (Not/AZone)", NOW), undefined);
  assert.equal(parseResetTime("resets Foo 3, 5am (UTC)", NOW), undefined);
});

test("wallToUtc follows summer time and formatWarsaw names the zone", () => {
  assert.equal(wallToUtc({ y: 2026, mo: 6, d: 1, h: 12, mi: 0 }, "Europe/Warsaw").toISOString(), "2026-07-01T10:00:00.000Z");
  assert.match(formatWarsaw(new Date("2026-12-09T05:00:00Z")), /06:00 \(Europe\/Warsaw\)$/);
});
