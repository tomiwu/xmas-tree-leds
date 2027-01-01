# HTTP API for the bot

The routes are in `tree_core::api`. The firmware and `tools/mock-server` use the same code. The list of routes is in `docs/overview.md`.

## API token

The token is optional. With no token, the API is open to all devices on the network.

When a token is set, each request that is not a GET and has a path under `/api/` needs this header:

```
Authorization: Bearer <token>
```

- A request with no token or a wrong token gets status 401 and the body `{"error":"Unauthorized"}`.
- `GET /api/state`, `GET /api/frame`, `GET /api/map` and the page files stay open.
- This applies to `POST /api/cmd`, `POST` and `DELETE` on `/api/map`, `POST /api/ota` and `POST /api/token`.
- The firmware compares the token in constant time.
- The firmware never writes the token or the header in a log line. A denied request gives a line like `api: Post /api/cmd denied, wrong token`.

A token has 8 to 64 visible ASCII characters. It has no space.

### Set the token

There are two ways. The token from the page has priority.

1. Build time: put `CHOINKA_API_TOKEN=<token>` in `.env`. The build puts it in the firmware image. Do not give the image to other people.
2. The page: open Settings and use the field "API token". The page sends `POST /api/token`. The firmware saves the token in flash. An empty field deletes the saved token. The browser keeps a copy of the token in `localStorage` to send it with each request. The control page and the mapping wizard use this copy.

When the token comes from the build, the browser does not have it. Type the token in the field and click "Use in this browser only". The page keeps the token in this browser and does not send it to the tree.

Anyone on the network can set the first token, because the first request has no token to check. Set it right after the first start.

```
curl -X POST --data 's3cret-token-1' http://choinka.local/api/token
```

To change or delete the token, send the old token in the header:

```
curl -X POST -H 'Authorization: Bearer s3cret-token-1' --data 'new-token-value' http://choinka.local/api/token
curl -X POST -H 'Authorization: Bearer new-token-value' --data '' http://choinka.local/api/token
```

The token is plain text on the network (HTTP, not HTTPS). Use it on a trusted Wi-Fi or through a VPN.

## Remote link

The tree can get signed commands from a relay (ADR 0003). The board connects out over WebSocket with TLS. It opens no port.

For the setup steps and for how the bot sends a change, see [the remote control guide](remote.md).

- `POST /api/remote-url` saves the relay URL from the body. The URL starts with `wss://` and has 128 bytes at most. An empty body deletes it. A bad URL gives status 400 with `BadRemoteUrl`.
- `POST /api/remote-key` saves the shared key from the body: 64 hex characters (32 bytes). An empty body deletes it. A bad key gives status 400 with `BadRemoteKey`.
- Both routes need the Bearer token when a token is set.
- `GET /api/state` has `remote_url_set` and `remote_key_set`. It never gives the URL or the key.
- `GET /api/state` also has `"remote"`. The value is `off` (no URL or no key), `connecting`, `connected` or `offline` (set, but not connected, for example on the hotspot). The text of the command `status` has `remote=<value>` at the end.
- The remote task writes the state. The state agrees with the saved settings: without a URL or a key it is `off`. With both, it is never `off`. On the hotspot the task reads no settings, thus the page shows `offline`.
- The page shows the line `Remote: <value>` in the form "Remote". An unknown value shows `Remote: offline`. The page reads the field from the state that it already polls.
- The page has a form "Remote" in Settings. The key field is a password field. The page does not read the key back.

The remote task connects only when the station has a Wi-Fi, the URL is set and the key is set. On the hotspot `Choinka` it does nothing.

Connection rules:

- The client sends a WebSocket ping each 30 s. The board closes the link when no frame comes in 90 s.
- After a close, the board waits 2 s, 4 s, 8 s, up to 300 s, plus a random 0 to 25 percent. A connection of 60 s or more sets the wait back to 2 s.
- The board reconnects after the close of the Kody session (each 24 h).
- A new URL closes the link. The board then connects to the new URL at once. The remote task reads the URL and the key again each second.
- A text frame from the relay is one envelope (`v1 <key_id> <counter> <mac> <command>`). The relay may send only `on`, `off`, `effect`, `brightness`, `speed`, `color`, `scale`, `seed`, `palette`, `auto`, `status`, `prog` and `text`. Other commands give the result `not_allowed`. One command has 2064 bytes or less (a program of 2048 bytes and `prog set `). The envelope has no line breaks: the relay makes a program one line.
- After each envelope, and each 60 s, the board sends one text frame:

