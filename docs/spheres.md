# Planet globes and 3D effects

These effects use the 3D position of each pixel. The code is in `tree-core`. Each effect is a pure function.

## Start

Send `effect <name>`. The control page shows the same names.

```sh
curl -X POST --data 'effect planets' http://<tree>/api/cmd
curl -X POST --data 'effect earth' http://<tree>/api/cmd
curl -X POST --data 'effect blocks' http://<tree>/api/cmd
curl -X POST --data 'effect lava_lamp' http://<tree>/api/cmd
curl -X POST --data 'effect hourglass' http://<tree>/api/cmd
curl -X POST --data 'effect tornado' http://<tree>/api/cmd
curl -X POST --data 'effect bouncing_balls' http://<tree>/api/cmd
```

When the tree has an API token, add the header `Authorization: Bearer <token>`. See [api.md](api.md).

## Planet globes on the front

Each planet effect shows a round, turning 3D globe in the lower middle of the tree, surrounded by dark space. The globe faces the `textfront` side, and the back of the tree stays dark so the round shape stays clear.

| Effect | What the tree shows |
|--------|---------------------|
| `planets` | The Sun, the Moon, Earth, Mars, Jupiter and Saturn, one after the other. Each globe blends smoothly into the next one. |
| `sun` | A gold and orange glowing globe with bright granules and warm flares. It has no night side. |
| `moon` | A silver-grey globe with dark maria, bright crater rims and a sweeping phase shadow. |
| `earth` | A deep-blue ocean globe with green continents, white polar caps and day/night shading. |
| `mars` | A rust-red globe with dark basalt patches, white polar caps and day/night shading. |
| `jupiter` | Cream, ochre and orange-brown bands with a turning Great Red Spot. |
| `saturn` | A smaller golden globe with a bright tilted 3D ring that passes in front of and behind the globe. |

## Spheres on the front

The effect `orbits` shows a glowing Sun in the lower middle of the tree. Earth, Mars and Jupiter move around it on tilted orbits. A planet goes in front of the Sun and behind it. A few dim stars twinkle in the dark sky. The back of the tree shows the same picture at 10 percent brightness.

## 3D and volume effects

| Effect | What the tree shows |
|--------|---------------------|
| `helix` | A double helix (DNA) turns around the tree. Glowing rungs join the two strands. |
| `shockwaves` | Three spherical waves grow from centres that move inside the tree. Each wave draws a coloured ring and fades. |
| `tilt_plane` | A tilted plane wobbles and moves up and down. It is a bright sheet in a colour gradient. |
| `blocks` | Glowing blocks drop from the top of the tree and lock into place from the bottom up until the full tree is built, then flash and reset. |
| `lava_lamp` | Five soft 3D metaball blobs drift slowly up and down inside the tree and merge smoothly when they meet. |
| `hourglass` | Glowing sand drains from the top chamber, falls in a bright stream through the narrow waist, piles up from the bottom and resets when full. |
| `tornado` | A bright spinning 3D funnel turns around the tree and pulls rising sparkles from the base to the tip. |
| `bouncing_balls` | Three brightly coloured 3D shaded spheres bounce inside the cone under gravity with short fading trails. |

## Settings

| Effect | `speed` | `scale` | `color a` | `color b` |
|--------|---------|---------|-----------|-----------|
| `planets` | The spin and the time of each globe | The radius of the globe | Not used | The sky |
| `sun`, `moon`, `earth`, `mars`, `jupiter`, `saturn` | The spin | The radius of the globe | Not used | The sky |
| `orbits` | The speed on the orbits | The size of the bodies and of the orbits | Not used | The sky |
| `helix` | The speed of the turn | The height of one turn (1.3 times `scale`) | The first strand | The second strand |
| `shockwaves` | The pace of the waves | The last radius of a wave (1.7 times `scale`) | Not used | The sky |
| `tilt_plane` | The speed of the plane | The length of the gradient (1.5 times `scale`) | The first gradient colour | The second gradient colour |
| `blocks` | The fall speed | Not used | The block tint | The background |
| `lava_lamp` | The drift speed | The radius of the blobs | The blob colour | The background |
| `hourglass` | The pour speed | Not used | The sand colour | The background |
| `tornado` | The spin and rise speed | The pitch of the funnel | The funnel colour | The background |
| `bouncing_balls` | The bounce speed | The radius of the balls | Not used | The background |

- **`speed`**: The slider position 70 is the default. At this position, one spin takes 10 s. Each globe of `planets` stays about 8 s. `speed 0` stops the motion.
- **`scale`**: The default is 1000. These effects use the range 250 to 4000. A value outside this range counts as the nearest limit.
- **Default colours**: With white as colour A and black as colour B, `helix` uses cyan and magenta, `tilt_plane` uses a rainbow, `lava_lamp` uses warm molten orange and yellow over deep plum, `hourglass` uses warm golden sand, and `tornado` uses bright cyan. Other colours replace them.
- **`textfront`**: This angle turns each of these effects around the tree. For the planet globes, `orbits`, `hourglass` and `bouncing_balls`, it sets the side that shows the front view.
- **`seed`**: The seed changes the surface of the planets, the places of the waves, the stars of `orbits`, the block colours of `blocks`, the blob paths of `lava_lamp`, the rising sparkles of `tornado` and the ball phases of `bouncing_balls`.

```sh
curl -X POST --data 'speed 60' http://<tree>/api/cmd
curl -X POST --data 'scale 1000' http://<tree>/api/cmd
curl -X POST --data 'color a ff4000' http://<tree>/api/cmd
curl -X POST --data 'color b 001020' http://<tree>/api/cmd
curl -X POST --data 'textfront 90' http://<tree>/api/cmd
curl -X POST --data 'seed 7' http://<tree>/api/cmd
```

## Speed of the code

The effects use a fast sine in `f32`, because the ESP32 has no `f64` hardware. The noise uses integer hashes and no table.
