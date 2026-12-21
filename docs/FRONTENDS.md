# Starting slot. from a frontend

A frontend (ES-DE, Daijisho, Beacon, Cocoon...) can start a game in slot. the way it
starts RetroArch or a standalone emulator: it hands slot. the ROM file.

- slot. finds the game in its own library: the same file (by its place on the device),
  else a file of the same name. The game must be in slot.'s ROM folder and on its shelf.
- The cart goes straight in. With **Settings > Systems > Android > Frontend Animation**
  on, it goes in and comes out with the cart's animation.
- The game plays as from the shelf: game menu, settings, save states, cheats,
  RetroAchievements, multiplayer.
- The screen comes on and goes off as from the shelf. **Save and Eject** saves the game;
  once the screen is off, slot. goes back to the frontend, the cart still in (it comes out
  unseen). slot. waits up to 1 second for the save's copies (RetroArch folders, RomM); the
  rest goes on in the background.
- A game started while another one plays: the first is saved and ejected, then the second
  goes in. The same game asked again just goes on. During Multiplayer, slot. asks you to
  leave Multiplayer first.
- If the save fails, slot. shows SAVE FAILED and stays: Retry, Cancel or Eject without
  saving.

## The intent

- Activity: `fyi.slot.konkr/.MainActivity`
- Action: `android.intent.action.VIEW`
- Data: the ROM's `content://` address (SAF or a file provider) or `file://` path.
- Extra `core` (string, optional): the core for this launch only. Without it, or with
  `auto`, slot. uses its own choice: the one picked on the cart's board, else the system's.

Do not ask for a new or cleared task (`FLAG_ACTIVITY_CLEAR_TASK`): slot. keeps one task.

### Core names

The libretro name or slot.'s own name, in any case:

| System | Cores |
|---|---|
| Game Boy Advance | `mgba`, `gpsp`, `pokedaisy` |
| Game Boy, Game Boy Color | `mgba`, `gambatte`, `pokedaisy` |
| NES | `fceumm`, `nestopia` |
| Super Nintendo | `snes9x`, `bsnes` |
| Mega Drive | `genesis_plus_gx`, `picodrive` |
| Master System, Game Gear | `genesis_plus_gx`, `gearsystem` |
| Sega 32X | `picodrive` |
| Nintendo 64 | `mupen64plus_next`, `parallel_n64`, `joey64` |
| Neo Geo Pocket | `mednafen_ngp`, `race` |
| WonderSwan | `mednafen_wswan` |
| Lynx | `handy`, `mednafen_lynx` |
| Pokemon mini | `pokemini` |
| PC Engine | `mednafen_pce_fast`, `mednafen_pce` |
| Neo Geo | `fbneo` (.zip), `geolith` (.neo) |
| PICO-8 | `fake08`, `pico8` |

`pokedaisy` plays the Pokemon games only: on another game slot. uses its own choice and
says so. A core that doesn't play the system is refused the same way. A Neo Geo file keeps
the core its kind needs.

## ES-DE

Make two files in `ES-DE/custom_systems/`.

`es_find_rules.xml`:

```xml
<?xml version="1.0"?>
<ruleList>
    <emulator name="SLOT">
        <rule type="androidpackage">
            <entry>fyi.slot.konkr/.MainActivity</entry>
        </rule>
    </emulator>
</ruleList>
```

`es_systems.xml`: copy the systems you want from ES-DE's own `es_systems.xml`
(`resources/systems/android/es_systems.xml` in ES-DE's sources), then add slot.'s lines to
their commands. For the Game Boy Advance:

```xml
<command label="slot. (Auto)">%EMULATOR_SLOT% %ACTION%=android.intent.action.VIEW %DATA%=%ROMSAF%</command>
<command label="slot. (mGBA)">%EMULATOR_SLOT% %ACTION%=android.intent.action.VIEW %DATA%=%ROMSAF% %EXTRA_core%=mgba</command>
<command label="slot. (gpSP)">%EMULATOR_SLOT% %ACTION%=android.intent.action.VIEW %DATA%=%ROMSAF% %EXTRA_core%=gpsp</command>
<command label="slot. (PokeDaisy)">%EMULATOR_SLOT% %ACTION%=android.intent.action.VIEW %DATA%=%ROMSAF% %EXTRA_core%=pokedaisy</command>
```

The Game Boy and Game Boy Color the same way, with `mgba`, `gambatte` and `pokedaisy`. Put
`slot. (Auto)` first to make slot. the system's default, and choose another line per game
in ES-DE's game options (for example `slot. (PokeDaisy)` for the Pokemon games).

## Daijisho

Add a player to the platform, with these start arguments:

```
-n fyi.slot.konkr/.MainActivity -a android.intent.action.VIEW -d {file.uri} --es core mgba
```

Leave `--es core mgba` out for slot.'s own choice.

## Beacon, Cocoon and other frontends

Add a custom emulator with:

- package `fyi.slot.konkr`, activity `fyi.slot.konkr.MainActivity`
- action `android.intent.action.VIEW`
- the ROM's address as the intent's data
- optionally a string extra `core`

## Other apps

slot. also takes the extra `fyi.slot.konkr.extra.GAME_ID`: a library key, the system and
the file name in lower case (`gba/pokemon emerald (usa).gba`), as slot.'s portable files
name a game.
