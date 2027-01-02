# Changelog — slot. for Android

This changelog covers the public releases of slot. for Android, an Android port born on the KONKR Pocket Advance (formerly slot. for KONKR Pocket Advance). Earlier development experiments are preserved in Git history.

## v3.5.0 — January 2027

- Nintendo 64: Mupen64Plus-Next (default), ParaLLEl N64 and Joey64; Resolution (Native to 4x, 4x by default on Snapdragon 8 Gen 2 and later), Widescreen, Crop Black Bars, 60 FPS codes verified by game, HD Textures, Overclock, changed while the game runs; Controller Pak, Rumble Pak, Transfer Pak, 64DD; Touch Control for handhelds without a stick; own overlay; netplay.
- HD Textures: thirteen packs downloaded, resumed after a cut and reduced on the handheld, offered before the game; player's .hts / .htc in the slot. folder's Textures/N64. The list of packs is read once a day at most (slot-n64-textures), so a new one needs no update; a newer version of a pack is offered once, before the game.
- Sega 32X (PicoDrive) as a system of its own, six-button pad, own overlay, netplay.
- Arcade (FinalBurn Neo, every board) as a system of its own: marquee labels and Logo Only, coin door and tokens for multiplayer, FinalBurn Neo's cheats, pedals, wheel and six-button layouts, machine settings, Overclock, samples and hiscore.dat from the BIOS folder, whole RAM read for RetroAchievements; Neo Geo sets found there go on the Neo Geo shelf.
- Frontends: games started by ES-DE, Cocoon, NeoStation, iiSU, Daijisho, Beacon and others (docs/FRONTENDS.md), with or without a core asked for, from the ROM folder or outside it; PlayActivity; no slide, logo or old picture between the two apps, with slot. open or closed, frontend as the Home app or not (Android 12 to 15); idea of PR #181 by yakirari.
- Launch times: the game is prepared while slot. starts; folders, BIOS, save states, shelf and menus read or drawn beside or after it.
- Special cartridges: Rumble, gyro, solar, tilt and Camera shells, labels cut to their shape, own back shell and board.
- Save states compressed (RetroArch's format); saves compressed by RetroArch read (#116); .before-slot copies only for a save slot. never had (#187); SAVE FAILED menu on eject: try again, cancel or eject without saving (PR #182 by yunake).
- RetroAchievements: one empty pointer no longer drops a whole set (#183), expired sign-in, refused and late offline unlocks, memory read as RetroArch does on NES and Game Boy.
- Fast Forward Sound (Steady, Sped-Up, OFF); every speed runs all its frames.
- Default Core (Auto, mGBA, gpSP / Gambatte) for GBA, GB and GBC; PokeDaisy 1.7.3.
- Controls: each stick direction plays any button; buttons by their real names on each system. Back is the slot. button on every handheld (menu, save states twice, eject held); Android's back gesture opens the menu and no longer ejects.
- Show Stats: FPS of the game itself and SPEED, in any corner.
- Screen: one order for the Screen page; no pixel art smoothers on the Nintendo 64; scanlines even at every size; PICO-8 at Original Ratio by default; the picture turns to the side a phone is held (#167, and PR #180 by Gamehavenlatam).
- Frame Pacing: Native by default on the Retroid Pocket Nova and KONKR Pocket Advance, Responsive on the RG Rotate and Retroid Pocket Classic.
- Shelf: new Nintendo 64, 32X, Arcade, Neo Geo, Neo Geo Pocket and PC Engine wallpapers; up to 24 collections; homebrew labels (PR #177 by yunake).
- slot. folder: first copy four files at a time, nothing copied twice, a card's folder taken by a new handheld without a question.
- RomM: a save that didn't reach the server goes again by itself.
- Android 11 (#171).
- Stable Android 3.5.0, versionCode 972. Signed ARM64 upgrade retaining existing package, signature and user data.

## v3.4.0 — 12 December 2026

- Android as a system of its own (no ROM, no core): Android cartridge mould, slot bar and shelf wallpaper; installed games found by Android's game category (Auto Detection) or every app (Show All Apps), Y on the APPS page adds or removes one (#169); labels drawn from the app's sharpest icon, redrawn after an app update (Cart Studio labels kept).
- Android games started when their cartridge is seated, A held for a fresh start; back to slot. with the game's last picture on the cartridge's screen, through the Back to slot. accessibility service.
- Slot Cap Press (KEEP OPEN / CLOSE GAME / NONE) and Slot Cap Hold (KEEP OPEN / CLOSE GAME, followed by SELECT+START) on the KONKR Pocket Advance, RG Rotate and Retroid Pocket Classic; On Eject elsewhere; Android 14 and later keep games open (Slot Cap Press KEEP OPEN or NONE only); In Recent Apps on Android 12-13; a second press right after a return is ignored.
- slot. as the Home app in Android's home task, out of the recent apps, without transitions; on Android 14 slot. itself is the Home entry (no slide around Android games). RG Rotate: lid shut over an Android game shows NOW PLAYING and returns to it on opening; Game Info ALL by default.
- APPS page drawn by slot.; Settings > Systems > Android; new default systems order (each maker's newest first).
- Themes as files (crates/slot-ui/themes), player themes from the slot. folder's Themes; Config/theme.txt no longer read; older GB art set removed.
- Wallpapers: collections on the Shelf row (own Wallpapers row removed), Import / Delete for a collection's picture.
- Folder pickers start at ROMs, BIOS and slot. on internal storage, whatever the case of their names.
- Six-button Retroid Pocket Classic (2022:3002) recognised, Mega Drive buttons by name; C / Z rows only for pads that have them.
- Labels: PICO-8 .p8 text carts and zipped carts; GB games on the GBC shelf by loose names.
- Cheats: long codes no longer crash Snes9x, Nestopia, PicoDrive and Genesis Plus GX; changing cheats no longer freezes mGBA or PokeDaisy; Game Boy Game Genie codes on mGBA stay in their bank.
- Save states: large states copied off the game threads, eject and next launch no longer wait. Neo Geo region USA by default (RetroArch Geolith states load). Genesis Plus GX multiplayer with the same FM chip and sprite limit on both handhelds.
- Shelves: tile ringed in the theme's colour, next and previous systems' carts preloaded; shelves open through a pause or sleep; B held in menus returns to the carousel.
- Code overhaul: slot. original's leftovers removed, runtime, game, settings and MainActivity split by subject, Kotlin / Rust native names checked by a test, Android Lint in Checks.
- Stable Android 3.4.0, versionCode 810. Signed ARM64 upgrade retaining existing package, signature and user data.

## v3.3.1 — 7 December 2026

- Labels: loose name match in the art set (articles, spaces, hyphens, apostrophes, & and Roman numerals ignored; a console prefix or subtitle more or less, closest names only, one game only) and ScreenScraper's other titles (<PLATFORM>.titles.json, harvest.py --titles).
- A cart with no region in its name or header takes its dump's region (Famicom cart and Japanese label for a Japanese NES game); another region's label scan as a last resort; misses recorded before an update are searched again.
- Stable Android 3.3.1, versionCode 757. Signed ARM64 upgrade retaining existing package, signature and user data.

## v3.3.0 — 6 December 2026

- Collections (up to 12, any system) and Visibility (hidden games, systems and collections), with Shared or Local lists in the slot. folder (#145); Y held adds to a collection, L2 / R2 switch systems and collections.
- Edit mode on the carousel and on the Shelves page (SELECT or a finger held): multi-selection, hide / show, move within a collection, batch actions; systems and collections reordered on the Shelves page.
- Cart Share on the home network (X held or two fingers swiped up): cartridge sent with its label, Cart Studio look and save; first-launch save choice.
- Player's own RetroArch GLSL shaders (Shaders/CRT, Shaders/LCD, .glsl and .glslp presets) and overlays (Overlays/[system], .png + .cfg) from the slot. folder, ordered and hidden by list.txt; crash guard for shaders.
- Cartridge shadows (from PR #151 by dontsnm, #142), always Soft, on the shelf, Shelves, RomM and Cart Studio.
- Label scenes from slot. original: downloaded labels applied as the old one peels off, slot. labels handwritten with a marker.
- RetroAchievements drawn in the frame as RetroArch places them (popup, Game Completed, progress, challenges); offline unlocks sent when the network returns.
- Multiplayer: rollback for home consoles (always on), UDP fast lane beside TCP, desync check, host / guest balance, sound fade while waiting, input delay and ping in Show Stats, Geolith netplay.
- Hotkey Button mappable to any allowed button (PR #160 by ridhoperdana, #158); Volume - / Volume + hotkeys (slot.'s own gain, 5 % steps, #157); Status Bar Clock & Battery and Icons can be OFF (#154).
- PokeDaisy 1.7.0 (cores/pokedaisy patches rebased), wide-frame crop on close, no THEME row for Game Boy games, sharp party icons with Screen Effects on (#155).
- Audio: low-latency track started one step above Android's minimum and grown on underruns; gpSP sound kept through Preemptive Frames rollbacks; Beetle Lynx at 75 fps.
- Core options: bsnes blur and hotfixes off, PC Engine and RACE sound options as in RetroArch.
- Screen: NES sizes follow Hide Side Bars in Settings (#156); PC Engine Screen Ratio applied at launch; square-screen Game Boy borders (#118).
- Retroid Pocket Classic: the centre button's double press (firmware Home) opens Save States when slot. is the home app.
- Library updates, Cart Studio art and RomM lookups off the GL thread; "Insert the SD card" for games on a missing card; a failing frame saves the game first.
- Stable Android 3.3.0, versionCode 755. Signed ARM64 upgrade retaining existing package, signature and user data.

## v3.2.2 — 30 November 2026

- Neo Geo (FinalBurn Neo) and PC Engine (Beetle PCE Fast, Beetle PCE) multiplayer; cheats for FinalBurn Neo and Beetle PCE Fast.
- PICO-8 on square screens (#140): Original Ratio fills the picture without cropping; Integer remains selectable. Distinct Screen Ratio options across systems and consistent in-game Screen menu ordering.
- Stable Android 3.2.2, versionCode 687. Signed ARM64 upgrade retaining existing package, signature and user data.

## v3.2.1 — 29 November 2026

- Fast Forward (MainActivity.kt, runtime.rs): sound at 3x and above (the audio track is sized for the speed, so Android's time-stretch is no longer refused); on a panel at the core's rate exactly the speed's frames each refresh, elsewhere at most one frame of debt, so no catch-up bursts.
- PokeDaisy: the quick menu as its own picture over the game (cores/pokedaisy/13), sized for square screens (GRID no longer cut off, RING no longer overlapping), the game's shader kept behind it; EXPAND kept while rewinding (cores/pokedaisy/14).
- Overlays (video_mode.rs, own_overlay.rs): NES, SNES and PC Engine square pixels placed for the picture actually drawn (RG Rotate Integer: the band no longer covers the game), with a cross-check test; PICO-8 Pocket overlay on black with the window edge of Color and Palette; no message when Stretch hides the overlay.
- Defaults, once (settings.rs): Game Boy Pocket overlay for Game Boy, Vignette +5 for NES, SNES, Mega Drive, Master System and PC Engine where it was 0; the player's own choices kept.
- Real PICO-8 (RetroArchStorage.kt): no RetroArch folder copy of its saves and states (RetroArch has no PICO-8 core), so no 3 s state copy at eject; fake-08 unchanged.
- RetroArch folders: slot.'s own unchanged .state.auto resumed without decoding it again.
- Shaders (slot-gfx program_cache.rs): linked programs kept on disk, so a game's shader is not compiled again at its next launch.
- RomM: FinalBurn Neo's memory card and Geolith's NVRAM synced with the save; Neo Geo sets from RomM's Arcade platform.
- Controls (runtime.rs, #139): a changed hotkey's Save and Eject lets go of the Hotkey Button and its key (their releases come once the game is gone), so neither stays held into the next game.
- Stable Android 3.2.1, versionCode 675. Signed ARM64 upgrade retaining existing package, signature and user data.

## v3.2.0 — 28 November 2026

- Neo Geo (FinalBurn Neo for .zip sets, Neo Geo subset build; Geolith for .neo files): one cart for a game found as both (FinalBurn Neo by default, SELECT for Geolith); sets found in neogeo, arcade, fbneo, fba and mame (only the sets FinalBurn Neo knows), with their real titles and labels by set name; neogeo.zip and aes.zip from the BIOS folder or next to the games; BIOS (Auto, AES, MVS, Universe BIOS) and Region settings; FinalBurn Neo's NVRAM and memory card in Saves/FinalBurn Neo/fbneo as in RetroArch, Geolith's memory card, NVRAM and cartridge RAM shared.
- PC Engine / TurboGrafx-16 / SuperGrafx (Beetle PCE Fast, Beetle PCE): one shelf over pcengine, tg16 and supergrafx; a .sgx, or a .pce in a supergrafx folder, always on Beetle PCE; 6-button pad (III to VI on Y, X, L1, R1); 224 lines shown; HuCard labels from slot.'s art set.
- PICO-8 (fake-08, or the player's own PICO-8 from its Raspberry Pi zip in the BIOS folder, with Splore as the shelf's first cart): .p8 and .p8.png carts, one cartdata save per game (.p8d.txt), Splore favourites saved in the ROM folder's pico8 and shown on the shelf; Integer picture; three overlays (Pocket by default, Color, Palette) drawn for the panel beside the picture when the bars are at least 8% of the height.
- PokeDaisy (mGBA 0.10.5 with its companion, HUD, minimap and palettes) for Pokémon games and ROM hacks on GB, GBC and GBA: picture filling the screen, quick menu Y, companion X, HUD cursor L3, intro Expanded or Original; its save is mGBA's own file.
- Vignette and Curvature for NES, SNES, Mega Drive, Master System, Neo Geo and PC Engine: one line each from -10 to +10 (GDV Mini Ultra's vignette / crt-pi's barrel below 0, crt-royale's border / sphere above 0), per system and per game.
- Overlays: Watomsk's Neo Geo, PC Engine, TurboGrafx-16 (AUTO from the game's name) and Master System (default); a band under the picture moved to the top on every system when there is no side room; thin bars start OFF once per handheld.
- Shelves: a third layout, OFF (B on the shelf no longer opens the Shelves page).
- Labels: GB, GBC and GBA ROM hacks matched by name to their own fan-made labels (with their authors' permission), official alternatives findable with Search in Cart Studio; Neo Geo labels for every FinalBurn Neo parent set.
- RetroAchievements (slot-achievements): rcheevos 12.5.0; PC Engine and Arcade (Neo Geo sets by name on FinalBurn Neo, .neo hash on Geolith); a new unlock is sent at once even while the worker waits after a network error; unlock, award and error lines in slot.'s own log.
- Cores: bsnes from bsnes-emu/bsnes d217a2c6 (save state format 115.1, as RetroArch's; earlier slot. bsnes states no longer load), Gearsystem and FCEUmm updated; Handy at 60 Hz unless the screen runs at 75 Hz, PokeMini rumble at RetroArch's level, FinalBurn Neo with RetroArch's sound and colour options, Geolith palette answered (no black picture) and full speed.
- Share Core Saves: Master System, Game Gear, Neo Geo Pocket and PICO-8.
- RetroArch folders (RetroArchStorage.kt): after a transfer that keeps the folder's save, RetroArch's own state is resumed instead of a cold start; slot.'s older states stay aside.
- Speed: games start sooner after the cart goes in, the next screen is prepared while the cart seats, labels ready before carts come on screen, an unchanged save is not written again at eject.
- RomM: SuperGrafx games downloaded to supergrafx, the pico8 platform recognised, a BIOS up to 16 MB (a full neogeo.zip).
- Controls (runtime.rs, #138): with changed hotkeys, a SELECT released in the game menu is no longer left held (X no longer opens the menu, START no longer ejects on their own); the Screen page's Hotkey Button and the controllers' held keys are let go on pause too.
- Core picker chips for every cart mould, a refused switch says why; on-screen messages fit one line; a game that shuts itself down is ejected.
- Stable Android 3.2.0, versionCode 667. Signed ARM64 upgrade retaining existing package, signature and user data.

## v3.1.1 — 26 November 2026

- slot. folder (SlotFolder.kt, FolderSync.kt): a folder whose name differs only in letter case is the same folder where storage doesn't tell case apart (internal storage, SD cards). It is found in any case instead of asked for again, so Android no longer makes "POKEMINI (1)", "(2)"... at each copy until it refuses ("Failed to create unique file", COPY FAILED; Pokémon mini's States/POKEMINI beside RetroArch's States/PokeMini). The folder's files are compared under slot.'s own names; the duplicate folders made before stay in the folder, never copied back.
- Shelves page (runtime/shelves_grid.rs): words inked from the page's own ground (the shelf's colour, or the wallpaper under its veil), dark on light grounds even under a dark bar (Original: GBA, Pokémon mini, Game Gear, Master System, Lynx, WonderSwan Color); on a light ground the chosen tile is outlined in that ink.
- README: B on the shelf opens Shelves.
- Stable Android 3.1.1, versionCode 595. Signed ARM64 upgrade retaining existing package, signature and user data.

## v3.1.0 — 25 November 2026

- Shelves page (runtime/shelves_grid.rs): B on the shelf. Rounded tiles over the whole screen (no heading, status bar, hints or task pill); each system's chosen cart fanned with the one before and after it, in its own colours and always opaque; Recents and Favorites first, apart, with their first three carts and their sign; the game count in a round pill; the chosen tile's name in a pill in the theme's ink; tiles as large as the screen allows, fewest rows first. Settings → Interface → Shelves: SCROLL (default: sideways, faded edges, the carousel's spring, held-key pace and fling) or GRID (whole rows, one large cart per system, scroll bar). D-pad to the nearest tile that way, L1/R1 previous/next; touch: tap, drag (the row under the finger), fling. Opens on the current system.
- Screen Size (video_mode.rs, #132, #135): smart integer scaling crops at most 8 native pixels per edge on home consoles and 4 on handhelds. NES, SNES, Mega Drive and Master System start in Integer when the next whole scale fits or crops within that limit, else Original Ratio; chosen once per launch for the game's own picture (Mega Drive 320 or 256 × 224/240 by region, SNES 256 × 224/239 by region, never the core's reset frame). Game and system choices take precedence. Integer and Original Ratio merge in the menus while they are the same picture. Launch log line with the mode and where it came from.
- Overlays: Watomsk side overlays frame the Integer picture when it leaves room on each side and isn't cropped, else hide; overlays that no longer fit retire.
- slot. folder (SlotFolder.kt, FolderSync.kt, TaskPill.kt): launch-critical files first, a launch waits (15 s at most) only for its game's own files; artwork and saves in their own passes, checkpointed and resumed; storage errors classified (SD CARD READ-ONLY, FOLDER ACCESS DENIED, NOT ENOUGH SPACE, COPY FAILED) with the full error chain logged, a write test when choosing the folder, retries 30 s apart; the same failed copy shows its problem once until a copy goes through; a refused rename writes the file under its own name. SYNCING only for files coming in, counted, shown after 1 s of copying across passes and for at least 1.5 s; Refresh Library's folder check shows SYNCING. slot.json records the BIOS folder: restoring a slot folder opens the ROM, then the BIOS folder picker; no BIOS question on a new installation.
- Labels and setup (HomeCartLabels.kt, CartStudioCatalog.kt, RomReads.kt, RomLibrary.kt, AutoCartLabels.kt): labels from the slot. folder before any download; ROM checksums 4 at once on internal storage, 2 on an SD card; library scans read 4 headers at once on internal storage; catalogue indexes refreshed and missing labels rechecked even with an unchanged library; GB/GBC colour hacks and numbered sequels matched; own catalogue before external fallback; cached home checksums; pipelined label downloads; ten community GB/GBC labels.
- Cart Studio: shell profiles restored from disk with the incoming library keys; colours, transparency and shell edits kept across updates, refreshes and slot. folders.
- Protected state generations validated for every core (Beetle WonderSwan launches, #133).
- RetroAchievements (slot-achievements, #134): the Smart Cache quota only gates bulk preparation, never awards, presence or badges; the active game's badges first; library preparation paused during play; cache progress counts queued Android hashes; an expired account stops Smart Cache after one game.
- BIOS: RomM firmware downloads for every recognized system; Sega BIOS boot stays off; local BIOS provenance tracked, removals reconciled only after a readable folder scan, RomM copies kept.
- Controls and options: Rumble OFF/LOW/MEDIUM/HIGH/MAX with per-game preferences and short pulses latched (#131); Swap Menu A/B in Settings → Controls, on every menu outside games (#127); LCD Effect for Game Gear, Neo Geo Pocket, WonderSwan and Lynx, after Shader (#128).
- RG Rotate: long titles scroll on the closed cover.
- Graphics: static texture recovery copies packed off the render thread and verified by their logical contents; bounded wallpaper uploads; menu palette initialised on the renderer thread.
- Build: Rust and libretro core caches; tests in a job beside the APK, and a release publishes only once both have passed.
- Stable Android 3.1.0, versionCode 593. Signed ARM64 upgrade retaining existing package, signature and user data.

## v3.0.0 — 23 November 2026

- Six more emulated systems: Master System, Game Gear, Neo Geo Pocket/Color, WonderSwan/Color, Atari Lynx and Pokémon mini; refreshed cartridge shells, themes and system settings.
- RomM: Sync States with RomM for same-core automatic resume states and screenshots, following the existing save conflict and safety rules. After queued uploads complete, one success pill reports SAVE SYNCED, STATE SYNCED or SAVE + STATE SYNCED; only actual uploads count (RommSaves.kt, RommStates.kt, MainActivity.kt, TaskPill.kt).
- RomM BIOS auto-downloads restricted to GB/GBC/GBA/Lynx (BiosLibrary.kt, Romm.kt); manually imported BIOS and core boot options for other systems remain untouched.
- Settings defaults: NES Hide Side Bars and Master System Hide Left Bar OFF on new installations, with no preference override during migrations (settings.rs).
- Audio: NES FCEUmm/Nestopia filters, Mega Drive MAME/Nuked YM2612 choice for Genesis Plus GX, WonderSwan low-pass; display-aware 60 Hz options for PokeMini and WonderSwan; Beetle Lynx and Handy unchanged (settings.rs, runtime.rs, game.rs).
- Tests: audio/refresh parity, NES settings rows, default/migration persistence, RomM BIOS auto allowlist and the four sync-indicator outcomes.
- Stable Android 3.0.0, versionCode 579. Signed ARM64 upgrade retaining existing package, signature and user data.

## v2.5.1 — 20 November 2026

- ROM scan (#122): bounds raised to 10,000 carts (RomLibrary.MAX_ROMS, library.rs), 30,000 listed files and 5,000 folders; ROM index cache up to 32 MB (shelf, Cart Studio, home labels, RetroAchievements cache). A scan over the bounds adds the carts it found and keeps every earlier one (toast "ROM folder too big: … some games skipped.") instead of leaving a fresh install with an empty shelf. The old index's text is dropped before the new index is built; an OutOfMemoryError during a scan keeps the shelf.
- Android-drawn pages follow Settings > Controls (#123): Apps, slot.'s dialogs (SlotModalDialog) and the RetroAchievements account read controller keys through SlotKeys.menuCode → controls_ui::menu_key, as the shelf does. With A and B swapped, B on Apps no longer launches the selected app.

## v2.5.0 — 20 November 2026

- slot. folder (SlotFolder.kt, FolderSync.kt): Library → Choose slot. Folder (INTERNAL STORAGE, SD CARD, NONE); saves, states, labels, Studio, game settings, cheats, custom cheats, wallpapers, settings, controls, favorites, recents and Config/ travel; RomM, RetroAchievements (cache and token), trusted devices, caches and ROMs never do. First copy, A5 window (CANCEL / FOLDER ONLY / MERGE BOTH, this handheld backed up first), A6 (create slot inside), newer-format refusal, old folder offered for deletion. Copies after saves, at pause and on return; a launch waits only for its own game's files; the folder is read again when its card comes back. Conflicts: TWO SAVES at launch (THIS HANDHELD'S / THE FOLDER'S), the other kept in Conflicts/. Deletions kept in deleted.json.
- Per-handheld settings (slot-konkr-device.json, GameEmulationLocal/): Screen Size, overlays, Frame Pacing, Run-Ahead, Handheld page, Touchscreen.
- Portable game keys: system + file name (library::game_key, GameKeys.kt); favorites, recents, cores, game settings, controls, labels, shapes, saves, states and polaroids carried over from 2.4.
- Library: Choose slot. Folder, Choose ROM Folder, Choose BIOS Folder, Saves & States › (Save Folder, Save State Folder, Share Core Saves, Sync Saves with RomM), RomM Server, Refresh Library.
- RomM saves (RommSaves.kt): .srm and .rtc up after each save, newer one down before launch, ROMM SAVE window when both changed; DELETED window when another handheld deleted it; shared-core saves (mGBA / gpSP); at most 2 s wait on the server; uploads on their own queue. GB, GBC and GBA BIOS from RomM.
- Saves deleted outside slot. (RetroArch folders, slot. folder): DELETED at launch, PUT IT BACK / DELETE IT; deletion reaches slot.'s files, the RetroArch folders, the slot. folder and RomM; backup in Saves/FolderBackups.
- Custom cheats: slot/CustomCheats/<system>/<ROM name>.cht, first in Cheats as My Cheats.
- ROM card out: carts grey (C/D by the ground's brightness), insertion refused with a toast; no BIOS read without its card.
- Wallpapers: Default is a mosaic per shelf (2048x2048 4-bit masks, colours per theme); the wood becomes slot.; Wallpaper page: Shelf, Wallpaper, Blur (0–100 %), Halo (Default) or Tint (images, Random), Import, Delete, per shelf (WallpaperLook). Migration: Default Blur → Blur 30 %, Default Halo → Halo 70 %, slot. Blur → Blur 40 %, Tint Low/Medium/High → 30/50/70 %. Wallpapers prepared on a worker.
- Touch: push the middle cart up for its core picker, tap a chip; hold a cart for Cart Studio (flight to and from the page, X lifts first). Touchscreen only on touch screens.
- Task pill (slot_ui::task_pill_face, TaskPill.kt): long tasks after 1 s, before Wi-Fi / Bluetooth; SAVED TO ROMM and FOLDER UP TO DATE confirmations.
- Menus: one text size on every row; values shrink up to 10 % then scroll; short forms on narrow screens (ORIG. RATIO, INTERNAL, GPGX, FF Sound, Sync with RomM, Wi-Fi & BT, Built-in); Controls keep short labels whole; Cart Studio's edit page centred on the cart, text sized per screen; names under carts on two lines, never cut inside a word. Android windows' titles drawn by slot. (Headings.kt).
- Settings read key by key (Settings::lenient): an unknown value resets alone.
- Low battery (#87), selected title fitted to narrow screens (#119), X Logs in About with slot.'s own journal (#107), RetroAchievements GB sets on colourised DX hacks (#117).
- Performance: cold start pictures and shadows off the GL thread (KPA start 5.3 → 3.1 s), bezel fitted only in game (shelf change 46 → 5 ms), settings and selection written off the GL thread, labels drawn by the raster workers, menu paths prepared on a still shelf, Cart Studio's cart drawn on a worker.
- RomM library read page by page as it arrives (OutOfMemoryError on large libraries, #121).
- Wallpapers (mosaics and imported images): exact-coverage reductions and Mitchell enlargements (wallpaper_scale.rs); centred crop as before.
- RG Rotate: closes on the display's turn.
- Simpletex: 720p grid at non-integer scales.
- Cores: Genesis Plus GX, Gambatte, Snes9x at libretro's latest.
- Light / Original: console bars with a soft shadow; RomM game card over the whole page; Update available in a capsule; keys during a dialog's fade reach slot.

## v2.4.2 — 17 November 2026

- Save and states folders (#116): a print of what slot. last read from or wrote to the folder (`FolderSync/<core>/<file>.seen`, SHA-256, per folder) tells a file changed outside slot.
- A save changed outside slot. while slot. would resume its own state, with the folder's state unchanged, asks SAVE FOLDER: Use the folder's save (slot.'s save copied to `Saves/FolderBackups/`, its states kept by a new state generation) or Resume where you left off (the folder's save kept as `<game>.srm.folder-<date>`); B doesn't start the game. Without a print yet, the folder is compared with slot.'s copy (and the Share Core Saves journal).
- A protected auto-state (after a core switch) gives way to a folder state that differs from the one slot. last saw, whatever its date; dates only before the first print.
- A folder that still holds what slot. last synced no longer replaces slot.'s newer save (an export that failed after a Link trade or an eject); slot. sends its save back.
- The folder's save is read once with Share Core Saves, its state only when needed.

## v2.4.1 — 17 November 2026

- RetroArch states: RZIP v2 (zstd) read with zstd-jni 1.5.7-9 (arm64); written as RZIP v1 (zlib) as before.
- Saves: an unreadable save folder falls back to slot.'s own save with a toast and no copy to the folder for that session; Keep Folder Saves marks a folder save (`FolderSaves/<core>/<stem>.once`) so the next launch skips slot.'s older state.
- Touch on the shelf (runtime/touch.rs, shelf.rs Finger/Coast motion): drag, fling with friction, tap a side cart to centre it, tap or pull down the middle cart to insert; Settings → Controls → Touchscreen, on by default.
- Handwritten carts: hand.rs ported from slot. original 1.16 (No Smear, OFL 1.1, rustybuzz 0.20 for its `rand` alternates), on the bare plastic in black or white by contrast, every mould; Cart Studio's slot. label writes it as a see-through label; the cart face disk cache redraws label-less carts once.
- Shelf: no rebuild for an identical library or for the first games on an empty shelf (in place); labels redrawn one per frame once the shelf is still, menus open included; CartRender::invalidate drops faces drawn before a label or a Cart Studio change; Cart Studio shells kept over a library prepared before the save; a label pass with only retries left ends on screen.
- Folders: ROM or BIOS chosen → back to the shelf, cancelled or saves/states → back to the menu row; a deleted ROM folder (storage present) empties the shelf with ROM FOLDER NOT FOUND; no "0 cartridges ready." toast.
- Controls: GBA X / Y → L / R; the Controls page cursor counts its five rows.
- Menus: Update available right-aligned on About in the rows' ink; in-game Screen page, Light and Original: the selected row in the theme's ink on the theme's bar.
- Updates: download percentage in About, install permission asked before downloading.
- Cores' warnings and errors in the Android log (SlotCore, 8 lines per second at most).

## v2.4.0 — 15 November 2026

- Interface redesign: anthracite ground, rounded selection bar with margins, dimmed unselected rows, path line and page title, thin scroll bar, long pages that slide only near the edge; the same style on Cart Studio, Library, RomM and the Android pages (Apps, RetroAchievements, dialogs).
- Themes: Dark, OLED, Light and Original on every page (ink remapped on the GPU), shelf colours per theme (Light cream, Original pale console tints). Wallpaper None shows the theme's colour, including during insert and eject; the Theme wallpaper is removed. OLED is saved so older versions still read the settings.
- Settings: Interface (Theme, Wallpaper ›, Recents, Game Titles, Status Bar ›), Systems, Gameplay, Emulation, Controls, and Handheld on the RG Rotate. Interface → Wallpaper: Shelf (General, then each shelf with games), Wallpaper, Wallpaper Tint, Import, Delete; a wallpaper per shelf (`wallpaper_shelves`), the old Shelf mode converted on load.
- Anbernic RG Rotate: square screen held in its orientation (no upside-down start); the middle button as the slot. cap (tap, double-tap, hold 0.4 s to eject), the side button left to Android; one slot. when it is the home app. Closed cover (Hall sensor): Playing (Inserted Cart, Full Cart, Last Frame), Game Info (Off, Title, Time, All: Now Playing, title, system, time played while the game runs), Standby (Drifting Shelf from the cart in view, Last Played, Random Cart, Black, Digital Clock, Analog Clock), Dim After, Sleep After, Sleep When Closed (DevicePolicyManager.lockNow under a Swipe lock screen, NEEDS SWIPE LOCK without one). Opening returns straight to the game or the cart shown. The screen going off shut (power key, timeout) hands over to the lock screen, so the lid's keys never reach slot. without a window. Retrogame_Joypad is the built-in controller. Apps takes slot.'s orientation.
- C and Z for six-button pads (#108, Eugene Yunak): slot. buttons C (98) and Z (101), appended; Mega Drive defaults unchanged; a C / Z row with L1 / R1's choices on the other systems when a six-button pad is connected.
- MainActivity is singleTask (#109): a second launch brings back the one instance instead of opening a copy whose core stays locked.
- Menus: L1 / R1 page by six rows without wrapping (L2 / R2 in Cheats); labels at full size, long values and cheat names cut with a fade and scrolling while selected (Draw::Span), a few pixels too long shrunk instead; the in-game Screen page shows three rows.
- About: a rounded rectangle label with shadow and edge, printed at the screen's width (440-660) on narrow screens with slot.'s wordmark beside the name; rows right under it; Automatic Checks at the rows' size.
- RomM and RetroAchievements dialogs aligned with the RA page, legends fitted to narrow screens, back to the top on the first item, RA sentence on two lines. Apps: slot.'s own key repeat. Light theme: Mega Drive slot inside in the SNES greys.
- A running game keeps the screen on (FLAG_KEEP_SCREEN_ON) on every handheld.

## v2.3.0 — 13 November 2026

- RomM: START → Library → RomM (row after Choose ROM Folder) lists the carts of the player's own RomM server per system (L1/R1), A selects, Y downloads into the system's folder with its label, SELECT filters (search, region, official only, hide carts already on the shelves, RomM favorites), START shows a game's info. Sign-in with a RomM 5 pairing code or username/password, http on the LAN or https; the list is cached and refreshed in parallel; downloads join their shelf without a folder rescan.
- Game Boy Advance Video shelf behind the GBA shelf (L2/R2 tap), GBA code 'M' detected, hidden when empty; plays on mGBA (Game Boy Player off); Screen → Upscaler: Off, FSR (default), Anime4K Fast, Anime4K (OpenGL ES 3, bilinear fallback).
- Carousel: hold L2 + R2 for 1.5 s to delete the cart in hand (red ring, eject animation, ROM deleted through Android, saves and states kept). Library changes update the shelves in place.
- Motion games (#106): without TYPE_GYROSCOPE, gyro Z is worked out from the accelerometer (rate of the gravity angle in the screen plane, soft deadzone ~7°/s, clamped). Per-game Sensitivity 1-10 (0.25x to 4x, 5 = sensors as read) for WarioWare: Twisted!, Yoshi Topsy-Turvy, Koro Koro Puzzle and Kirby Tilt 'n' Tumble (MBC7): Settings → Emulation, R3/L3 or SELECT+R2/L2 with a toast.
- Picture: NES, SNES and Mega Drive in 4:3 at Original Ratio whatever the core reports; on near-square screens NES and SNES in 8:7, FCEUmm and Nestopia hiding 8 lines top and bottom (224 lines like the SNES).
- Shaders: crt-royale for NES/SNES/Mega Drive; lighter LCD Effect, Dot Matrix and CRT shaders (per-frame caches, same look); new shader order on every system.
- Fast Forward MAX (Settings → Gameplay): up to 120 frames or 11 ms per refresh.
- RetroAchievements (#105): status names what is happening (Caching games, Caching badges, Retrying, Check login, Storage error, Server error, Offline, Online); a missing badge is given up after 3 tries instead of keeping "Needs attention".
- Mega Drive: Accolade, Codemasters, Virtua Racing and Sonic & Knuckles moulds; EA's cart for every game ScreenScraper shows in it. Home labels: title key without extension, cut again when the shell changes.
- Status Bar: icons centred on the digits, even gaps, each line inked for its wallpaper (black on light ones), SleepManager moon filled when running.
- Steadier game launches: recently played games kept warm.

## v2.2.2 — 10 November 2026

- In game, Frame Blending, LCD Effect and Dither Blending are the game's own (per-game profile); Settings → Systems keeps the system's default.
- Dot Matrix Color for the Game Boy Color: Dot Matrix's dots, gaps, shadow and background, each dot in its pixel's colour. Dot Matrix gaps are anti-aliased by coverage (even at Original Ratio, unchanged at Integer).
- Simpletex's paper grain is sized to the screen, so it shows on dense screens (Retroid Pocket Classic).
- Cart Studio: SELECT cycles cartridge sizes, one step for every system, tiers by screen width; opens on the first system with carts, on its first cart.
- Home carts: original shell colours for NES and SNES carts released in other colours outside Japan (Tengen, Color Dreams, Camerica, Wisdom Tree, red Doom…).
- Refresh Library: SCANNING done/total top right without a bar, like the labels' indicator.

## v2.2.1 — 10 November 2026

- Simpletex on the GBA without its own GBA Color: Color Correction (mGBA/gpSP core option) works with it; players who used it get Color Correction ON once. "Grid V2 + GBA" unchanged. Simpletex GB/GBC/GBA share one GLSL function with Russ's settings and 2.2.0's grid.
- Refresh Library: the scan bar stays as wide as its caption, top right.

## v2.2.0 — 9 November 2026

- Native Cart Studio in slot. replaces the web Studio (WebView activity, WASM build and staging scripts removed; third_party/slot-cart-studio keeps dat.rs): X on a cart opens the editor (Label: Current, Real Label, Logo Only, slot. label, Search game…, Picture…; Background; Colour chart of real and fun shell colours; Finish: Original, Solid, Clear, Solid glitter, Clear glitter; Shape), START → Cart Studio opens the library page per system (L1/R1 system, L2/R2 letter, SELECT full grid, Y saves every edited cart, B asks before dropping edits), live label count.
- Labels from slot. for Android's own art set (art.slot-android.app, every system, rom hacks included) first, prefetched in parallel; the old art set and ScreenScraper only for carts it lacks. Harvester tools/home-art publishes the set to R2.
- Cheats: libretro-database's cheat files (CC BY-SA 4.0) built in for GB, GBC, GBA, NES, SNES and Mega Drive; Game menu → Cheats, A toggles, L1/R1 change the cheat file, kept per game in RetroArch .cht format.
- Shaders: LCD Effect (Matt Akins' Pixel Transparency and Sunlight Shimmer, with permission; Sunlight follows the accelerometer) for GB/GBC/GBA; Dot Matrix in the player's palette for GB; crt-easymode, crt-hyllian, SABR, Super Eagle and xBR-lv2 for NES/SNES/Mega Drive; Dither Blending (Sp00kyFox's GDAPT, with permission) for Mega Drive; Simpletex paper texture back.
- Status Bar: Clock & Battery and Icons TOP/BOTTOM, Wi-Fi & Bluetooth row, Apps ALL/RUNNING/OFF, Time Format; clock left, battery right; fresh installs show clock and battery at the top, nothing until the first scan.
- Screenshot hotkey (none by default): PNG in Pictures/Screenshots (#86).
- Library scan progress: bar and count on the first scan, SCANNING done/total top right on Refresh Library (#102).
- Settings → General is Interface; with the Shelf wallpaper, a Shelf row picks whose wallpaper Import and Delete act on.
- NES/Famicom, SNES and Mega Drive slot openings sized to their carts; the GBA bar on an empty shelf. Button bars and toasts fit every screen width.
- Fixed: Pokémon Gen III on mGBA no longer blocks Save & Eject after loading a state with an empty Flash; the save on disk is kept (#103). An older auto-state no longer resumes over a newer in-game save. A clear cart's lid no longer lifts with the board drawn on it. Mega Drive neutral shells take any colour. RetroAchievements sign-in fields no longer cut, B closes the keyboard first.

## v2.1.1 — 8 November 2026

- Game Boy / Game Boy Color labels: art.slot-cfw.fyi serves WebP (its index still names .png); the art proxy asks for <art>.webp first, then <art>.png, and converts to PNG for the automatic labels and Cart Studio.
- Settings → Controls: A, Up and Down can't be cleared or left keyless by a swap (slot.'s menus need them); a controller saved by 2.1.0 without one gets its own key back on load.
- Choosing a save or state folder copies slot.'s saves and RTCs, or auto-states and the manual slots mirroring the Polaroids (with their pictures), in RetroArch's layout; for files the folder holds differently the player keeps slot.'s (folder's kept as .before-transfer-<date>) or the folder's (slot.'s kept as .slot-<date>).
- Cart Studio: a fully opaque PNG picked as Custom logo is used as the Custom label.

## v2.1.0 — 6 November 2026

The repository is renamed slot-for-android: releases are tagged vX.Y.Z with slot-for-android-X.Y.Z-arm64.apk, and the updater asks slot-for-android directly (2.0 follows GitHub's redirect; 1.3 needs one manual install).

- Multiplayer over the Internet (WAN, beta) next to LAN: relay server (tools/slot-relay, one-command installer), four-digit room codes, Y Share, round-trip based input delay; Gambatte's Game Boy link stays on LAN. L1 / R1 switch LAN / WAN, shown by a house / globe slide switch.
- Settings → Controls: Port 1 / Port 2 controllers with their own bindings, player 2 on NES/SNES/Mega Drive through libretro port 2 (real, Run-Ahead and Preemptive frames); Hotkeys with SELECT, L3 or R3 as Hotkey Button, fixed fast-forward, rewind and Boktai sun; Reset to Default.
- Systems → [system] → Controls and the in-game Controls: console button layout per port, X / Y roles (GBA, GB, GBC, NES) and L1 / R1 roles (GB, GBC, NES), per system or per game.
- In-game Screen menu over the paused game with the slot rising (slot. v1.14 animations), Hotkey + Y to open and close it, live shader / color correction / palette / overlay, L1 / R1 screen size on every system; the other in-game pages are opaque. Color Correction has no default hotkey.
- Frame Blending per system: Off, Mix, Ghosting (mGBA, Gambatte and gpSP core options; slot.'s own blend for NES, SNES and Mega Drive).
- Game menu after 120 ms with a 100 ms fade; a double tap opens Save States without the menu showing first; B in Save States opened from the menu returns to it.
- Menus show six rows and scroll; settings labels give way to their values on narrow screens; Multiplayer keycaps tighten (then drop "Swap") when too wide.
- Shaders: Grid as slot. original with Pixel AA; LCD Grid V2 smear range in texels per screen pixel as upstream; AGB-001 / AGS-001 emulate upstream's 4x pass filtered to the screen.
- Settings order: General, Systems, Gameplay, Emulation, Controls, Status Bar. Systems pages titled with their system. No LABELS flash after an eject.

## v2.0.0 — 5 November 2026

Renamed slot. for Android; the installed app is called "slot.". Package name, signature, saves and settings unchanged.

- NES/Famicom, Super Nintendo and Mega Drive: scan (.nes .fc .unf .unif, .sfc .smc, .md .gen .smd .bin, ZIP), shelves, Recents/Favorites, home cart shells (Famicom, Japanese and EA Mega Drive moulds), console slot bars, ScreenScraper labels (automatic and Cart Studio), RetroAchievements (not on bsnes), RetroArch-style netplay (bsnes refused, use Snes9x).
- Cores built for arm64: FCEUmm, Nestopia, Snes9x, bsnes (0RGB1555 conversion), Genesis Plus GX, PicoDrive; default core per system.
- CRT shaders for the home consoles: zfast-crt (default), fakelottes, crt-aperture, CRT GDV Trinitron, CRT Geom Deluxe without curvature, crt-pi.
- Any screen: canvas 480 high with the panel's width (1:1 to 21:9) at native density; game laid out on the real panel off the 3:2 KONKR; bezels refitted per ratio; About sticker with slot.'s wordmark and the device name off the KONKR.
- First-install defaults per device: RESPONSIVE frame pacing except on the KONKR (panel 960x640 or model GT78-VN), Original Ratio, Watomsk overlays where the screen has room; Retroid Pocket Classic recognised by its model.
- Retroid centre key is the slot. button; SELECT+X taps it and SELECT+START saves and ejects on any handheld.
- Multiplayer screen: console-specific connectors (GB, GBC and GBA Link Cables, GBA Wireless Adapter, NES/SNES/Mega Drive controller ports 1 and 2) following the real session state.
- mGBA GBA Link with any BIOS: per-player BIOS exchange (same, built-in or file).
- mGBA Game Boy Link: direct cable between the two Game Boys (byte exchange on the master's internal-clock transfer) instead of thread lockstep; GB hooks only while two Game Boys are linked; interrupted transfers restarted on state load. Host build test in CI.
- Link desync detection every 120 frames (pair hash without the GB's screen colours) and resync from Host's pair state.
- Gambatte Link: exact two-byte TCP packet framing. Wi-Fi kept out of power save during a Link session. Live Wi-Fi interface chosen, VPN/stale IPv4 rejected.
- Share Saves renamed Share Core Saves; battery carried between mGBA and Gambatte (GB/GBC), FCEUmm and Nestopia, Snes9x and bsnes, Genesis Plus GX and PicoDrive (battery SRAM only, not EEPROM carts); mGBA/gpSP as before.
- Pixel AA in the LCD shaders (fewer taps, same picture); Simpletex LCD for GB/GBC and GBA; LCD3x default for GBA/GB/GBC; Watomsk overlays for every system.
- TWB64 028 Game.com Ver. palette, new Game Boy default on mGBA and Gambatte; SELECT+L2/R2 palettes only on Game Boy carts.
- Artwork at 3x from masters at panel density (shells, slot bars, bezels, wood wallpaper, button art); Dark, Light and Original console bars; Shelf wallpaper following the current shelf.
- Real shell colours: Classic NES Series, Famicom Mini, Donkey Kong Land, European Pokémon Pinball.
- Boktai: AUTO sun following the time of day.
- SELECT+Up/Down screen size, SELECT+Left/Right Run-Ahead; game menu Color Correction and GBC Shader rows fixed; no Color Correction row for the Game Boy.
- Save states kept in step with RetroArch both ways; Gambatte states converted between RetroArch core versions.
- Faster scan (ES-DE folders of other systems skipped) and label fetching.
- First Game Boy frame after the LCD turns on kept blank on mGBA; shelf kept drawn during a held letter jump; battery and clock 12 px from the edges on narrow screens; charging icon whenever plugged in.
- Updater accepts the slot-for-kpa and slot-for-android repositories, konkr-v and v tags, slot-for-konkr and slot-for-android APK names.

## v1.3.4 — 27 October 2026

- Analog stick: the first centred stick event reaches Android again, so its stick-to-D-pad conversion releases the direction (#68).
- Libretro sensor interface: accelerometer and gyroscope from Android, in RetroArch's Android units and rotation; MBC7 tilt axes inverted as mGBA expects (#67).
- Boktai 1/2/3: per-game Sun setting (0..8 / 0..10, one gauge bar per level; SENSOR with a light sensor), handed to mGBA through slot_mgba_set_sun so resumed games keep it; L3/R3 and SELECT+L2/R2 adjust it; starts at 0 so the game calibrates in the dark (#69).
- Sensor cartridges start on mGBA instead of gpSP; MBC7 cartridges on mGBA instead of Gambatte.
- Core options are available in retro_init: Gambatte now shows the GB/GBC boot ROM (#71). Gambatte rumble level 10.
- An empty save state is refused instead of crashing mGBA.

## v1.3.3 — 26 October 2026

- GB/GBC multiplayer over Wi-Fi (SELECT + HOME, Host/Join). mGBA: GB lockstep link, cartridge identity for GB/GBC, peer ROM .gb/.gbc, Pokémon Gold/Silver/Crystal clock kept during the link. Gambatte: Game Link (netlink) driven by HOST/JOIN, with reconnect, timeouts and a serial shift fix.
- In-app update: the Android installer starts in its own task, so "App installed" no longer gets stuck when the old slot. task is killed.

## v1.3.2 — 26 October 2026

- RetroAchievements on GBA: achievement RAM is exposed when Run-Ahead saves a state before the first frame (Super Mario Advance "Core does not expose achievement RAM").
- RetroAchievements: no "tracking interrupted" after activating a large achievement set (Pokémon Emerald); larger evaluator frame queue and logcat diagnostics.
- No "Couldn't import BIOS files" toast after a reboot with slot. as the home app; the silent startup restore retries quietly. Shorter "BIOS ready." toast.
- Controls no longer frozen for ~2 s after waking the console: Wi-Fi and Bluetooth status are read off the UI thread.

## v1.3.1 — 25 October 2026

- Fixed "Couldn't save" on Save and Eject for Pokémon Gen III games on mGBA that had not been saved in-game yet. The Flash guard now only refuses an image that would replace a complete save on disk.

## v1.3.0 — 24 October 2026

- **Gambatte** as a second core for Game Boy and Game Boy Color, picked on a drawn GB pak board; battery saves carried between mGBA and Gambatte.
- Settings → Systems: one page per system with a **Default Core** row; a cart's own core choice still wins.
- GB/GBC screen sizes on L1/R1: Integer, Original Ratio (10:9, sharp-bilinear when no shader is picked) and Stretch.
- Watomsk's Game Boy, Game Boy Pocket and Game Boy Color overlays (with permission), adapted to 3:2; a toast explains when a bezel cannot be shown.
- Live GB Palette row and button-art legends, as slot. 1.8.1.
- Visuals drawn at the KONKR's native 960x640 density; redrawn status bar icons.
- Controls: direct, unbuffered hat D-pad; quick taps kept between two core frames; NATIVE runs one core frame per swap as RetroArch; low-latency audio output and display priority for the emulator thread.
- Adaptive Link Cable input delay (mGBA Cable).
- Clearer messages and menu labels; Status Bar settings page.
- Faster launch after idling on the shelf; smooth first scroll after ejecting a game.
- New first-install defaults: Fast Forward 3x, Rewind 3x, X/Y Buttons A/B, GB Palette GBC Green, no GB/GBC bezel. Existing settings are kept.
- Removed: the original Linux Slot app, retired pacing modes and beta experiments (controlled EGL presenter, latch wait).

## v1.2.3 — 23 October 2026

- New **Native** Frame Pacing, the default: the display clocks the core as in RetroArch, with a 48 kHz windowed-sinc resampler, dynamic audio rate control and GPU hard sync. Measured on KONKR as smooth as RetroArch (2 late frames in 2 minutes) at lower latency.
- **Responsive** Frame Pacing for the lowest latency (VSync callback loop with automatic Frame Delay).
- All previous pacing modes (SYNC LAB, Standard, Display Sync and lab modes), global and per game, migrate to Native. Link keeps its own lockstep pacing.
- RetroArch-style Run-Ahead with a second instance and Preemptive Frames; Run-Ahead stays OFF by default.
- Game Boy / Game Boy Color audio played at its real 131072 Hz rate.
- Rewind speed 1x/2x/3x/5x, per ROM and core; 2x default as in original slot.
- Fast Forward can be set to Off (from original slot. 1.8.1).
- Save State Switcher asks before deleting a state (from original slot. 1.8.0).
- Durable settings, profiles, favorites and recents; battery saves written off the graphics thread with barriers before rewind, state restore, suspend, eject and Link.
- Event-driven RetroAchievements evaluation.
- Upstream mGBA MBC2 save RAM, FLASH1M bank and DMG palette fixes; gpSP serial session fix.
- Smoother game start and fewer per-frame allocations in audio and rendering.

## v1.2.2 — 20 October 2026

- **SYNC LAB** emulation pacing; new installs default to SYNC LAB with Run-Ahead OFF. Existing settings and per-game overrides remain unchanged.
- ZIP ROM loading for GBA/GB/GBC with bounded, read-only extraction, stable game identity and RetroArch saves/RetroAchievements compatibility.
- Retry logic for transient official cartridge label download failures, without overwriting user labels.
- Improved GB/GBC Cart Studio and shelf cartridge material matching, including ZIP ROMs.
- Targeted mGBA **Drill Dozer** Game Boy Player mode compatibility fix.
- SleepManager **0.7.3 Status API v1** support for the shelf indicator, read-only and queried off the graphics thread, with legacy fallback.
- Better audio startup, additional pacing/audio diagnostics and QA regression coverage; native JNI export validation in signed APK CI.
- Preserves single-real-frame SYNC LAB display cadence after an experimental double-frame recovery was rejected for its perceived control/visual regression.
- Run-Ahead audio optimization intentionally deferred to **v1.2.3**.

## v1.2.1 — 18 October 2026

- Optional saved **12-hour / 24-hour clock** setting in START → Settings → Interface, based on a contribution by [Its-TroyM](https://github.com/Its-TroyM) ([PR #2](https://github.com/Baggio94/slot-for-kpa/pull/2)).
- Improved About, Software Update and RetroAchievements spacing and alignment.
- More consistent white Wi-Fi, Bluetooth and app integration icons; transparent, automatically stacked background progress indicators.
- Automatic label scanning uses the validated v1.2.0 downloading logic, with clearer progress and diagnostics.
- All v1.2.0 features and in-place upgrade compatibility preserved.

## v1.2.0 — 18 October 2026

- Automatic official Cart Studio artwork downloads for missing cartridge labels.
- Better matching of translated, patched and regional ROMs.
- Low-priority ROM preloading to reduce launch time.
- Built-in software updater with optional automatic checks.
- Browsing, performance, navigation and stability improvements.

## v1.1.0 — 16 October 2026

- KONKR Pocket Advance-focused ARM64 port of original [slot.](https://slot-cfw.fyi/) v1.7.0.
- RetroAchievements with offline unlocks, native Cart Studio, and Android app launcher.
- Link Cable and Wireless RFU multiplayer for compatible games.
- RetroArch/Syncthing-oriented saves and save states.
- Screen customization, shaders, controller integration and performance improvements.

Older pre-release development milestones remain accessible through commit history and prior tags.

Original slot. by [Brandon Kowalski](https://github.com/BrandonKowalski/slot) and contributors. Unofficial Android port distributed under the GPL-3.0 license.
