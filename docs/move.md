# Move the controller to another tree

Use these steps when you put the controller on a new tree, a new pixel string or in a new place. See the [API guide](api.md) for the commands. See the [placement guide](placement.md) for the mapping setup.

All settings are in the control page. Open the page, then open **Settings**. Each change asks for confirmation.

## What each setting does

| Setting | Command | Range | Effect |
| --- | --- | --- | --- |
| Pixel count | `pixels <n>` | 1 to 1024 | The tree uses the new count at once. A new count deletes the saved map. |
| Colour order | `order <name>` | `rgb`, `rbg`, `grb`, `gbr`, `brg`, `bgr` | Use the order of the new pixel chips. |
| Data speed | `data <khz>` | 800 or 400 | Most WS2811 strings use 800. Some 12 V strings use 400. |
| Current limit | `current <ma>` | 100 to 60000 | The power limiter keeps the current under this value. |
| Captive portal | `captive on`, `captive off` | `on`, `off` | In hotspot mode, the tree answers every DNS name with `192.168.4.1`. It redirects unknown pages to `/`. A phone then shows the "sign in" page. The default is `on`. |
| Forget map | `forget map` | - | The tree uses the computed spiral again. |
| Join Wi-Fi | `wifi <ssid> <password>` | SSID: one word | The tree saves the data and restarts. It tries the network for 20 seconds. Then the hotspot `Choinka` comes back if it fails. |
| Forget Wi-Fi | `forget wifi` | - | The tree deletes the home Wi-Fi data and restarts. It makes the hotspot `Choinka`. |

The firmware saves each setting in flash. A power cycle keeps it.

A new pixel count deletes the saved map, because the map has one position for each pixel. The page warns you before it sends the change. The same count keeps the map.

## Steps: new tree, same controller

1. Export the old map. Click **Export map (JSON)**. Keep the file `choinka-map.json`. This step is optional.
2. Turn off the power. Connect the new pixel string. Check the wiring with [the hardware guide](hardware.md).
3. Open **Settings**. Set the pixel count of the new string. Click **Save count** and confirm. The page warns that the map is deleted.
4. Set the colour order. Make a test with the effect `solid` and the colours red, green and blue. When the colours are wrong, change the order.
5. Set the data speed. When the pixels flicker or stay dark, try the other speed.
6. Set the current limit to the size of your power supply, minus 20 %.
7. Hang the lights. Then map the tree again with the [mapping wizard](placement.md). The computed spiral works until you do this.

## Steps: same tree, new place or new controller

1. On the old controller, click **Export map (JSON)**.
2. On the new controller, set the same pixel count, colour order, data speed and current limit.
3. Click **Import map**. Select `choinka-map.json`. Confirm.
4. Check the preview. When the tree looks wrong, map the tree again.

## Map file

The file is JSON. Positions are in millimetres. The origin is the centre of the tree base. The Z axis points up.

```json
{"format":"choinka-map","version":1,"unit":"mm","pixels":2,"positions":[[1,-2,3],[300,-400,500]]}
```

- `positions` has one `[x, y, z]` entry for each pixel, in wire order.
- Each number is a whole number from -32768 to 32767.
- The page refuses a file that is not JSON, has another `format` or `version`, has a bad position, or has another number of positions than the pixel count of the tree. The tree is not changed then.
- The tree keeps a map for at most 1024 pixels. This is the largest pixel count that the tree accepts.
- The page refuses a file with more than 1024 positions. It shows the message before it sends the file.

## Forget Wi-Fi

1. Click **Forget Wi-Fi** and confirm.
2. The tree restarts in about 1 second.
3. Join the Wi-Fi `Choinka` with your phone. Open `http://192.168.4.1`.
4. Enter the new Wi-Fi name and password in **Settings**, if you want the tree on the home Wi-Fi.

The hotspot password does not change.

## Use the commands without the page

```
curl -X POST -H "Authorization: Bearer $CHOINKA_API_TOKEN" --data 'pixels 300' http://choinka.local/api/cmd
curl -X POST -H "Authorization: Bearer $CHOINKA_API_TOKEN" --data 'forget map' http://choinka.local/api/cmd
```

Leave out the header when no API token is set. A command with a wrong value gives status 400. A change that the flash cannot save gives status 500. The tree uses the new value until the next restart then.
