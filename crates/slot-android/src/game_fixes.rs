//! The games slot. plays with a known fix, set up before they start
//! (Siham 2026-12-26: "transparent", on by default): the arcade and console
//! slowdowns a faster CPU removes, as players with overclocked consoles
//! measured, and the games one core plays wrong. A game's Overclock, in its
//! Emulation page, starts at its list's speed (OFF off the lists).
use std::io::Read;
use std::path::Path;

use slot_store::{Core, Platform};

mod lists;

/// A game's faster CPU: which list it is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speed {
    #[default]
    None,
    /// The SNES's CPU: MiSTer's SNES Turbo tests, rank A.
    SnesCpu,
    /// A Super FX game's chip.
    SuperFx,
    /// The Mega Drive's 68000 at about 12 MHz (Game Pilgrimage's list).
    MdCpu,
    /// At about 10 MHz: the faster one runs the game too fast.
    MdCpuLight,
    /// A Neo Geo's 68000 at 24 MHz: the Metal Slug games (MiSTer's tests,
    /// FinalBurn Neo's "fix native slowdowns").
    NeoGeoCpu,
    /// An N64 game whose frame rate rises with a faster CPU: OFF until the
    /// player turns it on (the handheld must have the power), its row
    /// says it may help.
    N64Cpu,
}

impl Speed {
    /// The game's list, from its dump or its set.
    pub fn of(platform: Platform, rom: &Path, stem: &str) -> Self {
        match platform {
            Platform::Snes => match snes_crc(rom) {
                Some(crc) if listed(lists::SNES_CPU, crc) => Self::SnesCpu,
                Some(crc) if listed(lists::SNES_SUPERFX, crc) => Self::SuperFx,
                _ => Self::None,
            },
            Platform::Md => match file_crc(rom) {
                Some(crc) if listed(lists::MD_CPU, crc) => Self::MdCpu,
                Some(crc) if listed(lists::MD_CPU_LIGHT, crc) => Self::MdCpuLight,
                _ => Self::None,
            },
            Platform::NeoGeo if neo_game(rom, stem).is_some_and(|game| game.metal_slug) => Self::NeoGeoCpu,
            Platform::N64 if n64_code(rom).is_some_and(|code| lists::N64_CPU.binary_search(&code.as_str()).is_ok()) =>
                Self::N64Cpu,
            _ => Self::None,
        }
    }

    /// The game's Overclock until the player changes it: the list's
    /// speed, the console's own (100) off the lists.
    pub fn percent(self) -> u8 {
        match self {
            Self::None | Self::N64Cpu => 100,
            Self::MdCpuLight => 125,
            Self::SnesCpu | Self::MdCpu => 150,
            Self::SuperFx | Self::NeoGeoCpu => 200,
        }
    }
}

/// A game's Overclock steps, in percent of the console's CPU; none for a
/// system without it. Geolith has a single faster clock (24 MHz), and the
/// Neo Geo's two cores run alike.
pub fn steps(platform: Platform) -> &'static [u8] {
    match platform {
        Platform::Snes | Platform::Md => &[100, 125, 150, 200],
        // FCEUmm, the PC Engine's two and the N64's recompiler double.
        Platform::NeoGeo | Platform::Arcade | Platform::Nes | Platform::Pce | Platform::N64 => &[100, 200],
        _ => &[],
    }
}

/// The step after (or before) `percent` in `platform`'s, round.
pub fn step(platform: Platform, percent: u8, up: bool) -> u8 {
    let list = steps(platform);
    let Some(at) = list.iter().position(|&p| p == percent) else { return list.first().copied().unwrap_or(100) };
    let next = if up { (at + 1) % list.len() } else { (at + list.len() - 1) % list.len() };
    list[next]
}

