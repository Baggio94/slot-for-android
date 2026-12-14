//! GBA Video carts (cartoons on a Game Boy Advance cart) get their own
//! shelf, Screen settings, light grey shell and no Game Boy Player. Their
//! game code starts with M, but so does the made-up code of some ROM hacks
//! and homebrews: a cart is a GBA Video only when its ROM's CRC32 is one of
//! the known GBA Video dumps too. The scan reads that CRC for M carts only.

const KNOWN: &str = include_str!("../data/gba_video_crcs.txt");

/// A GBA Video's game code: M then three letters or digits.
pub fn video_code(code: &str) -> bool {
    let code = code.as_bytes();
    code.len() == 4 && code[0] == b'M' && code[1..].iter().all(u8::is_ascii_alphanumeric)
}

/// Whether `crc` (the uncompressed ROM's CRC32) is a known GBA Video dump.
pub fn known_crc(crc: u32) -> bool {
    let wanted = format!("{crc:08X}");
    KNOWN.lines().any(|line| line.trim() == wanted)
}

/// Whether a GBA cart is a GBA Video, from its game code and its ROM's
/// CRC32 as hex ("FC042F18", empty when the scan has none).
pub fn is_gba_video(code: &str, crc: &str) -> bool {
    video_code(code) && u32::from_str_radix(crc.trim(), 16).is_ok_and(known_crc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gba_video_needs_its_m_code_and_a_known_dump() {
        // Cartoon Network Collection - Edition Platinum (France).
        assert!(is_gba_video("MCNF", "FC042F18"));
        assert!(is_gba_video("MCNF", "fc042f18"));
        // A ROM hack with a made-up M code is a GBA game.
        assert!(!is_gba_video("MHAK", "12345678"));
        assert!(!is_gba_video("MCNF", ""));
        // A real dump with another code (a hack of a GBA Video) is not one either.
        assert!(!is_gba_video("AXVE", "FC042F18"));
        assert!(!video_code("M\0\0\0"));
        assert!(KNOWN.lines().filter(|l| !l.starts_with('#')).count() >= 150);
    }
}
