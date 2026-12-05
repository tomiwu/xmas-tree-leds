# Issue list (draft)

Status: draft. The bot creates these issues on GitHub after Tomasz gives the PAT (PS3) and the repository exists (PS1).
GitHub numbers follow the order below. Issue 1 is the first issue. If a number changes, update all "Blocked by" lines.

## How to read this list

- Labels: `Sandcastle` = the loop takes it. `hardware` = Tomasz does it (the loop does not take it). `needs-validation` = Tomasz must check the result on real hardware or on his phone. Priority labels: `priority: critical`, `priority: high`, `priority: medium`, `priority: low`.
- "Size" is the expected diff size. The limit is 500 lines. If the agent sees more, it stops and says so in a comment.
- "Blocked by" lists issue numbers. The loop does not start an issue until all blockers are closed.
- Every code issue ends with the checks in `scripts/precommit.sh`. The CI must be green.

## Versions (checked 2026-12-03; do not search the web for newer ones)

| Item | Version |
|------|---------|
| Rust (host, WASM) | stable 1.100.1 (`rust-toolchain.toml`, components `rustfmt`, `clippy`, `llvm-tools-preview`, target `wasm32-unknown-unknown`) |
| Rust (ESP32 firmware) | Xtensa fork `esp` 1.100.0.0, installed by `espup` 0.19.0 (`espup install -t esp32,esp32s3`) |
| ESP-IDF | v5.5.6 (`ESP_IDF_VERSION=v5.5.6`) |
| `esp-idf-svc` / `esp-idf-hal` / `esp-idf-sys` | 0.54.2 / 0.48.0 / 0.39.0 |
| `embuild` (build dependency) | 0.33.7 |
| `embedded-svc` | `^0.29` (the version that `esp-idf-svc` 0.54.2 needs) |
| `ldproxy` / `espflash` / `cargo-espflash` | 0.3.5 / 4.7.0 / 4.7.0 |
| ESP-IDF component `espressif/mdns` | 1.15.1 |
| `libm` / `heapless` | 0.2.16 / 0.9.4 |
| `proptest` | 1.12.0 |
| `wasm-bindgen` and `wasm-bindgen-cli` | 0.2.130 (the two must be equal) |
| `web-sys` / `js-sys` | 0.3.107 / 0.3.107 |
| `wasm-bindgen-test` | 0.3.80 |
| `cargo-llvm-cov` | 0.9.2 |
| `tiny_http` | 0.12.0 |
| `qrcode` | 0.15.0 |
| `anyhow` / `log` / `dotenvy` | 1.0.105 / 0.4.35 / 0.15.7 |
| GitHub Actions | `actions/checkout@v7.0.1`, `Swatinem/rust-cache@v2.9.3`, `taiki-e/install-action@v2.90.12`, `actions/upload-artifact@v7.0.2`, `actions/cache@v6.1.0`, `esp-rs/xtensa-toolchain@v1.7.0`, `dtolnay/rust-toolchain@master` with `toolchain: 1.100.1` |
| Sandcastle (bot setup, not an issue) | `@ai-hero/sandcastle` 0.18.0 (crap4s uses 0.12.0; read the changes first) |
| WLED (optional issue 35) | v16.0.1 |

A crate that is not in this table: run `cargo add <name>` and commit the `Cargo.lock`. Write the version in the pull request text.

## Bot tasks (not issues)

These tasks need a write token and a machine that can run Podman. The loop does not do them.

B1. Create the repository (PS1), push the first commit (docs, `LICENSE`, `.gitignore`, `.env.example`, `docs/placement.md` from `placement-plan.md`).
B2. Create the labels and the issues in this file.
B3. After issue 1 is merged: set branch protection on `main`. Required checks: `fmt`, `clippy`, `test`, `coverage`, `wasm`, `firmware-esp32`, `firmware-esp32s3`. Require a pull request. Allow squash merge only. Block force push. Delete the branch after merge.
B4. Set up Sandcastle: `.sandcastle/` from crap4s (Containerfile with Rust 1.100.1, `rustfmt`, `clippy`, `llvm-tools-preview`, wasm target, `wasm-bindgen-cli` 0.2.130, `cargo-llvm-cov` 0.9.2; no Xtensa toolchain, see PRD D7). Image tag `xmas-tree-leds`. Check free disk first. Start script with `flock` and pidfile. Loop-health routines.
B5. Keep `Cargo.lock` and cache folders on bind mounts to save disk.