```json
{"t":"status","seq":42,"result":"ok","effect":"rainbow_height","brightness":60,"speed":50,"scale_mm":1000,"seed":0,"palette":"custom","color_a":"ffffff","color_b":"000000","prog":"good:1a2b3c4d","on":true,"uptime_s":1234,"fw":"8a95dca0"}
```

- `seq` is the last accepted counter. `result` is `ok`, `bad_mac`, `replay`, `bad_format`, `unknown_key`, `not_allowed`, `store_failed` or the name of the parser error.
- The log lines are `remote: connecting`, `remote: connected`, `remote: disconnected, retry in <n> s` and `remote: envelope <seq> rejected: <reason>`. They have no key, no MAC and no URL.
- With no relay, the tree keeps its last effect and settings. The page, the hotspot and the games work as before.

## Program commands

The bot can send a new effect as a program (source text). The tree compiles it. `POST /api/cmd` takes `prog set <source>`, `prog run`, `prog clear` and `prog list`. `GET /api/prog` gives the source of the saved program. The state has the fields `prog`, `prog_id`, `prog_good` and `prog_failed`. A compile error gives status 400 with `{"error":"Program","kind":"...","line":N,"col":N}`. The longest command body is 2112 bytes. See [program.md](program.md) for the language, the limits and the safety rules.

## Setting commands

`POST /api/cmd` also takes these commands: `pixels <n>`, `order <name>`, `data <khz>`, `current <ma>`, `captive on|off`, `forget map` and `forget wifi`. The state has the fields `order`, `data_khz` and `current_ma`. See [move.md](move.md) for the ranges and the steps.

`POST /api/cmd` also takes `wifi <ssid> <password>`. The SSID is one word (1 to 32 bytes, no spaces). The password is the rest of the line, so it can hold spaces. It is empty or 8 to 63 bytes. An empty password means an open network. The tree saves the data and restarts after 1 second. It tries the station for 20 seconds. If the station does not connect, the hotspot `Choinka` comes back. A wrong length gives status 400 with `BadSsid` or `BadPassword`. The answer, the log and the `Debug` text never show the password. The relay may not send this command.

The state has the fields `wifi` and `ip`. `wifi` is `none` (no saved data), `connecting`, `connected` or `hotspot`. `ip` is the station IP address while `wifi` is `connected`. Otherwise it is an empty text.

## Look commands

`POST /api/cmd` takes these commands. They change the look of the built-in effects.

The command `effect <name>` selects an effect. The names are in the `effects` list of `GET /api/state`. The list has the effect `kmb`, the Kolęda loop (see [spheres.md](spheres.md)).

- `scale <mm>` sets the length of the spatial pattern in millimetres. The range is 50 to 10000. The default is 1000. A value outside the range gives status 400 with `OutOfRange`. A text that is not a number gives `BadNumber`.
- `seed <n>` sets the seed of the random effects (`sparkle`, `fire`, `snow`, `twinkle`, `aurora`, `fireworks`, the planet effects, `orbits`, `shockwaves`, `blocks`, `lava_lamp`, `tornado`, `bouncing_balls` and `tree_show`). The range is 0 to 4294967295. The default is 0.
- `text <words>` sets the words of the effects `text` and `text_rainbow`. The words are the rest of the line, so they can hold spaces. The tree cuts the spaces at the start and at the end. The words are UTF-8 with 1 to 64 bytes and no control character. A wrong text gives status 400 with `MissingArgument` (no words) or `BadText`. The tree saves the words in flash. The default is `Wesołych Świąt 🎄`. The words can hold a Unicode emoji or an alias like `:heart:`. The effect `emoji` shows all pictures. See [text.md](text.md).
- `textmode letters|scroll`, `textsurface front|around`, `textspin on|off`, `textpos <x_mm> <z_mm>`, `textdir <deg>` and `textfront <deg>` set the layout of the effects `text` and `text_rainbow`: the mode, the surface, the spin of the letters, the offset from the default place (X from -1000 to 1000, Z from -600 to 2400), the travel direction and the angle of the front. An angle is a whole number of degrees from -3600 to 3600. The tree keeps it from 0 to 359. A wrong name gives `UnknownTextOption`. The tree saves the layout in flash. The state has the fields `textmode`, `textsurface`, `textspin`, `textx`, `textz`, `textdir` and `textfront`. The defaults are `letters`, `front`, `false`, 0, 0, 0 and 0. See [text.md](text.md).
- `palette <name>` sets colour A and colour B together. An unknown name gives status 400 with `UnknownPalette`.
- `palette custom` keeps the colours that `color a` and `color b` set.
- `color a <hex>` or `color b <hex>` after a palette changes that one colour. The palette name becomes `custom`.

