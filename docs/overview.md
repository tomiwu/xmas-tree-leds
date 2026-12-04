# Overview

```
 Phone (browser)                     ESP32 (the tree controller)
 +-------------------+   Wi-Fi      +-----------------------------------+
 | control page      |<------------>| HTTP server + mDNS (choinka.local) |
 | 3D preview (WASM) |              |   |                                |
 | mapping page      |              |   v                                |
 +-------------------+              | tree-core: engine + effects        |
        ^                           |   |            ^                   |
        | video file                |   v            |                   |
 Phone camera app                   | RMT output   flash (config, map)   |
        |                           +---|-------------------------------+
        v                               | 3.3 V data
   dark room, tripod            level shifter (3.3 V -> 5 V)
                                        |
                                 about 500 WS2811 pixels on the tree
```

## Parts

- **Engine** (`tree-core`). It holds the state (effect, brightness, speed, colour, on/off). Each frame, it calls the effect for each pixel and applies the power limiter.
- **Effects.** Plain functions: position and time in, colour out. No state. The same code runs in the browser preview.
- **Positions.** Before mapping: a computed spiral. After mapping: measured positions from flash.
- **Control page.** Plain HTML, CSS and JavaScript. No framework. It loads from the ESP32. It works with no internet.
- **Preview.** WASM build of the same effects. It draws the tree in 3D on a 2D canvas (drag to turn).
- **Mapping.** The ESP32 lights pixels one at a time. Tomasz records a video. The page finds the pixel in each frame. `tree-mapping` computes the 3D positions. See `PRD.md` section 8.
- **Commands.** One text command language (for example `effect rainbow`, `brightness 60`). The page, the bot and the tests use the same parser.

## Network modes

1. No saved Wi-Fi: the ESP32 makes the hotspot `Choinka` (WPA2). The page is at `http://choinka.local` or `http://192.168.4.1`.
2. Saved Wi-Fi: the ESP32 joins it. If this fails for 20 s, it makes the hotspot.

## Move to another tree or place

1. Change the Wi-Fi on the page (or join the hotspot).
2. Change the pixel count and the colour order on the page.
3. Map again (about 10 minutes). Or import a saved map file.

## HTTP API

The routes are in `tree_core::api`. The firmware (`EspHttpServer`) and `tools/mock-server` use the same code.

| Method | Path | Answer |
|--------|------|--------|
| GET | `/`, `/app.css`, `/app.js` | The control page. The firmware sends gzip. |
| GET | `/api/state` | The state and the effect list as JSON. |
| POST | `/api/cmd` | Does the command in the body (at most 1024 bytes). The answer is the state. A bad command gives 400. |
| GET | `/api/frame` | The colours: red, green and blue bytes for each pixel. |
| GET | `/api/map` | The pixel positions as a binary record with a CRC. |
| POST | `/api/map` | Save a map record (4 KB at most). The firmware checks the CRC first. |
| DELETE | `/api/map` | Delete the saved map. The tree uses the computed spiral. |

The ESP32 also answers to `choinka.local` (mDNS).
