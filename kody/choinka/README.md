# @tomiwu/choinka

This folder holds the source of the Kody package `@tomiwu/choinka`. It is the relay of ADR 0003 ([remote effects](../../docs/adr/0003-remote-effects.md)).

## Intent

The tree has no public address. This package gives it one. The board connects out to the app, and the bot sends signed commands through the app. Success: the bot changes the effect of the tree with one call, and nobody who lacks the key can change it.

The board connects out to `wss://<app host>/ws/board`. The bot calls an export. The app signs the commands and pushes them to the board.

## Exports

| Export | Result |
|--------|--------|
| `setEffect(params, note?)` | Makes the command lines, signs them, pushes them, saves a version and returns the version id. The note has 200 characters or less. |
| `status()` | The last status frame of the board, its age in seconds, the remote state (`online`, `offline` or `unknown`) and the active version. |
| `rollback(id?)` | Sends the commands of a version again and marks it active. Without an id, it uses the version before the active one. |
| `listEffects()` | The saved versions: id, time and note. |

The parameters of `setEffect` are `effect`, `palette`, `color_a`, `color_b`, `scale_mm`, `seed`, `speed`, `brightness`, `program` and `programAction`. The app turns them into commands (`effect fire`, `color a ff0000` and so on). An unknown parameter or a bad value is an error. The app signs nothing in this case.

## Rules

- The allow list is `on`, `off`, `effect`, `brightness`, `speed`, `color`, `scale`, `seed`, `palette`, `auto`, `status` and `prog`. One command has 2064 bytes or less. Each command is checked before the app signs it. This is also true for the commands of a stored version.
- The key is the Kody secret `choinkaRemoteKey-xmas-tree-leds`: 64 hex characters. The code and the tests have no real key. No log line and no stored value has the key.
- The counter is in the storage key `counter`. One call reserves one counter for each command. When the board answers `replay`, the app raises the counter and sends the active version again. It does this at most once in 10 s. The `seq` of the frame must be an integer and at most 100 above the own counter.
- The app keeps 50 versions. One storage key holds one version: `effect:<id>`. The key `effect:active` holds the active id.
- The status frames of the board are not signed. The socket is public. The app keeps only known small fields. Do not trust a status frame for a decision.
- A version holds the commands that the call sent. A rollback does not restore a setting that the version did not set.

## How the bot sends a command

Run an export from a saved-package context. Use the CLI `kody execute --invoke` or the Kody MCP tool `execute`. Do not use ad hoc code that calls `realtime` itself.

1. Read the state: `kody execute --invoke kody:@tomiwu/choinka/status`. The result has `remote` (`online` when the last frame is 120 s old or less), `age_s` and `board` (the last frame with `effect`, `result` and `seq`). Write down `board.effect` to go back later.
2. Look at the commands first: `kody execute --invoke kody:@tomiwu/choinka/setEffect --params '{"effect":"snow","dryRun":true}'`. The result lists the commands. Nothing is signed or sent.
3. Send: `kody execute --invoke kody:@tomiwu/choinka/setEffect --params '{"effect":"snow","note":"test"}'`. The result is `{ "id": "<version id>" }`.
4. Check: after 2 s read `http://<board ip>/api/state` (field `effect`) or call `status` again.
5. Go back: call `setEffect` with the old effect, or `rollback` with no id to send the version before the active one. `rollback` also accepts `dryRun`.

In the MCP tool `execute`, use the same exports with a static import: `import setEffect from "kody:@tomiwu/choinka/setEffect"; return await setEffect({ effect: "snow" });`.

Rules for the bot:

- Send small changes. Use only the parameters of `setEffect`. The allow list blocks all other commands.
- The status of the board is not signed. Use it to show, not to decide.
- Do not print the key. The key file on the box is `/workspace/xmas-tree-leds-secrets/choinka-remote-key` (mode 600). Pass it to a tool only from the file.
- To change the key: make a new key, save the Kody package secret `choinkaRemoteKey-xmas-tree-leds` (scope `package`) from the file, and send the same key to the board with `POST /api/remote-key` (body from the file). Do both steps one after the other. Until both are done, the board answers `bad_mac`.

## How the bot sends a program

A program is an effect as source text (language reference: [program.md](../../docs/program.md)). The tree compiles it. No new firmware is necessary.

1. Check the program on the box first. The relay does not send the compile error back. Use the same compiler: `cargo run -p tree-core --features std,alloc --example prog_preview -- <program.js> <out.ppm> [map.bin]`. It prints the error, or it writes one front view for each frame.
2. Look at the command: `kody execute --invoke kody:@tomiwu/choinka/setEffect --params '{"program":"<source>","dryRun":true}'`. The app removes the comments and makes the program one line (the envelope has no line breaks). The language has no strings, thus `//` always starts a comment.
3. Send it without `dryRun`. The tree runs the program as "pending". After 10 s of good frames it is "good". An error, slow frames or a restart within the 10 s go back to the good program.
4. Check `status`: the frame of the board has `prog` (for example `pending:1a2b3c4d` or `good:1a2b3c4d`). The id is the CRC-32 of the one-line text.
5. `{"programAction":"clear"}` deletes the program. `{"effect":"snow"}` stops it. `{"programAction":"run"}` starts it again.

## Tests

Run `scripts/kody-tests.sh` from the repository root. It needs Node 22.18 or newer. The tests use fakes and need no Kody and no network. CI runs them in the job `test`.

## Deployment

The Kody package is `@tomiwu/choinka`. The app URL is `https://choinka--tomiwu.kody.run`. The board connects to `wss://choinka--tomiwu.kody.run/ws/board`.

The package source is the content of this folder. The project bot pushes it to the Kody git remote of the package and publishes it (`kody package publish`). The loop does not deploy it.

- The key is a package secret (name `choinkaRemoteKey-xmas-tree-leds`). Kody never shows its value to code. The app signs through `credential(name).sign` (HMAC-SHA256, hex).
- `src/host.ts` is the only file with a `kody:runtime` import. `src/app.ts` has the realtime hook `handleRealtimeEvent` and the fetch handler.
- `credential(name).sign` needs a host name, also for HMAC. The Key must have that host in its allowed hosts, or `sign` fails with "This credential has no hosts". The host is `choinka--tomiwu.kody.run`. Nothing is sent to it. Only the owner can add it, on the Credentials page of Kody (Edit hosts) or through `/@tomiwu/-/connect/secrets?names=choinkaRemoteKey-xmas-tree-leds&hosts=choinka--tomiwu.kody.run`.
- The app needs two approvals by the owner in Kody: internet-visible, and anonymous two-way realtime (`kody.app.realtime.anonymous`). A new credential need on a published, internet-visible package needs a new approval.
