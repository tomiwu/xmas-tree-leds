# xmas-tree-leds

A standalone Christmas tree light controller. It runs on one ESP32. It is written in Rust.

- Drives about 500 WS2811-type pixels.
- Plays 3D effects. Each pixel has a 3D position.
- Makes its own Wi-Fi hotspot `Choinka`, or joins your Wi-Fi.
- Serves a control page for your phone. You need no app.
- Finds the pixel positions with your phone camera (mapping).
- Shows a 3D preview of the tree in the browser.

Status: planning. See `docs/PRD.md`, `docs/overview.md` and `docs/issues.md`.

## Safety (read this first)

- Use only a certified low-voltage DC power supply (5 V or 12 V, as your pixels need). Do not work on mains wiring unless you are qualified.
- Put a fuse on each power feed. Feed the string at several points. See [the hardware guide](docs/hardware.md).
- Use pixels that are rated for your place (indoor or outdoor).
- Set the brightness cap. A real tree can burn. Keep lights away from dry branches. Do not leave the tree on when nobody is at home.
- Connect the grounds of the PSU, the pixels and the ESP32 together.
- You build and use this project at your own risk (MIT licence).

## Quick start (planned)

1. Copy `.env.example` to `.env`. Fill in the hotspot password. `.env` is not committed.
2. Install the tools: `rustup`, `espup` 0.19.0, `ldproxy` 0.3.5, `espflash` 4.7.0.
3. Flash: see [the flash guide](docs/flashing.md).
4. Join the Wi-Fi `Choinka`. Open `http://choinka.local` (or `http://192.168.4.1`).
5. Map the tree: see the mapping page. To build the map file on a Mac, see [the mapping tool guide](docs/mapping-cli.md).
6. Optional: control the tree from the bot over the internet. See [the remote control guide](docs/remote.md).

## Repository layout (planned)

```
crates/tree-core      no_std effects, engine, commands, storage format
crates/tree-mapping   camera mapping algorithms (host and WASM)
crates/tree-web       WASM: 3D preview and mapping page glue
firmware              ESP32 binary (esp-idf-svc)
tools/mock-server     run the page and the engine on a laptop
tools/qr              make QR codes from .env
web                   HTML, CSS, JavaScript for the page
docs                  PRD, ADRs, issues, hardware guide
scripts/precommit.sh  all checks (same as CI)
```

## Checks

Run `scripts/precommit.sh` before each commit. CI runs the same checks plus the firmware build.

## Licence

MIT. See `LICENSE`.
