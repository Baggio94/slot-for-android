# Starting slot. from a frontend

A frontend (ES-DE, Daijisho, Beacon, Cocoon...) can start a game in slot. the way it
starts RetroArch or a standalone emulator: it hands slot. the ROM file.

- slot. finds the game in its own library: the same file (by its place on the device),
  else a file of the same name. One added while slot. runs is looked for in the ROM folder.
- A game outside the ROM folder, or with no ROM folder chosen, starts all the same: slot.
  reads the file it was handed. Its cart is on the shelf only while it is played; its saves
  and states are kept under the name they would have in the ROM folder.
- If Android doesn't let slot. read that file (a `file://` path, or an address given without
  the right to read it), slot. asks for the ROM folder: the game starts once it is chosen,
  **Back** goes back to the frontend.
- The cart goes straight in: the screen stays black while the game is read (4 seconds at
  most), then comes on. With **Settings > Gameplay > Frontend Animation** on, the
  game's cart alone is seen going in, then coming out.
- The game plays as from the shelf: game menu, settings, save states, cheats,
  RetroAchievements, multiplayer.
- The screen comes on and goes off as from the shelf. **Save and Eject** saves the game;
  once the screen is off, slot. goes back to the frontend, also when slot. is the Home app
  or was left meanwhile. slot. waits up to 1 second for the save's copies (RetroArch
  folders, RomM); the rest goes on in the background.
- A game started while another one plays: the first is saved and ejected, then the second
  goes in. The same game asked again just goes on. During Multiplayer, slot. asks you to
  leave Multiplayer first.
- A game started while slot. asks about another one: the HD textures question closes; a
  question about saves stays, and the new game goes in after the answer.
- If the save fails, slot. shows SAVE FAILED and stays: Retry, Cancel or Eject without
  saving.

## The intent

- Activity: `fyi.slot.konkr/.PlayActivity`. It hands the game to the slot. already open, or
  starts one, and nothing slides between the two apps. `.MainActivity` works too, but
  Android 14 and later slide slot. in with it.
- Action: `android.intent.action.VIEW`
- Data: the ROM's `content://` address (SAF or a file provider) or `file://` path. Give the
  right to read it (`FLAG_GRANT_READ_URI_PERMISSION`): a game outside slot.'s ROM folder
  needs it.
- Extra `core` (string, optional): the core for this launch only. Without it, or with
  `auto`, slot. uses its own choice: the one picked on the cart's board, else the system's.

`FLAG_ACTIVITY_CLEAR_TASK` closes the slot. that was open if `.MainActivity` is asked for;
`.PlayActivity` keeps it open.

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
| Arcade | `fbneo` |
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
            <entry>fyi.slot.konkr/.PlayActivity</entry>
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

ES-DE has several lists for the arcade, each with its own folder (`arcade`, `fbneo`, `mame`,
`cps1`...): every one you use needs slot.'s lines, or its games look for another emulator.

## Daijisho

Add a player to the platform, with these start arguments:

```
-n fyi.slot.konkr/.PlayActivity -a android.intent.action.VIEW -d {file.uri} --es core mgba
```

Leave `--es core mgba` out for slot.'s own choice.

## NeoStation

NeoStation (1.0.0-rc.2) has no screen to add an emulator yet: slot. goes in its description
of the system. Copy the system's file (`gba.json`...) from `assets/systems/` in NeoStation's
sources to the `systems` folder of its user data folder, and add this first in `emulators`:

```json
{
  "name": "slot.",
  "unique_id": "gba.fyi.slot.konkr",
  "description": "slot. for Android",
  "is_retroachievements_compatible": true,
  "platforms": {
    "android": {
      "launch_arguments": "-n fyi.slot.konkr/.PlayActivity -a android.intent.action.VIEW -d \"{file.localuri}\" --activity-no-animation",
      "keep_saf_uri": true
    }
  }
}
```

NeoStation doesn't know Lynx games named `.lyx`: add `"lyx"` to the `extensions` of `lynx.json`
too, or they are not listed.

Then start NeoStation again. `--activity-no-animation` keeps its screen from sliding away
as the game starts. NeoStation's own update of its systems takes the file's place: add slot.
again after it.

For one core, add a second entry with its own `name` and `unique_id` (`slot. (gpSP)`,
`gba.fyi.slot.konkr.gpsp`) and `--es core \"gpsp\"` at the end of `launch_arguments`.

## iiSU

iiSU (0.1.6.1) takes a command for each console. On the console, press Select (**Details**),
then **Edit console settings** > **Emulator** > **Custom Launch Command**, and paste:

```
fyi.slot.konkr/.PlayActivity -a android.intent.action.VIEW -d %ROM_URI% -f 0x10010000 --activity-clear-top
```

Paste it rather than type it: the field can lose letters. Close the page with B, then
**Summary** > **Update Console**. The emulator chosen above it no longer matters. `-f
0x10010000` keeps iiSU's screen from sliding away as the game starts.

slot. can also be one of iiSU's emulators. They are described in
`Android/media/com.iisulauncher/iiSULauncher/Emuladores/`; keep a copy of it first. In
`emuladores.json`, add this first in the console's `emulators`, with one command per core:

```json
{
  "id": "slot",
  "name": "slot. (Standalone)",
  "routeType": "uri",
  "commands": [
    {
      "description": "Auto",
      "command": "fyi.slot.konkr/.PlayActivity -a android.intent.action.VIEW -d %ROM_URI% -f 0x10010000 --activity-clear-top"
    }
  ],
  "packages": ["fyi.slot.konkr"]
}
```

and in `supported_emulators.json`, `{ "name": "slot. (Standalone)", "packages": ["fyi.slot.konkr"] }`.
Start iiSU again. A console already set up keeps its emulator until it is changed in **Edit
console settings** > **Emulator** > **Choose Emulator**, then **Summary** > **Update Console**.

## Beacon, Cocoon and other frontends

Add a custom emulator with:

- package `fyi.slot.konkr`, activity `fyi.slot.konkr.PlayActivity`
- action `android.intent.action.VIEW`
- the ROM's address as the intent's data
- optionally a string extra `core`

Cocoon asks for access to all files and to usage data before it starts a first game. It
counts a game as open for a few seconds after it is left, and a game started meanwhile
closes everything the app had open first: with `fyi.slot.konkr.MainActivity`, slot. would
start again.

In Cocoon, a custom player belongs to one platform: add slot. once for each console
(Settings > Library & data > Platforms > Custom players), then choose it as that platform's
default player. The other platforms keep starting RetroArch until then.

Cocoon also imports players from a file (SELECT on that same page), named after its platform
(`gba.yaml`, `snes.yaml`, `genesis.yaml`...):

```yaml
name: Game Boy Advance
players:
  - id: gba.fyi.slot.konkr
    name: slot.
    files: [gba, zip]
    am: |-
      -n fyi.slot.konkr/fyi.slot.konkr.PlayActivity
      -a android.intent.action.VIEW
      -d {file.uri}
```

A player for one core has its own `id` and `name`, and ends with `--es core gpsp`.

## Other apps

slot. also takes the extra `fyi.slot.konkr.extra.GAME_ID`: a library key, the system and
the file name in lower case (`gba/pokemon emerald (usa).gba`), as slot.'s portable files
name a game.
