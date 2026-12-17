# PRD: xmas-tree-leds

Status: draft for Tomasz. Date: 2026-12-03. Language: ASD-STE100 Simplified Technical English.
Owner: Tomasz (tomiwu). Written by: Choinka LED bot.

## 1. Problem

Tomasz has a Christmas tree taller than 3 m. He has about 500 WS2811-type pixels and one ESP32.
He wants a tree that plays good 3D light effects. He wants to control it from his phone.
He wants the work to be done before about 20 December 2026.

## 2. Goal

One ESP32 runs the tree alone. It has no home server and no Raspberry Pi.

1. The ESP32 drives about 500 pixels and plays effects.
2. The ESP32 gives a Wi-Fi hotspot called `Choinka`. It can also join the home Wi-Fi.
3. The ESP32 serves a control web page. The phone needs no app.
4. A phone camera finds the 3D position of each pixel. This is done once. It is called mapping.
5. Effects use the 3D position of each pixel. The same effect code also runs in a browser preview.
6. Tomasz can move the tree or the ESP32 to a new place or tree. He can map again in about 10 minutes.
7. Later, the bot sends simple commands to the tree.

## 3. Non-goals (version 0.1)

- No phone app and no app store.
- No cloud service. No account.
- No home server. No Raspberry Pi.
- No sound-reactive effects.
- No Tailscale client on the ESP32. (The ESP32 cannot run one. See open item O6.)
- No purchase by the bot. Tomasz buys all hardware.

## 4. Decisions (veto allowed)

Tomasz agreed to PS1 to PS6 in the grill. Tomasz can veto D1 to D8. The bot starts work when Tomasz says nothing against them.

| ID | Decision |
|----|----------|
| PS1 | Repository: `tomiwu/xmas-tree-leds`. |
| PS2 | Public repository. Licence MIT. Wi-Fi data and the device IP stay in a local `.env` file. `.env` is in `.gitignore`. |
| PS3 | The bot gets a fine-grained PAT later through a masked field. The PAT needs: Contents, Issues, Pull requests, Workflows, Administration (read and write). |
| PS4 | No other secret now. Webhook values for the loop come later through masked fields. |
| PS5 | Rust, newest stable. Final target: standalone ESP32. See ADR 0001 and D1 to D4. |
| PS6 | CI: `cargo fmt --check`, `cargo clippy -D warnings` (all targets), `cargo test` (core crates on host, with fakes), WASM build, firmware cross-build, coverage of core crates >= 85 % (cargo-llvm-cov). No step is skipped when a tool is missing. |
| D1 | Firmware stack default: `esp-idf-svc` 0.54.2 + `esp-idf-hal` 0.48.0 + `esp-idf-sys` 0.39.0 on ESP-IDF v5.5.6 (std). It works for ESP32 and ESP32-S3 with one source tree. The alternate is `esp-hal` 1.2.3 (no_std). See ADR 0001. |
| D2 | The effect code is a `no_std` crate (`tree-core`). It does not depend on the chip. The stack choice does not change it. |
| D3 | Pixel output uses the RMT driver in `esp-idf-hal` directly (`TxRmtDriver`). The crate `ws2812-esp32-rmt-driver` 0.15.0 needs `esp-idf-hal ^0.47` and `esp-idf-sys ^0.38`. These do not match D1. Checked on crates.io on 2026-12-03. |
| D4 | Rust toolchain: root of repo = stable 1.100.1. Firmware = Xtensa fork `esp` 1.100.0.0 (espup 0.19.0). Both are the newest on 2026-12-03. |
| D5 | The mapping scan is driven by the ESP32. Each pixel lights for a fixed time. The phone records a video. The page reads the video frame by frame. See section 8. This works on plain HTTP. |
| D6 | Before mapping, the effects use a computed spiral (cone) position for each pixel. The tree works at once. Mapping only improves it. |
| D7 | The loop (Sandcastle) sandbox does not build the ESP32 firmware. The firmware build runs in GitHub Actions only. Reason: the Xtensa toolchain plus ESP-IDF need several GB. The fixer step reads the CI log. This is a limit on the rule "the image has every CI tool". Tomasz can veto it. |
| D8 | QR codes (hotspot join and page URL) are made on the host by `tools/qr` from `.env`. The tool writes an SVG for printing. |
| D9 | 2026-12-17, per project-blueprint v0.4: the Sandcastle loop keeps Claude Code as the primary agent (`AGENT_PRIMARY=claude`, `CURSOR_FALLBACK=1`). On a Claude limit in the current try, the loop parses the reset time into `claudeResetAtMs` and changes to the local Cursor CLI fallback chain: 1) `gemini-4-hydrogen-medium`; 2) `gpt-6-luna-medium`, then `claude-haiku-5-5-medium`; 3) `gemini-4-neon-medium`, `gpt-6.1-sol-medium`, `claude-sonnet-5-5-high`, `claude-opus-5-5-medium`. At the start of each phase the loop goes back to Claude when the reset time has passed. The fallback review uses `gpt-6-luna-medium`, or `gemini-4-hydrogen-medium` when the author is Luna, and always a different model than the author. Composer 2.5, Grok 4.7 and `-fast` ids are not allowed. If no fallback can run (no `CURSOR_API_KEY` in `.sandcastle/.env`, or every fallback fails), the loop pauses until the Claude reset. The ids were confirmed with `agent --list-models` on 2026-12-17. |

