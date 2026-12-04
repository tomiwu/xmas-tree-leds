#!/usr/bin/env bash
# Print the size of a firmware image and fail when it is above the limit (issue 20).
# Usage: scripts/check-image-size.sh <image> [limit_bytes]
# The default limit is 1.6 MB (1600000 bytes). An app slot has 1.7 MB (firmware/partitions.csv).
set -euo pipefail

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
    echo "usage: $0 <image> [limit_bytes]" >&2
    exit 2
fi

IMAGE="$1"
LIMIT="${2:-1600000}"

if [ ! -f "$IMAGE" ]; then
    echo "error: missing image '$IMAGE'" >&2
    exit 1
fi

SIZE="$(wc -c < "$IMAGE")"
echo "size of $IMAGE: $SIZE bytes (limit: $LIMIT bytes)"
if [ "$SIZE" -gt "$LIMIT" ]; then
    echo "error: the image is above the size limit" >&2
    exit 1
fi
