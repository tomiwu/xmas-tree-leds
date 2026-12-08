# Map the tree with `tree-map` on a Mac

Use this guide to turn scan videos into a map file. The tool is `tree-map`. It runs on your computer. You do not need Rust for the main path. See [the placement notes](placement.md) for the phone and tree set-up.

The tool reads one video for each view. It writes three files:

- `choinka-map.json`: the map. Import it on the phone page.
- `choinka-map-preview.png`: a picture of the result.
- `choinka-map-report.txt`: the found and missing pixels of each view.

## 1. Install ffmpeg

`tree-map` calls `ffmpeg` and `ffprobe`. Install them with Homebrew:

```
brew install ffmpeg
```

## 2. Get the tree-map binary

Use one of these sources. The file works on Apple silicon and on Intel Macs.

- **CI artifact.** Open the latest successful run of the workflow `ci` on the branch `main` in GitHub Actions. Download the artifact `tree-map-macos`. Unzip it. The file name is `tree-map`.
- **GitHub release.** Open the latest release. Download the file `tree-map-macos`. Rename it to `tree-map`.

Mark the file as executable:

```
chmod +x tree-map
```

macOS can block a file that you download with a browser. If a window says that the file is not safe, remove the quarantine flag:

```
xattr -d com.apple.quarantine tree-map
```

The CI job `tree-map-macos` builds this file. Branch protection does not list it.

## 3. Record the scan

1. Put the phone on a tripod. Keep it still during one video.
2. For a full map, record the start flash, then the slots, then the end flash.
3. For a late recording, the tool still uses the end flash.
4. You can use a video that is already on your disk.

## 4. Run the tool

Use the number of pixels on your tree. The values below are an example.

```
./tree-map --pixels 750 --slot-ms 120 --height-mm 3000 --view 0:IMG_1908.MOV --out choinka-map
```

- `--pixels` is the number of pixels on the tree.
- `--slot-ms` is the slot time of the scan.
- `--height-mm` is the visible height of the tree.
- `--view ANGLE:FILE` gives one video and the camera angle in degrees.
- `--out` is the prefix of the output files.

The default tree height is 3000 mm. This is an assumption until you measure the tree. Pass `--height-mm` when you know the height.

## 5. Use four views

Keep the phone in the same place. Turn the tree by 90 degrees between the videos. Add one `--view` flag for each video. Change the file names and the angles to match your videos.

The angle is the direction of the camera, as the tree sees it. It goes counter-clockwise when you look from above. If you turn the tree clockwise (seen from above), the angles are 0, 90, 180 and 270, as in the example. If you turn the tree counter-clockwise, the angles are 0, 270, 180 and 90 in the order of the videos. A wrong direction gives a mirrored map.

```
./tree-map --pixels 750 --slot-ms 120 --height-mm 3000 \
  --view 0:IMG_1908.MOV --view 90:side.mov --view 180:back.mov --view 270:left.mov \
  --out choinka-map
```

## 6. Check the report and import the map

1. Open `choinka-map-report.txt` and `choinka-map-preview.png`. Check the pixels that are missing.
2. Join the tree Wi-Fi with your phone. Open the control page.
3. Open Settings. In Pixels, set the count and tap Save count. Do this before the import, because a new count deletes the saved map.
4. In Map and Wi-Fi, choose `choinka-map.json` and tap Import map.

Do not commit the videos or the output files of a real tree. The file `.gitignore` lists the default output names at the root of the repository.

## 7. Fallback for developers

Use this path when you already work on the code.

1. Clone the repository.
2. Install `rustup`. The file `rust-toolchain.toml` selects Rust 1.100.1.
3. Put `ffmpeg` on `PATH`.
4. Run the tool:

```
cargo run -p tree-map --release -- --pixels 750 --slot-ms 120 --height-mm 3000 --view 0:IMG_1908.MOV --out choinka-map
```
