// The Kody host glue. It is the only file with a `kody:runtime` import.
// The relay logic is in ./logic/ and has no Kody import.
import runtime, { credential, packageStorage } from "kody:runtime";
import { createRelay } from "./logic/relay.ts";
import type { KeyValue } from "./logic/store.ts";

// The name of the Key in Kody. It is also the slot in `kody.credentials` of package.json.
export const KEY_NAME = "choinkaRemoteKey-xmas-tree-leds";
// The board connects to `/ws/board`. The facet name is `board`.
export const BOARD_FACET = "board";
// `sign` needs a host name, also for HMAC. The text is only a label. Nothing is sent to it.
const SIGN_HOST = "choinka--tomiwu.kody.run";

const storage: KeyValue = {
  get: async (key) => {
    const value = await packageStorage().get(key);
    return value == null ? undefined : String(value);
  },
  set: async (key, value) => {
    await packageStorage().set(key, value);
  },
  delete: async (key) => {
    await packageStorage().delete(key);
  },
  keys: async (prefix) => (await packageStorage().list({ prefix })).map((entry: { key: string }) => entry.key),
};

export const relay = createRelay({
  storage,
  broadcast: async (envelope) => {
    await runtime.realtime.broadcast({ data: envelope, facet: BOARD_FACET });
  },
  sign: async (message) => {
    const key = await credential(KEY_NAME);
    return key.sign({ type: "hmac", algorithm: "hmac-sha256", message, encoding: "hex", host: SIGN_HOST });
  },
  now: () => Date.now(),
  log: (line) => console.log(line),
});
