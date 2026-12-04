# Hardware guide

Status: draft. No value in this file is measured on the real tree yet. Tomasz measures the values in issues 30 and 31. Then the bot copies them here.

The bot does not buy any part. Tomasz buys all parts. Tomasz checks the wiring before he turns it on (issues 31 and 33).

Rules for numbers in this file:

- A number with the word "estimate" is a planning value. It is not a measured value. Measure it before you rely on it.
- A number from a formula shows the formula next to it.
- A number from a datasheet is not copied here. Read the datasheet of your parts.

See also: [placement](placement.md) (spiral and feed points), [overview](overview.md) (system picture), [PRD](PRD.md) (limits), [glossary](../GLOSSARY.md) (terms).

## 1. Parts list

| Part | Value | Why |
| --- | --- | --- |
| DC power supply (PSU) | 5 V or 12 V, as the pixels need. Size: see section 4. | Powers the pixels. |
| Fuse for each feed | Rated below the wire limit. See section 4. | Stops a fire when a wire shorts. |
| ESP32 board | Classic ESP32 or ESP32-S3 (PRD O1). | The controller. |
| Level shifter | 74AHCT125, or an equal part. | Changes the 3.3 V data to 5 V. |
| Data resistor | 330 ohm to 470 ohm, in series with the data wire. | Reduces ringing on the data wire. |
| Capacitor | 1,000 uF, across the supply at the start of the string. The voltage rating must be well above the supply voltage. | Absorbs the switch-on current. |
| Power wire | Copper pair, thick. See section 4. | Carries the current to the feed points. |
| Pixels | WS2811-type, 5 V or 12 V (PRD O2). | The lights. |

The 74AHCT125 runs from 5 V. It accepts a 3.3 V input as a logic high. This is the reason for the AHCT type. Check the datasheet of your part for the input threshold (source: the part datasheet).

## 2. Wiring diagram

The diagram is for one string. The 5 V case is shown. For a 12 V string, see the notes below the diagram.

```
 mains
   |
 [ certified PSU ]  5 V (or 12 V)
   |  +V                         GND
   |   |                          |
 [ main fuse ]                    |
   |                              |
   +---------------+--------------+----------------------+
   |               |              |                      |
   |           [ 1000 uF ]        |                      |
   |            (+) ... (-)       |                      |
   |               |              |                      |
   |               |              +---- GND bus ---------+--------+
   |               |                                              |
   |       +-------+-----------------------+                      |
   |       |  74AHCT125 (VCC = 5 V)        |                      |
   +-------+ VCC                           |                      |
   |       |  1OE -> GND (output enabled)  |                      |
   |       |  1A  <- ESP32 data pin (3.3 V)|                      |
   |       |  1Y  -> [ 330..470 ohm ] ---------> pixel DIN        |
   |       |  unused inputs -> GND         |                      |
   |       |  GND -------------------------+----------------------+
   |       +-------------------------------+                      |
   |                                                              |
   |    ESP32 board: 5 V pin or USB power  (GND to the GND bus) --+
   |
 [ fuse A ]---- feed 1: +V to pixel 0 (base) ----------+
 [ fuse B ]---- feed 2: +V to a middle point -----------+--> pixel string
 [ fuse C ]---- feed 3: +V to the far end --------------+
                         GND of each feed -> GND bus ---+
```

Notes on the diagram:

1. **Common ground.** The GND of the PSU, the ESP32, the level shifter and every feed must be one connected net. Without it, the data signal does not work.
2. **Capacitor.** Put the 1,000 uF capacitor close to the first feed point. Connect the plus lead to +V and the minus lead to GND. Observe the polarity.
3. **Data resistor.** Put the 330 ohm to 470 ohm resistor close to the first pixel (or at the level shifter output). Use one value from the range.
4. **Level shifter.** Pin 1OE must be at GND. Tie all unused inputs to GND. A floating input can make noise.
5. **Data direction.** The data goes one way: ESP32, level shifter, resistor, pixel 0, then up the string. Do not join the data wires of two strings. A second string needs its own data path, or it continues the first string.
6. **Feed points.** Each feed has its own fuse. Each feed joins +V and GND to the string. The data wire is not cut at a feed point. See [placement](placement.md), section 5.
7. **12 V strings.** The PSU is 12 V. The pixels get 12 V. The level shifter and the ESP32 still need 5 V (or the 3.3 V from the board). Use a separate 5 V converter (a buck module) for them. Connect all the GND together. Check the data level of your 12 V pixels in the datasheet. Many 12 V pixels read a 5 V data signal, but this is an estimate until you check the label or the datasheet.
8. **ESP32 power.** During the bench test, power the ESP32 from USB. In the final build, power it from the 5 V rail. Do not feed 5 V into the board and USB at the same time unless the board has a protection diode. Read the board documentation.
9. **Order of connection.** Connect GND first. Connect the data wire second. Connect +V last. Disconnect in the reverse order.

