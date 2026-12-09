// The relay logic. It has no Kody import. The ports hide storage, realtime and the signing key.
import { assertAllowed } from "./allow.ts";
import { KEY_ID, type Signer, sealWith } from "./envelope.ts";
import { RelayError } from "./errors.ts";
import { type EffectParams, commandsFor } from "./params.ts";
import * as store from "./store.ts";

export interface Ports {
  storage: store.KeyValue;
  broadcast(envelope: string): Promise<void> | void;
  // Sign a text with HMAC-SHA256 and give the MAC as hex. The relay never sees the key.
  sign: Signer;
  now(): number;
  log(line: string): void;
}

// The board sends a status frame each 60 s. After 120 s the board is offline.
const ONLINE_S = 120;
// The relay accepts a `seq` of the board only when it is not far above the own counter.
const MAX_JUMP = 100;
const NOTE_MAX = 200;
// The relay retries after a `replay` at most once in this time.
const RETRY_GAP_MS = 10_000;
const RETRY_KEY = "retry:time";
const FRAME_FIELDS = [
  "t", "seq", "result", "effect", "brightness", "speed", "scale_mm", "seed", "palette",
  "color_a", "color_b", "prog", "on", "uptime_s", "fw",
];

// Keep only known fields with small plain values. The socket is public.
export function parseStatus(text: string): store.StoredStatus["frame"] | null {
  let data: unknown;
  try {
    data = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof data !== "object" || data === null || (data as { t?: unknown }).t !== "status") return null;
  const frame: store.StoredStatus["frame"] = {};
  for (const [key, value] of Object.entries(data)) {
    const plain = ["string", "number", "boolean"].includes(typeof value);
    if (FRAME_FIELDS.includes(key) && plain && String(value).length <= 64) frame[key] = value;
  }
  return frame;
}

export function createRelay(ports: Ports) {
  const kv = ports.storage;

  async function push(commands: string[]): Promise<void> {
    commands.forEach(assertAllowed);
    const first = await store.reserveCounters(kv, commands.length);
    for (const [i, command] of commands.entries()) {
      await ports.broadcast(await sealWith(ports.sign, KEY_ID, first + i, command));
    }
    ports.log(`push: ${commands.length} commands, counters ${first} to ${first + commands.length - 1}`);
  }

  // The commands that `setEffect` would send. It signs and sends nothing.
  function planEffect(params: EffectParams): string[] {
    const commands = commandsFor(params);
    commands.forEach(assertAllowed);
    return commands;
  }

  // The commands that `rollback` would send. It signs and sends nothing.
  async function planRollback(id?: string): Promise<string[]> {
    const version = await store.getVersion(kv, id ?? (await store.previousId(kv)));
    if (version === null) throw new RelayError("no_version", "the version does not exist");
    version.commands.forEach(assertAllowed);
    return version.commands;
  }

  async function setEffect(params: EffectParams, note = ""): Promise<string> {
    const commands = commandsFor(params);
    if (typeof note !== "string" || note.length > NOTE_MAX) {
      throw new RelayError("bad_param", "the note must be text of 200 characters or less");
    }
    await push(commands);
    return (await store.saveVersion(kv, commands, note, ports.now())).id;
  }

  async function rollback(id?: string): Promise<string> {
    const target = id ?? (await store.previousId(kv));
    const version = await store.getVersion(kv, target);
    if (version === null) throw new RelayError("no_version", "the version does not exist");
    await push(version.commands);
    await store.setActive(kv, version.id);
    return version.id;
  }

  async function listEffects(): Promise<Pick<store.Version, "id" | "time" | "note">[]> {
    const versions = await store.listVersions(kv);
    return versions.map(({ id, time, note }) => ({ id, time, note }));
  }

  async function status() {
    const saved = await store.loadStatus(kv);
    const age = saved === null ? null : Math.max(0, Math.round((ports.now() - saved.time) / 1000));
    const remote = age === null ? "unknown" : age <= ONLINE_S ? "online" : "offline";
    return { board: saved?.frame ?? null, age_s: age, remote, active: await store.activeVersion(kv) };
  }

  // A replay frame can come while a push is not complete. Thus the seq can be
  // lower than the own counter. The relay then sends the active version again.
  // The seq must be a safe integer: a fraction in the counter stops all pushes.
  async function retryAfterReplay(seq: unknown): Promise<void> {
    const counter = await store.readCounter(kv);
    const near = Number.isSafeInteger(seq) && (seq as number) >= 0 && (seq as number) - counter <= MAX_JUMP;
    const last = Number(await kv.get(RETRY_KEY) ?? 0);
    const active = await store.activeVersion(kv);
    if (!near || active === null || ports.now() - last < RETRY_GAP_MS) return;
    await kv.set(RETRY_KEY, String(ports.now()));
    await store.raiseCounter(kv, seq as number);
    await push(active.commands);
  }

  // A frame comes from a public socket. An error does not go back to the realtime hook.
  async function onBoardMessage(text: string): Promise<void> {
    const frame = parseStatus(text);
    if (frame === null) return;
    try {
      await store.saveStatus(kv, { time: ports.now(), frame });
      if (frame.result === "replay") await retryAfterReplay(frame.seq);
    } catch (error) {
      ports.log(`board frame: ${error instanceof RelayError ? error.code : "error"}`);
    }
  }

  return { setEffect, status, rollback, listEffects, planEffect, planRollback, onBoardMessage };
}