## Issues

### 1. CI, workspace skeleton and pre-commit script
- Labels: `Sandcastle`, `priority: critical`. Blocked by: none. Size: about 450 lines (mostly config).
- Scope:
  1. `rust-toolchain.toml` (stable 1.100.1). Root `Cargo.toml` workspace with members `crates/tree-core`, `crates/tree-mapping`, `crates/tree-web`, `tools/mock-server`, `tools/qr`. `firmware` is outside the workspace (`exclude`) because it uses another toolchain.
  2. Each crate has a stub `lib.rs` (or `main.rs`) and one test that passes. `tree-core` has `#![no_std]`.
  3. `firmware/`: minimal binary with `esp-idf-svc` 0.54.2 that logs "hello" once. Files: `Cargo.toml`, `build.rs` (calls `embuild::espidf::sysenv::output()`), `rust-toolchain.toml` (channel `esp`), `.cargo/config.toml` (targets, `build-std = ["std", "panic_abort"]`, linker `ldproxy`, `ESP_IDF_VERSION = v5.5.6`), `sdkconfig.defaults`. Cargo features `esp32` and `esp32s3` pick the target.
  4. `scripts/precommit.sh` with the five checks in `CLAUDE.md`. It fails on the first error. No step is skipped if a tool is missing: the script exits with an error and names the tool.
  5. `.github/workflows/ci.yml` with these jobs: `fmt`, `clippy`, `test`, `coverage` (`cargo llvm-cov --package tree-core --package tree-mapping --fail-under-lines 85`), `wasm` (build `tree-web`, run `wasm-bindgen` 0.2.130, fail when the gzip size is above 300 KB), `firmware-esp32`, `firmware-esp32s3` (xtensa toolchain action, `cargo build --release` and `cargo clippy -- -D warnings`, cache the ESP-IDF tools folder with `actions/cache`). Triggers: pull request and push to `main`.
- Acceptance:
  - [ ] All 7 jobs are green on the pull request.
  - [ ] The jobs have exactly the names above (branch protection uses them).
  - [ ] A test pull request with a bad format is red (the bot checks this after B3).
  - [ ] `scripts/precommit.sh` passes on the box.
- Note: B3 (branch protection) happens after this issue is merged.

### 2. tree-core: base types
- Labels: `Sandcastle`, `priority: high`. Blocked by: 1. Size: about 300 lines.
- Scope: `Vec3` (f32), `Rgb` (u8), `Hsv`, conversion functions, `PixelPos` (i16 mm), `MAX_PIXELS = 1024`, fixed-size frame buffer with `heapless` 0.9.4, gamma table (gamma 2.2, 256 entries computed with `libm` 0.2.16), colour order enum (`Rgb`, `Grb`, `Brg`, ...) with a function that writes the bytes for the wire.
- Acceptance: table tests for colour conversion; property test (`proptest` 1.12.0) that HSV to RGB never panics; the crate builds for `thumbv7em-none-eabihf` is NOT required; it builds for host and `wasm32-unknown-unknown`.

### 3. tree-core: config and position storage format
- Labels: `Sandcastle`, `priority: high`. Blocked by: 2. Size: about 350 lines.
- Scope: versioned binary format with CRC-32 for `Config` (pixel count, colour order, data speed, current limit, name, Wi-Fi mode) and for the position table (count x 3 x i16, little endian). Decode returns an error enum. A wrong CRC or version never panics. No allocation. Functions work on byte slices.
- Acceptance: round trip tests, corrupt-input tests, `proptest` for random bytes, 500 positions fit in 3,100 bytes or less.

### 4. tree-core: computed spiral position model
- Labels: `Sandcastle`, `priority: high`. Blocked by: 2. Size: about 250 lines.
- Scope: `fn spiral_positions(params) -> positions` for a cone-shaped tree. Parameters: pixel count N, height H (mm), base diameter, top diameter, turn spacing d (mm). Pixel 0 at the bottom. Equal wire length between pixels. Formulas are in `docs/placement.md`. Wire length is computed with a numeric sum (no closed form).
- Acceptance: for H = 3,300 mm, N = 500, d = 250 mm: pixel 0 has Z = 0, pixel 499 has Z = H (tolerance 1 mm); the number of turns is H/d; the distance between neighbours is equal within 2 %; no pixel is outside the cone.

