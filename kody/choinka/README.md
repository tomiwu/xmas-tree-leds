# @tomiwu/choinka

This folder holds the source of the Kody package `@tomiwu/choinka`. It is the relay of ADR 0003 ([remote effects](../../docs/adr/0003-remote-effects.md)).

The board connects out to `wss://<app host>/ws/board`. The bot calls an export. The app signs the commands and pushes them to the board.

## Exports

| Export | Result |
|--------|--------|
| `setEffect(params, note?)` | Makes the command lines, signs them, pushes them, saves a version and returns the version id. The note has 200 characters or less. |
| `status()` | The last status frame of the board, its age in seconds, the remote state (`online`, `offline` or `unknown`) and the active version. |
| `rollback(id?)` | Sends the commands of a version again and marks it active. Without an id, it uses the version before the active one. |
| `listEffects()` | The saved versions: id, time and note. |

The parameters of `setEffect` are `effect`, `palette`, `color_a`, `color_b`, `scale_mm`, `seed`, `speed` and `brightness`. The app turns them into commands (`effect fire`, `color a ff0000` and so on). An unknown parameter or a bad value is an error. The app signs nothing in this case.

## Rules

- The allow list is `on`, `off`, `effect`, `brightness`, `speed`, `color`, `scale`, `seed`, `palette`, `auto` and `status`. Each command is checked before the app signs it. This is also true for the commands of a stored version.
- The key is the Kody secret `choinkaRemoteKey-xmas-tree-leds`: 64 hex characters. The code and the tests have no real key. No log line and no stored value has the key.
- The counter is in the storage key `counter`. One call reserves one counter for each command. When the board answers `replay`, the app raises the counter and sends the active version again. It does this at most once in 10 s. The `seq` of the frame must be an integer and at most 100 above the own counter.
- The app keeps 50 versions. One storage key holds one version: `effect:<id>`. The key `effect:active` holds the active id.
- The status frames of the board are not signed. The socket is public. The app keeps only known small fields. Do not trust a status frame for a decision.
- A version holds the commands that the call sent. A rollback does not restore a setting that the version did not set.

## Tests

Run `scripts/kody-tests.sh` from the repository root. It needs Node 22.18 or newer. The tests use fakes and need no Kody and no network. CI runs them in the job `test`.

## Deployment

The project bot deploys this package by hand. The loop does not deploy it. `src/app.ts` is the only file that uses the Kody host API. Its names for storage, secrets and realtime are an assumption. The project bot checks them when it deploys. The approval of the public app and of anonymous two-way realtime is a step for Tomasz in Kody.