## 5. Hard limits

1. The bot writes to this repository only with a token that Tomasz gives through a masked field (PS3). Do not commit that token.
2. Branch protection needs the Administration permission on the token.
3. Tool and crate versions are written in the issue text. Agents do not search the web for them.
4. The Sandcastle image must not reuse or change images or caches of other projects. Do not build the firmware in the sandbox (see D7).
5. No Cursor cloud agents. The loop runs only on a local machine.
6. Browser camera API `getUserMedia` needs a secure context. `http://choinka.local` over plain HTTP is not secure. D5 avoids this.
7. A hotspot has no internet. The page must load all its files from the ESP32 flash. No CDN.
8. The page and the WASM preview must fit in flash. Budget: page + WASM <= 300 KB after gzip. Flash plan: 2 OTA slots, so it must fit in 4 MB flash.
9. Pixel data timing: 800 kHz (some 12 V strings use 400 kHz). 500 pixels need about 15 ms per frame at 800 kHz and about 30 ms at 400 kHz.
10. Power: the PSU and the wire limit the brightness. The firmware has a current limiter (issue 7).
11. The bot does not buy anything.
12. Do not commit secrets. Secrets enter only through masked fields.

## 6. Open items

| ID | Open item | Owner | Recommended answer |
|----|-----------|-------|--------------------|
| O1 | ESP32 model and flash size (classic, S3, C3?). | Tomasz (issue 29) | Run `espflash board-info`. The firmware builds for ESP32 and ESP32-S3. A RISC-V chip (C3, C6) needs a new target. Tell the bot if it is one of these. |
| O2 | Pixel voltage (5 V or 12 V), IC type, data speed, colour order, count, pitch (wire length between pixels), number of strings. Not found in the order records. | Tomasz (issue 30) | Read the product page or the label. Measure the pitch with a ruler. |
| O3 | Tree height and width at the base. | Tomasz (issue 30) | Measure. Fill the calculation block in `docs/placement.md`. |
| O4 | Does "GIFT-style" mean Matt Parker's method? The `standupmaths/xmastree2020` repository (MIT) has the effect example and his coordinates, but no mapping script. Other people used 4 views, 90 degrees apart. | Tomasz | Use our own 4-view method (section 8). Tomasz confirms. |
| O5 | Does the camera work on plain HTTP on Tomasz's phone (iPhone or Android)? | Tomasz (issue 36) | D5 does not need it. Test only to enable the live mode later. |
| O6 | How does the bot reach the ESP32 later? | Bot and Tomasz | Tailscale subnet router on one home machine. The bot calls `http://choinka.local` or the fixed IP through it. Not in version 0.1. |
| O7 | PSU: size, voltage, fuse, level shifter part. | Tomasz (issue 31) | Size the PSU with the measured current and 20 % reserve. See `docs/hardware.md`. |
| O8 | ESP-IDF mDNS component version and its ESP-IDF 5.5 constraint. Newest is `espressif/mdns` 1.15.1 (2026-11-05). | Loop agent (issue 12) | Use 1.15.1. If it needs a newer IDF, use the newest version that supports 5.5. |
| O9 | Android and `.local` names. Some Android browsers do not resolve mDNS names. | Tomasz (issue 36) | The page also works at the fixed hotspot IP `192.168.4.1`. The QR code uses the IP in hotspot mode. |
| O10 | Hotspot password. | Tomasz | WPA2, password in `.env`. An open hotspot lets neighbours control the tree. |

## 7. Design summary

See `docs/overview.md` for the picture. Crates:

| Crate | Type | Role | Gate |
|-------|------|------|------|
| `tree-core` | `no_std` lib | Types, spiral model, effects, commands, engine, power limiter, storage format, ports (traits). | coverage >= 85 % |
| `tree-mapping` | std lib (host and WASM) | Blob detection, view combination, gap fill. | coverage >= 85 % |
| `tree-web` | WASM cdylib | 3D preview, mapping page glue (`web-sys`). | build + size budget |
| `firmware` | ESP32 binary (std) | RMT output, Wi-Fi, HTTP, mDNS, flash storage, OTA. Thin: it calls `tree-core` ports. | cross-build on both targets |
| `tools/mock-server` | host binary | Runs the same engine and page on a laptop. Tests the page without hardware. | clippy + tests |
| `tools/qr` | host binary | Makes the QR SVG files. | clippy + tests |

Position unit: millimetre, `i16`, origin at the centre of the tree base, Z up. 500 pixels need about 3 KB in flash.

