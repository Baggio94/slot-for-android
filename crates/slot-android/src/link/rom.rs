//! Cartridge identification for Slot LAN matching.
//! Read the bounded official header, never read/hash a full ROM on the GL thread.
//! A GBA cart carries its own four-letter game code. A GB/GBC cart has none,
//! so its code is derived from the header (see `gb_code`).
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use crate::link::multiplayer::game_code;

pub struct GbaIdentity {
    pub code: String,
    pub title: String,
    pub clean_header: bool,
}

fn parse(buf: &[u8]) -> io::Result<GbaIdentity> {
    if buf.len() < 0xb3 {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "GBA ROM header truncated"));
    }
    let code = std::str::from_utf8(&buf[0xac..0xb0])
        .ok().and_then(game_code)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid GBA game code"))?;
    let title_bytes = &buf[0xa0..0xac];
    let title = String::from_utf8_lossy(title_bytes)
        .trim_matches(|c: char| c == '\0' || c == ' ').to_string();
    if title.is_empty() || !title.is_ascii() || title.chars().any(|c| c.is_control()) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid GBA title"));
    }
    // gpSP chooses RFU for retail Pokémon but Cable for some modified carts.
    let clean_header = buf[3] == 0xea && buf[0xb2] == 0x96;
    Ok(GbaIdentity { code, title, clean_header })
}

pub fn identify(path: &Path) -> io::Result<GbaIdentity> {
    let mut head = [0u8; 0xb3];
    File::open(path)?.read_exact(&mut head)?;
    parse(&head)
}

const GB_HEADER: usize = 0x150;
const BASE36: &[u8; 36] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// Pokémon Red/Blue/Green/Yellow and Gold/Silver/Crystal trade and battle with
/// each other (Gen 2 through its Time Capsule), but a Japanese cart must never
/// meet an overseas one: the two save formats differ and a trade corrupts them.
fn gb_pokemon(title: &str) -> bool {
    ["POKEMON RED", "POKEMON BLUE", "POKEMON GREEN", "POKEMON YELLOW",
     "POKEMON_GLD", "POKEMON_SLV", "PM_CRYSTAL"].iter().any(|t| title.starts_with(t))
}

/// The four-character Link code of a GB/GBC header. GBA codes never start
/// with a digit, so a Game Boy never meets a GBA on the network:
/// "0P"/"0Q" + 2 is Pokémon (overseas/Japan) and may link with another
/// Pokémon cart of its region; "1" + 3 is any other game, which links with
/// the same ROM only. The rest is a hash of the header, whose checksums
/// tell revisions apart.
fn gb_code(head: &[u8]) -> Option<(String, String)> {
    let head = head.get(..GB_HEADER)?;
    let checksum = head[0x134..0x14d].iter()
        .fold(0u8, |c, b| c.wrapping_sub(*b).wrapping_sub(1));
    // The boot ROM refuses a cart whose header checksum is wrong, so a real
    // cart always passes; a GBA image or random data almost never does.
    if head[0x104..0x108] != [0xce, 0xed, 0x66, 0x66] || head[0x14d] != checksum {
        return None;
    }
    let title: String = head[0x134..0x144].iter()
        .take_while(|b| (0x20..0x7f).contains(*b))
        .map(|b| *b as char).collect::<String>().trim().to_string();
    if title.is_empty() { return None; }
    let hash = head[0x134..GB_HEADER].iter()
        .fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(*b)).wrapping_mul(0x0100_0193));
    let digit = |n: u32| BASE36[(n % 36) as usize] as char;
    let code = if gb_pokemon(&title) {
        let region = if head[0x14a] == 0 { 'Q' } else { 'P' };
        format!("0{region}{}{}", digit(hash), digit(hash / 36))
    } else {
        format!("1{}{}{}", digit(hash), digit(hash / 36), digit(hash / 1296))
    };
    Some((code, title))
}

/// A minimal GB/GBC image with a valid header, for tests.
#[cfg(test)]
pub(crate) fn test_gb_rom(title: &str, japan: bool, size: usize, seed: u8) -> Vec<u8> {
    let mut rom = vec![seed; size.max(GB_HEADER)];
    rom[0x104..0x108].copy_from_slice(&[0xce, 0xed, 0x66, 0x66]);
    rom[0x134..0x144].fill(0);
    rom[0x134..0x134 + title.len()].copy_from_slice(title.as_bytes());
    rom[0x14a] = if japan { 0 } else { 1 };
    rom[0x14d] = rom[0x134..0x14d].iter()
        .fold(0u8, |c, b| c.wrapping_sub(*b).wrapping_sub(1));
    rom
}

