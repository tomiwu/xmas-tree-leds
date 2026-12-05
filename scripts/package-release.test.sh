#!/usr/bin/env bash
# Test scripts/package-release.sh with a fake `espflash`. Exit 1 on the first failure.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PACK="$HERE/package-release.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

fail() {
    echo "test failed: $1" >&2
    exit 1
}

# The fake writes its arguments to a log and makes the output file (the last argument).
cat > "$TMP/espflash" <<'FAKE'
#!/usr/bin/env bash
echo "$*" >> "$FAKE_LOG"
for last; do :; done
head -c 100 /dev/zero > "$last"
FAKE
chmod +x "$TMP/espflash"

export ESPFLASH="$TMP/espflash"
export FAKE_LOG="$TMP/log"
export FIRMWARE_DIR="$TMP/firmware"

build="$FIRMWARE_DIR/target/xtensa-esp32s3-espidf/release"
mkdir -p "$build/build/esp-idf-sys-abc/out/build/bootloader"
echo elf > "$build/firmware"
echo boot > "$build/build/esp-idf-sys-abc/out/build/bootloader/bootloader.bin"

"$PACK" esp32s3 v1.2.3 "$TMP/out" >/dev/null || fail "a good build must pass"
[ -f "$TMP/out/choinka-v1.2.3-esp32s3-app.bin" ] || fail "the app file is missing"
[ -f "$TMP/out/choinka-v1.2.3-esp32s3-merged.bin" ] || fail "the merged file is missing"
[ "$(wc -l < "$FAKE_LOG")" -eq 2 ] || fail "espflash must run two times"
grep -q -- "--chip esp32s3" "$FAKE_LOG" || fail "the chip must reach espflash"
grep -q -- "--merge --bootloader .*bootloader.bin --partition-table .*partitions.csv" "$FAKE_LOG" ||
    fail "the merge call needs the bootloader and the partition table"
[ "$(grep -c -- "--merge" "$FAKE_LOG")" -eq 1 ] || fail "only the merged image uses --merge"

"$PACK" esp32 v1.2.3 "$TMP/out" >/dev/null 2>&1 && fail "a missing build must fail"
"$PACK" esp32c3 v1 "$TMP/out" >/dev/null 2>&1 && fail "an unknown chip must fail"
"$PACK" esp32s3 "../x" "$TMP/out" >/dev/null 2>&1 && fail "a bad version must fail"
"$PACK" esp32s3 >/dev/null 2>&1 && fail "missing arguments must fail"

rm "$build/build/esp-idf-sys-abc/out/build/bootloader/bootloader.bin"
"$PACK" esp32s3 v1 "$TMP/out" >/dev/null 2>&1 && fail "a missing bootloader must fail"

rm -r "$build/build"
"$PACK" esp32s3 v1 "$TMP/out" 2>"$TMP/err" >/dev/null && fail "a missing build folder must fail"
grep -q "no bootloader.bin" "$TMP/err" || fail "a missing build folder must give the bootloader error"

echo "package-release tests passed"
