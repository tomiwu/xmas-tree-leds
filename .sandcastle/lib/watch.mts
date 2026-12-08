// Monotonic idle watch (does not count box sleep) and the process tree helpers.
export const MIN = 60_000;

// Idle limits per phase. A phase that is missing here waits on purpose and has no limit.
export const PHASE_IDLE_MS: Record<string, number> = {
  starting: 10 * MIN, implementing: 30 * MIN, reviewing: 30 * MIN, checking: 60 * MIN,
  fixing: 30 * MIN, fixing_ci: 30 * MIN, waiting_ci: 45 * MIN, merging: 10 * MIN,
};

export class IdleWatch {
  last: number;
  now: () => number;
  constructor(now: () => number) { this.now = now; this.last = now(); }
  mark(): void { this.last = this.now(); }
  idleMs(): number { return this.now() - this.last; }
  stalled(state: string): boolean {
    const limit = PHASE_IDLE_MS[state];
    return limit !== undefined && this.idleMs() > limit;
  }
}

// Child process ids of `root` (all depths) from `ps -eo pid,ppid` output.
export function descendants(psOutput: string, root: number): number[] {
  const children = new Map<number, number[]>();
  for (const line of psOutput.split("\n")) {
    const m = line.trim().match(/^(\d+)\s+(\d+)$/);
    if (m) children.set(Number(m[2]), [...(children.get(Number(m[2])) ?? []), Number(m[1])]);
  }
  const out: number[] = [];
  const queue = [root];
  while (queue.length) for (const kid of children.get(queue.shift() as number) ?? []) { out.push(kid); queue.push(kid); }
  return out;
}
