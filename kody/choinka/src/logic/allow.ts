// The allow list of remote commands. It is the same list as in the firmware (docs/api.md).
import { RelayError } from "./errors.ts";

export const ALLOWED: readonly string[] = [
  "on",
  "off",
  "effect",
  "brightness",
  "speed",
  "color",
  "scale",
  "seed",
  "palette",
  "auto",
  "status",
  "prog",
  "text",
  "textmode",
  "textsurface",
  "textspin",
  "textpos",
  "textdir",
  "textfront",
];

// The firmware limit of one command in bytes: `prog set ` and a program of 2048 bytes.
export const COMMAND_MAX = 2064;

const PLAIN = /^[\x21-\x7e]+( [\x21-\x7e]+)*$/;

export function assertAllowed(command: string): void {
  if (typeof command !== "string" || command.length > COMMAND_MAX || !PLAIN.test(command)) {
    throw new RelayError("bad_command", `the command is not plain text of ${COMMAND_MAX} bytes or less`);
  }
  const name = command.split(" ")[0] ?? "";
  if (!ALLOWED.includes(name)) {
    throw new RelayError("not_allowed", `the command "${name}" is not on the allow list`);
  }
}
