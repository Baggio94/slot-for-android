//! The N64's Transfer Pak (3.6.0): a Game Boy cart in the controller, for
//! Pokémon Stadium 1 and 2, Mario Golf, Mario Tennis and Perfect Dark.
//!
//! Android picks the cart (android N64TransferPak.kt): the compatible Game
//! Boy game whose save was played last. It copies that cart beside the N64
//! ROM as `<rom>.gb`, its save as `<rom>.sav` (the core's own names, as in
//! RetroArch), and writes `<rom>.tpak`: the save's path in slot.'s Saves
//! and a print of the bytes it gave. The core then writes `<rom>.sav` as
//! the Game Boy cart's RAM, like the real pak. When the game closes, what
//! changed goes back into the Game Boy game's own save, its RTC kept, the
//! save before kept beside it.

use std::path::{Path, PathBuf};

use slot_store::{atomic_write, Core};

fn side(rom: &Path, ext: &str) -> PathBuf {
    let mut name = rom.as_os_str().to_os_string();
    name.push(".");
    name.push(ext);
    PathBuf::from(name)
}

/// ParaLLEl N64 looks for the cart beside the ROM without its extension
/// (`<stem>.gb`, `<stem>.sav`); Mupen64Plus-Next and Joey64 after it.
fn parallel_side(rom: &Path, ext: &str) -> PathBuf {
    rom.with_extension(ext)
}

