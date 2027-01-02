# How slot. for Android is built

slot. for Android is an Android app split in two halves:

- **Kotlin (`android/`)** owns what Android owns: the activity and its lifecycle, the GL surface, the Storage Access Framework (ROM, BIOS and save folders), the network, sound output (AudioTrack), sensors, rumble and Android's own dialogs.
- **Rust (`crates/`)** owns everything else: the shelf, the carts and the menus, the libretro cores, saves and states, multiplayer and RetroAchievements.

The two talk through JNI. Kotlin declares `external fun native…` in `MainActivity` (and `SlotKeys`, `GameKeys`). Rust exports `Java_fyi_slot_konkr_<Class>_native…` from `crates/slot-android/src/runtime/bridge/`. A test (`runtime::bridge::tests`) fails when one side has a name the other lacks.

slot. for Android is a port of slot., the handheld frontend. Comments that say "original slot." or "upstream Slot v1.7" point at the behaviour of that frontend which the port keeps on purpose: timings, keycaps, menus and the link protocol. Keep that behaviour unless the comment says otherwise.

The app id is `fyi.slot.konkr`, and the Kotlin package keeps that name. Changing it would make a different app, without the player's settings and saves.

## One frame

Android's `Choreographer` calls `nativeDrawFrame` (`runtime/bridge/frame.rs`) once per vsync. The engine then works in this order:

1. **Inputs.** It takes the queued inputs: keys, controllers, touch and Android's answers. `Engine::handle` (`runtime.rs`) sends keys to `Engine::key` (`runtime/keys.rs`) and everything else to the `on_*` methods (`runtime/events.rs`).
2. **Game.** If a game is in play, it runs the core for the frame (`GameSession::advance`, `game.rs`), with Run-Ahead, Preemptive Frames or rollback when they are on.
3. **Shelf.** It moves the shelf and its animations, then makes ready the faces that will show (`runtime/carousel.rs`, `prepare_visible`).
4. **Drawing.** It builds a list of draw commands (`slot_gfx::Draw`) and hands it to the compositor (`slot_gfx::Compositor`).

`Engine::draw` (`runtime.rs`) is that frame, step by step. Its larger steps live in `runtime/frame_steps.rs`. Sound goes the other way: the core's samples queue in Rust, and Kotlin's audio worker reads them (`MainAudio.kt`, `runtime/bridge/audio.rs`).

## Crates

| Crate | What it is |
|---|---|
| `slot-android` | The app's native library: the engine, the game session, the bridge, the library, settings, multiplayer. |
| `slot-ui` | Drawing on the CPU: cart faces, labels, the shelf, menus, fonts, stickers. |
| `slot-gfx` | Drawing on the GPU: the GL ES compositor, shaders, LCD and CRT effects, upscalers. |
| `slot-retro` | The libretro host: loading a core, frames, audio, input, options, link and sensors. |
| `slot-store` | Shared data: platforms, carts, cores, the slot. state, ini files. |
| `slot-achievements` | RetroAchievements: evaluation, storage and HTTPS, each on its own worker. |
| `slot-power` | The battery as Android reports it. |

## `crates/slot-android/src`

| Where | What |
|---|---|
| `runtime.rs` | `Engine`: its state, the `Input` and `ShelfOverlay` enums, `handle` and `draw`. |
| `runtime/startup.rs` | `Engine::new`: the first frame's textures, the start pictures made off the GL thread. |
| `runtime/bridge/` | The JNI entry points, one file per subject. |
| `runtime/keys.rs`, `events.rs`, `hotkeys.rs` | What a key or an Android event does, where it happens. |
| `runtime/carousel.rs`, `carousel_delete.rs`, `touch.rs`, `label_scene.rs` | The carts on the carousel. |
| `runtime/shelves_grid.rs`, `library_ui.rs`, `collection_*.rs`, `organizer_ui.rs` | The Shelves page, collections, the organizer, library updates. |
| `runtime/menu_pages.rs`, `menu_draw.rs`, `menu_look.rs`, `controls_ui.rs` | The settings pages: their rows, values and drawing. |
| `runtime/game_options.rs`, `launch.rs`, `states_ui.rs`, `lid.rs` | A game from the engine's side: picture, options, start, Save States, RG Rotate's lid. |
| `runtime/link_menu.rs`, `cart_share.rs`, `romm.rs`, `ra_popup.rs`, `cart_studio.rs` | Multiplayer, Cart Share, RomM, RetroAchievements pop-ups, Cart Studio. |
| `game.rs`, `game/` | `GameSession`: one game's core. Opening it, two players, Run-Ahead and rewind, options, saves. |
| `link/` | Two players: the cable over Wi-Fi or the Internet, netplay, rollback, the Multiplayer menu (`link/menu.rs`). |
| `settings.rs`, `settings/` | `Settings` (one JSON file), its looks (`looks.rs`), what stays on the handheld (`device.rs`). |
| `controls.rs` | Controller layouts, hotkeys, ports. |
| `library.rs`, `organizer.rs`, `favorites.rs`, `recents.rs` | The library Android scanned and how it is shelved. |
| `video_mode.rs`, `custom_shader.rs`, `custom_overlay.rs`, `square_games.rs` | Screen sizes, the player's shaders and overlays. |
| `cart_render.rs`, `cart_disk_cache.rs` | Cart faces made on worker threads, cached on disk. |

## `android/app/src/main/java/fyi/slot/konkr`

`MainActivity.kt` keeps the lifecycle, `onCreate`, the input callbacks and the UI pulse. Each subject has its own file, as extension functions of `MainActivity`:

- `MainLibrary`, `MainRomm`, `MainSaves`, `MainGameLaunch`;
- `MainAudio`, `MainSensors`, `ScreenSide` (which way up, on a phone), `MainLabels`, `MainFiles`;
- `MainRetroAchievements`, `MainLinkNetwork`, `MainInput`, `MainDisplay`;
- `MainCollections`, `MainStatus`, `MainSplash`, `MainUpdates`.

The other classes are named after what they do, for example `RomLibrary`, `SlotFolder`, `FolderSync`, `Romm`, `AutoCartLabels`, `HomeCartLabels` and `SlotUpdater`.

## Labels

Every label comes from slot. for Android's own art set (`art.slot-android.app`):

- Game Boy, Game Boy Color and Game Boy Advance labels: `AutoCartLabels.kt`.
- Home consoles: `HomeCartLabels.kt`, plus ScreenScraper with the player's account.
- The strip or logo of a Rumble cart's label: `StripLabels.kt`, drawn by `slot-ui/src/special.rs`.

`tools/home-art` builds the set from ScreenScraper, the manual labels and the hack labels, and the `home-art` workflow publishes it.

## Themes

Dark, OLED, Light and Original are files in `crates/slot-ui/themes/`, which `slot_ui::themes` reads. The setting `Appearance` keeps a theme's file name. [THEMES.md](THEMES.md) explains how to write a theme.

## Files on the handheld

Settings and lists keep their historical names, for example `slot-konkr-settings.json`, `konkr-favorites.json` and `konkr-recents.json`. Renaming them would lose the player's data. The slot. folder (`SlotFolder.kt`, `FolderSync.kt`) copies what may travel to another handheld. What belongs to one handheld only stays out of it (`settings/device.rs`).

## Cores

`cores/` holds the patches applied to each libretro core, and `scripts/build-*-android.sh` builds them. The cores are built in CI, not committed. PokeDaisy's source comes from a draft release of this repository.
