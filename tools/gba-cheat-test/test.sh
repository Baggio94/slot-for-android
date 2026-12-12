#!/bin/bash
# GBA cheats changed during a game, on the build host: see harness.c.
#
# usage: tools/gba-cheat-test/test.sh [HOST_MGBA_LIBRETRO_SO]
# The core defaults to the host build tools/gb-link-test makes of the same
# patched source.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
HERE="$ROOT/tools/gba-cheat-test"
CORE="${1:-$ROOT/.build/gb-link-test/host/mgba_libretro.so}"
WORK="$ROOT/.build/gba-cheat-test"
[ -f "$CORE" ] || { echo "No host mGBA core at $CORE" >&2; exit 1; }
mkdir -p "$WORK"
cc -O1 -std=gnu11 "$HERE/harness.c" -ldl -o "$WORK/harness"
cd "$WORK"
"$WORK/harness" "$CORE"