### 5. tree-core: effect engine and first six effects
- Labels: `Sandcastle`, `priority: high`. Blocked by: 2. Size: about 450 lines.
- Scope: `type EffectFn = fn(Vec3, f32, &Params) -> Rgb`. `Params` has speed, colour A, colour B, scale, seed. A static table `EFFECTS` with name and function. Six effects: `solid`, `rainbow_height` (hue follows Z), `spiral_chase`, `rotating_plane` (a coloured plane that turns around the Z axis), `sparkle` (seeded), `breathe`. A function `render(frame, positions, effect, t, params)`.
- Acceptance: table tests; each effect always gives valid output; golden hash of one 500-pixel frame for each effect (PRD section 9); `render` for 500 pixels uses no heap.

### 6. tree-core: command language, engine state and ports
- Labels: `Sandcastle`, `priority: high`. Blocked by: 3, 5. Size: about 480 lines.
- Scope: text commands: `on`, `off`, `effect <name>`, `brightness <0-100>`, `speed <0-100>`, `color <a|b> <rrggbb>`, `status`, `scan start`, `scan stop`. Parser gives a `Command` enum or a `ParseError`. `Engine` holds state and calls the effect each frame. Ports (traits): `PixelSink`, `KvStore`, `Clock`. Fakes in a `testing` module (feature `std`). `Engine::tick(&mut self, now_ms)` renders one frame to the `PixelSink`. The engine loads and saves `Config` through `KvStore`.
- Acceptance: parser tests for each command and each error; an engine test with the fakes (change effect, check the frame sent to the fake sink); `proptest` for random text (no panic).

### 7. tree-core: power limiter and safety
- Labels: `Sandcastle`, `priority: high`. Blocked by: 6. Size: about 250 lines.
- Scope: `limit_power(frame, ma_per_channel_full, max_ma)`: it estimates the current of the frame and scales it down when the sum is above `max_ma`. Config has `max_ma` (default: 2,000 mA until Tomasz measures, issue 31), `brightness_cap`. Soft start: brightness ramps from 0 over 1 s at boot. The engine applies the limiter after the effect and before the output.
- Acceptance: tests for full white (scaled), dark frame (not scaled), exact limit, ramp; the limiter never raises a value.

### 8. tools/mock-server: engine and page on a laptop
- Labels: `Sandcastle`, `priority: high`. Blocked by: 6. Size: about 400 lines.
- Scope: host binary with `tiny_http` 0.12.0. It runs `tree-core` `Engine` with a fake sink that keeps the last frame. Routes: `GET /` (page from `web/`), `GET /api/state` (JSON), `POST /api/cmd` (body = one text command, answer = JSON state), `GET /api/frame` (500 colours, for the preview). Optional `--bind 0.0.0.0:8080`. It also serves `/phone-test` (one HTML file that tests `getUserMedia`, `isSecureContext` and video capture, for issue 36).
- Acceptance: a host test calls every route; the server starts with `cargo run -p mock-server`.

### 9. web: phone control page
- Labels: `Sandcastle`, `priority: high`. Blocked by: 8. Size: about 450 lines.
- Scope: `web/index.html`, `web/app.css`, `web/app.js`. No framework, no CDN, no external font. Big touch buttons: on/off, effect list, brightness, speed, two colours. Shows the status. Settings section: Wi-Fi name and password form (posts `wifi <ssid> <password>`; the form is wired to the firmware in issue 11 and 12), pixel count, colour order. Total size <= 40 KB before gzip. Works at a width of 360 px.
- Acceptance: with `mock-server`, a test script (Rust test using `tiny_http` client or `std` TCP) checks that the page lists all effects from `/api/state`; file size check in `scripts/precommit.sh`; the page works offline.

### 10. firmware: WS2811 output with RMT and render task
- Labels: `Sandcastle`, `priority: high`. Blocked by: 6, 7. Size: about 400 lines.
- Scope: `firmware/src/pixels.rs`. A small WS2811 encoder on `esp-idf-hal` 0.48.0 `TxRmtDriver` (do not use `ws2812-esp32-rmt-driver`; PRD D3). Data speed 800 kHz or 400 kHz from `Config`. Colour order from `Config`. Reset gap >= 300 microseconds. Implements `PixelSink`. A render task runs `Engine::tick` at 30 fps (frame limiter). GPIO from a constant (default GPIO 16 on ESP32, GPIO 5 on ESP32-S3) in `firmware/src/pins.rs`. The pulse timings are written as constants with the datasheet source in a comment, and tested on the host with a pure function `encode_bit(speed, bit) -> (high_ticks, low_ticks)` that lives in `tree-core` `wire` module.
- Acceptance: CI cross-build for both chips; host tests for the encode function (timing within the datasheet limits); device test in issue 32.