pub fn is_gb_code(code: &[u8]) -> bool {
    matches!(code.first(), Some(b'0' | b'1'))
}

/// A NES, SNES, Mega Drive, PC Engine or Neo Geo cartridge: "2" and three
/// base-36 digits of its image. The two consoles still compare the whole
/// ROM's fingerprint (`home_sha256`) before playing; this code only lets
/// them find each other.
///
/// A ZIP (a FinalBurn Neo set) is known by its files, never by its bytes:
/// slot. caches a set with its files stored (3.2.1-beta6), and one cached
/// before that is stored again later, so two handhelds with the same set
/// could hold differently packed copies and never meet (Siham 2026-11-29,
/// Metal Slug: 2K7J on one KPA, 2GQ7 on the other).
pub fn identify_home(path: &Path) -> io::Result<GbaIdentity> {
    let hash = match zip_listing(path)? {
        Some(listing) => fnv(listing.iter()),
        None => {
            let mut file = File::open(path)?;
            let size = file.metadata()?.len();
            let mut head = Vec::with_capacity(HOME_SAMPLE);
            file.by_ref().take(HOME_SAMPLE as u64).read_to_end(&mut head)?;
            if head.is_empty() {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "empty cartridge"));
            }
            fnv(head.iter().chain(size.to_le_bytes().iter()))
        }
    };
    let digit = |n: u32| BASE36[(n % 36) as usize] as char;
    let title = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(GbaIdentity {
        code: format!("2{}{}{}", digit(hash), digit(hash / 36), digit(hash / 1296)),
        title, clean_header: true,
    })
}

fn fnv<'a>(bytes: impl Iterator<Item = &'a u8>) -> u32 {
    bytes.fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(*b)).wrapping_mul(0x0100_0193))
}

/// The whole-ROM fingerprint two home consoles compare: the SHA-256 of a
/// ZIP's files (see `zip_listing`), else of the file. None when it isn't a
/// ZIP; the caller then hashes the file itself.
pub fn home_zip_sha256(path: &Path) -> io::Result<Option<[u8; 32]>> {
    Ok(zip_listing(path)?.map(|listing| {
        let mut hash = [0u8; 32];
        hash.copy_from_slice(ring::digest::digest(&ring::digest::SHA256, &listing).as_ref());
        hash
    }))
}

/// A ZIP's files as its central directory lists them, whatever their
/// packing: every file's name, CRC-32 and size, sorted by name, first of a
/// name only, folders left out (as slot.'s stored copy keeps them). None
/// when the file isn't a ZIP.
pub fn zip_listing(path: &Path) -> io::Result<Option<Vec<u8>>> {
    use std::io::{Seek, SeekFrom};
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut magic = [0u8; 4];
    if size < 22 || file.read_exact(&mut magic).is_err() || magic != *b"PK\x03\x04" {
        return Ok(None);
    }
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "ZIP central directory unreadable");
    // The end record is in the last 64 KiB + 22 bytes (its comment's room).
    let tail_len = size.min(65_557);
    file.seek(SeekFrom::Start(size - tail_len))?;
    let mut tail = vec![0u8; tail_len as usize];
    file.read_exact(&mut tail)?;
    let end = (0..=tail.len() - 22).rev()
        .find(|&i| tail[i..i + 4] == *b"PK\x05\x06").ok_or_else(bad)?;
    let le16 = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as usize;
    let le32 = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let count = le16(&tail, end + 10);
    let dir_size = le32(&tail, end + 12) as u64;
    let dir_at = le32(&tail, end + 16) as u64;
    if dir_size > 16 * 1024 * 1024 || dir_at.checked_add(dir_size).is_none_or(|e| e > size) {
        return Err(bad());
    }
    file.seek(SeekFrom::Start(dir_at))?;
    let mut dir = vec![0u8; dir_size as usize];
    file.read_exact(&mut dir)?;
    let mut files: Vec<(Vec<u8>, u32, u32)> = Vec::with_capacity(count);
    let mut seen = std::collections::HashSet::new();
    let mut at = 0usize;
    for _ in 0..count {
        if at + 46 > dir.len() || dir[at..at + 4] != *b"PK\x01\x02" { return Err(bad()); }
        let (name_len, extra, comment) = (le16(&dir, at + 28), le16(&dir, at + 30), le16(&dir, at + 32));
        let name_end = at + 46 + name_len;
        if name_end > dir.len() { return Err(bad()); }
        let name = dir[at + 46..name_end].to_vec();
        if !name.ends_with(b"/") && seen.insert(name.clone()) {
            files.push((name, le32(&dir, at + 16), le32(&dir, at + 24)));
        }
        at = name_end + extra + comment;
    }
    if files.is_empty() { return Err(bad()); }
    files.sort();
    let mut listing = b"slot-zip-1\0".to_vec();
    for (name, crc, len) in files {
        listing.extend_from_slice(&(name.len() as u32).to_le_bytes());
        listing.extend_from_slice(&name);
        listing.extend_from_slice(&crc.to_le_bytes());
        listing.extend_from_slice(&len.to_le_bytes());
    }
    Ok(Some(listing))
}

