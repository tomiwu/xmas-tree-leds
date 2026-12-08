// Retry transient GitHub and git network errors with backoff.
export const TRANSIENT = new RegExp([
  "HTTP 5\\d\\d", "HTTP 429", "\\b50[0234]\\b", "rate limit", "timed? ?out", "ECONNRESET", "ETIMEDOUT", "EAI_AGAIN",
  "connection (?:reset|refused)", "could not resolve", "TLS", "\\bEOF\\b", "temporar", "server error",
  "Bad Gateway", "Service Unavailable", "RPC failed", "unexpected disconnect",
].join("|"), "i");

export function isTransient(text: string): boolean {
  return TRANSIENT.test(text);
}

export function backoffMs(attempt: number, baseMs = 2_000, capMs = 60_000): number {
  return Math.min(capMs, baseMs * 2 ** attempt);
}

export interface Outcome { status: number | null; stderr: string }

export function retrySync<T extends Outcome>(run: () => T, sleepSync: (ms: number) => void, tries = 4): T {
  let result = run();
  for (let attempt = 0; attempt < tries - 1; attempt++) {
    if (result.status === 0 || !isTransient(result.stderr ?? "")) return result;
    sleepSync(backoffMs(attempt));
    result = run();
  }
  return result;
}
