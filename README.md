# xmas-tree-leds

![Rust](https://img.shields.io/badge/Rust-no__std%20%2B%20ESP--IDF-dea584)
![Platform: ESP32](https://img.shields.io/badge/platform-ESP32-informational)
![License: MIT](https://img.shields.io/badge/license-MIT-blue)

xmas-tree-leds is a standalone controller for a Christmas tree with about 500 addressable WS2811 pixels. One ESP32 runs the effects, serves a control page to your phone, and needs no app and no cloud. Each pixel has a 3D position, so the effects use the real shape of the tree.

![Fireworks effect on the real 800-pixel 3D tree map: one rocket rises and bursts in multicolour sectors](docs/media/fireworks.gif)

## Visuals

| Piano notes over fire | 3D pixel map (800 pixels) |
| --- | --- |
| ![Piano notes light bands over fire](docs/media/notes-on-fire.gif) | ![Estimated 3D positions of 800 pixels from front, side, and top views](docs/media/preview-3d-scan2.png) |

## Safety (read this first)

- Use only a certified low-voltage DC power supply (5 V or 12 V, as your pixels need). Do not work on mains wiring unless you are qualified.
- Put a fuse on each power feed. Feed the string at several points. See [the hardware guide](docs/hardware.md).
- Set the brightness cap. Keep lights away from dry branches. Do not leave the tree on when nobody is at home.
- Connect the grounds of the power supply, the pixels and the ESP32 together.
- You build and use this project at your own risk (MIT licence).

## Key features

- **3D effects on measured positions.** A computed spiral is the default. After mapping, the effects use the measured positions from flash.
- **34 built-in effects, including 3D planet globes, volume effects and two light shows.** Localized rotating 3D globes show the Sun, the Moon, Earth, Mars, Jupiter and Saturn on the front of the tree. Extra 3D effects include orbiting spheres, falling blocks, a lava lamp, an hourglass, a tornado, bouncing balls, a double helix, shockwaves and a tilting plane. The `tree_show` effect plays a looping light show with 12 scenes, spiral bands, colour wipes and beat pulses. The `kmb` effect plays a Kolęda (Epiphany) loop: it writes "K+M+B 2027" on the front, then a star climbs around the tree and rockets fly up to it. See [docs/spheres.md](docs/spheres.md).
- **Camera mapping.** The tree lights its pixels one at a time while you record a video with a phone. The mapping code finds each pixel and computes its 3D position.
- **Phone control page.** Plain HTML, CSS and JavaScript, served by the ESP32. It works with no internet. The tree makes its own Wi-Fi hotspot `Choinka` or joins your Wi-Fi.
- **3D preview in the browser.** A WASM build of the same effects draws the tree on a canvas. Drag to turn it.
- **Text effects.** The tree writes text one capital letter or one pictogram at a time, with Polish letters. Layout controls set the mode, size, position, direction and front angle.
- **Games.** Snake and Breakout on the tree, played from the phone.
- **Program language.** A small stack language for new effects. The tree compiles and runs the program text. A bad program goes back to the last good program.
- **Remote control.** A relay lets a bot change the effect over the internet with signed commands.
- **Piano notes.** The `note` command lights a band at a given height and colour. The piano game [Klawe Melodie](https://github.com/tomiwu/klawe-melodie) uses it.
- **Power limiter and safety.** A current limit and a brightness cap protect the tree.
- **Resume after a restart.** The tree saves the current show (effect, speed, brightness, power and colours) in flash. After a restart or a power cut, it starts the same show again. A missing record starts the tree off, not with all LEDs white. `/api/state` shows the reset reason and the boot count.
- **Updates over the air (OTA)** from the control page.

## Quick start

Try the control page and the engine on a laptop first, with no hardware:

```sh
cargo run -p mock-server
```

Then open `http://127.0.0.1:8080`.

For the real tree:

1. Copy `.env.example` to `.env`. Fill in the hotspot password. `.env` is not committed.
2. Install the tools: `rustup`, `espup` 0.19.0, `ldproxy` 0.3.5, `espflash` 4.7.0.
3. Flash the ESP32: see [the flash guide](docs/flashing.md).
4. Join the Wi-Fi `Choinka`. Open `http://choinka.local` (or `http://192.168.4.1`).
5. Map the tree on the mapping page. To build the map file on a Mac, see [the mapping tool guide](docs/mapping-cli.md).

Checks: run `scripts/precommit.sh` before each commit. CI runs the same checks plus the firmware build.

## How it was built

The project started on 3 December 2026. Each change was one GitHub issue, built by an automated agent loop, and merged only when all CI gates were green.

1. **Core first (3 Dec).** A `no_std` core crate with a position model, a storage format, an effect engine and a text command language. The same core runs on the ESP32, in the laptop mock server and in the browser preview.
2. **Hardware and network (4 Dec).** WS2811 output with the RMT peripheral, the Wi-Fi manager, the HTTP server, the phone control page, OTA updates and a power limiter.
3. **Mapping (4 to 8 Dec).** Scan mode, video capture in the browser, a mapping wizard, 3D positions from several views, and a command-line mapping tool.
4. **Play (5 to 8 Dec).** Snake and Breakout on a game grid built from the pixel positions.
5. **Remote effects (8 to 9 Dec).** A signed command envelope, an outbound WebSocket client to a relay, and a small program language with a stack VM, fuel and a stack limit.
6. **Text and music (10 to 17 Dec).** Text and pictogram effects with layout modes, then the `note` command for the piano game.
7. **3D globes and volume effects (23 Dec).** Localized rotating 3D planet globes (Sun, Moon, Earth, Mars, Jupiter, Saturn), orbiting spheres and volume effects (`blocks`, `lava_lamp`, `hourglass`, `tornado`, `bouncing_balls`, `helix`, `shockwaves`, `tilt_plane`), bringing the engine to 32 built-in effects.
8. **Looping light show (26 Dec).** The `tree_show` effect plays 12 scenes in a loop of 50 s at the default speed. It has spiral bands, colour wipes and brightness pulses on each beat. The engine now has 33 built-in effects.
9. **Resume after a restart (1 Jan 2027).** The tree saves its show in flash a few seconds after each change and before a planned restart. After a restart, it restores the same show. The API reports the reset reason and the boot count.
10. **Kolęda loop (1 Jan 2027).** The `kmb` effect writes "K+M+B 2027" one big letter at a time, moves the full text across the front, then sends a golden star in a spiral to the top, with rockets and a golden shimmer. One loop takes 50 s at the default speed. The engine now has 34 built-in effects.

```mermaid
flowchart LR
  P["Phone browser: control page, 3D preview, mapping"] <-- "Wi-Fi" --> E
  V["Scan video"] --> MAP["tree-mapping: pixel finder, 3D positions"] --> E
  subgraph E["ESP32"]
    API["HTTP server + command parser"] --> CORE["tree-core: engine, effects, programs, games"]
    CORE --> RMT["RMT output"]
    CORE <--> FL["flash: config, map, text"]
  end
  RMT --> L["Level shifter"] --> PIX["~500 WS2811 pixels"]
  B["Bot via relay"] -- "signed commands" --> API
  K["Klawe Melodie piano game"] -- "note command" --> API
```

## Documentation

| Document | Content |
| --- | --- |
| [docs/PRD.md](docs/PRD.md) | Product requirements |
| [docs/overview.md](docs/overview.md) | System overview and network modes |
| [docs/hardware.md](docs/hardware.md) | Wiring, power and safety |
| [docs/flashing.md](docs/flashing.md) | Flash guide |
| [docs/mapping-cli.md](docs/mapping-cli.md) | Mapping tool |
| [docs/api.md](docs/api.md) | HTTP API |
| [docs/program.md](docs/program.md) | Program language reference |
| [docs/text.md](docs/text.md) | Text effects |
| [docs/spheres.md](docs/spheres.md) | Planet globes, 3D effects and the light shows |
| [docs/note.md](docs/note.md) | Note command for the piano game |
| [docs/remote.md](docs/remote.md) | Remote control through the relay |
| [docs/adr/](docs/adr/) | Architecture decisions |

## Licence

MIT. See [LICENSE](LICENSE).
