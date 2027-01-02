use std::collections::HashMap;
use std::path::Path;

use crate::Platform;

pub const SELECTED_CORE_FILE: &str = "Config/selected_core.ini";
pub const DEFAULT_CORE_FILE: &str = "Config/default_core.ini";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Core {
    #[default]
    Mgba,
    Gpsp,
    Gambatte,
    Fceumm,
    Nestopia,
    Snes9x,
    Bsnes,
    GenesisPlusGx,
    Picodrive,
    // The 3.0 systems' cores, named on their boards.
    Neopop,
    Race,
    Gearsystem,
    Handy,
    BeetleLynx,
    BeetleCygne,
    PokeMini,
    /// PokeDaisy (mGBA with a companion), a third chip on the GB, GBC and
    /// GBA boards of the Pokemon games only (see `pokedaisy::plays`).
    PokeDaisy,
    /// fake-08, PICO-8's player (jtothebell/fake-08, MIT).
    Fake08,
    /// PICO-8's second socket: the player's own PICO-8 (the Raspberry Pi
    /// build in the BIOS folder) run by slot.'s own core, with Splore.
    Pico8,
    /// FinalBurn Neo without its home consoles: the arcade boards' and the
    /// Neo Geo's .zip sets.
    FbNeo,
    /// Geolith (BSD-3): the .neo files.
    Geolith,
    /// Beetle PCE FAST (Mednafen's pce_fast): PC Engine, TurboGrafx-16.
    BeetlePceFast,
    /// Beetle PCE (Mednafen's pce): the SuperGrafx too.
    BeetlePce,
    /// An Android game's own app (3.5.0): not a libretro core, never
    /// loaded; it only names the Android shelf's board.
    Android,
    /// Mupen64Plus-Next (GPLv2): the Nintendo 64, GLideN64 drawing on
    /// slot.'s OpenGL ES.
    Mupen64PlusNext,
    /// ParaLLEl N64 (GPLv2): the N64's second chip, on its OpenGL renderers.
    ParallelN64,
    /// Joey64's core (GPLv2+, a Mupen64Plus-Next made for Android
    /// handhelds): the N64's third chip.
    Joey64,
}

impl Core {
    pub const ALL: [Core; 27] = [
        Core::Mgba, Core::Gpsp, Core::Gambatte,
        Core::Fceumm, Core::Nestopia, Core::Snes9x, Core::Bsnes,
        Core::GenesisPlusGx, Core::Picodrive,
        Core::Neopop, Core::Race, Core::Gearsystem, Core::Handy, Core::BeetleLynx,
        Core::BeetleCygne, Core::PokeMini, Core::PokeDaisy, Core::Fake08, Core::Pico8,
        Core::FbNeo, Core::Geolith, Core::BeetlePceFast, Core::BeetlePce,
        Core::Android, Core::Mupen64PlusNext, Core::ParallelN64, Core::Joey64,
    ];