### 11. firmware: Wi-Fi manager (hotspot and station)
- Labels: `Sandcastle`, `priority: high`. Blocked by: 1. Size: about 400 lines.
- Scope: `firmware/src/wifi.rs` with `esp-idf-svc` 0.54.2 `EspWifi` and `BlockingWifi`. Logic in `tree-core` `net` module: a pure state machine (`NoCredentials`, `Connecting`, `Connected`, `Hotspot`) with a `WifiControl` port and fakes. Rules: with saved credentials try the station for 20 s, then start the hotspot. Without credentials start the hotspot at once. Hotspot: SSID `Choinka`, WPA2, password from the flash (default from `.env` at build time through `build.rs`). Credentials are saved in NVS. The state machine retries the station every 5 minutes while the hotspot runs only when no client is connected.
- Acceptance: state machine tests with the fake (all transitions); CI cross-build; device test in issue 32. `.env` is not in the repository (check `git ls-files`).

### 12. firmware: HTTP server, mDNS and API
- Labels: `Sandcastle`, `priority: high`. Blocked by: 6, 9, 11. Size: about 450 lines.
- Scope: `EspHttpServer` routes that are the same as `mock-server` (`/`, `/api/state`, `/api/cmd`, `/api/frame`). The page is embedded as gzip with `include_bytes!` (build step in `build.rs` or `scripts/build-web.sh`). mDNS hostname `choinka` with the ESP-IDF component `espressif/mdns` 1.15.1 through `esp-idf-svc` `EspMdns` (see PRD O8). Route handling logic (`handle(request) -> response`) lives in `tree-core` `api` module so that `mock-server` and the firmware share it.
- Acceptance: the shared handler has tests for all routes and errors; CI cross-build; the same page works on `mock-server`; device test in issue 32.

### 13. firmware: save config and positions in flash
- Labels: `Sandcastle`, `priority: high`. Blocked by: 3, 12. Size: about 300 lines.
- Scope: `KvStore` on NVS (`EspNvs`). Boot: load `Config` and positions; if empty or corrupt, use the computed spiral (issue 4) and defaults. Routes: `GET /api/map` (binary), `POST /api/map` (binary, max 4 KB, check CRC before saving), `DELETE /api/map`. NVS partition 24 KB in `partitions.csv`.
- Acceptance: tests of boot logic with a fake `KvStore` (corrupt data gives defaults); CI cross-build; device test in issue 32.

### 14. tree-mapping: pixel finder
- Labels: `Sandcastle`, `priority: high`. Blocked by: 2. Size: about 400 lines.
- Scope: input: a dark frame (grayscale, u8) and a lit frame. Output: `Option<Blob { u, v, score }>`. Steps: subtract dark frame, blur 3x3, find the brightest point, take the weighted centroid inside a radius of 6 px, give a score from peak height over noise. Reject when the score is low or when two equal peaks exist. Also: `find_sync(means: &[f32]) -> (start, end)` that finds the two flashes in a series of frame mean values.
- Acceptance: synthetic images with noise (the point is found within 0.5 px); no blob when the frame is dark; sync detection with a drift and with missing frames; coverage >= 85 %.

### 15. tree-mapping: combine views into 3D positions
- Labels: `Sandcastle`, `priority: high`. Blocked by: 3, 4, 14. Size: about 480 lines.
- Scope: input: 2 to 4 views, each with (u, v, score) for each pixel; view angles (0, 90, 180, 270 degrees); image size; tree height H (mm); camera distance (mm). Method: scale from H; orthographic first, then perspective correction with the camera distance; height from the best views; X and Y from the side views; weights by score. Gap fill: pixels with a low score in all views get a position from their neighbours on the wire (linear along the wire). Wire check: marks a pixel when the distance to its neighbour is more than 2.5 times the median (then it is replaced by gap fill). Output: positions (i16 mm, origin at the base centre, Z up) and a quality report (count seen, count filled, mean wire error).
- Acceptance: synthetic test (PRD section 9, item 4): mean error <= 5 cm and 95 % <= 15 cm for H = 3,500 mm at 5 m distance, with 2 px noise and 5 % missed pixels; works with 2 views (error limit doubled) and 4 views; coverage >= 85 %.

