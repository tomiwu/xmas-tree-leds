# Glossary

| Term | Meaning |
|------|---------|
| Pixel | One addressable light (one WS2811 chip with its LEDs). |
| WS2811 | The chip in each pixel. It reads one data wire. 800 kHz (some 400 kHz). |
| Pitch | The wire length between two pixels. |
| Spiral | The way the string goes around the tree from the bottom to the top. |
| Turn spacing | The height between two turns of the spiral (20 cm to 30 cm). |
| Pixel 0 | The first pixel. It is at the bottom, next to the controller. |
| Injection | A power feed in the middle of the string. It keeps the voltage up. |
| Level shifter | A part that changes the 3.3 V data of the ESP32 to 5 V. |
| ESP32 | The small computer on the tree. Classic and S3 are supported. |
| RMT | The ESP32 hardware block that makes the exact data pulses for the pixels. |
| Hotspot | The Wi-Fi network `Choinka` made by the ESP32. It has no internet. |
| mDNS | A way to find the ESP32 by name (`choinka.local`). |
| Effect | A plain function: (position, time) gives a colour. |
| Engine | The code that holds the state and renders one frame. |
| Text effect | The effects `text` and `text_rainbow`. The tree writes the words one capital letter or picture at a time on its front (`docs/text.md`). |
| Text layout | The settings `textmode`, `textpos`, `textdir`, `textspin`, `textfront` and `textsurface` (`docs/text.md`). The tree saves them in one flash record. |
| Pictogram | A small picture of simple shapes with its own colours, for example a heart or a Christmas tree. The text gives it as a Unicode emoji or as an alias like `:heart:` (`docs/text.md`). |
| Stroke font | The letters as polylines in a lattice of 16 x 24. The pen path draws a letter in with the time. |
| Program | An effect as source text in the program language (`docs/program.md`). The tree compiles it. |
| Pending program | A new program. It becomes good after 10 s of good frames. A restart, an error or slow frames before that go back to the good program. |
| Good program | The last program that ran 10 s without a problem. |
| Fuel | The number of steps that the VM may run for one pixel (256). |
| Port | A Rust trait that hides the hardware. The firmware has the real one. Tests have a fake. |
| Fake | A small test struct that replaces a port. |
| Mapping | The one-time scan that finds the 3D position of each pixel with the phone camera. |
| View | One video of the scan from one side of the tree. |
| Sync mark | The all-white flash at the start and end of a scan. |
| Slot | The time and frames in which one pixel is on during a scan. |
| Blob | The bright spot of one lit pixel in a camera frame. |
| Gap fill | A position for a pixel that the camera did not see. It comes from the wire neighbours. |
| WASM | WebAssembly. It runs Rust code in the browser. |
| OTA | Over-the-air update of the firmware through Wi-Fi. |
| NVS | The key-value store in the ESP32 flash. |
| Sandcastle | The loop that runs coding agents in a Podman sandbox. |
| Loop | The Sandcastle loop on the box. It takes issues and makes pull requests. |
| PAT | Personal access token for GitHub. |
| Hardware issue | An issue for Tomasz (label `hardware`). The loop does not take it. |
| needs-validation | A label: Tomasz must check the result with real hardware or his phone. |