/// The core options of a game's Overclock (100: the console's own speed).
/// A Super FX game's is its chip's.
pub fn options(core: Core, speed: Speed, percent: u8) -> Vec<(&'static str, &'static str)> {
    let at = |list: [&'static str; 4]| match percent {
        0..=100 => list[0],
        101..=137 => list[1],
        138..=175 => list[2],
        _ => list[3],
    };
    let superfx = speed == Speed::SuperFx;
    match core {
        // Snes9x's memory access cycles: light 8 -> 6 for slow ones,
        // compatible 5 instead of 8 (about bsnes's 150 %), max 3.
        Core::Snes9x if superfx => vec![("snes9x_overclock_superfx", at(["100%", "125%", "150%", "200%"]))],
        Core::Snes9x => vec![("snes9x_overclock_cycles", at(["disabled", "light", "compatible", "max"]))],
        // The key bsnes reads (it declares another, bsnes_sfx_overclock),
        // taken when the game starts.
        Core::Bsnes if superfx => vec![("bsnes_cpu_sfx_overclock", at(["100", "125", "150", "200"]))],
        Core::Bsnes => vec![("bsnes_cpu_overclock", at(["100", "125", "150", "200"]))],
        Core::GenesisPlusGx => vec![("genesis_plus_gx_overclock", at(["100", "125", "150", "200"]))],
        Core::Picodrive => vec![("picodrive_overclk68k", at(["disabled", "+25%", "+50%", "+100%"]))],
        // The 68000 alone (the Z80's sound runs at its own clock).
        Core::FbNeo => vec![("fbneo-cpu-speed-adjust", if percent > 100 { "200%" } else { "100%" })],
        Core::Geolith => vec![("geolith_oc", if percent > 100 { "on" } else { "off" })],
        // Extra scanlines after the picture: the game's own timing kept.
        Core::Fceumm => vec![("fceumm_overclocking", if percent > 100 { "2x-Postrender" } else { "disabled" })],
        Core::BeetlePceFast => vec![("pce_fast_ocmultiplier", if percent > 100 { "2" } else { "1" })],
        Core::BeetlePce => vec![("pce_ocmultiplier", if percent > 100 { "2" } else { "1" })],
        // Half the count per instruction: twice the instructions a frame,
        // from the next frame on (60 FPS sets its own count).
        Core::Mupen64PlusNext | Core::Joey64 =>
            vec![("mupen64plus-CountPerOpDenomPot", if percent > 100 { "1" } else { "0" })],
        _ => Vec::new(),
    }
}

/// Whether a game of this system on this core has an Overclock row
/// (Nestopia and ParaLLEl N64 have no faster CPU).
pub fn offered(platform: Platform, core: Core) -> bool {
    !steps(platform).is_empty() && !options(core, Speed::None, 100).is_empty()
}

/// The arcade boards whose CPU FinalBurn Neo can run faster, as it files
/// their drivers ("capcom/d_cps2"): on the others its option does nothing.
/// No arcade game is overclocked by itself: a shooter's slowdowns were
/// played with.
const ARCADE_BOARDS: [&str; 26] = [
    "cave/d_", "capcom/d_cps1", "capcom/d_cps2", "dataeast/d_dec0", "irem/d_m107", "irem/d_m72", "irem/d_m90", "irem/d_m92",
    "pgm/d_pgm", "pre90s/d_cybertnk", "pre90s/d_ddragon", "pre90s/d_sf", "pre90s/d_wc90", "psikyo/d_psikyo",
    "pst90s/d_1945kiii", "pst90s/d_aerofgt", "pst90s/d_powerins", "pst90s/d_taotaido", "pst90s/d_tecmosys",
    "sega/d_hangon", "sega/d_outrun", "sega/d_sys16", "sega/d_sys18", "sega/d_xbrd", "sega/d_ybrd", "toaplan/d_",
];

/// Whether an arcade game of this board has an Overclock row.
pub fn arcade_overclocks(board: &str) -> bool {
    // Its own way of keeping time (cv1k), or the later board only (Psikyo SH2).
    !matches!(board, "cave/d_cv1k" | "psikyo/d_psikyosh" | "psikyo/d_psikyo4")
        && ARCADE_BOARDS.iter().any(|known| board.starts_with(known))
}

/// Whether the row suggests 200 % for this game: the N64 list on
/// Mupen64Plus-Next only (on Joey64 GoldenEye gained nothing and its sound
/// cut more in the handheld's Eco mode).
pub fn suggests(speed: Speed, core: Core) -> bool {
    speed == Speed::N64Cpu && core == Core::Mupen64PlusNext
}

