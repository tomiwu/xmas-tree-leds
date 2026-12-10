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

- Every letter is a capital letter, also the Polish letters (`ł` gives `Ł`). The font has A to Z, 0 to 9, `Ą Ć Ę Ł Ń Ó Ś Ź Ż Ä Ö Ü` and `. , ! ? -`. A character that the font does not have is skipped.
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

## How it works

- The effect is a pure function of the position, the time and the settings. It uses X to the right and Z up. It uses Y only to find the front.
- The font is a list of strokes (polylines) in a lattice of 16 x 24 ([strokes.rs](../crates/tree-core/src/strokes.rs)). A pixel lights when it is near the part of the pen path that the pen has drawn. The edge is soft. A growing length of the pen path gives the writing animation.
- [font.rs](../crates/tree-core/src/font.rs) reads the text into letters, pictures and pauses.
- [emoji.rs](../crates/tree-core/src/emoji.rs) has the pictures. Each picture is a list of simple shapes (disc, box, triangle, line, ring) with a colour. The soft edge and the order of the shapes give the final picture.

## Why this look

The first version moved bitmap letters across the tree. On the real tree they were very hard to read: thin strokes fell between the pixels, and the letters moved. A still letter that is as big as the front allows, with a thick stroke, reads on 800 pixels. The map of the real tree (800 pixels, 387 on the front) was used to choose the size and the stroke.
