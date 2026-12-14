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
}