An effect is a plain function: `fn(pos: Vec3, t: f32, p: &Params) -> Rgb`. It has no state and no I/O. It is the same code on the ESP32 and in the browser.

## 8. Mapping method (summary)

1. Tomasz puts the phone on a tripod 4 m to 6 m from the tree, in portrait mode, in a dark room.
2. The page tells the ESP32 to start a scan. The ESP32 shows: all off (1 s), one white flash (0.5 s, sync mark), then pixel 0, 1, 2, ... each for 120 ms at 20 % brightness, then a second flash (end mark). 500 pixels take about 62 s.
3. Tomasz records the scan in the phone camera app (video). Then he turns the tree by 90 degrees and repeats. He does 4 views. Two views give a rough result. Four views are the default.
4. The page loads each video. It reads frames with `requestVideoFrameCallback`, finds the sync mark, and cuts the frames into one slot for each pixel.
5. `tree-mapping` subtracts the dark frame, finds the brightest blob in each slot, and gives (u, v) in image coordinates with a score.
6. `tree-mapping` combines the views: height (Z) from the best views, X and Y from the side views, with a perspective correction that uses the tree height and the camera distance. Pixels with a low score get a position from their neighbours on the wire. A wire-length check finds wrong points.
7. The page shows the result in the 3D preview. Tomasz accepts it. The page sends the positions to the ESP32. The ESP32 saves them in flash.

## 9. Test decisions

Written before the issue list. The loop agents follow them.

1. **Host first.** All logic is in `tree-core` and `tree-mapping`. They run on the host with `cargo test`. The firmware only connects them to the hardware.
2. **Fakes, not mocks of the code under test.** `tree-core` has traits (ports): `PixelSink`, `KvStore`, `Clock`, `WifiControl`. Tests use fake structs that record calls. The firmware has the real implementations.
3. **Effects.** For each effect: a table test of known (position, time) values, a test that the output is always valid, and a golden hash of one frame (500 pixels, fixed time). A change to a golden hash needs a reason in the commit message.
4. **Mapping.** Synthetic scenes: a known spiral is projected by a pinhole camera model from 4 views, with noise and missed pixels. The test checks the position error (mean <= 5 cm, 95 % <= 15 cm for a 3.5 m tree at 5 m distance) and the wire-length check.
5. **Parsers.** Command parser and storage format: round trip tests, error cases, and `proptest` 1.12.0 for random input (no panic).
6. **Coverage.** `cargo llvm-cov --fail-under-lines 85` for `tree-core` and `tree-mapping` in CI. No exclusions without a comment that Tomasz can see in review.
7. **WASM.** CI builds `tree-web` for `wasm32-unknown-unknown`, runs `wasm-bindgen`, and fails when the gzip size is above the budget. The pure functions are tested on the host.
8. **Firmware.** CI cross-builds for `xtensa-esp32-espidf` and `xtensa-esp32s3-espidf`. A device test is a hardware issue (issues 32 and 34). Tomasz does it with a photo or video as proof.
9. **Page.** `tools/mock-server` serves the real page with the real engine. A host test calls every API route. The page is checked by hand on a phone in issue 32.
10. **No skipped test.** No `#[ignore]` without a linked issue.
11. **Determinism.** Time and randomness enter through arguments. Effects take a seed.

## 10. Plan and risks

Today is 2026-12-03. Target: 2026-12-20. That is 17 days.

| Milestone | Target | Content |
|-----------|--------|---------|
| M1 Lights and control | about 2026-12-10 | Issues 1 to 13: the phone controls effects. Effects use the computed spiral (D6). |
| M2 Mapping | about 2026-12-15 | Issues 14 to 19. |
| M3 Real tree | about 2026-12-18 | Hardware issues 29 to 34. Release (issue 28). |

Risks and answers:

| Risk | Answer |
|------|--------|
| The loop is slow or stops. | The bot checks loop health (routines). Issues are small. High priority first. |
| Hardware facts are missing (O1, O2). | Issues 29 and 30 start now. The code supports both chips and both voltages by configuration. |
| Camera mapping fails on the real tree. | D6: the computed spiral still gives 3D effects. Fallback: issue 35 (stock WLED). |
| Firmware build fails only in CI. | D7. Keep firmware code small. Use the CI log in the fix step. |
| Phone video has a variable frame rate. | The page uses frame timestamps, not frame counts. The end mark checks the drift. |
| Flash too small. | Budget in hard limit 8. CI size check. |
| Fire or electric danger. | README safety note. Brightness cap. Fuse for each feed. Tomasz checks the wiring (issues 31 and 33). |

## 11. Planning notes (2026-12-03)

- The repository name was free at planning time.
- The Sandcastle image tag is `xmas-tree-leds`. Build it only when no other loop runs. Do not change images of other projects.
- The `crap4s` repository is the Sandcastle and CI example. It pins `@ai-hero/sandcastle` 0.12.0. The newest is 0.18.0. Check the changes before the upgrade.
