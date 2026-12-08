// The Kody glue of @tomiwu/choinka. The logic is in ./logic/ and has no Kody import.
// The project bot deploys this file by hand (ADR 0003). The names of the Kody
// host API below are an assumption. The project bot checks them at deploy time.
import { createRelay } from "./logic/relay.ts";
import type { KeyValue } from "./logic/store.ts";

const SECRET_NAME = "choinkaRemoteKey-xmas-tree-leds";

interface KodyHost {
  packageStorage(): {
    get(key: string): Promise<unknown>;
    set(key: string, value: unknown): Promise<void>;
    delete(key: string): Promise<void>;
    list(options: { prefix: string }): Promise<{ key: string }[]>;
  };
  packageSecrets: { get(name: string): Promise<string | undefined> };
  realtime: { broadcast(channel: string, data: string): Promise<void> };
}

const host = globalThis as unknown as KodyHost;

const storage: KeyValue = {
  get: async (key) => {
    const value = await host.packageStorage().get(key);
    return value == null ? null : String(value);
  },
  set: (key, value) => host.packageStorage().set(key, value),
  delete: (key) => host.packageStorage().delete(key),
  keys: async (prefix) => (await host.packageStorage().list({ prefix })).map((entry) => entry.key),
};

const relay = createRelay({
  storage,
  broadcast: (envelope) => host.realtime.broadcast("board", envelope),
  secret: () => host.packageSecrets.get(SECRET_NAME),
  now: () => Date.now(),
  log: (line) => console.log(line),
});

export const { setEffect, status, rollback, listEffects } = relay;

// Realtime hook: a text frame from the board.
export const onBoardMessage = relay.onBoardMessage;

// Fetch handler: a short text for a browser. The socket is `/ws/board`.
export default {
  fetch(request: Request): Response {
    const path = new URL(request.url).pathname;
    return path === "/" ? new Response("choinka relay\n") : new Response("not found\n", { status: 404 });
  },
};
