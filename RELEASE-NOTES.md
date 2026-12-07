**Collections, Cart Share, custom shaders and overlays, smoother multiplayer, and many refinements.**

### New in 3.3.0

- **Collections** — Games from any system can now be grouped on custom shelves, with up to 12 collections. Hold **Y** on a cartridge to add it to a collection, and use **L2 / R2** to switch between systems and collections ([#145](https://github.com/Baggio94/slot-for-android/issues/145)).
- **Edit mode** — Hold **SELECT**, or hold a finger on a cartridge, to edit the shelf. Several games can be selected at once to hide them, move them within a collection or add them to a collection or favorites. The Shelves page has its own edit mode to hide and reorder systems and collections.
- **Cart Share** — A game can be shared with another handheld on the same Wi-Fi by holding **X** or swiping up with two fingers. The cartridge is sent with its label and its save.
- **Custom shaders and overlays** — RetroArch GLSL shaders and overlays placed in the slot. folder now appear in slot., and a `list.txt` file sets their order or hides them.
- **Cartridge shadows** — Cartridges now cast a soft shadow on the shelf and in every other view ([#142](https://github.com/Baggio94/slot-for-android/issues/142)). Thanks to dontsnm.
- **Label scenes** — As in the original slot., a new label is applied onto the cartridge while the old one peels off, and slot. labels are written by hand with a marker.
- **RetroAchievements** — Achievements, progress and challenges are now drawn in the game, with a Game Completed screen. Achievements earned offline are sent once the network is back.
- **Multiplayer** — Home consoles now use rollback, as in RetroArch's netplay, so inputs respond immediately, including over the Internet. Both handhelds stay in sync automatically, **Show Stats** shows the input delay and the ping, and Neo Geo games on Geolith now support multiplayer.
- **Hotkey Button** — The Hotkey Button can now be set to almost any button ([#158](https://github.com/Baggio94/slot-for-android/issues/158)). Thanks to ridhoperdana.
- **Volume** — New **Volume -** and **Volume +** hotkeys, unassigned by default, set slot.'s own volume in 5 % steps, below Android's lowest level ([#157](https://github.com/Baggio94/slot-for-android/issues/157)).
- **Status Bar** — The clock and battery, and the status icons, can now be turned off ([#154](https://github.com/Baggio94/slot-for-android/issues/154)).
- **PokeDaisy 1.7.0** — The PokeDaisy core is updated to 1.7.0. Existing saves and save states remain compatible.
- **Audio latency** — Sound now starts with a shorter buffer, as in RetroArch, and the buffer only grows when the handheld needs it.
- **Retroid Pocket Classic** — With slot. set as the home app, a double press on the centre button opens Save States during a game.

### Fixed in 3.3.1

- **Labels** — More cartridges find their label, even when the file is named differently ("The Addams Family", "Arkanoid 2"). Japanese games without a region in their name get their Japanese cartridge and label.

### Fixed in 3.3.0

- **PokeDaisy** — The mini HUD's party icons are sharp with Screen Effects on ([#155](https://github.com/Baggio94/slot-for-android/issues/155)). Closing a game after choosing ORIGINAL no longer crashes, and Game Boy games keep their own window colours.
- **Run-Ahead** — On gpSP with Preemptive Frames, the sound no longer cuts out on button presses.
- **Atari Lynx** — Beetle Lynx games run at their full 75 frames per second, with clean sound.
- **Screen** — NES sizes in Settings follow Hide Side Bars ([#156](https://github.com/Baggio94/slot-for-android/issues/156)), the PC Engine starts in the chosen Screen Ratio, and square screens show Game Boy and Game Boy Color borders or custom overlays ([#118](https://github.com/Baggio94/slot-for-android/issues/118)).
- **SD card** — Games stored on a missing SD card now show **Insert the SD card**.
- **Interface** — Switching systems from the Shelves page fades instead of flashing, and text fields follow the theme.
- **Stability** — If a game stops on an error, slot. saves it first.
- Smoother library updates, faster Cart Studio and RomM pages, and many other refinements.

### Good to know

- Multiplayer requires slot. 3.3.0 on both handhelds.
- Custom shaders and overlays require a slot. folder, set in **START → Library → slot. Folder**.

As always, thanks for playing slot.!