### 16. firmware: scan mode
- Labels: `Sandcastle`, `priority: high`. Blocked by: 12. Size: about 300 lines.
- Scope: in `tree-core` `scan` module: a state machine driven by `tick(now_ms)`. Sequence: all off 1 s, white flash 0.5 s, pixel 0 to N-1 each for a slot time (default 120 ms, 20 % brightness, white), all off 0.5 s, white flash 0.5 s, off. Commands `scan start [slot_ms]` and `scan stop`; `status` shows the phase and the pixel. The scan stops at once on `scan stop`, on a new command, or after 10 minutes. The scan ignores the power limiter only for the 20 % level (it is low).
- Acceptance: tests with the fake sink and a fake clock (every pixel is lit once, in order, for the slot time; the flashes have the right length; stop works at any phase).

### 17. web: video capture and frame reader
- Labels: `Sandcastle`, `priority: high`, `needs-validation`. Blocked by: 14, 16. Size: about 450 lines.
- Scope: in `tree-web` (WASM, `web-sys` 0.3.107) and `web/mapping.js`. A file input `accept="video/*" capture` (opens the phone camera app; works on plain HTTP). The page plays the video with `requestVideoFrameCallback`, scales each frame to at most 540 x 960, converts it to grayscale and calls `tree-mapping`. It uses `metadata.mediaTime` for the time of each frame. It finds the two sync marks and cuts the slots with the slot time. It shows progress and the number of pixels found. The same page works on a laptop with a video file (for tests). Optional live mode with `getUserMedia` only when `window.isSecureContext` is true; it uses the same slot logic.
- Acceptance: pure parts (slot cutting from timestamps) are tested on the host in `tree-mapping`; CI builds the WASM; a checklist in the pull request for Tomasz: record a scan of 20 pixels on the bench (issue 31) and see 20 points. `needs-validation`: Tomasz tests on his phone.

### 18. tree-web: 3D preview in the browser
- Labels: `Sandcastle`, `priority: high`. Blocked by: 4, 5, 9. Size: about 450 lines.
- Scope: `tree-web` (WASM, `wasm-bindgen` 0.2.130) runs `tree-core` `render` and draws the pixels on a 2D canvas with a perspective projection. Drag to turn, pinch to zoom. It takes positions from `/api/map` or the computed spiral. Page route `/preview`. It also shows the real tree state (effect and time from `/api/state`). WASM + JS size budget: 150 KB after gzip.
- Acceptance: projection maths tested on the host; CI `wasm` job green with the size check; the preview shows the same frame as `/api/frame` for a fixed time (host test compares the two).

### 19. web: mapping wizard
- Labels: `Sandcastle`, `priority: high`, `needs-validation`. Blocked by: 13, 15, 17, 18. Size: about 480 lines.
- Scope: `web/mapping.html`. Steps: (1) enter the tree height and the camera distance (defaults 3,300 mm and 5,000 mm); (2) for each view: "Start scan", record, "Upload video", progress, number of pixels found, retake; (3) "Compute"; (4) show the result in the 3D preview with quality numbers; (5) "Save to tree" (`POST /api/map`) or "Discard". Plain English text with pictures made from CSS (no image files). The wizard accepts 2 to 4 views.
- Acceptance: a host test of the wizard state machine (steps, retake, skip); the CI `wasm` job is green; `needs-validation`: Tomasz runs one full mapping at issue 34.

### 20. firmware: OTA update from the page
- Labels: `Sandcastle`, `priority: medium`, `needs-validation`. Blocked by: 12. Size: about 350 lines.
- Scope: partition table `partitions.csv` with `nvs` 24 KB, `otadata`, `ota_0` and `ota_1` (1.7 MB each for 4 MB flash). Route `POST /api/ota` (the firmware file). It writes the other slot, checks the image, reboots, and rolls back if the new firmware does not mark itself valid within 60 s. The settings section of the page has a file chooser. Optional token (issue 24).
- Acceptance: update logic as a state machine with fakes; CI cross-build for both chips; the image size of both chips is below 1.6 MB (a CI step prints it and fails above the limit); `needs-validation`: Tomasz updates the device once.

