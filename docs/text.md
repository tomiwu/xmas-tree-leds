# Text effects

The effects `text` and `text_rainbow` write a text on the front of the tree, one big capital letter or one picture at a time. The tree draws each letter in, like a pen. The letter holds for a moment. Then the tree goes dark and the next letter starts. The back of the tree stays fully dark.

## Start

1. Send `effect text` (or `effect text_rainbow`). The page has a Text box and a button for this. The page has a section "Text layout" with a mode list, a surface list, and sliders for size, left and right, down and up, scroll direction and front angle. It also has a switch to turn the letters with the direction. Each control sends the command of the same name (`textmode`, `textsurface`, `scale`, `textpos`, `textdir`, `textfront`, `textspin`).
2. Send `text <words>`, for example `text Wesołych Świąt 🎄`. The default words are `Wesołych Świąt 🎄`.

```sh
curl -X POST --data 'effect text' http://<tree>/api/cmd
curl -X POST --data 'text Wesołych Świąt 🎄' http://<tree>/api/cmd
curl -X POST --data 'text Hej :heart: :star:' http://<tree>/api/cmd
```

The tree saves the words in flash. They stay after a restart. The words are 1 to 64 bytes of UTF-8. A Polish letter has 2 bytes.

## What the tree shows

- Every letter is a capital letter, also the Polish letters (`ł` gives `Ł`). The font has A to Z, 0 to 9, `Ą Ć Ę Ł Ń Ó Ś Ź Ż Ä Ö Ü` and `. , ! ? - +`. A character that the font does not have is skipped.
- A space gives a longer dark pause. A row of spaces gives one pause. After the last letter the tree is dark for a longer time, then the text starts again.
- The letter is in the middle of the front. A capital letter is 1000 mm high and 670 mm wide (at the default `scale`). The stroke is 190 mm wide, about 3 times the distance of two pixels. The letter fills the widest part of the tree.
- The back is black, not dim. A pixel is on the front when its Y value is below 0. The front shows colour B where there is no ink.

## Pictures

A picture has its own colours and is as big as a letter. It draws in from the bottom to the top, holds, and goes dark, with the same times as a letter. Write the Unicode emoji, or an alias between colons. The aliases use ASCII only, so the remote relay can send them. An alias is not case sensitive. An unknown alias is skipped.

| Picture | Alias | Unicode |
|---------|-------|---------|
| Heart | `:heart:` | ❤ ♥ 💖 |
| Star | `:star:` | ⭐ 🌟 ★ |
| Christmas tree | `:tree:` | 🎄 |
| Snowman | `:snowman:` | ⛄ ☃ |
| Smiley | `:smile:` `:smiley:` | 😀 😃 😄 🙂 😊 |
| Gift | `:gift:` | 🎁 |
| Snowflake | `:snowflake:` `:snow:` | ❄ |
| Bell | `:bell:` | 🔔 |
| Santa hat | `:hat:` `:santa:` | 🎅 |

The effect `emoji` shows all nine pictures in this order, then starts again. It does not use the text.

## Modes, place and size

The effects `text`, `text_rainbow` and `emoji` have two modes. Choose the mode with `textmode`.

| Command | What it does | Default |
|---------|--------------|---------|
| `textmode letters` | One letter or picture at a time, written like with a pen (the mode above). | `letters` |
| `textmode scroll` | The whole text travels across the tree. It uses the same capital letters and pictures. | |
| `textpos <x_mm> <z_mm>` | Move the text from the default place: X to the right (-1000 to 1000), Z up (-600 to 2400). | `0 0` |
| `scale <mm>` | The height of a letter in `letters` mode. In `scroll` mode a letter is 0.8 times this height. | `1000` |
| `textdir <deg>` | The travel direction in `scroll` mode (see below). | `0` |
| `textspin on\|off` | Turn the letters with the travel direction in `scroll` mode. | `off` |
| `textfront <deg>` | The side that shows the text. 0 is the -Y side. The angle turns the front around the tree, counter-clockwise seen from above. 90 is the +X side. | `0` |
| `textsurface front\|around` | `front`: the text is on the front only. `around`: the text goes around the tree and no side is dark. | `front` |

