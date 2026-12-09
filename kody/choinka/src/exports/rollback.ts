import { relay } from "../host.ts";

/**
 * Send an earlier effect version to the tree again. Call it to undo a change.
 * @param input Optional `id` of the version and optional `dryRun`. Without an id, the version before the active one is used. With `dryRun: true` the call only lists the commands.
 * @returns The id of the version that is now active, or the commands for a dry run.
 * @example
 * import rollback from "kody:@tomiwu/choinka/rollback";
 * await rollback({});
 */
export default async function rollback(input: { id?: string; dryRun?: boolean } = {}): Promise<{ id: string } | { dryRun: true; commands: string[] }> {
  const keys = Object.keys(input ?? {}).filter((key) => key !== "id" && key !== "dryRun");
  if (keys.length > 0) throw new Error(`unknown parameter: ${keys[0]}`);
  if (input?.dryRun === true) return { dryRun: true, commands: await relay.planRollback(input.id) };
  return { id: await relay.rollback(input?.id) };
}
