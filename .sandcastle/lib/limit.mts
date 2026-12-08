// Classify agent failures and read the reset time of a vendor 5-hour or weekly limit.
export type Failure = "runtime" | "limit" | "other";

const RUNTIME = /crun:|OCI runtime|container state improper|no such container|error opening file|exited with code 127/i;
const LIMIT = /hit your (?:[\w-]+ ){0,2}limit|(?:5-hour|five-hour|weekly|usage|rate) limit|quota|out of (?:fast )?requests|limit reached|credit balance|insufficient (?:credit|quota)/i;
export const MODEL_NOT_AVAILABLE = /not included in your (?:weekly )?usage|ActionRequiredError|model not found|invalid model|unknown model/i;

// A container fault is not a limit: check it first (lesson of 2026-11-27).
export function classifyFailure(text: string): Failure {
  if (RUNTIME.test(text)) return "runtime";
  return LIMIT.test(text) ? "limit" : "other";
}

const MONTHS = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const RESET = /resets?\s+(?:at\s+)?(?:([A-Za-z]{3,9})\s+(\d{1,2}),?\s+(?:at\s+)?)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)\s*(?:\(([^)]+)\))?/i;

interface Wall { y: number; mo: number; d: number; h: number; mi: number }

function offsetMs(date: Date, tz: string): number {
  const parts = new Intl.DateTimeFormat("en-US", {
    timeZone: tz, hourCycle: "h23", year: "numeric", month: "numeric", day: "numeric",
    hour: "numeric", minute: "numeric", second: "numeric",
  }).formatToParts(date);
  const v = Object.fromEntries(parts.map((p) => [p.type, Number(p.value)]));
  return Date.UTC(v.year, v.month - 1, v.day, v.hour, v.minute, v.second) - Math.floor(date.getTime() / 1000) * 1000;
}

export function wallToUtc(w: Wall, tz: string): Date {
  const guess = Date.UTC(w.y, w.mo, w.d, w.h, w.mi);
  const first = guess - offsetMs(new Date(guess), tz);
  return new Date(guess - offsetMs(new Date(first), tz));
}

function todayIn(now: Date, tz: string): { y: number; mo: number; d: number } {
  const parts = new Intl.DateTimeFormat("en-US", { timeZone: tz, year: "numeric", month: "numeric", day: "numeric" }).formatToParts(now);
  const v = Object.fromEntries(parts.map((p) => [p.type, Number(p.value)]));
  return { y: v.year, mo: v.month - 1, d: v.day };
}

function hour24(hour: number, meridiem: string): number {
  return (hour % 12) + (meridiem.toLowerCase() === "pm" ? 12 : 0);
}

function pick(m: RegExpMatchArray, now: Date, tz: string): Date | undefined {
  const day = todayIn(now, tz);
  const h = hour24(Number(m[3]), m[5]);
  const mi = Number(m[4] ?? "0");
  const month = m[1] ? MONTHS.indexOf(m[1].slice(0, 3).toLowerCase()) : -1;
  if (m[1] && month < 0) return undefined;
  if (m[1]) {
    const dated = wallToUtc({ y: day.y, mo: month, d: Number(m[2]), h, mi }, tz);
    return dated.getTime() < now.getTime() - 86_400_000 ? wallToUtc({ y: day.y + 1, mo: month, d: Number(m[2]), h, mi }, tz) : dated;
  }
  const today = wallToUtc({ ...day, h, mi }, tz);
  return today.getTime() > now.getTime() ? today : wallToUtc({ ...day, d: day.d + 1, h, mi }, tz);
}

// Text like "resets 5am (UTC)", "resets 3:30pm (Europe/Warsaw)" or "resets Dec 9, 5am (UTC)".
// Returns undefined when the text has no readable reset time.
export function parseResetTime(text: string, now: Date = new Date()): Date | undefined {
  const m = text.match(RESET);
  if (!m) return undefined;
  try {
    return pick(m, now, m[6]?.trim() || "UTC");
  } catch {
    return undefined;
  }
}

export function formatWarsaw(date: Date): string {
  return new Intl.DateTimeFormat("en-GB", {
    timeZone: "Europe/Warsaw", dateStyle: "medium", timeStyle: "short",
  }).format(date) + " (Europe/Warsaw)";
}