/// Says at an N64 game's first launches that Overclock may run it smoother.
pub const OVERCLOCK_TELLS: usize = 3;

/// Whether to say it at this launch (counted in the app's storage).
pub fn tell_overclock(storage: &Path, game: &str) -> bool {
    let list = storage.join("n64-overclock-told.txt");
    let mut told = std::fs::read_to_string(&list).unwrap_or_default();
    if told.lines().filter(|line| *line == game).count() >= OVERCLOCK_TELLS { return false; }
    told.push_str(game);
    told.push('\n');
    let _ = slot_store::atomic_write(&list, told.as_bytes());
    true
}

/// An N64 cart header's media and game code ("NGE"), in any byte order.
fn n64_code(rom: &Path) -> Option<String> {
    let mut head = [0u8; 0x40];
    std::fs::File::open(rom).ok()?.read_exact(&mut head).ok()?;
    let head = if slot_store::n64::is_z64(&head) { head.to_vec() } else { slot_store::n64::to_z64(&head)? };
    let code = head.get(0x3B..0x3E)?;
    code.iter().all(|b| b.is_ascii_alphanumeric()).then(|| String::from_utf8_lossy(code).into_owned())
}

/// The core options a game always needs, whatever Game Fixes says: Ganryu's
/// and Nightmare in the Dark's sound effects, which their ADPCM chip plays
/// past its end on Geolith (its author's note on the option).
pub fn always_options(platform: Platform, core: Core, rom: &Path, stem: &str) -> Vec<(&'static str, &'static str)> {
    if platform == Platform::NeoGeo && core == Core::Geolith
        && neo_game(rom, stem).is_some_and(|game| game.adpcm_wrap) {
        vec![("geolith_disable_adpcm_wrap", "on")]
    } else {
        Vec::new()
    }
}

/// Snes9x plays these games wrong and bsnes right (Snes9x's own
/// compatibility list): they start on bsnes, as the sensor carts leave
/// gpSP for mGBA.
pub fn snes9x_cannot_run(rom: &Path) -> bool {
    snes_crc(rom).is_some_and(|crc| listed(lists::SNES_BSNES, crc))
}

fn listed(list: &[u32], crc: u32) -> bool {
    list.binary_search(&crc).is_ok()
}

fn file_crc(rom: &Path) -> Option<u32> {
    let bytes = std::fs::read(rom).ok()?;
    let mut crc = flate2::Crc::new();
    crc.update(&bytes);
    Some(crc.sum())
}

/// A SNES dump's CRC as No-Intro gives it: without the 512 bytes a copier
/// put in front.
fn snes_crc(rom: &Path) -> Option<u32> {
    let bytes = std::fs::read(rom).ok()?;
    let body = if bytes.len() % 1024 == 512 { &bytes[512..] } else { &bytes[..] };
    let mut crc = flate2::Crc::new();
    crc.update(body);
    Some(crc.sum())
}

struct NeoGame { metal_slug: bool, adpcm_wrap: bool }

/// A Neo Geo game by its set (FinalBurn Neo's mslug.zip) or, for a .neo
/// file, by the NGH number in its header (Geolith's own way).
fn neo_game(rom: &Path, stem: &str) -> Option<NeoGame> {
    let set = stem.to_ascii_lowercase();
    // mslug, mslug2 ... mslug5 and their sets, the 4 and 5 Plus hacks.
    let by_set = NeoGame {
        metal_slug: set.starts_with("mslug") || set.starts_with("ms4plus") || set.starts_with("ms5plus"),
        adpcm_wrap: set == "ganryu" || set.starts_with("nitd"),
    };
    if by_set.metal_slug || by_set.adpcm_wrap { return Some(by_set); }
    let ngh = neo_ngh(rom)?;
    Some(NeoGame {
        metal_slug: matches!(ngh, 0x201 | 0x241 | 0x250 | 0x256 | 0x263 | 0x268),
        adpcm_wrap: matches!(ngh, 0x252 | 0x260),
    })
}

