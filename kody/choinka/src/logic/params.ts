// Turn the parameters of an effect into command lines. The order matters:
// `palette` sets both colours, so `color a` and `color b` come after it.
import { RelayError } from "./errors.ts";

export interface EffectParams {
  effect?: string;
  palette?: string;
  color_a?: string;
  color_b?: string;
  scale_mm?: number;
  seed?: number;
  speed?: number;
  brightness?: number;
  /** Source text of a program (docs/program.md). 2048 bytes or less after the app makes it one line. */
  program?: string;
  /** `run` starts the saved program again. `clear` deletes it. */
  programAction?: string;
}

// The longest program in bytes (the firmware limit `SOURCE_MAX`).
export const PROGRAM_MAX = 2048;

// Make a program one line: the envelope has no line breaks. The language has
// no strings, thus `//` always starts a comment. Block comments go first, so
// that a `//` in a block comment does not cut its end. The tree reports an
// open `/*` as an error.
export function oneLine(source: string): string {
  return source
    .replace(/\/\*[\s\S]*?\*\//g, " ")
    .replace(/\/\/[^\n]*/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

const isProgram = (v: unknown) =>
  typeof v === "string" && /^[\x20-\x7e\t\r\n]*$/.test(v) && oneLine(v).length > 0 && oneLine(v).length <= PROGRAM_MAX;

type Rule = [key: keyof EffectParams, valid: (value: unknown) => boolean, line: (value: never) => string];

const isName = (v: unknown) => typeof v === "string" && /^[a-z0-9_]{1,32}$/.test(v);
const isHex = (v: unknown) => typeof v === "string" && /^#?[0-9a-fA-F]{6}$/.test(v);
const isInt = (min: number, max: number) => (v: unknown) =>
  typeof v === "number" && Number.isInteger(v) && v >= min && v <= max;
const hex = (v: string) => v.replace("#", "").toLowerCase();

const RULES: Rule[] = [
  ["effect", isName, (v: string) => `effect ${v}`],
  ["palette", isName, (v: string) => `palette ${v}`],
  ["color_a", isHex, (v: string) => `color a ${hex(v)}`],
  ["color_b", isHex, (v: string) => `color b ${hex(v)}`],
  ["scale_mm", isInt(50, 10000), (v: number) => `scale ${v}`],
  ["seed", isInt(0, 4294967295), (v: number) => `seed ${v}`],
  ["speed", isInt(0, 100), (v: number) => `speed ${v}`],
  ["brightness", isInt(0, 100), (v: number) => `brightness ${v}`],
  ["program", isProgram, (v: string) => `prog set ${oneLine(v)}`],
  ["programAction", (v) => v === "run" || v === "clear", (v: string) => `prog ${v}`],
];

function lineFor(rule: Rule, params: Record<string, unknown>): string[] {
  const [key, valid, line] = rule;
  const value = params[key];
  if (value === undefined) return [];
  if (!valid(value)) throw new RelayError("bad_param", `the value of ${key} is not valid`);
  return [line(value as never)];
}

export function commandsFor(params: EffectParams): string[] {
  if (typeof params !== "object" || params === null) throw new RelayError("empty", "give at least one parameter");
  const known = RULES.map((rule) => rule[0] as string);
  const unknown = Object.keys(params).filter((key) => !known.includes(key));
  if (unknown.length > 0) throw new RelayError("unknown_param", `unknown parameter: ${unknown[0]}`);
  const lines = RULES.flatMap((rule) => lineFor(rule, params as Record<string, unknown>));
  if (lines.length === 0) throw new RelayError("empty", "give at least one parameter");
  return lines;
}
