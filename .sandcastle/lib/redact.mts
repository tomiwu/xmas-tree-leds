// Secret redaction for loop logs, status files and crash text (code-rules A3.4).
import { readFileSync, writeFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

const SECRET_NAME = /(TOKEN|KEY|SECRET|PASSWORD|PAT)$/i;
const MIN_SECRET_LENGTH = 12;
const TOKEN_SHAPES: RegExp[] = [
  /github_pat_[A-Za-z0-9_]{20,}/g,
  /gh[pousr]_[A-Za-z0-9]{20,}/g,
  /sk-ant-[A-Za-z0-9_-]{16,}/g,
  /sk-[A-Za-z0-9_-]{24,}/g,
  /xai-[A-Za-z0-9]{20,}/g,
  /Bearer\s+[A-Za-z0-9._~+/=-]{16,}/gi,
];
export const MASK = "[REDACTED]";

function escapeRegExp(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

export function secretValues(env: Record<string, string | undefined>): string[] {
  const values = Object.entries(env)
    .filter(([name, value]) => SECRET_NAME.test(name) && (value ?? "").length >= MIN_SECRET_LENGTH)
    .map(([, value]) => value as string);
  return [...new Set(values)].sort((a, b) => b.length - a.length);
}

export function parseEnvFile(text: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const line of text.split("\n")) {
    const m = line.match(/^\s*([A-Za-z_][A-Za-z0-9_]*)=(.*)$/);
    if (m) out[m[1]] = m[2].replace(/^(['"])(.*)\1$/, "$2");
  }
  return out;
}

export function redact(text: string, secrets: string[]): string {
  let out = text;
  for (const secret of secrets) out = out.replace(new RegExp(escapeRegExp(secret), "g"), MASK);
  for (const shape of TOKEN_SHAPES) out = out.replace(shape, MASK);
  return out;
}

type Writable = { write: (chunk: unknown, ...rest: unknown[]) => boolean };

// Replace stream.write so that everything the process prints passes the redaction.
export function wrapStream(stream: Writable, secrets: string[]): void {
  const original = stream.write.bind(stream);
  stream.write = (chunk: unknown, ...rest: unknown[]) => {
    const text = typeof chunk === "string" ? chunk : Buffer.from(chunk as Uint8Array).toString("utf8");
    return original(redact(text, secrets), ...rest);
  };
}

export function redactFileInPlace(path: string, secrets: string[]): boolean {
  const before = readFileSync(path, "utf8");
  const after = redact(before, secrets);
  if (after === before) return false;
  writeFileSync(path, after);
  return true;
}

// Redact every log file changed since `sinceMs`. Returns the number of files rewritten.
export function redactFolder(dir: string, secrets: string[], sinceMs: number): number {
  let changed = 0;
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    const info = statSync(path);
    if (info.isFile() && info.mtimeMs >= sinceMs && redactFileInPlace(path, secrets)) changed++;
  }
  return changed;
}