/// A .neo file's NGH number (byte 40, after its "NEO" mark and sizes).
fn neo_ngh(rom: &Path) -> Option<u32> {
    if !rom.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("neo")) { return None; }
    let mut head = [0u8; 44];
    std::fs::File::open(rom).ok()?.read_exact(&mut head).ok()?;
    head.starts_with(b"NEO").then(|| u32::from_le_bytes(head[40..44].try_into().unwrap()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_are_sorted_for_their_search() {
        for list in [lists::SNES_CPU, lists::SNES_SUPERFX, lists::SNES_BSNES, lists::MD_CPU, lists::MD_CPU_LIGHT] {
            assert!(list.windows(2).all(|pair| pair[0] < pair[1]));
        }
        assert!(lists::N64_CPU.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn metal_slug_runs_its_68000_at_24_mhz_on_both_neo_geo_cores() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("mslug3.zip");
        std::fs::write(&zip, b"PK").unwrap();
        let speed = Speed::of(Platform::NeoGeo, &zip, "mslug3");
        assert_eq!(speed, Speed::NeoGeoCpu);
        assert_eq!(options(Core::FbNeo, speed, speed.percent()), vec![("fbneo-cpu-speed-adjust", "200%")]);
        assert_eq!(options(Core::FbNeo, speed, 100), vec![("fbneo-cpu-speed-adjust", "100%")]);
        // A .neo named anyhow: its header's NGH number (Metal Slug X, 250).
        let mut neo = vec![0u8; 4096];
        neo[..4].copy_from_slice(b"NEO\x01");
        neo[40..44].copy_from_slice(&0x250u32.to_le_bytes());
        let file = dir.path().join("Metal Slug X.neo");
        std::fs::write(&file, &neo).unwrap();
        let speed = Speed::of(Platform::NeoGeo, &file, "Metal Slug X");
        assert_eq!(options(Core::Geolith, speed, speed.percent()), vec![("geolith_oc", "on")]);
        assert_eq!(Speed::of(Platform::NeoGeo, &zip, "kof98"), Speed::None);
        assert_eq!(Speed::None.percent(), 100, "a game off the lists starts OFF");
    }

    #[test]
    fn goldeneye_is_known_by_its_header_in_every_byte_order_and_starts_off() {
        let dir = tempfile::tempdir().unwrap();
        let mut rom = vec![0u8; 0x1000];
        rom[..4].copy_from_slice(&[0x80, 0x37, 0x12, 0x40]);
        rom[0x3B..0x3F].copy_from_slice(b"NGEE");
        let z64 = dir.path().join("ge.z64");
        std::fs::write(&z64, &rom).unwrap();
        let v64 = dir.path().join("ge.v64");
        let swapped: Vec<u8> = rom.chunks(2).flat_map(|w| [w[1], w[0]]).collect();
        std::fs::write(&v64, &swapped).unwrap();
        for file in [&z64, &v64] {
            let speed = Speed::of(Platform::N64, file, "ge");
            assert_eq!(speed, Speed::N64Cpu);
            assert_eq!(speed.percent(), 100, "OFF until the player turns it on");
        }
        rom[0x3B..0x3F].copy_from_slice(b"NSME");
        std::fs::write(&z64, &rom).unwrap();
        assert_eq!(Speed::of(Platform::N64, &z64, "sm64"), Speed::None);
        assert!(tell_overclock(dir.path(), "ge") && tell_overclock(dir.path(), "ge") && tell_overclock(dir.path(), "ge"));
        assert!(!tell_overclock(dir.path(), "ge"), "three launches only");
    }

    #[test]
    fn overclock_steps_round_through_each_system_s_values() {
        assert_eq!(step(Platform::Snes, 100, true), 125);
        assert_eq!(step(Platform::Md, 200, true), 100);
        assert_eq!(step(Platform::Md, 100, false), 200);
        assert_eq!(step(Platform::NeoGeo, 100, true), 200);
        assert_eq!(step(Platform::NeoGeo, 200, true), 100);
        assert_eq!(steps(Platform::Nes), [100, 200]);
        assert!(steps(Platform::Gba).is_empty());
    }

    #[test]
    fn an_arcade_game_has_an_overclock_row_only_where_it_does_something() {
        for board in ["capcom/d_cps1", "capcom/d_cps2", "toaplan/d_batsugun", "sega/d_outrun", "pgm/d_pgm"] {
            assert!(arcade_overclocks(board), "{board}");
        }
        for board in ["capcom/d_cps3", "pre90s/d_pacman", "konami/d_tmnt", "cave/d_cv1k", "psikyo/d_psikyosh", ""] {
            assert!(!arcade_overclocks(board), "{board}");
        }
        assert!(offered(Platform::Arcade, Core::FbNeo));
        assert_eq!(options(Core::FbNeo, Speed::None, 200), [("fbneo-cpu-speed-adjust", "200%")]);
        assert_eq!(Speed::of(Platform::Arcade, Path::new("/none/strider.zip"), "strider").percent(), 100);
    }

    #[test]
    fn ganryu_and_nightmare_in_the_dark_keep_their_sound_effects_on_geolith() {
        let dir = tempfile::tempdir().unwrap();
        let mut neo = vec![0u8; 4096];
        neo[..4].copy_from_slice(b"NEO\x01");
        neo[40..44].copy_from_slice(&0x260u32.to_le_bytes());
        let file = dir.path().join("nightmare.neo");
        std::fs::write(&file, &neo).unwrap();
        assert_eq!(always_options(Platform::NeoGeo, Core::Geolith, &file, "nightmare"),
            vec![("geolith_disable_adpcm_wrap", "on")]);
        assert!(always_options(Platform::NeoGeo, Core::FbNeo, &file, "ganryu").is_empty());
        assert_eq!(always_options(Platform::NeoGeo, Core::Geolith, Path::new("/none/ganryu.zip"), "ganryu"),
            vec![("geolith_disable_adpcm_wrap", "on")]);
    }

    #[test]
    fn a_snes_copier_header_is_left_out_of_the_checksum() {
        let dir = tempfile::tempdir().unwrap();
        let rom = vec![7u8; 4096];
        let mut crc = flate2::Crc::new();
        crc.update(&rom);
        let plain = dir.path().join("plain.sfc");
        std::fs::write(&plain, &rom).unwrap();
        let headed = dir.path().join("headed.smc");
        std::fs::write(&headed, [vec![0u8; 512], rom].concat()).unwrap();
        assert_eq!(snes_crc(&plain), Some(crc.sum()));
        assert_eq!(snes_crc(&headed), Some(crc.sum()));
    }

    #[test]
    fn each_core_takes_the_overclock_its_own_way() {
        assert_eq!(options(Core::Snes9x, Speed::None, 150), vec![("snes9x_overclock_cycles", "compatible")]);
        assert_eq!(options(Core::Snes9x, Speed::SuperFx, 200), vec![("snes9x_overclock_superfx", "200%")]);
        assert_eq!(options(Core::Bsnes, Speed::SuperFx, 100), vec![("bsnes_cpu_sfx_overclock", "100")]);
        assert_eq!(options(Core::Picodrive, Speed::MdCpuLight, 125), vec![("picodrive_overclk68k", "+25%")]);
        assert_eq!(options(Core::GenesisPlusGx, Speed::None, 100), vec![("genesis_plus_gx_overclock", "100")]);
        assert_eq!(options(Core::Fceumm, Speed::None, 200), vec![("fceumm_overclocking", "2x-Postrender")]);
        assert_eq!(options(Core::BeetlePceFast, Speed::None, 200), vec![("pce_fast_ocmultiplier", "2")]);
        assert_eq!(options(Core::Joey64, Speed::N64Cpu, 200), vec![("mupen64plus-CountPerOpDenomPot", "1")]);
        assert!(!offered(Platform::Nes, Core::Nestopia), "Nestopia has no overclock");
        assert!(!offered(Platform::N64, Core::ParallelN64));
        assert!(offered(Platform::N64, Core::Mupen64PlusNext));
        assert!(suggests(Speed::N64Cpu, Core::Mupen64PlusNext));
        assert!(!suggests(Speed::N64Cpu, Core::Joey64), "Joey64 gains nothing");
        assert!(!suggests(Speed::None, Core::Mupen64PlusNext));
        assert!(!offered(Platform::Gba, Core::Mgba));
    }
}
