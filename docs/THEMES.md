# Themes

A theme is a file. The themes slot. ships are in `crates/slot-ui/themes/`, and players can add their own in their slot. folder (see below). To add a theme you add a file and change no code.

The four themes slot. ships are good models:

- `dark.toml` and `oled.toml` keep the pages' own art.
- `light.toml` gives the pages one set of colours.
- `original.toml` gives each console its own colours.

[`docs/themes/example.toml`](themes/example.toml) is a complete theme with a comment on every line.

## Making one

1. Copy `docs/themes/example.toml` to `crates/slot-ui/themes/<id>.toml`. The `<id>` is what the settings keep: lower case, with no spaces. Never rename it once players use it.
2. Change its colours.
3. Check it:

   ```sh
   cargo run -p slot-ui --example check_theme -- crates/slot-ui/themes/<id>.toml
   cargo test -p slot-ui themes
   ```

   The checker names everything the theme lacks or gets wrong, for example `shelves.PCE is missing` or `consoles.lynx.pill: "#12345" is not a colour such as "#1c1c20"`.
4. Build the app. Your theme appears in the Settings ring, in its `order`.

## A player's own themes

Players don't need to build the app. They put a theme file in the `Themes` folder of their slot. folder, and it reaches the handheld with the rest of the folder:

- The theme appears in Settings > Interface > Theme, among the others, in its `order`.
- A file that isn't complete, that takes a built-in theme's file name (`dark.toml`, say), or another theme's name, is left out, and slot. says why.
- Changing the file and copying the folder again redraws the theme.

The slot. folder writes a `README.txt` in `Themes` that points to this guide.

## A theme must be complete

A theme that leaves a system out is refused, so no shelf or console ever falls back to another theme's colours:

- **Shelves.** Every theme lists all 21 shelves, each with its Default wallpaper colours. The shelves are:
  - the systems: `GBA`, `GB`, `GBC`, `NES`, `SNES`, `MD`, `SMS`, `GG`, `NGP`, `WS`, `LYNX`, `POKEMINI`, `PICO8`, `NEOGEO`, `PCE`, `ANDROID`, `32X`, `N64`, `ARCADE`;
  - and `Recents`, `Favorites` and `GBAV`.
- **Consoles.** A theme with `pages = "console"` lists all 20 consoles that have a bar, each with its page colours. The consoles are `famicom`, `nes`, `super_nintendo`, `mega_drive`, `game_boy`, `game_boy_color`, `game_boy_advance`, `neo_geo_pocket`, `wonderswan`, `wonderswan_color`, `game_gear`, `master_system`, `lynx`, `pokemon_mini`, `pico8`, `neo_geo`, `pc_engine`, `android`, `n64` and `arcade` (a 32X game takes the Mega Drive's; a theme without `arcade` gives it the Neo Geo's).

When slot. gains a system, its shelf or console is added to these lists (`MOSAIC_KEYS` in `slot-ui/src/mosaic.rs`, `CONSOLES` in `slot-ui/src/themes.rs`). Every theme file then gets its line, or the tests fail.

## The keys

Colours are written `"#rrggbb"`.

| Key | What it does |
|---|---|
| `name` | What Settings shows. Each theme needs its own name. |
| `order` | Where the theme comes in the Settings ring, the lowest first. Each theme needs its own order. |
| `black` | `true` puts black grounds under the pages and the shelf, for OLED screens. It defaults to `false`. |
| `light` | `true` writes dark words on slot.'s own bar, the clock and the status icons, for a light theme. It defaults to `false`. |
| `bars` | Which drawings of the console bars show: `"console"` (each bar in its own plastic), `"dark"` or `"light"`. |
| `pages` | What colours the pages take: `"art"` (the pages' own dark art), `"colours"` (the `colours` table) or `"console"` (the `consoles` table, for the console whose bar is on screen). |
| `colours` | With `pages = "colours"`: `ground`, `pill`, `ink` and `shelf` (see below). |
| `consoles.<console>` | With `pages = "console"`: the same four colours for that console. |
| `shelves.<shelf>` | The shelf's Default wallpaper. `ground` is the drawing's ground and `line` is its lines. |

The page colours are:

- `ground`: the pages' ground.
- `pill`: the rounded bar under the chosen row.
- `ink`: the words. Leave it out to keep white words, which suits a dark `ground`.
- `shelf`: the shelf's ground when the wallpaper is None.

## How the settings keep a theme

The settings file keeps the theme's file name. Versions before 3.4 know only `dark`, `light` and `original` (and OLED through a key of its own), and the oldest of them reset every setting on a value they don't know. So any other theme is saved as `dark`, with its own name in a separate `theme` key, which those versions ignore. A theme this version does not have reads as Dark.

## What a theme doesn't change yet

These come from drawings rather than from colours:

- the console bars themselves (`assets/slot_*.png`, `assets/home/slot_*.png`);
- the carts;
- the Default wallpapers' drawings (`assets/wallpapers/*.png`).

A theme chooses among the bar drawings (`bars`) and colours the wallpaper drawings (`shelves`), but it can't bring new drawings.
