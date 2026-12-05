# Flash guide

Use this guide to put the firmware on the ESP32 and to update it later. See the [overview](overview.md) for the OTA design and the [API guide](api.md) for the token.

The tool is `espflash` 4.7.0. Install it with `cargo install espflash --version 4.7.0 --locked`. Run this command outside the repository.

## 1. Release files

Each release has two files for each chip and one checksum file. `<version>` is the tag, for example `v0.1.0`. `<chip>` is `esp32` or `esp32s3`.

| File | Use |
| --- | --- |
| `choinka-<version>-<chip>-merged.bin` | First flash by USB. It has the bootloader, the partition table and the app. |
| `choinka-<version>-<chip>-app.bin` | OTA update from the page. It has the app only. |
| `SHA256SUMS` | Checksums of all files. |

The workflow `release` (file `.github/workflows/release.yml`) makes these files. It runs on a tag `v*`. A manual run with `dry_run` set to true makes the same files as workflow artifacts. The artifacts are `choinka-esp32`, `choinka-esp32s3` and `SHA256SUMS`. The version in the file names of a manual run is `dev-<commit>`.

Each green run of the workflow `ci` on `main` also keeps these files as artifacts for 30 days. The artifacts are `choinka-esp32` and `choinka-esp32s3`. Each one has the merged image and the app image. The version in the file names is `dev-<commit>`. A pull request run does not keep artifacts.

To get the newest build, find the run id of the newest green run of `ci` on `main`. Then download the artifact for your chip:

```
gh run list --workflow ci --branch main --event push --status success --limit 1
gh run download <run id> -n choinka-esp32s3
```

The same run has the ELF files `firmware-elf-esp32` and `firmware-elf-esp32s3`. The ELF file has the symbols of the build. Use it to decode the addresses of a panic backtrace:

```
gh run download <run id> -n firmware-elf-esp32s3
xtensa-esp-elf-addr2line -pfiaC -e firmware <addresses>
```

The tool `xtensa-esp-elf-addr2line` is part of the Xtensa toolchain that `espup` installs. Use the ELF file of the same run as the image on the board. The release build has no line data for the Rust code. For a Rust frame, the tool shows the function name and `??` for the file and line.

Use the file for your chip. The firmware refuses an OTA image for the other chip. A USB flash of the wrong image gives a boot loop. Recover it with section 5.

The partition table has an NVS partition of 48 KB (it had 24 KB before issue #75). An OTA update does not change the partition table. Flash the merged image by USB one time on a tree that has the old table. The saved settings are lost then.

Check the files before you flash:

```
sha256sum --check --ignore-missing SHA256SUMS
```

On macOS, use `shasum -a 256 --check --ignore-missing SHA256SUMS`.

## 2. Find the serial port

1. Connect the board to the computer with a USB data cable. Some cables only charge. Try another cable when no port appears.
2. List the ports: `espflash list-ports`.
3. Match the name to your system:
   - Linux: `/dev/ttyUSB0` or `/dev/ttyACM0`. Compare `ls /dev/ttyUSB* /dev/ttyACM*` before and after you connect the board.
   - macOS: `/dev/cu.usbserial-*` or `/dev/cu.usbmodem*`.
   - Windows: `COM3` or a similar name. See Device Manager, "Ports (COM & LPT)".
4. Linux: when you get "permission denied", add your user to the group `dialout`, then log in again: `sudo usermod -aG dialout $USER`.
5. Use `--port <name>` in the commands below. Or set the variable once: `export ESPFLASH_PORT=<name>`.

Check that `espflash` can talk to the chip:

```
espflash board-info --port <name>
```

The output shows the chip type, the flash size and the MAC address. The flash size must be 4 MB or more. The chip type must match the file name.

When the command cannot connect, hold the BOOT button, press and release EN (reset), then release BOOT. The chip is now in download mode. Run the command again. Some boards do this by themselves.

## 3. First flash by USB

Flash the merged image at address 0:

```
espflash write-bin --port <name> 0x0 choinka-<version>-<chip>-merged.bin
```

The merged image fills the whole 4 MB. It erases the settings, the map, the Wi-Fi data and the API token. Export the map from the page first when you flash a tree again. For an update that keeps the data, use OTA (section 4).

Then restart the board with the EN button. Watch the log:

```
espflash monitor --port <name>
```

The tree makes the hotspot `Choinka`. Open `http://choinka.local` or `http://192.168.4.1`. See the [README](../README.md) for the next steps.

Do not use `espflash flash` with the app image for the first flash. That command uses the default bootloader of `espflash`. The default bootloader does not roll back a bad OTA update. The merged image has the ESP-IDF bootloader of the build.

## 4. Update by OTA

An OTA update keeps the settings, the map and the Wi-Fi data. The tree must run and be on your network.

1. Download `choinka-<version>-<chip>-app.bin`. Use the file for your chip.
2. Open the page. Go to **Firmware update**. Choose the file. Click **Update**.
3. Wait. Do not close the page. The page says "Done. The tree restarts." The page reloads when the tree is back (about 15 seconds).

The same update from a terminal:

```
curl -X POST --data-binary @choinka-<version>-<chip>-app.bin http://choinka.local/api/ota
```

When you set an API token, add the header `-H 'Authorization: Bearer <token>'`.

The firmware writes the image to the slot that does not run. It checks the image header and the chip ID. A wrong file gives an error and the tree keeps the old firmware.

The new firmware must mark itself valid within 60 seconds. It does this when the network is up. When it does not, or when it resets before, the bootloader goes back to the old slot. The tree then runs the old firmware again. A tree with a bad firmware is not lost. Send the update again with a good file.

The app image must be 1.6 MB or smaller. CI checks this.

## 5. Recover a bad flash

Use this when the tree does not start, loops on reboot, or does not answer on the network.

1. Connect the board by USB. Find the port (section 2).
2. Put the chip in download mode: hold BOOT, press and release EN, release BOOT.
3. Erase the whole flash:

   ```
   espflash erase-flash --port <name>
   ```

4. Flash the merged image again (section 3).

The erase deletes all settings, the map, the Wi-Fi data and the API token. Export the map from the page first when you can. The page keeps a map file in **Export map (JSON)**. After the recovery, the tree uses the default settings. See [move.md](move.md) to set it up again.

When the flash fails with a timeout, remove the `--baud` option. The default speed is 115200 baud. It is the safe speed. Try another USB cable or port. Disconnect the pixel data wire from the board during the flash.

## 6. Return from WLED

When you flashed WLED to the board, it erased this firmware. Do the steps of section 5. The erase removes WLED. Then flash the release.
