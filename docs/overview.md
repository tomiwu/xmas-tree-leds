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

1. No saved Wi-Fi: the ESP32 makes the hotspot `Choinka` (WPA2). The page is at `http://choinka.local` or `http://192.168.4.1`. A captive portal opens the page on a phone that joins the hotspot (command `captive off` turns it off).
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
| GET | `/mapping`, `/mapping.js`, `/wizard.js` | The mapping page. The firmware sends gzip. |
| GET | `/preview`, `/preview.js` | The 3D preview. The firmware sends gzip. |
| GET | `/pkg/tree_web.js`, `/pkg/tree_web_bg.wasm` | The WASM package of the preview and the mapping page. The firmware sends gzip. |
| GET | `/api/state` | The state and the effect list as JSON. |
| POST | `/api/cmd` | Does the command in the body (at most 1024 bytes). The answer is the state. A bad command gives 400. |
| GET | `/api/frame` | The colours: red, green and blue bytes for each pixel. |
| GET | `/api/map` | The pixel positions as a binary record with a CRC. |
| POST | `/api/map` | Save a map record (8200 bytes at most, 1024 pixels). The firmware checks the CRC first. |
| DELETE | `/api/map` | Delete the saved map. The tree uses the computed spiral. |
| POST | `/api/token` | Save the API token in the body. An empty body deletes it. |
| POST | `/api/remote-url` | Save the relay URL (`wss://...`, 128 bytes at most). An empty body deletes it. |
| POST | `/api/remote-key` | Save the shared key (64 hex characters). An empty body deletes it. |
| POST | `/api/ota` | The firmware file (an app image for the same chip). The firmware streams it to the other slot. The answer is 200 and the tree restarts. |

With an API token, each request that is not a GET and is under `/api/` needs the header `Authorization: Bearer <token>`. See `docs/api.md`.

The main page has a button "Start scan" or "Stop scan". It sends `scan start` or `scan stop` to `/api/cmd`. It also has links to `/mapping` and `/preview`. All files are in the firmware image, thus the mapping flow works with no internet. `firmware/build.rs` compresses the WASM package from `target/wasm-pkg`. Run `scripts/wasm-size.sh` before a firmware build. The CI action `.github/actions/firmware` does this step.

The ESP32 also answers to `choinka.local` (mDNS).

## OTA update

The 4 MB flash has two app slots of 1.7 MB each (`firmware/partitions.csv`). The page sends the new firmware file to `POST /api/ota`. The firmware writes it to the slot that does not run. It checks the image header (magic byte and chip ID) and the image at the end. Then it restarts.

The new firmware must mark itself valid within 60 s. It does this when the network is up (`tree_core::ota::Validation`). If it does not, or if it resets before, the bootloader goes back to the old slot. This needs the ESP-IDF bootloader of the build (`CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE`). The default bootloader of `espflash` does not roll back. CI fails when an image is larger than 1.6 MB.
