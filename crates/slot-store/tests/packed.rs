use slot_store::{pack_state, state_len, unpack_state, Core, Platform, StateRing};
use tempfile::tempdir;

/// A state as cores make them: runs of zeros between bytes that differ.
fn state(len: usize) -> Vec<u8> {
    (0..len).map(|i| if i % 4096 < 900 { ((i * 31) ^ (i >> 7)) as u8 } else { 0 }).collect()
}

#[test]
fn a_state_comes_back_byte_for_byte_whatever_its_size() {
    // Under a chunk, on its edges, and big enough for several cores.
    for len in [0, 1, 19, 20, 4095, 4096, 131_071, 131_072, 131_073, 400_000, 5 << 20] {
        let raw = state(len);
        let packed = pack_state(&raw);
        assert!(packed.len() <= raw.len(), "{len}");
        assert_eq!(unpack_state(packed).unwrap(), raw, "{len}");
    }
}

#[test]
fn a_pico8_sized_state_takes_a_fraction_of_the_room() {
    let raw = state(33 << 20);
    assert!(pack_state(&raw).len() * 2 < raw.len());
}

#[test]
fn a_state_from_before_the_compression_still_loads() {
    let d = tempdir().unwrap();
    let ring = StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Emerald");
    ring.push(&state(400_000), b"png", "2026-12-28_10-00-00").unwrap();
    let file = ring.list().unwrap()[0].state.clone();
    assert!(std::fs::metadata(&file).unwrap().len() < 200_000, "compressed");
    let old = state(500_000);
    std::fs::write(&file, &old).unwrap();
    assert_eq!(ring.read("2026-12-28_10-00-00").unwrap().0, old);
}

/// Chunks made by Python's zlib, laid out as RetroArch's rzip_stream.c: the
/// same bytes as RetroArchCompressionTest's fixture.
#[test]
fn a_file_laid_out_by_retroarch_is_read() {
    let file = b"#RZIPv\x01#\x00\x00\x02\x00\x20\x00\x00\x00\x00\x00\x00\x00\x24\x00\x00\x00\
        \x78\x9c\x0b\x72\x0c\x0e\x71\x0c\x71\x65\xf4\x75\xf5\x55\x60\x61\x60\x60\x08\x71\x0d\x0e\
        \x01\x52\x0c\xae\x7e\x2e\x0a\x20\x1a\x00\x6c\x24\x05\x50";
    assert_eq!(unpack_state(file.to_vec()).unwrap(),
        b"RASTATE\x01MEM \x04\x00\x00\x00TEST\x00\x00\x00\x00END \x00\x00\x00\x00");
}

#[test]
fn a_damaged_file_is_refused_never_half_read() {
    let packed = pack_state(&state(400_000));
    let mut flipped = packed.clone();
    let middle = flipped.len() / 2;
    flipped[middle] ^= 0x10;
    let mut longer = packed.clone();
    longer.push(0);
    for bad in [packed[..packed.len() - 1].to_vec(), packed[..22].to_vec(), flipped, longer] {
        assert!(unpack_state(bad).is_err());
    }
}

#[test]
fn a_state_s_size_is_known_without_unpacking_it() {
    let d = tempdir().unwrap();
    let file = d.path().join("a.state");
    for bytes in [state(400_000), state(10)] {
        std::fs::write(&file, pack_state(&bytes)).unwrap();
        assert_eq!(state_len(&file).unwrap(), bytes.len() as u64);
        std::fs::write(&file, &bytes).unwrap();
        assert_eq!(state_len(&file).unwrap(), bytes.len() as u64);
    }
}
