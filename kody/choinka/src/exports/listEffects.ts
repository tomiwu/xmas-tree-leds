import { relay } from "../host.ts";

/**
 * List the saved effect versions, newest last. Call it to pick a version for `rollback`.
 * @returns A list of `{ id, time, note }`.
 * @example
 * import listEffects from "kody:@tomiwu/choinka/listEffects";
 * const versions = await listEffects();
 */
export default async function listEffects() {
  return relay.listEffects();
}