    /// libretro's own core name: lib{as_str}_libretro.so, and the key
    /// written to the ini files.
    pub fn as_str(&self) -> &'static str {
        match self {
            Core::Mgba => "mgba",
            Core::Gpsp => "gpsp",
            Core::Gambatte => "gambatte",
            Core::Fceumm => "fceumm",
            Core::Nestopia => "nestopia",
            Core::Snes9x => "snes9x",
            Core::Bsnes => "bsnes",
            Core::GenesisPlusGx => "genesis_plus_gx",
            Core::Picodrive => "picodrive",
            Core::Neopop => "mednafen_ngp",
            Core::Race => "race",
            Core::Gearsystem => "gearsystem",
            Core::Handy => "handy",
            Core::BeetleLynx => "mednafen_lynx",
            Core::BeetleCygne => "mednafen_wswan",
            Core::PokeMini => "pokemini",
            Core::PokeDaisy => "pokedaisy",
            Core::Fake08 => "fake08",
            Core::Pico8 => "pico8",
            Core::FbNeo => "fbneo",
            Core::Geolith => "geolith",
            Core::BeetlePceFast => "mednafen_pce_fast",
            Core::BeetlePce => "mednafen_pce",
            Core::Android => "android",
            Core::Mupen64PlusNext => "mupen64plus_next",
            Core::ParallelN64 => "parallel_n64",
            Core::Joey64 => "joey64",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    /// A home console core that plays Multiplayer like RetroArch netplay:
    /// one console on both devices, the second player on port 2. bsnes keeps
    /// its own save file and cannot hand a session to another device.
    pub fn netplay(self) -> bool {
        matches!(self, Core::Fceumm | Core::Nestopia | Core::Snes9x
            | Core::GenesisPlusGx | Core::Picodrive
            // 3.2.2: the Neo Geo's FinalBurn Neo (made for netplay) and the
            // PC Engine's two Beetle cores. 3.2.3: Geolith, whose libretro
            // core plays RetroArch's netplay too (docs.libretro.com).
            | Core::FbNeo | Core::Geolith | Core::BeetlePceFast | Core::BeetlePce
            // 3.5.0: the N64 on Mupen64Plus-Next (as NX Redux), lockstep, and
            // on Joey64, the same core changed for handhelds.
            | Core::Mupen64PlusNext | Core::Joey64)
    }

    /// The name RetroArch gives the core, also its save folder name.
    pub fn text(self) -> &'static str {
        match self {
            Core::Mgba => "mGBA",
            Core::Gpsp => "gpSP",
            Core::Gambatte => "Gambatte",
            Core::Fceumm => "FCEUmm",
            Core::Nestopia => "Nestopia",
            Core::Snes9x => "Snes9x",
            Core::Bsnes => "bsnes",
            Core::GenesisPlusGx => "Genesis Plus GX",
            Core::Picodrive => "PicoDrive",
            Core::Neopop => "Beetle NeoPop",
            Core::Race => "RACE",
            Core::Gearsystem => "Gearsystem",
            Core::Handy => "Handy",
            Core::BeetleLynx => "Beetle Lynx",
            Core::BeetleCygne => "Beetle WonderSwan",
            Core::PokeMini => "PokeMini",
            Core::PokeDaisy => "PokeDaisy",
            Core::Fake08 => "fake-08",
            Core::Pico8 => "PICO-8",
            Core::FbNeo => "FinalBurn Neo",
            Core::Geolith => "Geolith",
            Core::BeetlePceFast => "Beetle PCE Fast",
            Core::BeetlePce => "Beetle PCE",
            Core::Android => "Android",
            Core::Mupen64PlusNext => "Mupen64Plus-Next",
            Core::ParallelN64 => "ParaLLEl N64",
            Core::Joey64 => "Joey64",
        }
    }

