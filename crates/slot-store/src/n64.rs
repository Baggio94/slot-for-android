//! Nintendo 64 dumps come in three byte orders: big-endian .z64 (the
//! console's own, No-Intro's), byte-swapped .v64 and little-endian .n64.
//! Their first word tells which.

/// The cart's first word in each order.
const Z64: [u8; 4] = [0x80, 0x37, 0x12, 0x40];
const V64: [u8; 4] = [0x37, 0x80, 0x40, 0x12];
const N64: [u8; 4] = [0x40, 0x12, 0x37, 0x80];

/// The dump in the console's big-endian order, as No-Intro checksums it:
/// None when it already is (or is no N64 dump).
pub fn to_z64(rom: &[u8]) -> Option<Vec<u8>> {
    let head: [u8; 4] = rom.get(..4)?.try_into().ok()?;
    let mut out = rom.to_vec();
    match head {
        V64 => out.chunks_exact_mut(2).for_each(|w| w.swap(0, 1)),
        N64 => out.chunks_exact_mut(4).for_each(|w| w.reverse()),
        _ => return None,
    }
    Some(out)
}

/// Whether a dump is in the console's own order.
pub fn is_z64(rom: &[u8]) -> bool {
    rom.starts_with(&Z64)
}

/// The cart header's key, as N64 cheat lists name a game: its two
/// checksums and its country byte, "3E5055B6-2E92DA52-45". `head` is the
/// dump's first 64 bytes or more, in any of the three orders.
pub fn header_key(head: &[u8]) -> Option<String> {
    let head = head.get(..0x40)?;
    let head = if is_z64(head) {
        head.to_vec()
    } else {
        to_z64(head)?
    };
    let word = |at: usize| u32::from_be_bytes(head[at..at + 4].try_into().unwrap());
    Some(format!(
        "{:08X}-{:08X}-{:02X}",
        word(0x10),
        word(0x14),
        head[0x3E]
    ))
}

const SIXTY_FPS: &str = include_str!("../data/n64_60fps.tsv");
const WIDESCREEN: &str = include_str!("../data/n64_widescreen.tsv");

/// A game's line in one of the code tables (key, name, code): its code.
fn code_in(table: &'static str, key: &str) -> Option<&'static str> {
    table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .find_map(|line| {
            let mut parts = line.split('\t');
            (parts.next()? == key).then(|| parts.nth(1)).flatten()
        })
}

/// The game's 60 fps code (Joey64's, GameShark lines joined by +), when
/// it has one: Settings > Systems > Nintendo 64 > 60 FPS turns it on.
pub fn sixty_fps_code(head: &[u8]) -> Option<&'static str> {
    code_in(SIXTY_FPS, &header_key(head)?)
}

