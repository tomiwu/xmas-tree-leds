# ADR 0001: Rust on a standalone ESP32

Status: proposed (Tomasz can veto). Date: 2026-12-03.

## Context

- The tree must run alone. There is no home server and no Raspberry Pi.
- The ESP32 model is not known yet (open item O1). It is probably ESP32 classic or ESP32-S3.
- The firmware must do: pixel output, Wi-Fi hotspot and station, HTTP server, mDNS, flash storage, OTA update.
- The effect code must also run in a browser (WASM) for a 3D preview.

## Options

| | A: `esp-idf-svc` + `esp-idf-hal` (std) | B: `esp-hal` (no_std) |
|--|--|--|
| Versions (2026-12-03) | esp-idf-svc 0.54.2, esp-idf-hal 0.48.0, esp-idf-sys 0.39.0, ESP-IDF v5.5.6 | esp-hal 1.2.3, esp-radio 0.18.0, esp-rtos 0.4.0 |
| Wi-Fi hotspot + station together | Yes. Mature. | Yes. Needs `unstable` features. |
| HTTP server | `EspHttpServer` built in | Not built in. Use `picoserve` 0.21.0. |
| mDNS | ESP-IDF component `espressif/mdns` 1.15.1 | `edge-mdns` 0.9.0 |
| NVS storage, OTA | Built in | Manual |
| Chips | One source tree for ESP32 and S3 with features | One source tree, different features |
| Build | Xtensa fork (espup 0.19.0), ESP-IDF download (several GB) | Xtensa fork, no ESP-IDF |
| Build time and disk | High | Low |
| Risk | Large toolchain in CI | Many parts are new or unstable |

## Decision

Use option A. The core crate `tree-core` is `no_std` and does not depend on the chip or on the stack.
The firmware crate is thin. If the chip is RISC-V (C3, C6) or if option A fails, we replace only the `firmware` crate with option B.

## Consequences

- Rust: root = stable 1.100.1. Firmware = Xtensa fork 1.100.0.0 (`esp` channel). `tree-core` must compile with both. Its minimum Rust version is 1.100.
- The `ws2812-esp32-rmt-driver` crate is not used. It needs `esp-idf-hal ^0.47`. We write a small WS2811 encoder on `TxRmtDriver` (issue 10).
- CI has two firmware jobs: `firmware-esp32` and `firmware-esp32s3`.
- The Sandcastle sandbox does not build the firmware (PRD D7).
- The ESP32 cannot run Tailscale. The bot reaches it through a subnet router (PRD O6).

## Review trigger

Review this ADR when Tomasz tells the chip model, or when the firmware CI job is red for more than two days.