The default place is on the axis of the tree, 600 mm above the base. A bigger `scale` grows the text around its centre.

Small sizes: a letter below about 500 mm has only a few pixels for each stroke. The stroke is never thinner than 70 mm. Use `scale` 500 or more for text that people read from far away.

### Scroll mode

- The text moves at about 12 letter units in each second at speed 70. Each letter is 22 units wide, so about one letter in 1.8 s at the default size. A higher speed is faster. The number of passes in 100 s is a whole number, so there is no jump when the effect time wraps. `speed 0` holds the text in the middle.
- The travel direction is an angle in degrees. 0 moves to the left (the text reads to the right). 90 moves up. 180 moves to the right. 270 moves down. Other angles move across. The tree keeps the angle from 0 to 359, so -90 is 270.
- The letters stay upright. For a travel that goes mostly up or down, the letters stand one under the other and the text reads from the top to the bottom. For a travel to the right the text still reads to the right.
- `textspin on` turns the row of letters with the travel, so a diagonal travel gives a diagonal text.
- `textsurface around` wraps the row around the tree with one turn of 2827 mm. The text crosses the front, the sides and the back. Use `textfront` to change the side where the text starts.
- The letters mode in `around` shows the letter on the front only, but the rest of the tree has colour B.

## Times

At the default speed 70 each letter has this timing:

| Part | Time |
|------|------|
| Draw in | 0.9 s |
| Hold | 1.0 s |
| Dark gap | 0.3 s |
| Space | 0.8 s |
| End of the text | 2.0 s |

A text of 14 letters has a run of about 33 s. A picture has the same times as a letter. A higher speed makes all times shorter. The number of runs in 100 s is a whole number, so the effect does not jump when the effect time wraps. `speed 0` holds the first letter, fully drawn.

## Settings

| Command | What it does |
|---------|--------------|
| `speed <0-100>` | The pace. The default is 70. |
| `scale <mm>` | The height of a capital letter. The default is 1000. |
| `color a <hex>` | The colour of the letters in `text`. |
| `color b <hex>` | The colour of the front where there is no ink. |

`text_rainbow` gives each letter its own hue. It does not use colour A.

## Examples

```sh
curl -X POST --data 'textmode scroll' http://<tree>/api/cmd
curl -X POST --data 'textdir 90' http://<tree>/api/cmd
curl -X POST --data 'textpos 0 400' http://<tree>/api/cmd
curl -X POST --data 'scale 700' http://<tree>/api/cmd
curl -X POST --data 'textsurface around' http://<tree>/api/cmd
```

To go back to the letters mode in the middle of the front: `textmode letters`, `textpos 0 0`, `textdir 0`, `textfront 0`, `textspin off`, `textsurface front`, `scale 1000`.

The tree saves the layout (mode, place, direction, spin, front angle, surface) in flash. It stays after a restart. `scale` is saved with the look.

## How it works

- The effect is a pure function of the position, the time and the settings. It uses X to the right and Z up. It uses Y only to find the front.
- The font is a list of strokes (polylines) in a lattice of 16 x 24 ([strokes.rs](../crates/tree-core/src/strokes.rs)). A pixel lights when it is near the part of the pen path that the pen has drawn. The edge is soft. A growing length of the pen path gives the writing animation.
- [place.rs](../crates/tree-core/src/place.rs) turns the place of a pixel into the plane of the text (offset, front angle, front or around). [scroll.rs](../crates/tree-core/src/scroll.rs) draws the travelling row.
- [font.rs](../crates/tree-core/src/font.rs) reads the text into letters, pictures and pauses.
- [emoji.rs](../crates/tree-core/src/emoji.rs) has the pictures. Each picture is a list of simple shapes (disc, box, triangle, line, ring) with a colour. The soft edge and the order of the shapes give the final picture.

## Why this look

The first version moved bitmap letters across the tree. On the real tree they were very hard to read: thin strokes fell between the pixels, and the letters moved. A still letter that is as big as the front allows, with a thick stroke, reads on 800 pixels. The map of the real tree (800 pixels, 387 on the front) was used to choose the size and the stroke.