    /// The name printed on the board's chip: FinalBurn Neo's short one, as
    /// the Neo Geo board showed it (Siham 2026-11-27).
    pub fn chip_text(self) -> &'static str {
        match self {
            Core::FbNeo => "FBNeo",
            other => other.text(),
        }
    }

    pub fn parse(s: &str) -> Option<Core> {
        let s = s.trim();
        Core::ALL.into_iter().find(|core| s.eq_ignore_ascii_case(core.as_str()))
    }

    pub fn runs(self, platform: Platform) -> bool {
        self == Core::primary_for(platform) || self == Core::alternate_for(platform)
            || (self == Core::PokeDaisy && Core::pokedaisy_system(platform))
            || Core::third_for(platform) == Some(self)
    }

    /// A system's third chip, for all its games: Joey64's on the N64.
    pub fn third_for(platform: Platform) -> Option<Core> {
        (platform == Platform::N64).then_some(Core::Joey64)
    }

    /// Cores whose states leave the cartridge's battery out: Multiplayer
    /// sends it beside them. Checked on every netplay core by loading a
    /// state over another battery (2026-12-24): Genesis Plus GX, PicoDrive
    /// and Mupen64Plus-Next (its Controller Paks too), so Joey64 as well.
    pub fn battery_outside_state(self) -> bool {
        matches!(self, Core::GenesisPlusGx | Core::Picodrive | Core::Mupen64PlusNext | Core::Joey64)
    }

    /// One of the N64's cores: they read the same pad (the D-pad moves the
    /// stick, R2 the C buttons) and draw on slot.'s OpenGL ES.
    pub fn n64(self) -> bool {
        matches!(self, Core::Mupen64PlusNext | Core::ParallelN64 | Core::Joey64)
    }

    /// The systems whose Pokemon games PokeDaisy plays: GB, GBC and GBA.
    pub fn pokedaisy_system(platform: Platform) -> bool {
        matches!(platform, Platform::Gb | Platform::Gbc | Platform::Gba)
    }

    /// A core a whole system can run on by default. PokeDaisy is chosen
    /// cart by cart, for the games it knows, never for a system.
    pub fn system_wide(self) -> bool {
        self != Core::PokeDaisy
    }

    /// The first socket on the board, and the system's default core.
    pub fn primary_for(platform: Platform) -> Core {
        platform.system().cores[0]
    }

    /// The second socket on the board: gpSP for GBA, Gambatte for GB/GBC,
    /// Nestopia for NES, bsnes for SNES, PicoDrive for Mega Drive.
    pub fn alternate_for(platform: Platform) -> Core {
        platform.system().cores[1]
    }

    /// Which of the board's sockets this core sits in: PokeDaisy has the
    /// third, on the Pokemon games' boards.
    pub fn socket(self) -> usize {
        match self {
            Core::Mgba | Core::Fceumm | Core::Snes9x | Core::GenesisPlusGx
            | Core::Neopop | Core::Handy | Core::BeetleCygne | Core::PokeMini | Core::Fake08
            | Core::FbNeo | Core::BeetlePceFast | Core::Android | Core::Mupen64PlusNext => 0,
            Core::Gpsp | Core::Gambatte | Core::Nestopia | Core::Bsnes | Core::Picodrive
            | Core::Race | Core::Gearsystem | Core::BeetleLynx | Core::Pico8
            | Core::Geolith | Core::BeetlePce | Core::ParallelN64 => 1,
            Core::PokeDaisy | Core::Joey64 => 2,
        }
    }

    pub fn default_for(platform: Platform) -> Core {
        Core::primary_for(platform)
    }

    /// The core a cart's file imposes, whatever was picked: a Neo Geo
    /// .zip set is FinalBurn Neo's and a .neo file Geolith's (neither plays
    /// the other's), a SuperGrafx .sgx Beetle PCE's (Beetle PCE FAST has
    /// no SuperGrafx), a 64DD .ndd disk ParaLLEl N64's. `ext` is the cart's
    /// extension, any case.
    pub fn imposed_by(platform: Platform, ext: &str) -> Option<Core> {
        let ext = ext.to_ascii_lowercase();
        match (platform, ext.as_str()) {
            (Platform::NeoGeo, "zip") => Some(Core::FbNeo),
            (Platform::NeoGeo, "neo") => Some(Core::Geolith),
            (Platform::Pce, "sgx") => Some(Core::BeetlePce),
            // A 64DD disk alone: only ParaLLEl N64 boots the drive without a cart.
            (Platform::N64, "ndd") => Some(Core::ParallelN64),
            _ => None,
        }
    }
}

pub fn read_selected_cores(root: &Path) -> HashMap<String, Core> {
    crate::ini::read(root, SELECTED_CORE_FILE)
        .into_iter()
        .filter_map(|(stem, name)| Core::parse(&name).map(|core| (stem, core)))
        .collect()
}

pub fn core_for(root: &Path, stem: &str) -> Core {
    crate::ini::value(root, SELECTED_CORE_FILE, stem)
        .as_deref()
        .and_then(Core::parse)
        .unwrap_or_default()
}

pub fn core_for_platform(root: &Path, stem: &str, platform: Platform) -> Core {
    crate::ini::value(root, SELECTED_CORE_FILE, stem)
        .as_deref()
        .and_then(Core::parse)
        .filter(|core| core.runs(platform))
        .unwrap_or_else(|| default_core(root, platform))
}

/// The system's key in default_core.ini: its folder name in lower case.
fn default_key(platform: Platform) -> String {
    platform.dir_name().to_ascii_lowercase()
}

