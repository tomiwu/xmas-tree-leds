# ADR 0003: Remote effects from the bot

Status: accepted (Tomasz approved phase 1 on 2026-12-08; veto allowed). Date: 2026-12-08.

## Context

- Tomasz tells the bot how the tree must look. The bot makes or changes the effect.
- The bot runs on a cloud Linux box. It is not on the home LAN.
- The board (ESP32-S3, ESP-IDF v5.5.6, esp-idf-svc 0.54.2) is on the home Wi-Fi. The tree will have Wi-Fi with internet.
- The ESP32 cannot run a Tailscale client (PRD O6).
- The board already has a text command language and `POST /api/cmd` with an optional Bearer token (`docs/api.md`).

## Decision

1. **Reach.** The board connects out over WebSocket with TLS (wss) to a Kody package app (`@tomiwu/choinka`). The board is the client. No port is opened on the home router. The bot writes a command into the Kody app. The app pushes the command to the board.
2. **Commands are signed.** Each remote command has an envelope: a key id, a counter and an HMAC-SHA256. The key is a shared secret of the board and Kody. The board rejects an envelope with a bad HMAC, an unknown key id or a counter that is not larger than the last accepted counter. The last counter is saved in NVS. The relay is then only a pipe.
3. **Offline.** When the relay or the internet is not available, the tree keeps the last effect and the last settings. The phone page on the LAN and on the hotspot `Choinka` works as before. The remote link is never necessary for the tree to work.
4. **No polling.** The board does not poll Kody. It keeps one WebSocket open. Kody free plan limits (read on 2026-12-08): outbound fetches 2500 per week, execute 400 per week, saved packages 10 (8 used), secrets 25 (20 used).
5. **Kody source is in the repo.** The source of the Kody app is in `kody/choinka/`. The project bot deploys it to Kody by hand. The loop does not deploy to Kody.

## Phase plan

| Phase | Content |
|-------|---------|
| 1 | Parameters of the built-in effects (`scale`, `seed`, `palette`, `speed`, colours, brightness) and the relay (signed envelope, WebSocket client, Kody app, remote status on the phone page, docs). |
| 2 | A small expression language with a stack machine in `tree-core` (Pixelblaze model: `render3D(index, x, y, z)`). Safety: no loops, fuel per pixel, frame-time watchdog, revert after a bad program. |
| 3 | A library of programs with versions, stored clips, and a camera feedback loop (the bot sees the tree). |

## Rejected options

- Port forward on the router: plain HTTP with a token on the internet.
- WireGuard client on the board: `trombik/esp_wireguard` 0.9.0 lists ESP-IDF 4.2 to 4.4 and does not list the ESP32-S3.
- Tailscale subnet router or a Kody execution context on an always-on home machine: needs a machine that stays on. Bad for a tree that moves.
- Frames streamed from the cloud: needs a stable link. The Kody realtime channel has a soft limit of about 20 broadcasts per second.