### 21. tools/qr: QR codes for hotspot and page
- Labels: `Sandcastle`, `priority: medium`. Blocked by: 1. Size: about 250 lines.
- Scope: host binary with `qrcode` 0.15.0 and `dotenvy` 0.15.7. It reads `.env`. It writes `qr-hotspot.svg` (text `WIFI:T:WPA;S:<ssid>;P:<password>;;`) and `qr-page.svg` (text `http://choinka.local`; option `--ip` gives `http://192.168.4.1`). A print sheet `qr-sheet.html` with both codes and the SSID in text. The files are in `.gitignore` (they hold the password). The Wi-Fi text escapes `\`, `;`, `,`, `:` and `"`.
- Acceptance: tests of the escape function and of the text; the output SVG is valid XML; no secret appears in the git history.

### 22. docs: placement and hardware guide
- Labels: `Sandcastle`, `priority: medium`. Blocked by: 4. Size: about 400 lines.
- Scope: update `docs/placement.md` (the bot added it from the placement plan in B1: spiral, turn spacing, formulas, calculation block, power feeds, mapping notes; fix errors and add the measured values) and write `docs/hardware.md`: wiring diagram in text (PSU, fuse, feed points, ESP32, level shifter 74AHCT125 or equal, 330 ohm to 470 ohm data resistor, 1,000 uF capacitor on the supply, common ground), tables for 5 V and 12 V strings, how to measure current, how to test with 50 pixels first, safety list. No part is bought by the bot. No claim without a source: mark estimates as estimates.
- Acceptance: the docs have the section list above; a link check script in `scripts/precommit.sh` (relative links only) passes.

### 23. tree-core: more effects and auto-play
- Labels: `Sandcastle`, `priority: medium`. Blocked by: 5. Size: about 450 lines.
- Scope: effects `fire` (rises along Z), `snow` (falling points, seeded), `twinkle`, `aurora` (smooth noise along Z and angle), `sweep` (a plane that moves up and down), `candy` (spiral stripes in red and white). A playlist: the engine can change the effect every N seconds (`auto <seconds|off>`). Each effect has a golden test.
- Acceptance: the PRD section 9 item 3 rules for each new effect; the command `auto` has parser and engine tests.

### 24. firmware and mock-server: API token for the bot
- Labels: `Sandcastle`, `priority: medium`. Blocked by: 12. Size: about 300 lines.
- Scope: optional token (`CHOINKA_API_TOKEN` at build time, or set once through the page). When set, `POST /api/*` needs the header `Authorization: Bearer <token>`. `GET /api/state` stays open. Constant-time compare. `docs/api.md` with `curl` examples for the bot (`curl -X POST --data 'effect rainbow_height' http://choinka.local/api/cmd`). A note about the subnet router for Tailscale (PRD O6).
- Acceptance: tests (no token, wrong token, right token, token unset); the token never appears in logs (test with a log capture).

### 25. page and firmware: move to another tree
- Labels: `Sandcastle`, `priority: medium`. Blocked by: 13, 19. Size: about 350 lines.
- Scope: settings page: change pixel count (1 to 1,024), colour order, data speed and current limit; export the map as a JSON file; import a JSON file; "forget map" (back to the computed spiral); "forget Wi-Fi" (back to the hotspot). Each change asks for confirmation. `docs/move.md` with the steps.
- Acceptance: tests for export and import (round trip, bad file); a change of the pixel count resets the map (with a warning).

### 26. firmware: captive portal for the hotspot
- Labels: `Sandcastle`, `priority: low`. Blocked by: 11, 12. Size: about 250 lines.
- Scope: in hotspot mode, a DNS server answers every name with `192.168.4.1`, and the HTTP server redirects unknown paths to `/`. Phones then show the "sign in" page. A switch in `Config` turns it off.
- Acceptance: the DNS packet logic is pure and tested on the host (query in, answer out); CI cross-build.

### 27. firmware: time and schedule
- Labels: `Sandcastle`, `priority: low`. Blocked by: 12, 13. Size: about 350 lines.
- Scope: SNTP when a station connection exists. Time zone `CET-1CEST,M3.5.0,M10.5.0/3` (Europe/Warsaw). Commands `schedule on <hh:mm> off <hh:mm>` and `schedule clear`. The schedule is saved. Without a time source, the schedule is not used and `status` says so.
- Acceptance: schedule logic in `tree-core` with a fake `Clock` (day change, midnight cross, no time); CI cross-build.

