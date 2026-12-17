import { test } from "node:test";
import assert from "node:assert/strict";
import {
  CURSOR_DEFAULT_MODELS, agentBeforePhase, agentLabel, buildChain, isDisallowedCursorModel,
  nextAgentAfterStall, parseCursorModels, pickReviewModel, sameModel,
} from "../lib/chain.mts";
import { classifyFailure } from "../lib/limit.mts";

const CHAIN = buildChain("claude-sonnet-5-5", CURSOR_DEFAULT_MODELS, true);

test("the default chain is Claude, then the v0.4 fallback order", () => {
  assert.deepEqual(CHAIN.map(agentLabel), [
    "Claude Code (claude-sonnet-5-5)",
    "Cursor CLI (gemini-4-hydrogen-medium)",
    "Cursor CLI (gpt-6-luna-medium)",
    "Cursor CLI (claude-haiku-5-5-medium)",
    "Cursor CLI (gemini-4-neon-medium)",
    "Cursor CLI (gpt-6.1-sol-medium)",
    "Cursor CLI (claude-sonnet-5-5-high)",
    "Cursor CLI (claude-opus-5-5-medium)",
  ]);
});

test("without the Cursor CLI the chain is Claude only", () => {
  assert.deepEqual(buildChain("claude-sonnet-5-5", CURSOR_DEFAULT_MODELS, false).map(agentLabel), ["Claude Code (claude-sonnet-5-5)"]);
});

test("no forbidden model id is in the chain", () => {
  for (const m of CURSOR_DEFAULT_MODELS) assert.equal(isDisallowedCursorModel(m), false, m);
  for (const m of ["composer-2.5", "composer-2.5-fast", "grok-4.7-high", "cursor-grok-4.6-high", "gemini-4-hydrogen-medium-fast"])
    assert.equal(isDisallowedCursorModel(m), true, m);
});

test("parseCursorModels uses the default, reads a list, and refuses a forbidden id", () => {
  assert.deepEqual(parseCursorModels(undefined), [...CURSOR_DEFAULT_MODELS]);
  assert.deepEqual(parseCursorModels(""), [...CURSOR_DEFAULT_MODELS]);
  assert.deepEqual(parseCursorModels(" gpt-6-luna-high ,gemini-4-neon-low"), ["gpt-6-luna-high", "gemini-4-neon-low"]);
  assert.throws(() => parseCursorModels("composer-2.5"), /not allowed/);
  assert.throws(() => parseCursorModels("gemini-4-hydrogen-medium,grok-4.7-high"), /not allowed/);
});

test("a stall moves to the next model, and -1 after the last one", () => {
  assert.equal(nextAgentAfterStall(CHAIN, 0), 1);
  assert.equal(nextAgentAfterStall(CHAIN, 1), 2);
  assert.equal(nextAgentAfterStall(CHAIN, CHAIN.length - 1), -1);
  const claudeOnly = buildChain("claude-sonnet-5-5", CURSOR_DEFAULT_MODELS, false);
  assert.equal(nextAgentAfterStall(claudeOnly, 0), -1);
});

test("at the start of a phase the loop goes back to Claude after the reset", () => {
  const reset = 1_000_000;
  assert.equal(agentBeforePhase(CHAIN, 3, reset, reset - 1), 3);
  assert.equal(agentBeforePhase(CHAIN, 3, reset, reset), 0);
  assert.equal(agentBeforePhase(CHAIN, 3, reset, reset + 5), 0);
  assert.equal(agentBeforePhase(CHAIN, 3, undefined, reset + 5), 3);
  assert.equal(agentBeforePhase(CHAIN, 0, reset, reset + 5), 0);
});

test("the reviewer is a different model than the author", () => {
  assert.equal(pickReviewModel("gemini-4-hydrogen-medium", ["gpt-6-luna-medium", "gemini-4-hydrogen-medium"]), "gpt-6-luna-medium");
  assert.equal(pickReviewModel("gpt-6-luna-medium", ["gpt-6-luna-high", "gemini-4-hydrogen-medium"]), "gemini-4-hydrogen-medium");
  assert.equal(pickReviewModel("claude-sonnet-5-5", ["claude-sonnet-5-5-high", "gpt-6-luna-medium"]), "gpt-6-luna-medium");
  assert.equal(pickReviewModel("opus", ["claude-opus-5-5-medium", "gemini-4-neon-medium"]), "gemini-4-neon-medium");
  assert.equal(pickReviewModel("gemini-4-hydrogen-medium", ["grok-4.7-high", "composer-2.5"]), undefined);
  assert.equal(sameModel("claude-haiku-5-5-medium", "haiku"), true);
});

test("a container runtime error is not a Claude limit", () => {
  assert.equal(classifyFailure("crun: error: executable file not found"), "runtime");
  assert.equal(classifyFailure("OCI runtime error"), "runtime");
  assert.equal(classifyFailure("agent exited with code 127"), "runtime");
  assert.equal(classifyFailure("You've hit your 5-hour limit · resets 10:50pm (UTC)"), "limit");
});
