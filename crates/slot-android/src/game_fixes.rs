//! The games slot. plays with a known fix, set up before they start
//! (Siham 2026-12-26: "transparent", on by default): the arcade and console
//! slowdowns a faster CPU removes, as players with overclocked consoles
//! measured, and the games one core plays wrong. Settings > Emulation >
//! Game Fixes turns the faster CPUs off, for every game or for one.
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
            _ => Self::None,
        }
    }

    /// The core options for this list: the faster CPU, or the core's own
    /// speed when Game Fixes is off (the row changes it in game).
    pub fn options(self, core: Core, on: bool) -> Vec<(&'static str, &'static str)> {
        let pick = |fast: &'static str, normal: &'static str| if on { fast } else { normal };
        match (self, core) {
            // Snes9x's "compatible": a memory access 5 cycles instead of 8,
            // about bsnes's 150 %.
            (Self::SnesCpu, Core::Snes9x) => vec![("snes9x_overclock_cycles", pick("compatible", "disabled"))],
            (Self::SnesCpu, Core::Bsnes) => vec![("bsnes_cpu_overclock", pick("150", "100"))],
            // 21 MHz to 42: Star Fox's own frame rate, which libretro's
            // players keep at that (more desyncs its intro's music).
            (Self::SuperFx, Core::Snes9x) => vec![("snes9x_overclock_superfx", pick("200%", "100%"))],
            // The key bsnes reads (it declares another, bsnes_sfx_overclock).
            (Self::SuperFx, Core::Bsnes) => vec![("bsnes_cpu_sfx_overclock", pick("200", "100"))],
            (Self::MdCpu, Core::GenesisPlusGx) => vec![("genesis_plus_gx_overclock", pick("150", "100"))],
            (Self::MdCpuLight, Core::GenesisPlusGx) => vec![("genesis_plus_gx_overclock", pick("125", "100"))],
            (Self::MdCpu, Core::Picodrive) => vec![("picodrive_overclk68k", pick("+50%", "disabled"))],
            (Self::MdCpuLight, Core::Picodrive) => vec![("picodrive_overclk68k", pick("+25%", "disabled"))],
            // The 68000 alone (the Z80's sound runs at its own clock).
            (Self::NeoGeoCpu, Core::FbNeo) => vec![("fbneo-cpu-speed-adjust", pick("200%", "100%"))],
            (Self::NeoGeoCpu, Core::Geolith) => vec![("geolith_oc", pick("on", "off"))],
            _ => Vec::new(),
        }
    }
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
    }

    #[test]
    fn metal_slug_runs_its_68000_at_24_mhz_on_both_neo_geo_cores() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("mslug3.zip");
        std::fs::write(&zip, b"PK").unwrap();
        let speed = Speed::of(Platform::NeoGeo, &zip, "mslug3");
        assert_eq!(speed, Speed::NeoGeoCpu);
        assert_eq!(speed.options(Core::FbNeo, true), vec![("fbneo-cpu-speed-adjust", "200%")]);
        assert_eq!(speed.options(Core::FbNeo, false), vec![("fbneo-cpu-speed-adjust", "100%")]);
        // A .neo named anyhow: its header's NGH number (Metal Slug X, 250).
        let mut neo = vec![0u8; 4096];
        neo[..4].copy_from_slice(b"NEO\x01");
        neo[40..44].copy_from_slice(&0x250u32.to_le_bytes());
        let file = dir.path().join("Metal Slug X.neo");
        std::fs::write(&file, &neo).unwrap();
        let speed = Speed::of(Platform::NeoGeo, &file, "Metal Slug X");
        assert_eq!(speed.options(Core::Geolith, true), vec![("geolith_oc", "on")]);
        assert_eq!(Speed::of(Platform::NeoGeo, &zip, "kof98"), Speed::None);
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
    fn a_game_off_the_lists_keeps_every_core_at_its_own_speed() {
        assert!(Speed::None.options(Core::Snes9x, true).is_empty());
        assert!(Speed::SnesCpu.options(Core::GenesisPlusGx, true).is_empty());
        assert_eq!(Speed::MdCpuLight.options(Core::Picodrive, true), vec![("picodrive_overclk68k", "+25%")]);
        assert_eq!(Speed::SuperFx.options(Core::Bsnes, false), vec![("bsnes_cpu_sfx_overclock", "100")]);
    }
}