### 28. release workflow and flash guide
- Labels: `Sandcastle`, `priority: medium`. Blocked by: 20, 25. Size: about 300 lines.
- Scope: `.github/workflows/release.yml` on a tag `v*`: builds both firmware images, makes a merged flash image for each chip, attaches both and the checksums to the GitHub release. `docs/flashing.md`: `espflash` 4.7.0 commands for the first flash by USB, how to find the serial port, how to recover a bad flash, how to update by OTA. Workflow job names are not in the required list.
- Acceptance: a dry run on a pull request (`workflow_dispatch` input `dry_run`) builds the images; the guide has been followed by the bot on the CI artifacts (the file names match).

### 29. HARDWARE: identify the ESP32
- Labels: `hardware`, `needs-validation`, `priority: critical`. Blocked by: none.
- Tomasz does: connect the ESP32 to a computer by USB. Run `espflash board-info` (espflash 4.7.0). Copy the output into the issue: chip, revision, flash size, MAC. Take a photo of the board (both sides). Tell if it has a USB-C or micro-USB port and a BOOT button.
- Done when: the chip and the flash size are in the issue. Then the bot updates PRD O1 and checks that the firmware targets match. A RISC-V chip needs a new issue.

### 30. HARDWARE: pixel facts and tree measurements
- Labels: `hardware`, `needs-validation`, `priority: high`. Blocked by: none.
- Tomasz does: read the product page or the label of the pixels. Write: voltage (5 V or 12 V), chip (WS2811, WS2815, other), data speed (800 kHz or 400 kHz), colour order, pixel count, number of strings, wire length between pixels (pitch), connector type, indoor or outdoor rating. Measure the tree: height, base diameter, diameter at the top of the lights. Fill the calculation block in `docs/placement.md`.
- Done when: all values are in the issue. The bot copies them to `docs/placement.md` and `Config` defaults.

