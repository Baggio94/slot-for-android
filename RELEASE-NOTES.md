**Nintendo 64, Sega 32X and Arcade join the shelf, and your favourite frontend can now start games in slot.**

### New in 3.5.0

- **Nintendo 64** — Grey cartridges, three cores (Mupen64Plus-Next, ParaLLEl N64, Joey64), Resolution up to 4×, Widescreen, Crop Black Bars, 60 FPS for the games with a verified code, Overclock, Transfer Pak and two-player netplay. Nearly everything changes while the game runs.
- **HD Textures** — Thirteen Nintendo 64 texture packs to download from slot., offered when the game starts. New packs come without an update. Custom GLideN64 packs (`.hts`, `.htc`) work too.
- **Sega 32X** — On its own shelf, with PicoDrive.
- **Arcade** — FinalBurn Neo's arcade games, each with its marquee on the cartridge, and a token dropped in the coin door for multiplayer. Cheats, pedals, steering wheel and six-button layouts are ready, and each machine has its own settings.
- **Play from a frontend** — ES-DE, Cocoon, NeoStation, iiSU and others start a game straight in slot., then find their page as they left it. Ready-made files are in the [Wiki](https://github.com/Baggio94/slot-for-android/wiki/Frontends).
- **Special cartridges** — Rumble, gyro, solar, tilt and Camera cartridges have their real shape, outside and inside.
- **Faster starts** — Games start sooner on every system, above all with slot. closed.
- **Fast Forward Sound** — Steady keeps the music at its normal speed, Sped-Up follows the game, OFF is silent.
- **Default Core** — Auto, or a core of your choice, for Game Boy, Game Boy Color and Game Boy Advance.
- **Controls** — Each stick direction can play any button, and the real button names of each system are shown. **Back** is now the slot. button on every handheld: press for the menu, twice for the save states, hold to eject.
- **Show Stats** — The game's own FPS and its speed, in the corner of your choice.
- **Collections** — Up to 24.
- **Wallpapers** — New drawings for the Nintendo 64, 32X, Arcade, Neo Geo, Neo Geo Pocket and PC Engine shelves.
- **PICO-8** — Original Ratio by default on every screen: nothing is cut at the edges.
- **PokeDaisy 1.7.3**.
- **Android 11** is now enough ([#171](https://github.com/Baggio94/slot-for-android/issues/171)), and on a phone the picture turns to the side it is held ([#167](https://github.com/Baggio94/slot-for-android/issues/167)).

### Fixed in 3.5.0

- **Saves** — A save compressed by RetroArch is read ([#116](https://github.com/Baggio94/slot-for-android/issues/116)), and a `.before-slot` copy is only kept for a save slot. never had ([#187](https://github.com/Baggio94/slot-for-android/issues/187)).
- **Save states** — slot.'s own states are compressed and take much less room. Saving one no longer stops the game.
- **RetroAchievements** — One unreadable achievement no longer holds back a whole set ([#183](https://github.com/Baggio94/slot-for-android/issues/183)), an expired sign-in asks for the account, and a refused unlock no longer keeps every game offline.
- **Save and Eject** — When a save can't be written, slot. says so and offers to try again, cancel, or eject without saving.
- **Library** — A ROM replaced under the same name plays its new version ([#186](https://github.com/Baggio94/slot-for-android/issues/186)).
- **slot. folder** — The first copy is faster, and a new handheld takes a card's slot. folder without a question.
- **RomM** — A save that didn't reach the server is sent again by itself.
- **Sound** — No more holes in Fast Forward, and less delay when a game starts.
- **Shaders and overlays** — Scanlines stay even at every size, and overlays no longer shade the whole picture.
- **Square screens** — Windows, open cartridges and long values are shown whole.

### Good to know

- **Coming from a frontend?** With slot. added once in the frontend, every game and core can be started from there.
- **Arcade games** need sets made for FinalBurn Neo. Never unzip or rename them.
- **Compressed save states**: a handheld still on 3.4.0 that shares the same slot. folder can't read them. Update both.
- **HD Textures** need room: from 54 MB for Star Fox 64 to 3.4 GB for Ocarina of Time.

### Thank you

To the contributors of this version: **[yunake](https://github.com/yunake)** (homebrew labels, [#177](https://github.com/Baggio94/slot-for-android/pull/177), and saves that fail on eject, [#182](https://github.com/Baggio94/slot-for-android/pull/182)), **[yakirari](https://github.com/yakirari)** (starting games from another app, [#181](https://github.com/Baggio94/slot-for-android/pull/181)) and **[Gamehavenlatam](https://github.com/Gamehavenlatam)** (screen orientation, [#167](https://github.com/Baggio94/slot-for-android/issues/167), [#180](https://github.com/Baggio94/slot-for-android/pull/180)). And to the authors of the HD texture packs, listed on the [HD Textures](https://github.com/Baggio94/slot-for-android/wiki/HD-Textures) page.

As always, thanks for playing slot.!
