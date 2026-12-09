// Fakes for the tests. They need no Kody and no network.
import { hmacHex, parseKey } from "../src/logic/envelope.ts";
import { createRelay } from "../src/logic/relay.ts";
import type { KeyValue } from "../src/logic/store.ts";

// A fake key. It is not a real secret.
export const FAKE_KEY_HEX = "ab".repeat(32);

export function fakeStorage(): KeyValue & { map: Map<string, string> } {
  const map = new Map<string, string>();
  return {
    map,
    get: async (key) => map.get(key),
    set: async (key, value) => void map.set(key, value),
    delete: async (key) => void map.delete(key),
    keys: async (prefix) => [...map.keys()].filter((key) => key.startsWith(prefix)),
  };
}

export function fakeRelay(start = 1_800_000_000_000, secret = FAKE_KEY_HEX) {
  const storage = fakeStorage();
  const sent: string[] = [];
  const logs: string[] = [];
  const clock = { now: start };
  const relay = createRelay({
    storage,
    broadcast: (envelope) => void sent.push(envelope),
    sign: async (message) => hmacHex(parseKey(secret), message),
    now: () => clock.now,
    log: (line) => void logs.push(line),
  });
  return { relay, storage, sent, logs, clock };
}
