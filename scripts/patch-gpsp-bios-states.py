#!/usr/bin/env python3
"""Keep gpSP's built-in BIOS readable by the states saved before.

A game sleeping in a BIOS call (VBlankIntrWait, on most frames) keeps what
the call pushed on its stack. Since December 2026 the built-in BIOS pushes
r2 and lr there, and pushed r2, r3 and lr before: a state saved by one crashed
the game when the other one resumed it, in slot. as with RetroArch. Only
these two instructions go back to what they were; the rest stays new, the
Div loop that never ended included. gpSP's dynarec answers Div itself, r3
included, without this BIOS. A player's own gba_bios.bin is not concerned.
"""
import sys
from pathlib import Path

WORDS = {
    0x88: (0xE92D4004, 0xE92D400C),  # stmfd sp!, {r2, lr} -> {r2, r3, lr}
    0x94: (0xE8BD4004, 0xE8BD400C),  # ldmfd sp!, {r2, lr} -> {r2, r3, lr}
}

if len(sys.argv) != 2:
    raise SystemExit("usage: patch-gpsp-bios-states.py GPSP_SOURCE")
path = Path(sys.argv[1]) / "bios/open_gba_bios.bin"
bios = bytearray(path.read_bytes())
for at, (new, old) in WORDS.items():
    found = int.from_bytes(bios[at:at + 4], "little")
    if found not in (new, old):
        raise SystemExit(f"gpSP BIOS changed at {at:#x}: {found:#010x}")
    bios[at:at + 4] = old.to_bytes(4, "little")
path.write_bytes(bios)
print("Kept the built-in BIOS's stack for older states")