fn print(bytes: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The Game Boy save's path and the print of what `<rom>.sav` last held.
fn read_mark(rom: &Path) -> Option<(PathBuf, String)> {
    let text = std::fs::read_to_string(side(rom, "tpak")).ok()?;
    let mut lines = text.lines();
    let save = PathBuf::from(lines.next()?.trim());
    let printed = lines.next()?.trim().to_owned();
    (save.is_absolute() && !printed.is_empty()).then_some((save, printed))
}

fn write_mark(rom: &Path, save: &Path, printed: &str) -> std::io::Result<()> {
    atomic_write(&side(rom, "tpak"), format!("{}\n{printed}\n", save.display()).as_bytes())
}

/// Brings `<rom>.sav` and the Game Boy game's own save together: the one
/// that changed since the last time goes to the other. Both changed (the
/// Game Boy game played after a crash): the newer file wins, the other is
/// kept as `.before-transfer-pak`. Returns false when there is no pak.
pub(super) fn sync(rom: &Path) -> std::io::Result<bool> {
    let Some((save, printed)) = read_mark(rom) else { return Ok(false) };
    let pak_path = side(rom, "sav");
    let pak = std::fs::read(&pak_path)?;
    let own = match std::fs::read(&save) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    let mut prefix = own.iter().copied().take(pak.len()).collect::<Vec<_>>();
    prefix.resize(pak.len(), 0);
    let pak_changed = print(&pak) != printed;
    let own_changed = print(&prefix) != printed;
    let newer = |a: &Path, b: &Path| -> bool {
        let at = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        at(a) >= at(b)
    };
    let to_own = pak_changed && (!own_changed || newer(&pak_path, &save));
    if to_own {
        if !own.is_empty() {
            let mut kept = save.as_os_str().to_os_string();
            kept.push(".before-transfer-pak");
            atomic_write(Path::new(&kept), &own)?;
        }
        // Only the cart's RAM: mGBA's RTC after it stays.
        let mut merged = own;
        if merged.len() < pak.len() {
            merged.resize(pak.len(), 0);
        }
        merged[..pak.len()].copy_from_slice(&pak);
        if let Some(parent) = save.parent() {
            std::fs::create_dir_all(parent)?;
        }
        atomic_write(&save, &merged)?;
        write_mark(rom, &save, &print(&pak))?;
    } else if own_changed {
        atomic_write(&pak_path, &prefix)?;
        write_mark(rom, &save, &print(&prefix))?;
    }
    Ok(true)
}

/// At an N64 launch: the pak's files brought up to date, and ParaLLEl
/// N64's own names linked to them. True when the game has a Game Boy cart
/// in its Transfer Pak.
pub(super) fn open(rom: &Path, which: Core) -> bool {
    if !side(rom, "gb").is_file() {
        return false;
    }
    match sync(rom) {
        Ok(true) => {}
        Ok(false) => return false,
        Err(error) => {
            super::log_launch_timing(&format!("Transfer Pak not plugged: {error}"));
            return false;
        }
    }
    if which == Core::ParallelN64 {
        for ext in ["gb", "sav"] {
            let link = parallel_side(rom, ext);
            let _ = std::fs::remove_file(&link);
            if let Err(error) = std::os::unix::fs::symlink(side(rom, ext), &link) {
                super::log_launch_timing(&format!("Transfer Pak link for ParaLLEl N64: {error}"));
                return false;
            }
        }
    }
    true
}

/// When the game closes: what the N64 game wrote goes back into the Game
/// Boy game's save, and the pak is unplugged, so the next launch picks the
/// cart again.
pub(super) fn close(rom: &Path) {
    match sync(rom) {
        Ok(true) => {
            for path in [side(rom, "gb"), side(rom, "sav"), side(rom, "tpak"),
                         parallel_side(rom, "gb"), parallel_side(rom, "sav")] {
                let _ = std::fs::remove_file(path);
            }
        }
        Ok(false) => {}
        // Kept as it is: the next launch tries again before anything else.
        Err(error) => super::log_launch_timing(&format!("Transfer Pak save not given back: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plug(dir: &Path, own: &[u8], pak_len: usize) -> (PathBuf, PathBuf) {
        let rom = dir.join("0123abcd.z64");
        std::fs::write(&rom, b"n64").unwrap();
        std::fs::write(side(&rom, "gb"), b"gb cart").unwrap();
        let save = dir.join("Saves/mGBA/Pokemon Red.srm");
        std::fs::create_dir_all(save.parent().unwrap()).unwrap();
        std::fs::write(&save, own).unwrap();
        let pak = own[..pak_len].to_vec();
        std::fs::write(side(&rom, "sav"), &pak).unwrap();
        write_mark(&rom, &save, &print(&pak)).unwrap();
        (rom, save)
    }

    #[test]
    fn what_the_n64_game_wrote_goes_back_with_the_rtc_kept() {
        let dir = tempfile::tempdir().unwrap();
        // 8 bytes of cart RAM, then mGBA's RTC.
        let (rom, save) = plug(dir.path(), b"RAMRAMRA-RTC", 8);
        assert!(open(&rom, Core::Mupen64PlusNext));
        std::fs::write(side(&rom, "sav"), b"STADIUM!").unwrap();
        close(&rom);
        assert_eq!(std::fs::read(&save).unwrap(), b"STADIUM!-RTC");
        let mut kept = save.as_os_str().to_os_string();
        kept.push(".before-transfer-pak");
        assert_eq!(std::fs::read(kept).unwrap(), b"RAMRAMRA-RTC");
        assert!(!side(&rom, "gb").exists() && !side(&rom, "tpak").exists());
        // Unchanged: nothing written, nothing kept aside.
        let (rom, save) = plug(dir.path(), b"SAMESAME", 8);
        let before = std::fs::metadata(&save).unwrap().modified().unwrap();
        close(&rom);
        assert_eq!(std::fs::read(&save).unwrap(), b"SAMESAME");
        assert_eq!(std::fs::metadata(&save).unwrap().modified().unwrap(), before);
    }

    #[test]
    fn a_game_boy_save_played_since_comes_into_the_pak() {
        let dir = tempfile::tempdir().unwrap();
        let (rom, save) = plug(dir.path(), b"OLDSAVE!", 8);
        // A crash left the pak plugged, then the Game Boy game was played.
        std::fs::write(&save, b"NEWSAVE!").unwrap();
        assert!(open(&rom, Core::ParallelN64));
        assert_eq!(std::fs::read(side(&rom, "sav")).unwrap(), b"NEWSAVE!");
        // ParaLLEl N64 reads the same files under its own names.
        assert_eq!(std::fs::read(parallel_side(&rom, "sav")).unwrap(), b"NEWSAVE!");
        assert_eq!(std::fs::read(parallel_side(&rom, "gb")).unwrap(), b"gb cart");
        close(&rom);
        assert!(!parallel_side(&rom, "gb").exists());
        assert_eq!(std::fs::read(&save).unwrap(), b"NEWSAVE!");
    }

    #[test]
    fn no_cart_no_pak() {
        let dir = tempfile::tempdir().unwrap();
        let rom = dir.path().join("0123abcd.z64");
        std::fs::write(&rom, b"n64").unwrap();
        assert!(!open(&rom, Core::Mupen64PlusNext));
        close(&rom);
    }
}
