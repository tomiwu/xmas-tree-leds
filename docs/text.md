# Text effects

The effects `text` and `text_rainbow` show words that move across the tree. A viewer in front of the tree reads them from the left to the right, like a ticker.

## Start

1. Send `effect text` (or `effect text_rainbow`). The page has a Text box and a button for this.
2. Send `text <words>`, for example `text Wesołych Świąt`. The default words are `Wesołych Świąt`.

```sh
curl -X POST --data 'effect text' http://<tree>/api/cmd
curl -X POST --data 'text Wesołych Świąt' http://<tree>/api/cmd
```

The tree saves the words in flash. They stay after a restart. The words are 1 to 64 bytes of UTF-8. A Polish letter has 2 bytes.

## Settings

| Command | What it does |
|---------|--------------|
| `speed <0-100>` | The pace. The default 70 moves 5 columns each second. One pass of `Wesołych Świąt` takes about 19 s. `speed 0` holds the start of the words at the left edge. |
| `scale <mm>` | The size. A cell of the letter is `scale / 7` mm. The default 1000 gives a cell of 143 mm and a capital letter of 1000 mm. |
| `color a <hex>` | The colour of the letters in `text`. |
| `color b <hex>` | The background. |

`text_rainbow` gives each letter its own hue. It does not use colour A.

## How it works

- The effect is a pure function of the position, the time and the settings. It uses the plane that the viewer sees: X to the right, Z up. It does not use the Y value, except to keep the back dark.
- A pixel on the back side of the tree stays dark. A pixel at the side edge fades.
- The font has 5 columns and 10 rows for each letter ([font.rs](../crates/tree-core/src/font.rs)). It has ASCII, the Polish letters, `ä ö ü Ä Ö Ü ß é € ° ♥`. A character that is not in the table shows as a box.
- The effect reads the bitmap with a soft edge and makes the ink 1.6 times stronger. Thin strokes then stay visible between two pixels.
- The words start and end outside of the tree, so no part of them stays on the tree. The number of passes in 100 s is a whole number. The words do not jump when the effect time wraps.

## Why a horizontal ticker

- A reader looks along the lines of the text. A horizontal line is the easy case. Letters that stand upright are easier to read than letters that lie on their side.
- The tree is about 1.4 m wide at the base and gets narrower. A letter of 1 m at the base shows about 1.4 letters at once, so the words must move.
- A line that goes from bottom to top needs a turned head, and the narrow top shows only 1 letter.
- A real map is not available for the first version. The preview used a model of 800 pixels. Check the size on the real tree and change `scale` if needed.