| Name | Colour A | Colour B |
|------|----------|----------|
| `classic` | `ff0000` (red) | `00ff00` (green) |
| `warm` | `ffb040` (warm white) | `ff3000` (orange red) |
| `ice` | `a0d0ff` (light blue) | `ffffff` (white) |
| `gold` | `ffd000` (gold) | `ff4000` (orange) |
| `candy` | `ff0040` (pink red) | `ffffff` (white) |

Rules:

- The state has the fields `scale_mm`, `seed`, `palette` and `text`. The text of the command `status` has `scale=<mm> seed=<n> palette=<name> remote=<value>` at the end.
- The firmware saves the three values in flash in the key `look`. The saved configuration is not changed. A missing or damaged record gives the defaults (1000 mm, seed 0, `custom`).
- The tree saves the show in flash in the key `show`: the effect, the speed, the brightness, the power (`on` or `off`) and the two colours. It saves the show 5 s after the last change. When the show changes again during these 5 s, the wait starts again. A show that keeps changing, for example with `auto`, is saved at the latest 30 s after the first change. A show that is the same as the saved show does not write the flash.
- After a restart, the tree restores the saved show. Thus the tree starts the last effect that was on, with its speed, brightness, power and colours. A saved palette gives its colours again.
- A missing or damaged `show` record gives the safe boot default: the tree starts off, with the effect `solid`. Thus the boot does not light all LEDs white.
- The `show` record also says if a program of the program language runs. If an effect stopped the program, the restart keeps the effect and does not start the program again.
- A schedule has priority over the restored power. At the first reading with a time, the schedule sets `on` or `off` for its window.
- A failed save tries again after 5 s.
- `GET /api/state` also has `"reset"` and `"boots"`. `reset` is the reason of the last reset: `poweron`, `external`, `software`, `panic`, `interrupt_watchdog`, `task_watchdog`, `watchdog`, `brownout`, `power_glitch`, `cpu_lockup` or `unknown`. Other rare reasons are `deepsleep`, `sdio`, `usb`, `jtag` and `efuse`. `boots` is the number of boots, this boot included. The tree saves the count in flash in the key `boots` at each boot.
- The brightness and the current limiter work after the effect. These commands do not change them.
- Any of these commands ends a running game, as the other commands do.

## Schedule commands

The tree can turn on and off at fixed times each day. `POST /api/cmd` takes these commands:

- `schedule on <hh:mm> off <hh:mm>` sets the schedule. The tree turns on at the first time and off at the second time. When the second time is before the first, the window crosses midnight. The two times must differ.
- `schedule clear` deletes the schedule.

Rules:

- The firmware saves the schedule in flash.
- The time zone is Europe/Warsaw (`CET-1CEST,M3.5.0,M10.5.0/3`).
- The time comes from SNTP. SNTP starts when the tree joins the home Wi-Fi. The hotspot has no internet, thus a tree that never joined the home Wi-Fi has no time.
- Without a time, the tree does not use the schedule. The state has the field `schedule` with the value `<on>-<off>/no-time`. With a time, the value is `<on>-<off>`. With no schedule, the value is `none`. The text of the command `status` has the same value after `schedule=`.
- The schedule changes the power state only at the on time and at the off time. A command `on` or `off` between the two times stays active until the next change.
- After a restart or a new schedule, the tree takes the state of the schedule at the first reading with a time.

## Game commands

The tree can play Snake and Breakout. One game runs at a time. `POST /api/cmd` takes these commands for Snake: `game snake start`, `game snake left`, `game snake right`, `game snake up`, `game snake down` and `game snake stop`.

