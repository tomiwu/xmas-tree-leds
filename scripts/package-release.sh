#!/usr/bin/env bash
# Make the release files of one chip from a firmware build (issue 28).
# Usage: scripts/package-release.sh <chip> <version> <out_dir>
# The chip is esp32 or esp32s3. Run `cargo build --release` for the chip first.
# The script writes two files to <out_dir>:
#   choinka-<version>-<chip>-merged.bin  bootloader, partition table and app. Flash it at 0x0 by USB.
#   choinka-<version>-<chip>-app.bin     app image only. Send it to the page for an OTA update.
# The merged image has the ESP-IDF bootloader of the build. This bootloader does the
# rollback after a bad OTA update (CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE).
# Environment: ESPFLASH (default `espflash`) and FIRMWARE_DIR (default `firmware`).
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ESPFLASH="${ESPFLASH:-espflash}"
FIRMWARE_DIR="${FIRMWARE_DIR:-$HERE/../firmware}"
APP_LIMIT=1600000

die() {
    echo "error: $1" >&2
    exit 1
}

# Print the newest bootloader image that the ESP-IDF build made. Print nothing when
# there is none: `find` fails when the build folder is missing, and `set -e` must not
# stop the script before it prints the error.
find_bootloader() {
    { find "$1/release/build" -path '*/out/build/bootloader/bootloader.bin' -printf '%T@ %p\n' 2>/dev/null || true; } |
        sort -rn | head -n 1 | cut -d' ' -f2-
}

if [ "$#" -ne 3 ]; then
    echo "usage: $0 <chip> <version> <out_dir>" >&2
    exit 2
fi
CHIP="$1"
VERSION="$2"
OUT="$3"

case "$CHIP" in
    esp32 | esp32s3) ;;
    *) die "the chip must be esp32 or esp32s3" ;;
esac
[[ "$VERSION" =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ ]] || die "the version has a character that is not allowed"

TARGET_DIR="$FIRMWARE_DIR/target/xtensa-$CHIP-espidf"
ELF="$TARGET_DIR/release/firmware"
[ -f "$ELF" ] || die "missing build output '$ELF'"
BOOTLOADER="$(find_bootloader "$TARGET_DIR")"
[ -n "$BOOTLOADER" ] || die "no bootloader.bin in '$TARGET_DIR'"

mkdir -p "$OUT"
APP="$OUT/choinka-$VERSION-$CHIP-app.bin"
MERGED="$OUT/choinka-$VERSION-$CHIP-merged.bin"

"$ESPFLASH" save-image --chip "$CHIP" --flash-size 4mb "$ELF" "$APP"
"$HERE/check-image-size.sh" "$APP" "$APP_LIMIT"
"$ESPFLASH" save-image --chip "$CHIP" --flash-size 4mb --merge \
    --bootloader "$BOOTLOADER" --partition-table "$FIRMWARE_DIR/partitions.csv" "$ELF" "$MERGED"
echo "wrote $APP"
echo "wrote $MERGED"
