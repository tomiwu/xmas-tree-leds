// Decide from the check runs of one exact head SHA. Only "success" passes. A skipped job is allowed.
export type Ci = "pass" | "fail" | "pending" | "none";
export interface CheckRun { id: number; name: string; status: string; conclusion: string | null }

const GOOD = new Set(["success", "skipped"]);

function latestByName(runs: CheckRun[]): Map<string, CheckRun> {
  const latest = new Map<string, CheckRun>();
  for (const run of runs) {
    const old = latest.get(run.name);
    if (!old || run.id > old.id) latest.set(run.name, run);
  }
  return latest;
}

function verdict(run: CheckRun | undefined): Ci {
  if (!run || run.status !== "completed") return "pending";
  return GOOD.has(run.conclusion ?? "") ? "pass" : "fail";
}

export function evaluateChecks(required: string[], runs: CheckRun[]): Ci {
  if (!runs.length) return "none";
  const latest = latestByName(runs);
  const states = required.map((name) => verdict(latest.get(name)));
  if (states.includes("fail")) return "fail";
  return states.includes("pending") ? "pending" : "pass";
}

const BILLING = /billing|payment|spending limit|plan|minutes|quota|not started|recent account payments/i;

// A blocker means a fixer try cannot help: no job started, or a billing or plan annotation exists.
export function blockerReason(runs: CheckRun[], annotations: string[]): string | undefined {
  if (!runs.length) return "no check job started for this head SHA";
  const hit = annotations.find((a) => BILLING.test(a));
  return hit ? `billing or plan annotation: ${hit.slice(0, 160)}` : undefined;
}
