// The error of the relay logic. The message never holds a key.
export class RelayError extends Error {
  code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = "RelayError";
    this.code = code;
  }
}
