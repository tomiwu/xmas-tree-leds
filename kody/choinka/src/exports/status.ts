import { relay } from "../host.ts";

/**
 * Read the last status frame of the board. Call it to see if the board is online and which effect runs.
 * @returns `board` (last frame), `age_s`, `remote` ("online", "offline" or "unknown") and `active` (the saved version).
 * @example
 * import status from "kody:@tomiwu/choinka/status";
 * const state = await status();
 */
export default async function status() {
  return relay.status();
}
