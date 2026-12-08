// Pure issue rules: priority, "Blocked by #N", stale labels, and the ready list.
export interface Issue { number: number; title: string; body: string; labels: { name: string }[] }

export const PRIORITY: Record<string, number> = {
  "priority: critical": 0, "priority: high": 1, "priority: medium": 2, "priority: low": 3,
};
export const BLOCKED_LABEL = "blocked";
export const FAILED_LABEL = "loop-failed";

export function priority(issue: Issue): number {
  const values = issue.labels.map((l) => PRIORITY[l.name]).filter((v) => v !== undefined);
  return values.length ? Math.min(...values) : PRIORITY["priority: medium"];
}

export function blockers(issue: Issue): number[] {
  return [...(issue.body ?? "").matchAll(/Blocked by:?\s*\**\s*((?:#\d+[\s,and]*)+)/gi)]
    .flatMap((m) => [...m[1].matchAll(/#(\d+)/g)].map((n) => Number(n[1])));
}

export function hasLabel(issue: Issue, name: string): boolean {
  return issue.labels.some((l) => l.name === name);
}

// Issues that keep a `blocked` label although every "Blocked by #N" issue is closed.
export function staleBlocked(open: Issue[], isOpen: (n: number) => boolean): Issue[] {
  return open.filter((i) => hasLabel(i, BLOCKED_LABEL) && blockers(i).every((b) => !isOpen(b)));
}

export function orderReady(open: Issue[], skip: Set<number>, finished: Set<number>, isOpen: (n: number) => boolean): Issue[] {
  return open
    .filter((i) => !skip.has(i.number) && !finished.has(i.number) && !hasLabel(i, FAILED_LABEL))
    .filter((i) => blockers(i).every((b) => !isOpen(b)))
    .sort((a, b) => priority(a) - priority(b) || a.number - b.number);
}

// MAX_ITERATIONS counts worked issues only. An idle poll never counts. A ready issue always continues the loop.
export function shouldStopForCap(workedIterations: number, max: number, readyCount: number): boolean {
  return max > 0 && workedIterations >= max && readyCount === 0;
}
