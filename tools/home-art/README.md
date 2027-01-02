# Cart art

slot. for Android's own cart label set, for every system it plays: Game Boy, Game Boy Color,
Game Boy Advance, NES, Super Nintendo and Mega Drive, and from 3.0 Neo Geo Pocket (Color),
WonderSwan (Color), Game Gear, Master System, Lynx and Pokémon mini (`--platform 3.0`), and
from 3.2 PC Engine HuCards (with the SuperGrafx's) and Neo Geo AES (`--platform 3.2`). Neo Geo
games are indexed by set name (`mslug` for `mslug.zip` or `mslug.neo`), not by CRC32. It is built ahead of time from
ScreenScraper, the way slot.'s art set (art.slot-cfw.fyi) is, and published to an R2 bucket.

- `harvest.py` asks ScreenScraper about every dump in libretro's No-Intro and rom hack dats,
  keeps the label scans and front renders the app can pick (pixel for pixel) and one clear logo,
  and writes one index per platform (`GB.json` ... `POKEMINI.json`), mapping CRC32 to
  `[type, region, file]`. Files live under
  `files/`, named by SHA-1, so revisions of one game share them. It paces itself to the account's
  quota and resumes where it stopped.
  A dump ScreenScraper has no label for wears the label of the game it comes from: a revision,
  beta, proto, demo or alternate dump that of the same game in the same region, a rom hack that
  of the dump its dat names (`.state/<PLATFORM>.derived.json` lists them; they are asked again
  like any dump without a label).
- `test_harvest.py` proves that the app's `HomeCartLabels.pick` answers the same over the stored
  set as over ScreenScraper's full list, so the shelf shows exactly the labels it shows today.
- `preview.py` writes a contact sheet, `preview.html`, of a set.

```sh
SS_DEVID=... SS_DEVPASSWORD=... SS_SSID=... SS_SSPASSWORD=... \
    tools/home-art/harvest.py --platform SNES --out ../slot-art --limit 40
python3 -m unittest tools/home-art/test_harvest.py
```

The **Cart art** workflow runs it once a week with the repository's ScreenScraper secrets,
starting from the published indexes, asks again about a dump without a label a month after the
last answer (`--retry-after 30`), and publishes new files and indexes to the R2 bucket
(`R2_ACCOUNT_ID`, `R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY`, `R2_BUCKET`). Manual non-publishing runs are kept as artifacts.

Images come from [ScreenScraper](https://www.screenscraper.fr/) (CC BY-NC-SA 4.0); game names
and CRCs from [libretro-database](https://github.com/libretro/libretro-database) (CC BY-SA 4.0).
A published set carries both attributions.

## The arcade's marquees

An arcade game is indexed by set name, an original only: a clone wears its original's marquee.
Its label is the cabinet's sign (`marquee`). Where ScreenScraper only has its generic
`screenmarquee` (the name on a blue background, a maker's or an emulator's logo beside it), the
image is changed: cut on the game's name (`harvest.sign_only`), as the app does for one it asks
ScreenScraper for itself. The first set came from a trial run through `arcade_signs.py` (the
workflow's `arcade_trial`), with each game's logo for Cart Studio's Logo Only.

## Labels added by hand

`import_manual.py` adds the labels of `manual-labels/manifest.json` after every harvest. An entry
with `"type": "support-strip"` is the strip label of a cart with a motor (Pokémon Pinball): it is
kept beside the dump's square `support-texture`, and slot. shows the one its cart's shape wants.

## ROM hacks and cleaned labels

- `import_hacks.py` adds the labels listed in `hack-labels/manifest.json`, each source with its
  permission and credits:
  [Ddaretrogamer's ROM-Hack-Labels](https://github.com/Ddaretrogamer/ROM-Hack-Labels) (art by
  Ddaretrogamer, Oom, yosoo5000, Jaizu, PacoScarso, PurrfectDoodle, Phantonomy, Replay Modding
  and BearlyApple), [krizdingus' Game Boy labels](https://github.com/krizdingus/gameboy-cartridge-labels)
  (CC BY-NC 4.0, kept whole with their Reproduction marking) and labels made for slot. by
  Baggio94 (`hack-labels/own`). A hack has no fixed CRC32, so these are found by name:
  `HACKS.json` maps a key such as `radical red` to its labels, `HACKS.names.json` to its title,
  `HACKS.platforms.json` to its system, `HACKS.about.json` holds the credits. The app looks
  there when a cart's CRC32 is in no index, with `import_hacks.key_of` as the rule.
  Every label, and the alternative labels of official games, also joins GB/GBC/GBA.json under
  a reserved eight-digit key no dump has (listed in `HACKS.extra.json`), so Cart Studio's
  Search finds it by name.
- `fix_labels.py` swaps published labels for cleaned copies kept in `label-fixes/` (a scan that
  kept the white paper around its corners, cleared with `label-fixes/clear_border.py`).
- `import_oldset.py` adds the Game Boy, Game Boy Color and Game Boy Advance labels of slot.
  original's art set (art.slot-cfw.fyi, by Brandon Kowalski, with his permission) wherever the
  set has no label: a dump that only had a logo, a CRC32 in no dat, a hack kept by name. A
  scan, a contributed label or a hack label is never replaced. What it imported is kept in
  `.state/OLDSET.json` and put back each run without asking the old set again.

All three run on every publishing run and on a push to main that changes them.
