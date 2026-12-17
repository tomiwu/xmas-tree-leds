# Note command and browser access

The piano game Klawe Melodie can light the tree for each note. It sends one `note` command for each key.

## 1. The command

```
note <height> <rrggbb> [ms] [strength]
```

Send the line as the body of `POST /api/cmd`.

| Word | Meaning | Range | Default |
|------|---------|-------|---------|
| `height` | The height of the band. 0 is the bottom of the tree, 1 is the top. It is a part of the tree height, from the lowest pixel to the highest pixel of the map. A decimal point is allowed. | 0.0 to 1.0 | none, necessary |
| `rrggbb` | The colour, 6 hexadecimal digits. A leading `#` is not allowed. | | none, necessary |
| `ms` | The fade time in milliseconds. The band starts bright and fades to nothing in this time. | 50 to 10000 | 600 |
| `strength` | The brightness of the band at the start. | 0.0 to 1.0 | 1.0 |

- The tree holds 8 notes at the same time. When a ninth note comes, it replaces the note that started first. A note that ended frees its place first.
- The band is a horizontal ring around the tree. It uses all sides of the tree. The band is fully bright up to 3.5 % of the tree height from its centre, and it fades with a soft edge to 0 at 9 %.
- The band is drawn over the current effect or program, before the brightness, the brightness cap and the current limit (`current_ma`).
- A note does not change the effect, the game or the scan. It writes nothing to the flash. A restart removes all notes.
- When the tree is off (`off`), the notes are not shown.
- The answer is the state as JSON, the same as for each other command. A bad value gives status 400 and `{"error":"<kind>"}`.

### Dark colours

A dark colour is hard to see on the tree. The tree lifts it and keeps the hue and the saturation:

- If the largest channel is 150 or more, the colour does not change.
- If the largest channel is below 150, all channels are multiplied so that the largest channel is 150.
- Black (`000000`) becomes grey (`969696`).

Example: the black key colour `#37474F` (55, 71, 79) becomes (104, 135, 150). The game can send the block colours as they are.

### Examples

```
curl -X POST --data-binary 'note 0.5 ff0000' http://192.168.20.12/api/cmd
curl -X POST --data-binary 'note 0.5 ff0000 600 1' http://192.168.20.12/api/cmd
curl -X POST --data-binary 'note 0 37474f 1200 0.5' http://192.168.20.12/api/cmd
curl -X POST --data-binary 'note 1 29b6f6 300' http://192.168.20.12/api/cmd
```

If the API token is set, add `-H 'Authorization: Bearer <token>'`.

### The relay

`note` is not on the allow list of the Kody relay. The relay is for a few changes of the look. Each relay command writes the counter to the flash, and a note comes many times each second. Send notes on the local network only.

## 2. Browser access (CORS)

The game page is on `https://tomiwu.github.io`. The tree answers with CORS headers for these origins:

- `https://tomiwu.github.io`
- `http://localhost` and `http://127.0.0.1`, with any port (for development)

The headers are on the answers of `/api/cmd` and `/api/state` only. Another origin gets no CORS header. The command still runs for a simple request, but the browser does not let the page read the answer.

### Actual request

For an allowed origin, the answer has:

```
Access-Control-Allow-Origin: <the origin of the request>
Vary: Origin
```

### Preflight

`OPTIONS /api/cmd` and `OPTIONS /api/state` answer with status 204 and no body. The preflight does not need the token. For an allowed origin, the answer has:

```
Access-Control-Allow-Origin: <the origin of the request>
Vary: Origin
Access-Control-Allow-Methods: POST, GET, OPTIONS
Access-Control-Allow-Headers: Content-Type, Authorization
Access-Control-Max-Age: 600
```

When the preflight has `Access-Control-Request-Private-Network: true`, the answer also has:

```
Access-Control-Allow-Private-Network: true
```

A preflight from another origin gets 204 with no CORS header.

```
curl -i -X OPTIONS -H 'Origin: https://tomiwu.github.io' -H 'Access-Control-Request-Method: POST' -H 'Access-Control-Request-Private-Network: true' http://192.168.20.12/api/cmd
```

### Token

The optional API token works as before. When a token is set, `POST /api/cmd` needs `Authorization: Bearer <token>`. A request with this header is not a simple request, so the browser sends a preflight first. The tree answers the preflight. `GET /api/state` never needs the token.

## 3. From the browser

```js
fetch("http://192.168.20.12/api/cmd", {
  method: "POST",
  headers: { "Content-Type": "text/plain" },
  body: "note 0.5 ff0000 600 1",
});
```

- `Content-Type: text/plain` makes a simple request. The browser sends no preflight for it.
- Chrome 142 and later ask the user once for the Local Network Access permission when a public HTTPS page calls a local address. When the user allows it, the request to `http://192.168.20.12` is not blocked as mixed content, because the host is a private IP address.
- `targetAddressSpace: "private"` is an old value. The current values are `"local"` and `"loopback"`. A private IP address does not need the option. Add `targetAddressSpace: "local"` only when the page uses a name that is not a private IP and not `.local`, for example `http://choinka.lan`.
- Older Chrome versions without Local Network Access block `http://` from an HTTPS page as mixed content. Then use a local bridge on the computer, or serve the game from `http://localhost`.
- Chrome sends the old private network preflight only in some versions. The tree answers it, so both cases work.
- The page must be on the same network as the tree, or on a network that can reach it.

## 4. Limits

- The rate: send at most about 20 notes each second. Keep one request at a time, or a small queue, and drop old notes.
- The time from the command to the light is at most one frame (33 ms) plus the network time.
- The latency on the local network is not measured on the tree.
