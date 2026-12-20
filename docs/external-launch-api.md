# External game launch API

Other Android frontends can ask Slot to play a game already in its ROM library. Slot
looks up the game's current document URI and launches it through its normal path, so
the selected core, saves, states, cheats, and per-game settings remain Slot-managed.

## Intent contract

- Action: `fyi.slot.konkr.action.PLAY_GAME`
- Required string extra: `fyi.slot.konkr.extra.GAME_ID`
- Optional string extra: `fyi.slot.konkr.extra.RETURN_PACKAGE`
- Target package: `fyi.slot.konkr`

The ID is the portable key used by Slot's library: lower-case
`<platform>/<filename>`, for example `gba/pokemon emerald (usa).gba`. If two games
on the same platform have the same filename, Slot includes their path inside the
selected ROM folder to distinguish them. IDs must match a game currently in Slot's
ROM library and fit within 4,096 UTF-8 bytes.

```kotlin
startActivity(
    Intent("fyi.slot.konkr.action.PLAY_GAME")
        .setPackage("fyi.slot.konkr")
        .putExtra("fyi.slot.konkr.extra.GAME_ID", "gba/pokemon emerald (usa).gba")
        .putExtra("fyi.slot.konkr.extra.RETURN_PACKAGE", "com.example.frontend")
)
```

Slot reports invalid or unknown IDs in its UI. If another game is currently running,
eject it before requesting a different one. This API currently accepts library IDs;
direct ROM content URIs are not part of this contract.
