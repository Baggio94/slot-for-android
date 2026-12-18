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

/// The game's 60 fps code (Joey64's, GameShark lines joined by +), when
/// it has one: Settings > Systems > Nintendo 64 > 60 FPS turns it on.
pub fn sixty_fps_code(head: &[u8]) -> Option<&'static str> {
    let key = header_key(head)?;
    SIXTY_FPS
        .lines()
        .filter(|line| !line.starts_with('#'))
        .find_map(|line| {
            let mut parts = line.split('\t');
            (parts.next()? == key).then(|| parts.nth(1)).flatten()
        })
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
    fn every_60_fps_line_is_a_key_a_name_and_gameshark_lines() {
        let lines: Vec<&str> = SIXTY_FPS.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(lines.len(), 45);
        for line in lines {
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
