**Neo Geo, PC Engine and PICO-8 join the shelves, the PokéDaisy core for your Pokémon games, new shader options, and more!**

### What's new in 3.2.2

- **Multiplayer and Cheats** — Neo Geo (FinalBurn Neo) and PC Engine (Beetle PCE Fast) now support multiplayer and cheats. Multiplayer is also available on Beetle PCE (including SuperGrafx).

### New in 3.2.0

- **PokéDaisy** — A new core for Pokémon games and Pokémon ROM hacks on Game Boy, Game Boy Color and Game Boy Advance. The picture fills the screen whatever your handheld's screen ratio, with the companion, HUD, minimap and palettes. Open its quick menu with **Y**, the companion with **X**. Your save is shared with the mGBA core, so you can switch between the two at any time. The intro menus can be shown Expanded or Original.
- **PICO-8** — Play your PICO-8 games with the **fake-08** core or if you own PICO-8, put its Raspberry Pi zip (`pico-8_…_raspi.zip`) in your BIOS folder to play carts on the real PICO-8 core, with **Splore** as the first cart on the shelf. Games you mark as favourites in Splore are saved in the `pico8` folder of your ROM folder and appear on the shelf.
- **Neo Geo** — Play Neo Geo games with **FinalBurn Neo** (`.zip` sets) or **Geolith** (`.neo` files). When you have a game in both formats, slot. shows a single cartridge: FinalBurn Neo by default, and **SELECT** lets you choose the Geolith core. Games are found in your `neogeo`, `arcade`, `fbneo`, `fba` and `mame` folders, with their real titles and their own labels. slot. uses the AES (home console) BIOS from `neogeo.zip` (put it in your BIOS or ROMs folder), and you can change the region in the system settings.
- **PC Engine / TurboGrafx-16** — HuCards and SuperGrafx games on one shelf, played by **Beetle PCE Fast** or **Beetle PCE** (SuperGrafx games always use Beetle PCE). A 6-button pad is available, and HuCard labels come from slot.'s own art set.
- **Vignette and Curvature** — Two new settings for home consoles, each on one line from −10 to +10: GDV Mini Ultra's vignette below 0 and crt-royale's border above 0, crt-pi's barrel below 0 and crt-royale's sphere above 0.
- **ROM hack labels** — Game Boy, Game Boy Color and Game Boy Advance ROM hacks now get their own fan-made labels instead of the original game's. A few alternative labels for official games can also be found with **Search** in Cart Studio. Thanks to Ddaretrogamer, krizdingus and every label artist.
- **RetroAchievements** — Updated to rcheevos 12.5.0, now with PC Engine and Neo Geo (FinalBurn Neo and Geolith). Achievements are sent right away, even after a short connection problem, and your logs now show when each one was earned and sent.
- **Core updates** — bsnes now comes from its author's own source, as in RetroArch, so save states work in both apps. Gearsystem and FCEUmm are updated to their latest versions.
- **Share Core Saves** — Now for Master System, Game Gear, Neo Geo Pocket and PICO-8.

### Fixed in 3.2.2

- **PICO-8** — On the RG Rotate, Original Ratio now fills the square screen without cropping the picture, with Integer still available ([#140](https://github.com/Baggio94/slot-for-android/issues/140)).

### Fixed in 3.2.1

- **Fast-forward** — The sound now plays at 3x and above, and the picture stays smooth at every speed.
- **PokéDaisy** — On square screens such as the RG Rotate, the quick menu is no longer cut off (GRID) or overlapping (RING).
- **Overlays** — On square screens, the NES, SNES and PC Engine overlays no longer cover the picture.
- **Hotkeys** — After Save and Eject with a custom hotkey, the Hotkey Button no longer stays held in the next game.

### Fixed in 3.2.0

- **RetroArch states** — After a transfer that keeps your RetroArch folder's save, the game now resumes from RetroArch's state instead of restarting from the beginning (WonderSwan and others).
- **Toasts** — Shorter on-screen messages that fit on one line.
- **Core picker** — Chips now match every cartridge shape, and a refused core switch says why.
- **Hotkeys** — With custom hotkeys, SELECT no longer stays held after opening the game menu, so X and START work normally again.
- More refinements, fixes and improvements under the hood.

### Good to know

- **bsnes save states** made by earlier versions of slot. can no longer be loaded. Your in-game saves are kept.
- **In RetroArch**, update your cores. To share Neo Geo memory card saves with slot., set FinalBurn Neo's **Memory card mode** to **Per-game** (save states work without it).

As always, thanks for playing slot.!
