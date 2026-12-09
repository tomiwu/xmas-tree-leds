# Program language

Status: version 1 (issues #128 to #134).

## Intent

The bot makes new effects for the tree as text. The tree compiles the text and runs it. No new firmware is necessary. A bad program cannot stay on the tree: it goes back to the last good program.

The names follow Pixelblaze (`render3D`, `beforeRender`, `time`, `wave`, `hsv`). Thus most Pixelblaze 3D patterns need only small changes.

## A program

```js
var t1
function beforeRender(delta) { t1 = time(0.1) }
function render3D(index, x, y, z) {
  var angle = atan2(y - 0.5, x - 0.5) / PI2
  hsv(angle + z + t1, 1, 1)
}
```

- `render3D(index, x, y, z)` is necessary. It runs one time for each pixel in each frame. It sets the colour of the pixel with `hsv` or `rgb`.
- `beforeRender(delta)` is optional. It runs one time before each frame. `delta` is the time since the last frame in milliseconds.
- The code at the top level runs one time, when the program starts.
- The names of the parameters are free. Fewer parameters are allowed.

## Coordinates and time

- `index` is the pixel number (0 is the first pixel at the controller).
- `x`, `y` and `z` come from the camera map. Each axis is normalised from 0 to 1 by the bounds of the map. `z` is the height: 0 is the lowest pixel, 1 is the highest pixel. `x` and `y` are the horizontal axes. The axis of the tree is near `x = 0.5`, `y = 0.5`. An axis with no size gives 0.5.
- The axes are normalised one by one. Thus a distance in `x` and a distance in `z` are not the same length on the tree.
- `time(interval)` gives a sawtooth from 0 to 1. One cycle takes `interval * 65.536` seconds (Pixelblaze rule). `time(0.1)` repeats each 6.5 s. `time(0.015)` repeats each second.
- The speed slider of the tree has no effect on a program.

## Statements

| Statement | Meaning |
|-----------|---------|
| `var a = 1, b` | Declare variables. At the top level they are global and keep their values between frames. In a function they are local. A variable with no value starts at 0. |
| `a = expr` | Set a variable. `+=`, `-=`, `*=` and `/=` are also allowed. |
| `if (expr) statement else statement` | `else` is optional. A block `{ ... }` is a statement. |
| `expr` | For example a call of `hsv`. |

- The `;` at the end of a statement is optional.
- Comments: `// to the end of the line` and `/* block */`.
- Declare a global variable before the function that uses it.
- There are no loops, no strings, no arrays, no user functions and no `return`. Thus each program ends.

## Expressions

All values are numbers (32-bit floating point). Zero is false. Each other value is true.

| Operators (high to low) | Meaning |
|-------------------------|---------|
| `-a`, `!a` | Negative, not (gives 1 or 0) |
| `*`, `/`, `%` | Multiply, divide, remainder. A division by 0 gives 0. `%` has the sign of the left value. |
| `+`, `-` | Add, subtract |
| `<`, `<=`, `>`, `>=` | Compare (gives 1 or 0) |
| `==`, `!=` | Equal, not equal (gives 1 or 0) |
| `&&` | And (gives 1 or 0). Both sides are calculated. |
| `\|\|` | Or (gives 1 or 0). Both sides are calculated. |
| `c ? a : b` | `a` when `c` is true, else `b` |

Built-in values: `PI`, `PI2` (2 x PI) and `pixelCount`.

## Built-in functions

| Function | Result |
|----------|--------|
| `sin(a)`, `cos(a)`, `tan(a)` | Trigonometry in radians |
| `atan2(y, x)` | The angle of the point in radians (-PI to PI) |
| `hypot(x, y)` | The length of the vector |
| `abs(v)`, `floor(v)`, `ceil(v)` | As in JavaScript |
| `frac(v)` | The part after the decimal point (0 to 1, also for negative values) |
| `sqrt(v)` | The square root. A negative value gives 0. |
| `pow(a, b)`, `min(a, b)`, `max(a, b)` | As in JavaScript |
| `clamp(v, low, high)` | `v` kept between `low` and `high` |
| `mix(a, b, t)` | `a + (b - a) * t` |
| `mod(a, b)` | Modulo with the sign of `b` (`mod(-1, 4)` is 3). `b = 0` gives 0. |
| `wave(v)` | Sine wave from 0 to 1, one cycle for each unit (`wave(0)` is 0.5) |
| `triangle(v)` | Triangle wave from 0 to 1 (`triangle(0)` is 0, `triangle(0.5)` is 1) |
| `square(v, duty)` | 1 for the first `duty` part of each cycle, else 0 |
| `time(interval)` | Sawtooth from 0 to 1 (see above) |
| `noise(x, y, z)` | Smooth 3D noise from 0 to 1 |
| `hsv(h, s, v)` | Set the colour. The hue wraps (0 and 1 are red). |
| `rgb(r, g, b)` | Set the colour. Each value is 0 to 1. |

- Each pixel starts black. The last `hsv` or `rgb` call of the pixel wins.
- Colour values clamp to 0 to 1. A value that is not a number gives 0.
- `hsv` and `rgb` give 0.

## Limits

The compiler checks these limits before the program runs.

| Limit | Value |
|-------|-------|
| Source text | 2048 bytes |
| Steps of `render3D` (code length and fuel for each pixel) | 256 |
| Steps of `beforeRender` and of the top-level code | 256 each |
| Value stack | 16 |
| Global variables | 32 |
| Local variables in one function (parameters included) | 16 |
| Different constants | 64 |
| Nesting of expressions and statements | 32 |

All jumps go forward. Thus a pixel never uses more steps than the code length. The VM also counts the fuel and checks the stack at run time, as a second guard.

A compile error has a kind, a line and a column, for example `{"error":"Program","kind":"WrongArgCount","line":2,"col":3}`.

## Safety rules

- A new program is "pending". After 10 s of good frames, it becomes "good".
- These events stop a pending program and go back to the good program (or to the built-in effect when no good program exists):
  - a restart of the tree before the 10 s end (for example a crash or a power loss),
  - a run-time error in the VM,
  - 30 frames in a row that take more than 100 ms each (frame-time watchdog).
- The output of a program goes through the brightness, the brightness cap and the current limit (`current_ma`), the same as an effect.
- A game and a scan draw over the program.
- The tree keeps two source texts in NVS (`prog0`, `prog1`) and a state record (`prog_st`). The program id is the CRC-32 of the source text.

## Commands and API

| Command or route | Result |
|------------------|--------|
| `prog set <source>` | Compile, save and start the program. It is pending. The source is the rest of the body. It can have line breaks. |
| `prog run` | Start the saved program again (after `effect`). No saved program gives `NoProgram`. |
| `prog clear` | Delete the saved programs. The effect runs. |
| `prog list` | The answer is the state. |
| `effect <name>` | Stop the program. It stays saved. |
| `GET /api/prog` | The source of the saved program as text. No program gives 404. |

`GET /api/state` has the fields `prog` (`none`, `pending`, `good` or `stopped`), `prog_id` (the program that runs or is stopped), `prog_good` (the good program) and `prog_failed` (the last program that went back). An id is 8 hexadecimal digits, or an empty text. The text of `status` has `prog=<state>:<id>` before `remote=`.

Example:

```
curl -X POST --data-binary @rainbow.js -H 'Content-Type: text/plain' http://choinka.lan/api/cmd
```

The file `rainbow.js` starts with `prog set `. The bot can also send a program through the Kody relay (see [the relay README](../kody/choinka/README.md)).

## Check and preview

- The page code (`tree-web`) has `check_program(source)` (empty text when the program is good) and `Preview.program(source)`. The preview uses the same engine as the tree.
- On the box: `cargo run -p tree-core --features std,alloc --example prog_preview -- <program.js> <out.ppm> [map.bin] [frames] [step_ms]`. It prints the compile error, or it writes one front view for each frame. Get the map of the tree with `curl -o map.bin http://choinka.lan/api/map`.
- Speed on the host: `cargo run --release -p tree-core --example prog_bench`.

## Speed

Measured on the box (host, Intel Xeon): about 6 ns for each step. The examples on this page use 19 to 33 steps for each pixel.

ESTIMATE for the ESP32-S3 at 240 MHz (not measured on the board): 40 to 80 CPU cycles for each step, thus 0.17 to 0.33 us for each step. The functions `sin`, `atan2` and `noise` cost more than one simple step.

- The frame period is 33 ms. The data of 800 pixels takes 24 ms on the wire, and the render task waits for it. Thus about 8 ms are left for the program at 30 frames per second.
- 8 ms for 800 pixels gives about 10 us for each pixel: about 30 to 60 steps for each pixel at 30 frames per second.
- A program with more steps makes the frame rate lower. The longest possible program (256 steps) needs about 35 to 68 ms for the render and 60 to 90 ms for each frame (11 to 17 frames per second). The watchdog measures the render time only, thus this is below its limit of 100 ms.
- Measure the real value on the tree with `prog_bench` numbers and the frame rate before you trust these numbers.

## Examples

Rainbow spiral: a rainbow that turns around the tree and climbs.

```js
var t1
function beforeRender(delta) { t1 = time(0.1) }
function render3D(index, x, y, z) {
  var angle = atan2(y - 0.5, x - 0.5) / PI2
  hsv(angle + z + t1, 1, 1)
}
```

Fire: noise that moves up and fades at the top.

```js
var t
function beforeRender(delta) { t = time(0.05) * 20 }
function render3D(index, x, y, z) {
  var n = noise(x * 4, y * 4, z * 6 - t)
  var v = clamp(n * 1.6 - z, 0, 1)
  hsv(0.02 + v * 0.1, 1, v * v)
}
```

Ring and sparkle: a warm ring that goes up and down, with blue sparkles.

```js
var h, s
function beforeRender(delta) { h = triangle(time(0.08)); s = time(0.01) }
function render3D(index, x, y, z) {
  if (abs(z - h) < 0.08) rgb(1, 0.8, 0.3)
  else hsv(0.6, 1, square(s + index * 0.618, 0.03) * 0.6)
}
```
