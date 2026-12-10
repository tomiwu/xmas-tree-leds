# Remote control

This guide shows how to set up the remote control of the tree. It also shows how the bot sends a change to the tree.

## 1. What it is

The tree gets commands from the bot over the internet. The path is:

```
Tomasz -> bot -> Kody app @tomiwu/choinka -> WebSocket (TLS) -> board
```

- The board connects out to the Kody app. The board is the client.
- The router opens no port.
- The bot never talks to the board directly.
- Each command has a signature. The board checks it.

The reasons are in [ADR 0003](adr/0003-remote-effects.md). The wire rules are in [the API guide](api.md#remote-link). The source of the Kody app is in [kody/choinka](../kody/choinka/README.md).

## 2. Before you start

1. The tree has a Wi-Fi with internet.
2. The board joined this Wi-Fi. Open the page, go to Settings, Wi-Fi, and save the name and the password.
3. The Kody app `@tomiwu/choinka` is deployed at `https://choinka--tomiwu.kody.run`. The project bot did this step by hand. The loop does not deploy it. The board URL is `wss://choinka--tomiwu.kody.run/ws/board`.

## 3. Secrets

This guide has names only. It has no secret value.

| Name | What it is |
|------|------------|
| `choinkaRemoteKey-xmas-tree-leds` | The shared signing key. It has 32 bytes, written as 64 hex characters. |

- The project bot made the key with `openssl rand -hex 32`. It is in a file with mode 600 on the box, outside the repository. The bot put it in Kody as a package secret and on the board through `POST /api/remote-key`. No masked field was used.
- Never put the key in the repository, in an issue or in a log.
- The same key goes into Kody and into the board. When the keys are different, the board rejects each command.

## 4. Set up the board

1. Open the page of the tree.
2. Go to Settings and find the form "Remote".
3. Type the Remote URL in the field. It starts with `wss://` and has 128 bytes at most. The URL is `wss://<app host>/ws/board`.
4. Type the Remote key in the masked field. It has 64 hex characters.
5. Push Save.

The line under the form shows `Remote: connected`. The board needs no restart. It reads the new URL and key each second.

The page never shows the key again. To remove the link, push "Delete both".

## 5. How the bot sends a change

The bot calls the Kody exports of `@tomiwu/choinka`. The exact calls are in [the package README](../kody/choinka/README.md#how-the-bot-sends-a-command).

1. Call `setEffect` with the parameters and an optional note. The result is a version id.
2. Call `status`. Read the result. It has the last status frame of the board, its age in seconds and the remote state.
3. To go back to an older look, call `rollback`. Give a version id, or give none to use the version before the active one.

Parameters of `setEffect`:

| Parameter | Example | Range |
|-----------|---------|-------|
| `effect` | `rainbow_height` | The name of a built-in effect. |
| `speed` | `30` | 0 to 100. |
| `scale_mm` | `500` | 50 to 10000. |
| `palette` | `warm` | `classic`, `warm`, `ice`, `gold`, `candy` or `custom`. |
| `seed` | `7` | 0 to 4294967295. |
| `color_a`, `color_b` | `ff0000` | 6 hex characters. |
| `brightness` | `60` | 0 to 100. |

Example call:

```json
{"effect": "rainbow_height", "speed": 30, "scale_mm": 500, "palette": "warm", "seed": 7}
```

- An unknown parameter or a bad value is an error. The app signs nothing in this case.
- `listEffects` shows the saved versions.
- A rollback does not restore a setting that the version did not set.

## 6. Allowed remote commands

The relay may send only these commands: `on`, `off`, `effect`, `brightness`, `speed`, `color`, `scale`, `seed`, `palette`, `auto`, `status` and `text`. The relay takes only plain ASCII, so a text with Polish letters needs the page or the local API.

Other commands give the result `not_allowed`. The app checks the list before it signs. The board checks it again. The commands for Wi-Fi, the token, the pixels and the games are not on the list.

## 7. Offline

- When the relay or the internet is not available, the tree keeps the last effect and the last settings.
- The phone page on the LAN works.
- The phone page on the hotspot `Choinka` works. On the hotspot the remote task does nothing. When the URL and the key are set, the page shows `Remote: offline`.
- The board connects again by itself. The wait grows from 2 s up to 300 s.

## 8. Problems

| Sign | Cause | Action |
|------|-------|--------|
| `Remote: off` | The URL or the key is not set. | Set both in Settings, Remote. |
| `Remote: offline` | No internet, a wrong URL, or a TLS error. | Check the Wi-Fi and the URL. Check that the Kody app is deployed. |
| `Remote: offline` for more than 5 minutes, and the app is public | Firmware before the fix for issue #139 closed the link at the start event of the WebSocket client. | Flash firmware from the commit of that fix or later. |
| `bad_mac` | The key in Kody and the key on the board are different. | Set the same key in both places. |
| `replay` | The counter of the command is not larger than the last accepted counter. | Wait 10 s. The app raises the counter and sends the active version again by itself. Then call `status`. If the result is still `replay`, call `setEffect` again. |
| `not_allowed` | The command is not on the allow list. | Use a command from section 6. |

The `status` call shows the `result` of the last command.

## 9. Limits

The Kody free plan has these limits (read on 2026-12-08):

- Outbound fetches: 2500 each week.
- Executes: 400 each week.
- Saved packages: 10. The project uses 8.
- Secrets: 25. The project uses 20.

The board does not poll. It keeps one WebSocket open. Do not add a polling loop in the bot. Each `setEffect` and `status` call uses one execute.
