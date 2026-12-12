**Android games arrive as a new system in slot., with their own cartridges and shelf.**

### New in 3.4.0

- **Android games** — Android is now a system of its own in slot., with its own cartridge, slot bar and wallpaper ([#169](https://github.com/Baggio94/slot-for-android/issues/169)). Installed games are found automatically, or every app with **Show All Apps**, and each cartridge gets a label made from the game's sharpest icon. Inserting the cartridge starts the game; ejecting it brings slot. back, with the game's last picture on the cartridge's screen. Holding **A** while inserting starts the game afresh. Which apps appear on the Android shelf can also be chosen in **Menu → Apps**, now a native slot. page: **Y** on an app adds it to the shelf or removes it.
- **Slot cap** — On the KONKR Pocket Advance, the RG Rotate and the Retroid Pocket Classic, **Slot Cap Press** and **Slot Cap Hold** set what the slot. button does over an Android game: keep it open, close it, or nothing. **SELECT + START** follows Slot Cap Hold. Other handhelds use **On Eject**.
- **Settings > Systems > Android** — Auto Detection, Show All Apps, the slot cap's rows, In Recent Apps, and shortcuts to Android's own **Back to slot.** and **Home Screen** settings.
- **Home app** — With slot. set as the Home app, slot. stays out of the recent apps, and Android games open and close without a transition.
- **RG Rotate** — Closing the lid over an Android game shows the game's cover with NOW PLAYING; opening it returns to the game. Game Info shows ALL by default.
- **Themes** — Each theme is now a file, and custom themes placed in the **Themes** folder of the slot. folder appear in slot.
- **Wallpapers** — Collections are listed after the systems in the **Shelf** row, where their wallpaper is chosen.
- **Systems** — New default order of the systems: each maker's newest console first.
- **Six-button pads** — The Retroid Pocket Classic's six-button model is recognised, and Mega Drive buttons follow their names (A, B, C, X, Y, Z). The C and Z rows only appear for pads that have them.
- **Labels** — PICO-8 games get their label from .p8 text cartridges and zipped cartridges, and Game Boy games on the Game Boy Color shelf find their label more often.
- **Folder pickers** — The ROM, BIOS and slot. folder pickers open at Internal storage > ROMs, BIOS and slot., whatever the case of their names.
- **Shelves** — The selected tile is ringed in the theme's colour, and switching systems no longer waits for the next shelf's cartridges.
- **Menus** — Holding **B** goes back to the carousel.

### Fixed in 3.4.0

- **Cheats** — Long cheat codes no longer crash Snes9x, Nestopia, PicoDrive and Genesis Plus GX. Changing a game's cheats no longer freezes mGBA or PokeDaisy, turning cheats off no longer crashes mGBA, and Game Boy Game Genie codes stay in their bank.
- **Save states** — Large save states are written in the background: ejecting a game or starting the next one no longer waits.
- **Neo Geo** — The region is USA unless chosen otherwise, so RetroArch's Geolith save states load.
- **Multiplayer** — Both handhelds now run Genesis Plus GX with the same sound chip and sprite limit.
- **slot. folder** — Returns to slot. are lighter, and the folder is copied once at start.
- **Stability** — The shelves open correctly after a pause or a sleep, and the RG Rotate's lid works over the Shelves page and the menus.
- **Code** — Large internal cleanup: the code is reorganised and unused parts inherited from slot. are removed. Nothing changes in use.

### Good to know

- Returning from an Android game with the slot. button requires **Back to slot.** to be turned on (slot. offers it before the first Android game).
- From Android 14, Android does not let one app close another: Android games stay open, and holding **A** while inserting starts one afresh.
- On Android 14 and later, after the update, Android may ask once for the Home app: choosing **slot.** then **Always** keeps slot. as the Home app.
- `Config/theme.txt` is no longer read: custom themes go in the **Themes** folder of the slot. folder.
- The older Game Boy art set is no longer included.

As always, thanks for playing slot.!
