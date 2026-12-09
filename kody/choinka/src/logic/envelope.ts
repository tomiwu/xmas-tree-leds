// The signed envelope of ADR 0003: `v1 <key_id> <counter> <mac> <command>`.
// MAC = HMAC-SHA256 over `v1\n<key_id>\n<counter>\n<command>`. The key has 32 bytes.
import { createHmac } from "node:crypto";
import { RelayError } from "./errors.ts";

export const KEY_ID = 1;
const KEY_ID_MAX = 99;
const KEY_HEX = /^[0-9a-fA-F]{64}$/;

export function hmacHex(key: Uint8Array, text: string): string {
  return createHmac("sha256", key).update(text, "utf8").digest("hex");
}

// Read the secret as 64 hex characters. The error text does not show the value.
export function parseKey(hex: string | undefined | null): Uint8Array {
  if (typeof hex !== "string" || !KEY_HEX.test(hex.trim())) {
    throw new RelayError("bad_key", "the remote key must be 64 hex characters");
  }
  return Uint8Array.from(Buffer.from(hex.trim(), "hex"));
}

export function macInput(keyId: number, counter: number, command: string): string {
  return `v1\n${keyId}\n${counter}\n${command}`;
}

// A signer gives the MAC of a text as hex. Kody holds the key and never shows it to code.
export type Signer = (message: string) => Promise<string>;

function checkFields(keyId: number, counter: number): void {
  if (!Number.isInteger(keyId) || keyId < 0 || keyId > KEY_ID_MAX) {
    throw new RelayError("bad_key_id", "the key id must be 0 to 99");
  }
  if (!Number.isSafeInteger(counter) || counter < 1) {
    throw new RelayError("bad_counter", "the counter must be a positive integer");
  }
}

export function seal(key: Uint8Array, keyId: number, counter: number, command: string): string {
  checkFields(keyId, counter);
  const mac = hmacHex(key, macInput(keyId, counter, command));
  return `v1 ${keyId} ${counter} ${mac} ${command}`;
}

export async function sealWith(sign: Signer, keyId: number, counter: number, command: string): Promise<string> {
  checkFields(keyId, counter);
  const mac = await sign(macInput(keyId, counter, command));
  if (typeof mac !== "string" || !/^[0-9a-f]{64}$/.test(mac)) {
    throw new RelayError("bad_key", "the signer did not give a MAC of 64 hex characters");
  }
  return `v1 ${keyId} ${counter} ${mac} ${command}`;
}
