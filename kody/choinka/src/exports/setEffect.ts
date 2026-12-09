import { relay } from "../host.ts";
import { RelayError } from "../logic/errors.ts";
import type { EffectParams } from "../logic/params.ts";

/**
 * Send an effect to the tree and save it as a new version. Call it to change the look of the tree.
 * @param input Effect parameters (`effect`, `palette`, `color_a`, `color_b`, `scale_mm`, `seed`, `speed`, `brightness`), a `program` (source text, see docs/program.md) or a `programAction` (`run` or `clear`), an optional `note` and an optional `dryRun`. With `dryRun: true` the call only lists the commands. It signs and sends nothing.
 * @returns The id of the new version, or the commands for a dry run.
 * @example
 * import setEffect from "kody:@tomiwu/choinka/setEffect";
 * await setEffect({ effect: "snow", note: "winter" });
 */
export default async function setEffect(input: EffectParams & { note?: string; dryRun?: boolean }): Promise<{ id: string } | { dryRun: true; commands: string[] }> {
  if (typeof input !== "object" || input === null) throw new RelayError("empty", "give at least one parameter");
  const { note, dryRun, ...params } = input;
  if (dryRun === true) return { dryRun: true, commands: relay.planEffect(params) };
  return { id: await relay.setEffect(params, note) };
}