/// How a game is shown at 16:9 when Widescreen is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widescreen {
    /// A code (Joey64's) draws it wider: the picture stretched to 16:9.
    Code(&'static str),
    /// It has a 16:9 mode of its own, turned on in the game (where): the
    /// picture stretched to 16:9.
    Own(&'static str),
    /// GLideN64's "16:9 adjusted" draws it wider without breaking it.
    Adjusted,
    /// Nothing known to work: it stays 4:3.
    None,
}

/// The games with a 16:9 mode of their own, by the header's game code
/// without its region letter, and where it is turned on (Joey64's list,
/// the LaunchBox N64 Widescreen Project's first group plus Conker).
const OWN_WIDESCREEN: [(&str, &str); 15] = [
    ("NO7", "Options > Graphics"),
    ("NAR", "Resolution: Hi-Rez-LB"),
    ("NB7", "Settings > Wide-Screen"),
    ("NDO", "Options > Screen Size"),
    ("NGE", "pause watch > Ratio 16:9"),
    ("NJF", "Options > Widescreen"),
    ("NML", "Options > Wide-Screen"),
    ("NMI", "pause > Aspect Ratio 16:9"),
    ("NPD", "Options > Video > Ratio 16:9"),
    ("NDT", "Hi-Rez Letterbox"),
    ("NRC", "Setup > Hi Rez: Full"),
    ("NSC", "pause > 16/9 Ratio"),
    ("NT2", "Resolution: Hi-Rez-LB"),
    ("NTK", "Resolution: Letter Box"),
    ("NFU", "Options > Widescreen"),
];

/// The games GLideN64's "16:9 adjusted" draws well (the LaunchBox N64
/// Widescreen Project's lists, game codes from No-Intro's serials), and
/// Superman, whose own 16:9 needs it too.
const ADJUSTED: &[&str] = &[
    "NDW", "NHV", "NHY", "NWO", "NB4", "NJQ", "NBF", "NBP", "NBV", "NCD", "NCB", "NCH", "NCG",
    "NCF", "NC2", "NXO", "ND6", "NDE", "NDY", "NWI", "NFR", "NFD", "NGD", "NGX", "NHC", "NHW",
    "NIC", "N3H", "NKI", "NKE", "NNB", "NHM", "NBR", "NTM", "NMG", "NMO", "NH5", "NBA", "NB9",
    "NSO", "NBZ", "NBI", "NFB", "NSZ", "NCE", "NHN", "NEA", "NPO", "CPS", "NP3", "CP2", "NET",
    "NWQ", "NRD", "NRR", "NRG", "NR2", "NSF", "NRU", "NSG", "NGU", "NSK", "NK2", "NSW", "NSB",
    "NWA", "NWR", "NWM", "NW3", "NW2", "NWT", "NWD", "NTI", "NW4", "NWW", "NWX", "NXF", "NSP",
];

/// How this game goes 16:9: a code first (no setting to find in the
/// game), then its own mode, then GLideN64's adjusted picture.
pub fn widescreen(head: &[u8]) -> Widescreen {
    let Some(key) = header_key(head) else {
        return Widescreen::None;
    };
    if let Some(code) = code_in(WIDESCREEN, &key) {
        return Widescreen::Code(code);
    }
    let game = game_code(head).unwrap_or_default();
    if let Some((_, place)) = OWN_WIDESCREEN.iter().find(|(id, _)| *id == game) {
        return Widescreen::Own(place);
    }
    if ADJUSTED.contains(&game.as_str()) {
        return Widescreen::Adjusted;
    }
    Widescreen::None
}

/// The header's game code without its region letter ("NGE").
fn game_code(head: &[u8]) -> Option<String> {
    let head = head.get(..0x40)?;
    let head = if is_z64(head) {
        head.to_vec()
    } else {
        to_z64(head)?
    };
    std::str::from_utf8(&head[0x3B..0x3E])
        .ok()
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swapped_dump_reads_as_the_cart_itself() {
        let z64 = [0x80, 0x37, 0x12, 0x40, b'A', b'B', b'C', b'D'];
        let v64 = [0x37, 0x80, 0x40, 0x12, b'B', b'A', b'D', b'C'];
        let n64 = [0x40, 0x12, 0x37, 0x80, b'D', b'C', b'B', b'A'];
        assert!(is_z64(&z64));
        assert_eq!(to_z64(&z64), None);
        assert_eq!(to_z64(&v64).as_deref(), Some(&z64[..]));
        assert_eq!(to_z64(&n64).as_deref(), Some(&z64[..]));
        assert_eq!(to_z64(b"NES\x1a"), None);
    }

    #[test]
    fn a_game_with_a_60_fps_code_is_found_by_its_header_in_any_order() {
        // Mario Kart 64 (Europe) (Rev 1)'s header: checksums 2577C7D4
        // D18FAAAE, country P (0x50).
        let mut z64 = vec![0u8; 0x40];
        z64[..4].copy_from_slice(&Z64);
        z64[0x10..0x18].copy_from_slice(&[0x25, 0x77, 0xC7, 0xD4, 0xD1, 0x8F, 0xAA, 0xAE]);
        z64[0x3E] = 0x50;
        assert_eq!(header_key(&z64).as_deref(), Some("2577C7D4-D18FAAAE-50"));
        let code = sixty_fps_code(&z64).expect("Mario Kart 64 (E) has one");
        assert!(code.starts_with("D1000FC0 2406+"));
        let v64: Vec<u8> = z64.chunks_exact(2).flat_map(|w| [w[1], w[0]]).collect();
        assert_eq!(sixty_fps_code(&v64), Some(code));
        let n64: Vec<u8> = z64
            .chunks_exact(4)
            .flat_map(|w| [w[3], w[2], w[1], w[0]])
            .collect();
        assert_eq!(sixty_fps_code(&n64), Some(code));
        // Another country: no code.
        z64[0x3E] = 0x45;
        assert_eq!(sixty_fps_code(&z64), None);
        assert_eq!(sixty_fps_code(b"not an N64 dump"), None);
    }

    #[test]
    fn a_game_goes_16_9_by_its_code_its_own_mode_or_gliden64() {
        let cart = |crc: [u8; 8], country: u8, code: &[u8; 3]| {
            let mut z64 = vec![0u8; 0x40];
            z64[..4].copy_from_slice(&Z64);
            z64[0x10..0x18].copy_from_slice(&crc);
            z64[0x3B..0x3E].copy_from_slice(code);
            z64[0x3E] = country;
            z64
        };
        // Super Mario 64 (USA): Joey64's code.
        let mario = cart(
            [0x63, 0x5A, 0x2B, 0xFF, 0x8B, 0x02, 0x23, 0x26],
            0x45,
            b"NSM",
        );
        assert!(matches!(widescreen(&mario), Widescreen::Code(code) if code.starts_with("81")));
        // Perfect Dark: its own 16:9, in its options.
        let dark = cart([1; 8], 0x45, b"NPD");
        assert_eq!(
            widescreen(&dark),
            Widescreen::Own("Options > Video > Ratio 16:9")
        );
        // Diddy Kong Racing: GLideN64's adjusted picture.
        assert_eq!(
            widescreen(&cart([2; 8], 0x50, b"NDY")),
            Widescreen::Adjusted
        );
        // Anything else stays 4:3.
        assert_eq!(widescreen(&cart([3; 8], 0x45, b"NZZ")), Widescreen::None);
        assert_eq!(widescreen(b"not an N64 dump"), Widescreen::None);
    }

    #[test]
    fn every_60_fps_line_is_a_key_a_name_and_gameshark_lines() {
        let lines: Vec<&str> = SIXTY_FPS.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(lines.len(), 45);
        let wide: Vec<&str> = WIDESCREEN.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(wide.len(), 132);
        for line in lines.into_iter().chain(wide) {
            let parts: Vec<&str> = line.split('\t').collect();
            assert_eq!(parts.len(), 3, "{line}");
            assert_eq!(parts[0].len(), 20, "{line}");
            assert!(
                parts[2]
                    .split('+')
                    .all(|code| code.len() == 13 && code.as_bytes()[8] == b' '),
                "{line}"
            );
        }
    }
}
