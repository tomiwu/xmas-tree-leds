// Storage rules: effect versions, the counter and the last board status.
// Kody has no multi-key transaction, so each version has its own key.
import { RelayError } from "./errors.ts";

export interface KeyValue {
  get(key: string): Promise<string | null | undefined>;
  set(key: string, value: string): Promise<void>;
  delete(key: string): Promise<void>;
  keys(prefix: string): Promise<string[]>;
}

export const MAX_VERSIONS = 50;
const ACTIVE = "effect:active";
const COUNTER = "counter";
const STATUS = "board:status";

export interface Version {
  id: string;
  time: string;
  note: string;
  commands: string[];
}

const versionKey = (id: string) => `effect:${id}`;

// The ids sort by time, oldest first.
export async function versionIds(kv: KeyValue): Promise<string[]> {
  const keys = await kv.keys("effect:");
  return keys
    .filter((key) => key !== ACTIVE)
    .map((key) => key.slice("effect:".length))
    .sort();
}

async function freeId(kv: KeyValue, now: number): Promise<string> {
  const id = now.toString(36).padStart(9, "0");
  return (await kv.get(versionKey(id))) == null ? id : freeId(kv, now + 1);
}

export async function saveVersion(kv: KeyValue, commands: string[], note: string, now: number): Promise<Version> {
  const id = await freeId(kv, now);
  const version = { id, time: new Date(now).toISOString(), note, commands };
  await kv.set(versionKey(id), JSON.stringify(version));
  await kv.set(ACTIVE, id);
  const ids = await versionIds(kv);
  await Promise.all(ids.slice(0, Math.max(0, ids.length - MAX_VERSIONS)).map((old) => kv.delete(versionKey(old))));
  return version;
}

export async function getVersion(kv: KeyValue, id: string): Promise<Version | null> {
  const text = await kv.get(versionKey(id));
  return text == null ? null : (JSON.parse(text) as Version);
}

export async function listVersions(kv: KeyValue): Promise<Version[]> {
  const found = await Promise.all((await versionIds(kv)).map((id) => getVersion(kv, id)));
  return found.filter((version): version is Version => version !== null);
}

export async function activeVersion(kv: KeyValue): Promise<Version | null> {
  const id = await kv.get(ACTIVE);
  return id == null ? null : getVersion(kv, id);
}

export async function setActive(kv: KeyValue, id: string): Promise<void> {
  await kv.set(ACTIVE, id);
}

// The version before the active one. It is an error when there is none.
export async function previousId(kv: KeyValue): Promise<string> {
  const ids = await versionIds(kv);
  const active = await kv.get(ACTIVE);
  const before = active == null ? undefined : ids[ids.indexOf(active) - 1];
  if (before === undefined) throw new RelayError("no_previous", "there is no previous version");
  return before;
}

export async function readCounter(kv: KeyValue): Promise<number> {
  const value = Number(await kv.get(COUNTER) ?? 0);
  if (!Number.isSafeInteger(value) || value < 0) throw new RelayError("bad_counter", "the stored counter is damaged");
  return value;
}

// Reserve `count` counters. Return the first one. A lost update is possible
// when two calls run together. The board then answers `replay` and the relay retries.
export async function reserveCounters(kv: KeyValue, count: number): Promise<number> {
  const last = await readCounter(kv);
  await kv.set(COUNTER, String(last + count));
  return last + 1;
}

export async function raiseCounter(kv: KeyValue, floor: number): Promise<void> {
  await kv.set(COUNTER, String(Math.max(await readCounter(kv), floor)));
}

export interface StoredStatus {
  time: number;
  frame: Record<string, string | number | boolean>;
}

export async function saveStatus(kv: KeyValue, status: StoredStatus): Promise<void> {
  await kv.set(STATUS, JSON.stringify(status));
}

export async function loadStatus(kv: KeyValue): Promise<StoredStatus | null> {
  const text = await kv.get(STATUS);
  return text == null ? null : (JSON.parse(text) as StoredStatus);
}
