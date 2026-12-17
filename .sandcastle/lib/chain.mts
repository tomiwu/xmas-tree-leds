// Agent chain of the Sandcastle loop (project-blueprint v0.4, Tomasz 2026-12-11).
// Claude Code is the primary agent. On a Claude limit the loop changes to the local Cursor CLI
// with the fallback models below, and it goes back to Claude when the reset time has passed.
// Pure functions only. Tests: .sandcastle/test/chain.test.mts.

// Fallback order: Gemini 4 Hydrogen; GPT-6 Luna, Haiku 5.5; then the stronger set.
// Ids confirmed with `agent --list-models` on 2026-12-17.
export const CURSOR_DEFAULT_MODELS: readonly string[] = [
  "gemini-4-hydrogen-medium",
  "gpt-6-luna-medium",
  "claude-haiku-5-5-medium",
  "gemini-4-neon-medium",
  "gpt-6.1-sol-medium",
  "claude-sonnet-5-5-high",
  "claude-opus-5-5-medium",
];

// Composer 2.5, Grok 4.7 (and other Grok models) and every -fast id are not allowed.
export const isDisallowedCursorModel = (model: string): boolean => /composer|grok|-fast$/i.test(model.trim());

// Read a comma list of model ids. Empty input gives the default chain.
// Throws when an id is not allowed, so a bad setting stops the loop at the start.
export function parseCursorModels(list: string | undefined): string[] {
  const models = (list ?? "").split(",").map((m) => m.trim()).filter(Boolean);
  const chosen = models.length ? models : [...CURSOR_DEFAULT_MODELS];
  const bad = chosen.filter(isDisallowedCursorModel);
  if (bad.length) throw new Error(`Cursor model is not allowed (no Composer 2.5, no Grok, no -fast): ${bad.join(",")}`);
  return chosen;
}

export interface Agent {
  kind: "claude" | "cursor";
  model: string;
}

export const agentLabel = (a: Agent): string => `${a.kind === "claude" ? "Claude Code" : "Cursor CLI"} (${a.model})`;

// The chain: Claude Code first, then the Cursor fallback models when the Cursor CLI can run.
export function buildChain(claudeModel: string, cursorModels: readonly string[], cursorReady: boolean): Agent[] {
  const claude: Agent = { kind: "claude", model: claudeModel };
  return cursorReady ? [claude, ...cursorModels.map((model): Agent => ({ kind: "cursor", model }))] : [claude];
}

// Next agent after a stall or a limit. Returns -1 when no agent is left (the caller pauses).
export function nextAgentAfterStall(chain: readonly Agent[], index: number): number {
  return index + 1 < chain.length ? index + 1 : -1;
}

// At the start of a phase: go back to Claude (index 0) when its limit reset time has passed.
export function agentBeforePhase(
  chain: readonly Agent[],
  index: number,
  claudeResetAtMs: number | undefined,
  nowMs: number,
): number {
  if (claudeResetAtMs === undefined || chain[index]?.kind !== "cursor") return index;
  return nowMs >= claudeResetAtMs ? 0 : index;
}

// The base model name without the effort suffix, so "claude-opus-5-5-medium" and "opus" compare as the same family.
function family(model: string): string {
  const m = model.toLowerCase();
  if (m === "opus" || m.includes("opus")) return "opus";
  if (m === "sonnet" || m.includes("sonnet")) return "sonnet";
  if (m === "haiku" || m.includes("haiku")) return "haiku";
  return m.replace(/-(none|low|medium|high|xhigh|max)$/, "");
}

export const sameModel = (a: string, b: string): boolean => family(a) === family(b);

// The reviewer is a different model than the author. Pick the first candidate with another model.
// Candidates that are not allowed are skipped. Returns undefined when no candidate fits.
export function pickReviewModel(authorModel: string, candidates: readonly string[]): string | undefined {
  return candidates.find((c) => !isDisallowedCursorModel(c) && !sameModel(c, authorModel));
}
