#!/bin/bash
# Gambatte's Game Link over TCP, on the build host: two consoles play the
# test ROMs of tools/gb-link-test against each other, as slot. links them.
# Fails when a byte goes wrong, or when a game that sends one byte a frame
# waits for the other console (its answer comes at once, netlink-answer.patch).
#
# usage: tools/gambatte/link_test.sh [PATCHED_GAMBATTE_SOURCE]
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SRC="${1:-$ROOT/.build/gambatte/source}"
WORK="$ROOT/.build/gambatte-link-test"
mkdir -p "$WORK"
grep -q answerThread "$SRC/libgambatte/libretro/net_serial.cpp" ||
  { echo "No patched Gambatte source in $SRC" >&2; exit 1; }
make -C "$SRC" -f Makefile.libretro HAVE_NETWORK=1 -j"$(nproc)" > "$WORK/build.log" 2>&1 ||
  { tail -40 "$WORK/build.log"; exit 1; }
CORE="$SRC/gambatte_libretro.so"
cc -O2 -Wall -std=gnu11 -I"$SRC/libgambatte/libretro-common/include" \
  "$ROOT/tools/gambatte/link_harness.c" -ldl -o "$WORK/harness"
python3 "$ROOT/tools/gb-link-test/roms.py" "$WORK"

port=12400
for name in frame poll irq; do
  port=$((port + 1))
  ( "$WORK/harness" "$CORE" "$WORK/$name-slave.gb" Server "$port" 660 > "$WORK/$name-slave.txt" 2>&1 &
    sleep 0.3
    "$WORK/harness" "$CORE" "$WORK/$name-master.gb" Client "$port" 600 > "$WORK/$name-master.txt" 2>&1
    wait ) &
done
wait
failed=0
for name in frame poll irq; do
  line="$(grep '^speed=' "$WORK/$name-master.txt" || echo 'no result')"
  right="$(sed -n 's/.*right=\([0-9]*\).*/\1/p' <<< "$line")"
  mean="$(sed -n 's/.*mean_us=\([0-9]*\).*/\1/p' <<< "$line")"
  verdict=PASS
  { [ "${right:-0}" -ge 100 ] && [[ "$line" == *" wrong=0 "* ]]; } || verdict=FAIL
  # A Game Boy frame lasts 16742 us; waiting for the other took 15000.
  [ "$name" != frame ] || [ "${mean:-99999}" -lt 8000 ] || verdict=FAIL
  echo "$verdict $name: $line"
  [ "$verdict" = PASS ] || failed=1
done
exit "$failed"
