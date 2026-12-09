# @tomiwu/choinka (agent notes)

## Imports

```ts
import setEffect from "kody:@tomiwu/choinka/setEffect";
import status from "kody:@tomiwu/choinka/status";
import rollback from "kody:@tomiwu/choinka/rollback";
import listEffects from "kody:@tomiwu/choinka/listEffects";
```

## Smoke tests

- `status()` reads the last status frame of the board. It sends nothing.
- `setEffect({ effect: "snow" })` signs `effect snow` and pushes it. Run `status()` after 2 s and check `board.effect`.
- `rollback()` sends the version before the active one again.

## Edge cases

- Run the exports only from a saved-package context (`execute` with a static import). `runtime.realtime.broadcast` fails in ad hoc code.
- An unknown parameter or a bad value is an error, and nothing is signed.
- The board must be connected. When `status().remote` is `offline`, the push goes nowhere.