- The grid has 22 columns around the trunk and 10 rows in height. The top and the bottom are always walls. A move from the tip to the base does not exist.
- The command `game snake walls on` or `game snake walls off` sets the walls. The tree saves the setting in flash. The default is off.
- With walls off, the columns wrap around the tree. A snake that leaves column 0 to the left appears in the last column. The reverse also works.
- With walls on, a move that leaves the grid in any direction ends the game.
- The walls command does not end a running game. The new setting applies at the next move. `game snake start` uses the saved setting.
- The grid comes from the pixel positions: the camera map, or the computed spiral when no map is saved. It does not use the pixel index, thus the wiring does not matter.
- A column is a sector of the tree, seen from above. Column 0 starts at the +X axis. The columns rise counter-clockwise. Seen from the -Y side, a move to the right goes to your right. A row is a height step. The 10 rows split the height from the lowest pixel to the highest pixel of the map in equal steps. Row 0 is the base.
- The tree takes the grid when the game starts. A new map has an effect at the next `game snake start`.
- Each pixel lights with its cell.
- The food goes only on a cell that has pixels. Some cells have no pixels, mostly near the tip, where the tree is narrow. The snake is dark in these cells.
- The snake is green with a white head. The food is orange. After a game over, the snake is red. `game snake start` starts a new game.
- The snake moves faster when it is longer.
- The brightness, `on` and `off` do not end the game. Any other command ends it.
- The state has the fields `game` (`off`, `playing`, `over` or `won`), `play` (`none`, `snake` or `breakout`), `lives`, `score` and `walls` (`on` or `off`). The text of the command `status` has the value after `walls=`.

### Breakout

`POST /api/cmd` takes these commands for Breakout: `game breakout start`, `game breakout left`, `game breakout right`, `game breakout release` and `game breakout stop`.

- `game breakout start` starts a new game. A game that runs ends. This includes a Snake game. `game snake start` ends a Breakout game in the same way.
- `game breakout left` and `game breakout right` move the paddle one cell at once. They also set a hold in that direction. While the hold is set, the paddle moves one cell every 120 ms. `game breakout release` clears the hold.
- `game breakout stop` ends the game. The tree shows the effect again. `game snake stop` also ends a Breakout game. `game breakout stop` also ends a Snake game.
- A move command for the other game does nothing. For example, `game snake up` does nothing while Breakout runs. `game breakout left` does nothing while Snake runs.
- Breakout uses the same 22 by 10 grid as Snake. It uses the pixel positions. The paddle has three cells in row 0. The blocks fill the four top rows, on the cells that have pixels. The ball goes up from the paddle. The player has 3 lives.
- The paddle is blue and the ball is white. The blocks have one colour for each row. After `over`, the paddle and the ball are red. After `won`, they are green.
- A tree that has no pixel in the top rows has no blocks. Then the game is `won` at the start.
- The ball is faster when the player breaks more blocks. `score` is the number of broken blocks. `lives` is the number of lives that remain. `lives` is 0 when Breakout does not run.
- The brightness, `on` and `off` do not end the game. Any other command ends it, as in Snake.

## Examples for the bot

Keep the token in an environment variable. Do not put it in a file in the repository.

```
export CHOINKA_API_TOKEN=<token>
curl -X POST --data 'effect rainbow_height' http://choinka.local/api/cmd
curl -X POST -H "Authorization: Bearer $CHOINKA_API_TOKEN" --data 'effect rainbow_height' http://choinka.local/api/cmd
curl -X POST -H "Authorization: Bearer $CHOINKA_API_TOKEN" --data 'brightness 60' http://choinka.local/api/cmd
curl http://choinka.local/api/state
```

The first command works only when no token is set. The other commands work in both cases. A good command gives status 200 and the new state as JSON. A bad command gives status 400.

To try the same commands on your computer, start the mock server with a token:

```
CHOINKA_API_TOKEN=s3cret-token-1 cargo run -p mock-server
curl -X POST -H 'Authorization: Bearer s3cret-token-1' --data 'speed 70' http://127.0.0.1:8080/api/cmd
```

## Access from outside the home network (Tailscale)

The ESP32 cannot run a Tailscale client (PRD open item O6). Use a subnet router instead:

1. Run Tailscale on one machine in the home network that is always on.
2. Let this machine advertise the home subnet (for example `tailscale up --advertise-routes=192.168.1.0/24`).
3. Approve the route in the Tailscale admin page.
4. The bot calls `http://choinka.local` or the fixed IP of the tree through the subnet router. The name `choinka.local` (mDNS) may not work through Tailscale. Use the fixed IP then.

Set an API token before you open the tree to the bot. The subnet router does not add a login to the tree. This is not in version 0.1.

### Games tab

The control page has the tabs Lights and Games. The Games tab holds Snake and Breakout. The page sends `game breakout left` or `game breakout right` when the player presses a paddle button. It sends `game breakout release` when the player lifts the finger, when the browser cancels the press, or when the page loses the focus.