### 31. HARDWARE: bench build with 50 pixels
- Labels: `hardware`, `needs-validation`, `priority: high`. Blocked by: 29, 30.
- Tomasz does (with the bot's help in chat): follow `docs/hardware.md`. Connect the ESP32, a level shifter, a data resistor, a fused PSU and the first 50 pixels on a table. Common ground. Measure the current at full white for 50 pixels with a meter. Write the value in the issue. The bot uses it to set `max_ma` (issue 7) and to size the PSU for 500 pixels with 20 % reserve. Tomasz buys any missing part. The bot does not buy.
- Done when: the current value and the PSU size are in the issue, and the wiring has a photo.

### 32. HARDWARE: first flash and device test
- Labels: `hardware`, `needs-validation`, `priority: high`. Blocked by: 10, 11, 12, 31.
- Tomasz does: flash the firmware (the artifact `choinka-esp32` or `choinka-esp32s3` of the newest green `ci` run on `main`; download it with `gh run download <run id> -n choinka-esp32s3`; see `docs/flashing.md`). The same run has the ELF artifacts `firmware-elf-esp32` and `firmware-elf-esp32s3`. Decode a panic backtrace with `xtensa-esp-elf-addr2line -pfiaC -e firmware <addresses>`. Test with 50 pixels: (1) the pixels light in the right order and the right colours; (2) hotspot `Choinka` appears; (3) the phone opens `http://choinka.local` and `http://192.168.4.1`; (4) all effects run; (5) the brightness cap works; (6) a power cycle keeps the settings. Send a video of the pixels and a screenshot of the page.
- Done when: all 6 points pass, or the failing points are in new issues.

### 33. HARDWARE: hang the lights on the tree
- Labels: `hardware`, `needs-validation`, `priority: high`. Blocked by: 22, 30, 31.
- Tomasz does: follow `docs/placement.md`. One spiral from the bottom to the top. Turn spacing 20 cm to 30 cm. Pixel 0 at the bottom next to the controller. Keep pixels on the outside of the branches. Add power feeds as the plan says (every 50 pixels at 5 V, every 100 pixels at 12 V; use the measured current from issue 31). Put a fuse on each feed. Mark pixel 0 and the feed points. Check that the tree is stable. Take a photo.
- Done when: all pixels light with the all-white test at low brightness and there is no voltage drop that you can see (the top pixels are not red or dim).

### 34. HARDWARE: mapping session on the tree
- Labels: `hardware`, `needs-validation`, `priority: high`. Blocked by: 19, 32, 33.
- Tomasz does: dark room, phone on a tripod, 4 m to 6 m from the tree, portrait mode, lock exposure and focus if the phone allows it. Open the mapping page and follow the steps: 4 views, 90 degrees apart (turn the tree or walk with the tripod). Save the result. Check the 3D preview against the real tree. Send a screenshot and the quality numbers.
- Done when: at least 95 % of the pixels have a measured position and the preview looks like the tree. If not, the bot opens new issues with the video as proof.

### 35. HARDWARE (optional): stock WLED demo
- Labels: `hardware`, `needs-validation`, `priority: low`. Blocked by: 29.
- Use only if the Rust firmware is late. Tomasz flashes stock WLED v16.0.1 to the ESP32 from the WLED web installer and sets the pixel count and the pin. This erases the Rust firmware. To return, flash our release (issue 28). The bot does not do this step without Tomasz's say.
- Done when: the tree shows WLED effects.

### 36. HARDWARE: phone camera test over plain HTTP
- Labels: `hardware`, `needs-validation`, `priority: medium`. Blocked by: 8.
- Tomasz does: run `cargo run -p mock-server -- --bind 0.0.0.0:8080` on a laptop (or ask the bot to). Open `http://<laptop-ip>:8080/phone-test` on the phone. The page shows `isSecureContext`, tries `getUserMedia`, and tries the video file input. Repeat on every phone that you will use (iPhone, Android). Send the screenshots. Also test `http://choinka.local` on Android after issue 32.
- Done when: results are in the issue. The bot updates PRD O5 and O9. This only decides if the optional live mode (issue 17) is worth it.

## Summary table

| # | Title | Priority | Labels | Blocked by |
|---|-------|----------|--------|------------|
| 1 | CI, workspace skeleton, pre-commit | critical | Sandcastle | - |
| 2 | tree-core base types | high | Sandcastle | 1 |
| 3 | tree-core config and position format | high | Sandcastle | 2 |
| 4 | tree-core computed spiral | high | Sandcastle | 2 |
| 5 | tree-core engine and six effects | high | Sandcastle | 2 |
| 6 | tree-core commands, engine, ports | high | Sandcastle | 3, 5 |
| 7 | tree-core power limiter | high | Sandcastle | 6 |
| 8 | tools/mock-server | high | Sandcastle | 6 |
| 9 | web control page | high | Sandcastle | 8 |
| 10 | firmware WS2811 RMT output | high | Sandcastle | 6, 7 |
| 11 | firmware Wi-Fi manager | high | Sandcastle | 1 |
| 12 | firmware HTTP, mDNS, API | high | Sandcastle | 6, 9, 11 |
| 13 | firmware flash storage | high | Sandcastle | 3, 12 |
| 14 | tree-mapping pixel finder | high | Sandcastle | 2 |
| 15 | tree-mapping combine views | high | Sandcastle | 3, 4, 14 |
| 16 | firmware scan mode | high | Sandcastle | 12 |
| 17 | web video capture and frame reader | high | Sandcastle, needs-validation | 14, 16 |
| 18 | WASM 3D preview | high | Sandcastle | 4, 5, 9 |
| 19 | web mapping wizard | high | Sandcastle, needs-validation | 13, 15, 17, 18 |
| 20 | firmware OTA | medium | Sandcastle, needs-validation | 12 |
| 21 | tools/qr | medium | Sandcastle | 1 |
| 22 | docs placement and hardware | medium | Sandcastle | 4 |
| 23 | more effects and auto-play | medium | Sandcastle | 5 |
| 24 | API token for the bot | medium | Sandcastle | 12 |
| 25 | move to another tree | medium | Sandcastle | 13, 19 |
| 26 | captive portal | low | Sandcastle | 11, 12 |
| 27 | time and schedule | low | Sandcastle | 12, 13 |
| 28 | release workflow and flash guide | medium | Sandcastle | 20, 25 |
| 29 | HW: identify ESP32 | critical | hardware, needs-validation | - |
| 30 | HW: pixel facts, tree size | high | hardware, needs-validation | - |
| 31 | HW: bench build 50 pixels | high | hardware, needs-validation | 29, 30 |
| 32 | HW: first flash and device test | high | hardware, needs-validation | 10, 11, 12, 31 |
| 33 | HW: hang lights | high | hardware, needs-validation | 22, 30, 31 |
| 34 | HW: mapping session | high | hardware, needs-validation | 19, 32, 33 |
| 35 | HW (optional): WLED demo | low | hardware, needs-validation | 29 |
| 36 | HW: phone camera test over HTTP | medium | hardware, needs-validation | 8 |

Order for the loop (same priority): the loop takes the lowest number first.
