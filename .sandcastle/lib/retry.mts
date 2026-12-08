// Retry transient GitHub and git network errors with backoff.
export const TRANSIENT = new RegExp([
  "HTTP 5\\d\\d", "HTTP 429", "\\b50[0234]\\b", "rate limit", "timed? ?out", "ECONNRESET", "ETIMEDOUT", "EAI_AGAIN",
  "connection (?:reset|refused)", "could not resolve", "TLS", "\\bEOF\\b", "temporar", "server error",
  "Bad Gateway", "Service Unavailable", "RPC failed", "unexpected disconnect",
  "killed by signal SIG(KILL|TERM)", "spawn error E(AGAIN|NOMEM|TIMEDOUT)",
].join("|"), "i");

export function isTransient(text: string): boolean {
  return TRANSIENT.test(text);
}

export function backoffMs(attempt: number, baseMs = 2_000, capMs = 60_000): number {
  return Math.min(capMs, baseMs * 2 ** attempt);
}

// A killed or not-started process has status null and often an empty stderr. Keep the signal and the spawn error.
export interface Outcome { status: number | null; stderr: string; signal?: string | null; error?: { code?: string } }

export function failureText(r: Outcome): string {
  const parts = [(r.stderr ?? "").trim()];
  if (r.status === null) {
    if (r.signal) parts.push(`killed by signal ${r.signal}`);
    if (r.error?.code) parts.push(`spawn error ${r.error.code}`);
  }
  return parts.filter(Boolean).join("; ");
}

export function isTransientOutcome(r: Outcome): boolean {
  return r.status !== 0 && isTransient(failureText(r));
}

export function retrySync<T extends Outcome>(run: () => T, sleepSync: (ms: number) => void, tries = 4): T {
  let result = run();
  for (let attempt = 0; attempt < tries - 1; attempt++) {
    if (!isTransientOutcome(result)) return result;
    sleepSync(backoffMs(attempt));
    result = run();
  }
  return result;
}