## 3. Colour order and data speed

The pixel colour order (RGB, GRB or other) and the data speed (800 kHz or 400 kHz) change the output. Set the colour order on the control page (Settings). The page cannot set the data speed yet (issue 25). Until then, the bot sets the speed in the `Config` defaults from the values in issue 30. The default speed is 800 kHz. Some 12 V strings use 400 kHz (PRD hard limit 9). At 400 kHz, a frame of 500 pixels takes about 30 ms (source: PRD hard limit 9).

If the colours are wrong, change the colour order first. If the pixels flicker, check the ground, the data resistor and the speed.

## 4. Power tables

### 4.1 Estimate of the current

The current of one pixel at full white is not known for your strings (PRD O2). The tables use these estimates. Replace them with your measured value (section 6).

| String type | Estimate for one pixel at full white | Power of one pixel |
| --- | --- | --- |
| 5 V, three LEDs | 60 mA (estimate) | 0.3 W (formula: 5 V x 0.06 A) |
| 12 V, three LED groups | 20 mA (estimate) | 0.24 W (formula: 12 V x 0.02 A) |

The formulas for the next tables:

- `I = N x I_pixel`
- `P = V x I`
- `I_psu = I x 1.2` (a reserve of 20 %, from issue 31)

### 4.2 Table for a 5 V string

| Pixels N | I at full white (estimate) | I with 20 % reserve | P with 20 % reserve |
| --- | --- | --- | --- |
| 50 | 3.0 A | 3.6 A | 18 W |
| 100 | 6.0 A | 7.2 A | 36 W |
| 250 | 15 A | 18 A | 90 W |
| 500 | 30 A | 36 A | 180 W |

### 4.3 Table for a 12 V string

| Pixels N | I at full white (estimate) | I with 20 % reserve | P with 20 % reserve |
| --- | --- | --- | --- |
| 50 | 1.0 A | 1.2 A | 14.4 W |
| 100 | 2.0 A | 2.4 A | 28.8 W |
| 250 | 5.0 A | 6.0 A | 72 W |
| 500 | 10 A | 12 A | 144 W |

### 4.4 The current limiter

The firmware has a power limiter (`tree-core`, `power.rs`). It estimates the current of each frame and scales the colours down when the sum is above the limit.

- The config field is `current_limit_ma`. The default is 2,000 mA until Tomasz measures the current (issue 31).
- The limiter models each colour channel as 20 mA at full value. One pixel is then 60 mA at full white. It does not know the voltage of your string.
- At the default, a white frame of 500 pixels is scaled to about 7 % (formula: 2,000 mA / 30,000 mA). This is safe and dim. Raise the limit after the measurement.

The page cannot set `current_limit_ma` yet (issue 25). Until then, the bot changes the default in `Config`, and Tomasz flashes the new firmware.

How to set the limit after the measurement:

1. Find the real current limit of the PSU: `I_real = I_rated / 1.2` (the 20 % reserve, as in section 4.1).
2. Find the measured current of one pixel: `I_pixel` in mA.
3. Set `current_limit_ma = I_real x 60 / I_pixel`. The factor 60 is the pixel current in the limiter model.

The formula holds when the current is in proportion to the colour values. Check it with the test in section 6. The field is a 16-bit value, so the highest limit is 65,535 mA.

### 4.5 Wire and voltage drop

The voltage drop of a copper wire pair follows from the resistivity of copper, 0.0172 ohm mm2 per m at 20 C (a standard physical value):

- `R_wire = 0.0172 x L / A` for one conductor, with `L` in metres and `A` in mm2.
- The current goes out and back, so use `2 x L` for the pair.
- `V_drop = I x R_pair`.

| Cross-section A | Resistance of one conductor (formula) |
| --- | --- |
| 0.5 mm2 | 0.034 ohm per m |
| 0.75 mm2 | 0.023 ohm per m |
| 1.0 mm2 | 0.017 ohm per m |
| 1.5 mm2 | 0.011 ohm per m |
| 2.5 mm2 | 0.007 ohm per m |

Example (formula result): a feed of 3 m with a 1.0 mm2 pair and 5 A. `R_pair = 0.0172 x 6 / 1.0 = 0.103 ohm`. `V_drop = 5 x 0.103 = 0.52 V`. This is 10 % of a 5 V supply. Use a thicker wire or a shorter feed.

The current limit of a wire depends on the insulation, the temperature and the bundle. The wire datasheet gives it. Do not guess it. Choose a fuse that is below the wire limit and above the normal current of the feed.

### 4.6 Fuses

- Use one main fuse after the PSU. Its rating is below the PSU rating and below the weakest wire.
- Use one fuse for each feed. A good first plan is a feed for each 50 pixels on a 5 V string and for each 100 pixels on a 12 V string (see [placement](placement.md), section 5, estimate).
- Rate each feed fuse above the estimated feed current at full white and below the wire limit.
- Use fuses that are rated for the supply voltage and for DC.

