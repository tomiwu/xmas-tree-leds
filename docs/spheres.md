# Planet, sphere and volume effects

These effects use the 3D position of each pixel. The code is in `tree-core`. Each effect is a pure function.

## Start

Send `effect <name>`. The control page shows the same names.

```sh
curl -X POST --data 'effect planets' http://<tree>/api/cmd
curl -X POST --data 'effect earth' http://<tree>/api/cmd
curl -X POST --data 'effect orbits' http://<tree>/api/cmd
curl -X POST --data 'effect helix' http://<tree>/api/cmd
```

When the tree has an API token, add the header `Authorization: Bearer <token>`. See [api.md](api.md).

## Planets around the tree

The tree is a globe. The picture goes around the full tree. The body spins. The light comes from one side, so the tree has a day side and a night side.

| Effect | What the tree shows |
|--------|---------------------|
| `planets` | The Sun, the Moon, Earth, Mars, Jupiter and Saturn, one after the other. Each body blends smoothly into the next one. |
| `sun` | A gold and orange star with granules and white flares. It has no night side. |
| `moon` | Silver-grey ground with dark maria and craters. The surface turns in 20 s. The line between day and night goes around the Moon in 10 s. |
| `earth` | Blue oceans, green and brown land, and white polar caps. |
| `mars` | Rust-red ground, dark basalt and dim polar caps. |
| `jupiter` | Cream, ochre and rust bands with ripples. The Great Red Spot turns with the planet. |
| `saturn` | Pale gold bands and a bright tilted ring around the equator. |

On a wide tree, the south polar cap can be below the lowest pixels.

## Spheres on the front

The effect `orbits` shows a glowing Sun in the lower middle of the tree. Earth, Mars and Jupiter move around it on tilted orbits. A planet goes in front of the Sun and behind it. A few dim stars twinkle in the dark sky. The back of the tree shows the same picture at 10 percent brightness.

## Volume effects

| Effect | What the tree shows |
|--------|---------------------|
| `helix` | A double helix (DNA) turns around the tree. Glowing rungs join the two strands. |
| `shockwaves` | Three spherical waves grow from centres that move inside the tree. Each wave draws a coloured ring and fades. |
| `tilt_plane` | A tilted plane wobbles and moves up and down. It is a bright sheet in a colour gradient. |

## Settings

| Effect | `speed` | `scale` | `color a` | `color b` |
|--------|---------|---------|-----------|-----------|
| `planets` | The spin and the time of each body | The size of the surface detail | Not used | Not used |
| `sun`, `moon`, `earth`, `mars`, `jupiter`, `saturn` | The spin | The size of the surface detail | Not used | Not used |
| `orbits` | The speed on the orbits | The size of the bodies and of the orbits | Not used | The sky |
| `helix` | The speed of the turn | The height of one turn (1.3 times `scale`) | The first strand | The second strand |
| `shockwaves` | The pace of the waves | The last radius of a wave (1.7 times `scale`) | Not used | The sky |
| `tilt_plane` | The speed of the plane | The length of the gradient (1.5 times `scale`) | The first gradient colour | The second gradient colour |

- **`speed`**: The slider position 70 is the default. At this position, one spin takes 10 s. The surface of the Moon takes 20 s, but its line between day and night takes 10 s. Each body of `planets` stays about 8 s. `speed 0` stops the motion.
- **`scale`**: The default is 1000. These effects use the range 250 to 4000. A value outside this range counts as the nearest limit.
- **Default colours**: With white as colour A and black as colour B, `helix` uses cyan and magenta, and `tilt_plane` uses a rainbow. Other colours replace them.
- **`textfront`**: This angle turns each of these effects around the tree. For the planets, it turns the light. For `orbits`, it sets the side that shows the bright picture.
- **`seed`**: The seed changes the surface of the planets, the places of the waves and the stars of `orbits`. The effects `helix` and `tilt_plane` do not use it.

```sh
curl -X POST --data 'speed 60' http://<tree>/api/cmd
curl -X POST --data 'scale 1500' http://<tree>/api/cmd
curl -X POST --data 'color a ff4000' http://<tree>/api/cmd
curl -X POST --data 'color b 0040ff' http://<tree>/api/cmd
curl -X POST --data 'textfront 90' http://<tree>/api/cmd
curl -X POST --data 'seed 7' http://<tree>/api/cmd
```

## Speed of the code

The effects use a fast sine in `f32`, because the ESP32 has no `f64` hardware. The noise uses integer hashes and no table.