const HOME_SAMPLE: usize = 256 * 1024;

pub fn identify_gb(path: &Path) -> io::Result<GbaIdentity> {
    let mut head = [0u8; GB_HEADER];
    File::open(path)?.read_exact(&mut head)?;
    let (code, title) = gb_code(&head).ok_or_else(||
        io::Error::new(io::ErrorKind::InvalidData, "invalid GB/GBC header"))?;
    Ok(GbaIdentity { code, title, clean_header: true })
}

/// The Link code a whole ROM image carries, read the same way as its header
/// was when the code was negotiated.
pub fn rom_code(rom: &[u8], gb: bool) -> Option<[u8; 4]> {
    if gb {
        gb_code(rom)?.0.as_bytes().try_into().ok()
    } else {
        rom.get(0xac..0xb0)?.try_into().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_gba_header_is_network_identifier() {
        let mut head = [0u8; 0xb3];
        head[0xa0..0xac].copy_from_slice(b"POKEMON FIRE");
        head[0xac..0xb0].copy_from_slice(b"BPRE");
        head[3] = 0xea;
        head[0xb2] = 0x96;
        let id = parse(&head).unwrap();
        assert_eq!(id.code, "BPRE");
        assert_eq!(id.title, "POKEMON FIRE");
        assert!(id.clean_header);
        head[0xb2] = 0;
        assert!(!parse(&head).unwrap().clean_header);
    }
    #[test]
    fn empty_invalid_and_short_headers_are_rejected_without_guessing() {
        assert!(parse(&[]).is_err());
        let mut head = [0u8; 0xb3];
        head[0xa0..0xa4].copy_from_slice(b"GAME");
        head[0xac..0xb0].copy_from_slice(b"bpre");
        assert!(parse(&head).is_err());
        head[0xac..0xb0].copy_from_slice(b"BPRE");
        head[0xa0..0xa4].fill(0);
        assert!(parse(&head).is_err());
    }

    fn gb_head(title: &str, japan: bool) -> Vec<u8> {
        test_gb_rom(title, japan, GB_HEADER, 0)
    }

    #[test]
    fn gb_codes_never_look_like_gba_codes_and_follow_the_header() {
        let tetris = gb_head("TETRIS", false);
        let (code, title) = gb_code(&tetris).unwrap();
        assert_eq!(title, "TETRIS");
        assert!(code.starts_with('1') && code.len() == 4);
        assert!(game_code(&code).is_some(), "a GB code must pass the wire check");
        assert!(is_gb_code(code.as_bytes()) && !is_gb_code(b"BPRE"));
        assert_eq!(rom_code(&tetris, true), Some(code.as_bytes().try_into().unwrap()));
        let mut revision = tetris.clone();
        revision[0x14c] = 1;
        revision[0x14d] = revision[0x14d].wrapping_sub(1);
        assert_ne!(gb_code(&revision).unwrap().0, code, "a revision is another ROM");
    }

    #[test]
    fn pokemon_carts_share_a_family_per_region() {
        for title in ["POKEMON RED", "POKEMON BLUE", "POKEMON YELLOW", "POKEMON_GLDAAUE",
                      "POKEMON_SLVAAXF", "PM_CRYSTALBYTE"] {
            assert!(gb_code(&gb_head(title, false)).unwrap().0.starts_with("0P"), "{title}");
            assert!(gb_code(&gb_head(title, true)).unwrap().0.starts_with("0Q"), "{title}");
        }
        assert!(gb_code(&gb_head("POKEMON PINBALL", false)).unwrap().0.starts_with('1'));
    }

    #[test]
    fn non_gb_data_has_no_gb_code() {
        let mut bad = gb_head("TETRIS", false);
        bad[0x14d] ^= 1;
        assert!(gb_code(&bad).is_none(), "wrong header checksum");
        assert!(gb_code(&[0u8; 0x100]).is_none(), "too short");
        assert!(gb_code(&gb_head("", false)).is_none(), "no title");
    }

    /// A ZIP of `files`, each packed with `method` (0 stored, 8 deflate:
    /// the bytes differ, the listing doesn't), `extra` bytes in each header.
    fn zip(files: &[(&str, &[u8])], method: u16, extra: &[u8]) -> Vec<u8> {
        let crc = |d: &[u8]| { let mut c = flate2::Crc::new(); c.update(d); c.sum() };
        let (mut out, mut dir) = (Vec::new(), Vec::new());
        for (name, data) in files {
            let packed = if method == 8 {
                use std::io::Write;
                let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
                e.write_all(data).unwrap();
                e.finish().unwrap()
            } else { data.to_vec() };
            let at = out.len() as u32;
            let mut head = |sig: &[u8], central: bool| {
                let mut h = sig.to_vec();
                if central { h.extend_from_slice(&20u16.to_le_bytes()); }
                h.extend_from_slice(&20u16.to_le_bytes());
                h.extend_from_slice(&0u16.to_le_bytes());
                h.extend_from_slice(&method.to_le_bytes());
                h.extend_from_slice(&[0x21, 0x60, 0x7d, 0x5b]); // time, date
                h.extend_from_slice(&crc(data).to_le_bytes());
                h.extend_from_slice(&(packed.len() as u32).to_le_bytes());
                h.extend_from_slice(&(data.len() as u32).to_le_bytes());
                h.extend_from_slice(&(name.len() as u16).to_le_bytes());
                h.extend_from_slice(&(extra.len() as u16).to_le_bytes());
                if central {
                    h.extend_from_slice(&[0; 10]); // comment, disk, attributes
                    h.extend_from_slice(&at.to_le_bytes());
                }
                h.extend_from_slice(name.as_bytes());
                h.extend_from_slice(extra);
                h
            };
            out.extend(head(b"PK\x03\x04", false));
            dir.extend(head(b"PK\x01\x02", true));
            out.extend_from_slice(&packed);
        }
        let dir_at = out.len() as u32;
        out.extend_from_slice(&dir);
        out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(dir.len() as u32).to_le_bytes());
        out.extend_from_slice(&dir_at.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn a_neo_geo_set_has_one_code_however_it_is_packed() {
        let dir = tempfile::tempdir().unwrap();
        let chips: [(&str, &[u8]); 3] = [("201-p1.p1", &[7u8; 5000]), ("201-s1.s1", &[3u8; 900]),
            ("201-c1.c1", b"sprites sprites sprites")];
        let deflated = dir.path().join("mslug.zip");
        let stored = dir.path().join("cached.zip");
        std::fs::write(&deflated, zip(&chips, 8, b"")).unwrap();
        // slot.'s cache: the same chips stored, in another order, other extras.
        let mut reordered = chips;
        reordered.reverse();
        std::fs::write(&stored, zip(&reordered, 0, b"UT\x05\0\x01\0\0\0\0")).unwrap();
        assert_ne!(std::fs::read(&deflated).unwrap(), std::fs::read(&stored).unwrap());
        let (a, b) = (identify_home(&deflated).unwrap(), identify_home(&stored).unwrap());
        assert_eq!(a.code, b.code);
        assert!(a.code.starts_with('2') && game_code(&a.code).is_some());
        assert_eq!(home_zip_sha256(&deflated).unwrap(), home_zip_sha256(&stored).unwrap());
        assert!(home_zip_sha256(&deflated).unwrap().is_some());
        // Another set (one chip changed) is another game.
        let other = dir.path().join("mslugx.zip");
        std::fs::write(&other, zip(&[("201-p1.p1", &[8u8; 5000])], 0, b"")).unwrap();
        assert_ne!(identify_home(&other).unwrap().code, a.code);
        // A plain ROM is no ZIP: the file itself, as before.
        let sfc = dir.path().join("game.sfc");
        std::fs::write(&sfc, vec![1u8; 4096]).unwrap();
        assert!(home_zip_sha256(&sfc).unwrap().is_none());
    }

    #[test]
    fn a_broken_zip_has_no_listing() {
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("bad.zip");
        std::fs::write(&bad, b"PK\x03\x04 no directory here at all, just bytes").unwrap();
        assert!(zip_listing(&bad).is_err());
        assert!(identify_home(&bad).is_err());
    }

    #[test]
    fn home_cartridges_have_their_own_codes() {
        let dir = std::env::temp_dir().join(format!("slot-home-code-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.sfc"), dir.join("b.sfc"));
        std::fs::write(&a, vec![1u8; 4096]).unwrap();
        std::fs::write(&b, vec![2u8; 4096]).unwrap();
        let (x, y) = (identify_home(&a).unwrap(), identify_home(&b).unwrap());
        assert!(x.code.starts_with('2') && game_code(&x.code).is_some());
        assert_ne!(x.code, y.code);
        assert_eq!(x.code, identify_home(&a).unwrap().code);
        assert!(!is_gb_code(x.code.as_bytes()));
        std::fs::remove_dir_all(dir).unwrap();
    }
}