## 5. Feed points

The rules are in [placement](placement.md), section 5. In short:

1. Feed the start of each string at the base.
2. Feed the far end of each long string.
3. Add feeds in the middle: about every 50 pixels on 5 V strings, about every 100 pixels on 12 V strings (both are estimates).
4. Run a thick power pair up the trunk. Do not use only the thin wire of the string.
5. Give each string its own feed from the bus at the base.

## 6. How to measure the current

You need a digital multimeter with a DC current range that is above the expected current. You can also use a bench supply with a current display.

Do this on the bench with 50 pixels (section 7). Do not measure the full tree first.

1. Turn the PSU off. Connect the fused +V wire to the meter. Connect the meter output to the string +V. The meter is in series. Use the correct meter socket and range. A wrong socket can blow the meter fuse.
2. Check the wiring with the safety list (section 8).
3. Set the pixel count to 50 on the page (Settings). Keep `current_limit_ma` at the default of 2,000 mA. With a higher pixel count, the limiter scales the frame down, and the values in the next steps are wrong.
4. Turn the PSU on. The pixels must be dark or low. Write the idle current.
5. On the page, select the effect `solid`, set colour A to white and set the brightness to 30. You can also send the commands `effect solid`, `color a ffffff` and `brightness 30` to `/api/cmd` (for example `curl -X POST --data 'brightness 30' http://choinka.local/api/cmd`). Wait 10 seconds. Write the current as `I_30`.
6. Set the brightness to 60. Write the current as `I_60`.
7. Check that `I_60` is about two times `I_30`. If not, stop and write the values in issue 31.
8. Compute `I_full = I_30 / 0.30`. Compute `I_pixel = I_full / 50`.
9. Measure the voltage at the supply and at the last pixel of the string, at the same time, at brightness 60. The difference is the voltage drop. Compare it with section 4.5.
10. Optional full white test: this needs a `current_limit_ma` above 3,000 mA, thus a new firmware until issue 25 is done. Set the brightness to 100 and read the current and the voltage drop for a few seconds only. Turn the pixels off after the reading. Stay near the PSU. Stop when anything gets hot.
11. Write all values in issue 31: `I_30`, `I_60`, `I_full`, `I_pixel`, the voltage drop, and a photo of the wiring.

The bot uses `I_pixel` to set `current_limit_ma` (section 4.4) and to size the PSU for 500 pixels with a 20 % reserve.

## 7. Test with 50 pixels first

Test a short piece before you wire the whole tree. A fault then costs little.

1. Lay 50 pixels on a table. Do not put them in a bag or on a bed.
2. Wire the ESP32, the level shifter, the data resistor, the capacitor, the fuse and the PSU as in section 2. Use one feed at the start.
3. Look at the wiring twice. Check the polarity of the capacitor, the PSU and the pixels.
4. Power the ESP32 from USB first. Check that the hotspot `Choinka` appears.
5. Turn the PSU on. The pixels must light in the right order, from pixel 0.
6. Set the pixel count to 50 on the page. Set the colour order. Check red, green and blue. If the pixels flicker, the data speed can be wrong (section 3).
7. Run all effects. Look for flicker or wrong colours at the end of the string.
8. Measure the current (section 6).
9. Touch the fuse holder, the wires, the PSU and the capacitor after 10 minutes at 30 % brightness. They must not be hot. Turn off at once if one part is hot.
10. Write the result in issue 31 with a photo.
11. Add more pixels in steps (for example 50, 100, 250, then all). Measure the current at each step.

## 8. Safety list

1. Use only a certified low-voltage DC supply (5 V or 12 V). Do not work on mains wiring unless you are qualified.
2. Turn the PSU off from the mains before you change any wire.
3. Put a fuse on the main output and on each feed.
4. Do not use a wire that is thinner than the fuse and the current need. Check the wire datasheet.
5. Connect all grounds together. Connect GND first.
6. Check the polarity of the capacitor, the PSU and the pixels before power on.
7. Use pixels that are rated for the place (indoor or outdoor). Keep the PSU, the ESP32 and the joints dry.
8. Insulate each joint. Do not leave bare copper. Use strain relief so that a pulled wire does not pull a joint.
9. Keep the PSU in open air. Do not cover it. Do not put it on the tree or near dry needles.
10. Keep the lights away from dry branches. Do not push hot parts into the tree.
11. Keep the brightness cap and the current limit on. Do not set the limit above the PSU rating with the 20 % reserve.
12. Do not leave the tree on when nobody is at home. Turn it off at night.
13. Do the first power on with the fuse in place and the tree not yet wrapped.
14. After the first hour on the tree, touch the feed joints and the PSU. If one is hot, turn off and find the cause.
15. Do not connect pixel data wires of two strings together.
16. Use a smoke alarm near the tree.

You build and use this project at your own risk (MIT licence, see the [README](../README.md)).
