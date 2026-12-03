# Placement plan for the Christmas tree (height more than 3 m)

Status: draft. Fill the calculation block at the end when issue 30 is done.

## 1. Source data

The exact pixel count, pixel pitch and string count are not known yet (PRD open item O2, issue 30). Do not treat any number below as a measured product value. Read the product label or page. Write the values in the table.

| Item | Value | Source |
| --- | --- | --- |
| Number of strings (S) | _unknown_ | product page / label |
| Pixels per string (N_s), or total pixels (N) | _unknown_ | same |
| Pixel pitch p (wire length between pixel centres) | _unknown_ | same, usually 5 cm, 10 cm, or 12.5 cm for bullet / node pixels |
| Voltage (5 V or 12 V) | _unknown_ (project plan allows both) | same |

## 2. Spiral wrap versus vertical runs

**Recommended layout: one continuous spiral (helix), from the bottom to the top.**

For a natural tree taller than 3 m, a spiral is the better first layout:

- One path is easier for a camera pixel map (a chase from pixel 0 upward follows the wire).
- Density stays more even around the tree than a small number of vertical drops.
- You can use one or a few long strings without a top ring.

Use **vertical runs** (many drops from a top ring to the base, like a mega-tree) only if you have many separate strings (typically 8 or more) and you want up/down effects as the main look. With few strings, vertical runs leave large dark gaps.

If you have more than one string, still use a spiral: start string 1 at the base, continue string 2 where string 1 ends, and keep the same turn spacing. Do not put each string on its own height band if you can avoid it; that makes the map and the power plan harder.

## 3. Number of turns and spacing between turns

Measure H and D first.

Choose a vertical spacing between turns, `d`:

- Target: **20 cm to 30 cm** between turns for a tree taller than 3 m. This spacing is dense enough for a camera map and does not hide pixels in the needles.
- If the available length L is short, increase `d` (fewer turns) rather than stretch the pitch or hide pixels inside the tree.
- If L is long, keep `d` near 20 cm and stop when the remaining wire would force overlapping turns.

Number of turns:

`n = H / d`

Example only (not a product measurement): if H = 3.5 m and d = 0.25 m, then n = 14 turns.

Length that a cone-shaped tree needs for n equally spaced turns, if the top diameter is near zero:

`L_needed ≈ π × D × n / 2`

If the top also has a measured diameter D_top:

`L_needed ≈ π × (D + D_top) / 2 × n`

Compare `L_needed` to the real string length L.

- If `L` is less than `L_needed`, increase `d` (fewer turns) until the lengths match, or leave the top or the back less dense and record that in the map notes.
- If `L` is more than `L_needed`, you can decrease `d` or add a short extra turn at the base, where the circumference is largest.

Leave a short slack loop at the base and at the top so the wire does not pull tight on a branch.

## 4. Pixels per metre of tree height

This is the vertical density the camera and the effects will “see”:

`pixels_per_m_height = N / H`

On the wire itself the linear density is fixed by the product:

`pixels_per_m_wire = 1 / p`

For a spiral, one metre of tree height contains about `n / H = 1 / d` turns, so the pixels along the height are spread around the circumference. For even brightness from the outside, keep `d` almost constant from base to top. Do not pack all spare pixels at the base only.

## 5. Where to put power injection

Put the **controller and the main power supply at the base**, next to pixel 0.

Inject power at least at these points:

1. **Start of every string** (the input end, at the base for string 1).
2. **End of a long string**, or at the top if that string goes to the top.
3. **Mid points** on a long run, so that voltage drop does not dim or colour-shift the far pixels.

Rule of thumb (confirm with the actual voltage and the current on the label; do not exceed the supply rating):

- **5 V pixels:** inject about every 50 pixels, or about every 2–3 m of wire, whichever is shorter. 5 V drops quickly.
- **12 V WS2811-type pixels:** you can often go farther (about every 100 pixels, or about every 5 m), but still inject at the start and at the far end on a tree taller than 3 m.

Run a separate thick power pair (not only the pixel wire) up the trunk or up the back of the tree to the injection points. Join +V and GND to the string at those points; keep data in one direction only (from the controller toward the last pixel).

Do not daisy-chain the power of all strings from one thin pigtail. If you have several strings, give each string its own power feed from a common bus at the base.

At full white, budget about 0.3 W per pixel unless the product page gives a different current. Check that the supply has reserve (about 20 %).

## 6. Notes that help camera pixel mapping later

- **Start at the bottom, next to the controller.** Pixel 0 must be the first visible pixel on the tree, at the base, in a position the camera can see. Do not start the count mid-tree or behind the trunk.
- **One clear direction.** Walk the spiral in one direction (for example clockwise when you look from above), from base to top. Write this direction down before you hang the wire.
- **Keep pixels visible from the outside.** Rest each node on the outer face of a branch. Do not push pixels into the centre of the tree. Hidden pixels become black holes in the camera map and make the effects look uneven.
- **Even density.** Keep turn spacing `d` as constant as you can. Avoid crossing the wire over an earlier turn. If two pixels sit in the same place, the map will merge them.
- **Mark the string ends.** Put a small tag on pixel 0, on the last pixel of each string, and on each power-injection join. This helps if a string fails or if you remap later.
- **For the mapping session:** fix the camera on a tripod, in the dark, at a distance that shows the whole tree. Run a slow chase from pixel 0 to the last pixel (or the T-1000S / WLED mapping test). Do not move the camera or the tree during the capture. If you use more than one camera later, record the first map as the reference.
- **Do not cut the factory pitch.** If a branch gap is wider than `p`, add a small hidden loop behind the branch rather than stretching the wire, so that the map stays linear along the string.

## 7. Calculation block (fill after you have the product data)

```
S              = ____ strings
N_s            = ____ pixels per string
N              = S × N_s = ____ pixels
p              = ____ m  (pitch)
L              = S × (N_s − 1) × p = ____ m  (plus pigtails)
H              = ____ m  (must be > 3 m)
D              = ____ m  (base diameter)
D_top          = ____ m  (0 if the top is a point)
d              = ____ m  (chosen turn spacing, target 0.20–0.30 m)
n              = H / d = ____ turns
L_needed       = π × (D + D_top) / 2 × n = ____ m
pixels_per_m   = N / H = ____ pixels per metre of height
Voltage        = 5 V / 12 V
Injection      = start of each string, far end, and mid points as in section 5
Start pixel    = base, next to the controller, visible from the outside
Spiral sense   = clockwise / counter-clockwise (from above)
```

Hang the wire only after `L` and `L_needed` are close. If they differ a lot, change `d` first, not the pitch.