/// The core a system's carts run on unless a cart was given the other one.
pub fn default_core(root: &Path, platform: Platform) -> Core {
    crate::ini::value(root, DEFAULT_CORE_FILE, &default_key(platform))
        .as_deref()
        .and_then(Core::parse)
        .filter(|core| core.runs(platform) && core.system_wide())
        .unwrap_or_else(|| Core::default_for(platform))
}

/// `chosen` tells a cart whose mGBA line may be the player's own choice.
pub fn write_default_core(root: &Path, platform: Platform, core: Core,
                          chosen: impl Fn(&str) -> bool) -> std::io::Result<()> {
    // Before default cores existed every confirmed pick was written down,
    // mGBA included. Those mGBA lines only meant "the default": drop them
    // once so those carts follow the new default too.
    if !root.join(DEFAULT_CORE_FILE).exists() {
        for (stem, _) in read_selected_cores(root)
            .into_iter()
            .filter(|(stem, core)| *core == Core::Mgba && !chosen(stem))
        {
            crate::ini::write_entry(root, SELECTED_CORE_FILE, &stem, None)?;
        }
    }
    crate::ini::write(root, DEFAULT_CORE_FILE, &default_key(platform), core.as_str())
}

/// What a system's Pokemon games start on, those without a pick of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PokemonCore {
    /// Default Core on Auto, or never touched: PokeDaisy.
    PokeDaisy,
    /// gpSP or Gambatte chosen before 3.5.0, when a Pokemon game started on
    /// PokeDaisy all the same: PokeDaisy for those already played on it, so
    /// nobody's save seems lost, the system's core for the others.
    PokeDaisyIfPlayed,
    /// The core chosen is for every game.
    Default,
}

/// Beside the system's core in default_core.ini: `gba_pokemon = default`
/// once that core is for the Pokemon games too. An older slot. reads the
/// system's core alone, as before.
fn pokemon_key(platform: Platform) -> String {
    format!("{}_pokemon", default_key(platform))
}
const LIKE_THE_OTHERS: &str = "default";

pub fn pokemon_core(root: &Path, platform: Platform) -> PokemonCore {
    let follows = crate::ini::value(root, DEFAULT_CORE_FILE, &pokemon_key(platform))
        .is_some_and(|value| value.eq_ignore_ascii_case(LIKE_THE_OTHERS));
    if follows || !Core::pokedaisy_system(platform) { PokemonCore::Default }
    else if default_core(root, platform) == Core::default_for(platform) { PokemonCore::PokeDaisy }
    else { PokemonCore::PokeDaisyIfPlayed }
}

/// The Default Core row's value: None is Auto (PokeDaisy for the Pokemon
/// games, the system's first core for the others), on the systems that have it.
pub fn default_choice(root: &Path, platform: Platform) -> Option<Core> {
    (pokemon_core(root, platform) != PokemonCore::PokeDaisy).then(|| default_core(root, platform))
}

pub fn write_default_choice(root: &Path, platform: Platform, choice: Option<Core>,
                            chosen: impl Fn(&str) -> bool) -> std::io::Result<()> {
    write_default_core(root, platform, choice.unwrap_or(Core::default_for(platform)), chosen)?;
    if !Core::pokedaisy_system(platform) { return Ok(()); }
    crate::ini::write_entry(root, DEFAULT_CORE_FILE, &pokemon_key(platform), choice.map(|_| LIKE_THE_OTHERS))
}

/// A cart's pick from the board: only a core other than the system's
/// default is written down, so the cart keeps following the default.
pub fn choose_core(root: &Path, stem: &str, platform: Platform, core: Core) -> std::io::Result<()> {
    let value = (core != default_core(root, platform)).then(|| core.as_str());
    crate::ini::write_entry(root, SELECTED_CORE_FILE, stem, value)
}

pub fn write_selected_core(root: &Path, stem: &str, core: Core) -> std::io::Result<()> {
    crate::ini::write(root, SELECTED_CORE_FILE, stem, core.as_str())
}
