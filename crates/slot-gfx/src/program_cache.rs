//! Linked shader programs kept on disk (3.2.1 perf). The first use of a
//! game shader in a session compiled it on the GL thread while the cart was
//! seated (265 ms for fake-08's Sharp Bilinear on the KPA), and Android's own
//! shader cache is emptied by every app update. A program the driver handed
//! back is loaded again next time instead; one the driver refuses (another
//! driver, another source) is compiled as before.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
static DRIVER: Mutex<String> = Mutex::new(String::new());
static USABLE: AtomicBool = AtomicBool::new(false);
static TIDIED: AtomicBool = AtomicBool::new(false);
const MAGIC: &[u8; 4] = b"SLPB";
const HEADER: usize = 16;
/// More programs than slot. has variants: old sources pile up, start again.
const MOST_FILES: usize = 400;

/// Where the programs are kept (app-private Cache folder).
pub fn set_dir(dir: PathBuf) {
    *DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir);
}

/// At GL load: whether this context hands programs back (OpenGL ES 3), and
/// the driver they belong to.
pub(crate) fn on_load(version: &str) {
    let es3 = version.strip_prefix("OpenGL ES ")
        .and_then(|v| v.chars().next())
        .and_then(|c| c.to_digit(10))
        .is_some_and(|major| major >= 3);
    let mut usable = es3 && gl::ProgramBinary::is_loaded() && gl::GetProgramBinary::is_loaded()
        && gl::ProgramParameteri::is_loaded();
    if usable {
        let mut formats = 0;
        unsafe { gl::GetIntegerv(gl::NUM_PROGRAM_BINARY_FORMATS, &mut formats) };
        usable = formats > 0;
    }
    let renderer = unsafe { gl::GetString(gl::RENDERER) };
    let renderer = if renderer.is_null() { String::new() } else {
        unsafe { std::ffi::CStr::from_ptr(renderer as *const std::ffi::c_char) }.to_string_lossy().into_owned()
    };
    *DRIVER.lock().unwrap_or_else(|e| e.into_inner()) = format!("{version}\n{renderer}");
    USABLE.store(usable, Ordering::Relaxed);
}

/// The graphics chip as its driver names itself ("Adreno (TM) 830"), empty
/// before GL has loaded.
pub fn renderer() -> String {
    DRIVER.lock().unwrap_or_else(|e| e.into_inner())
        .split_once('\n').map(|(_, renderer)| renderer.to_string()).unwrap_or_default()
}

fn fnv(seed: u64, parts: &[&[u8]]) -> u64 {
    let mut h = seed;
    for part in parts {
        for &b in part.iter().chain(std::iter::once(&0xff)) {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    h
}

pub(crate) struct Key {
    path: PathBuf,
    check: u64,
}

/// The file for this program on this driver, when programs can be kept.
pub(crate) fn key(vert: &str, frag: &str) -> Option<Key> {
    if !USABLE.load(Ordering::Relaxed) { return None; }
    let dir = DIR.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    let driver = DRIVER.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if !TIDIED.swap(true, Ordering::Relaxed) { tidy(&dir, &driver); }
    let parts = [driver.as_bytes(), vert.as_bytes(), frag.as_bytes()];
    let name = fnv(0xcbf29ce484222325, &parts);
    let check = fnv(0x9e3779b97f4a7c15, &parts);
    Some(Key { path: dir.join(format!("{name:016x}.bin")), check })
}

/// Once a session: another driver (a system update) or too many files
/// start the folder again.
fn tidy(dir: &std::path::Path, driver: &str) {
    let mark = dir.join("driver.txt");
    let same = std::fs::read_to_string(&mark).is_ok_and(|kept| kept == driver);
    let files = std::fs::read_dir(dir).map(|d| d.count()).unwrap_or(0);
    if same && files <= MOST_FILES { return; }
    let _ = std::fs::remove_dir_all(dir);
    if std::fs::create_dir_all(dir).is_ok() {
        let _ = std::fs::write(&mark, driver);
    }
}

/// The kept program, linked; None when there is none or the driver refuses
/// it (the file is then dropped and the program compiled).
pub(crate) fn load(key: &Key) -> Option<gl::types::GLuint> {
    let bytes = std::fs::read(&key.path).ok()?;
    let header_ok = bytes.len() > HEADER && &bytes[..4] == MAGIC
        && bytes[8..16].try_into().map(u64::from_le_bytes).ok() == Some(key.check);
    if !header_ok {
        let _ = std::fs::remove_file(&key.path);
        return None;
    }
    let format = u32::from_le_bytes(bytes[4..8].try_into().ok()?);
    let binary = &bytes[HEADER..];
    unsafe {
        let p = gl::CreateProgram();
        gl::ProgramBinary(p, format, binary.as_ptr() as *const std::ffi::c_void, binary.len() as i32);
        let mut ok = 0;
        gl::GetProgramiv(p, gl::LINK_STATUS, &mut ok);
        if ok == 0 {
            gl::DeleteProgram(p);
            while gl::GetError() != gl::NO_ERROR {}
            let _ = std::fs::remove_file(&key.path);
            return None;
        }
        Some(p)
    }
}

/// Before linking: the driver keeps the program's binary for keep().
pub(crate) fn retrievable(program: gl::types::GLuint) {
    unsafe { gl::ProgramParameteri(program, gl::PROGRAM_BINARY_RETRIEVABLE_HINT, gl::TRUE as i32) };
}

/// After a link: the program's binary, written to disk off the GL thread.
pub(crate) fn keep(key: Key, program: gl::types::GLuint) {
    let mut len = 0;
    unsafe { gl::GetProgramiv(program, gl::PROGRAM_BINARY_LENGTH, &mut len) };
    if len <= 0 { return; }
    let mut bytes = vec![0u8; HEADER + len as usize];
    let (mut written, mut format) = (0, 0);
    unsafe {
        gl::GetProgramBinary(program, len, &mut written, &mut format,
            bytes[HEADER..].as_mut_ptr() as *mut std::ffi::c_void);
    }
    if written <= 0 {
        unsafe { while gl::GetError() != gl::NO_ERROR {} }
        return;
    }
    bytes.truncate(HEADER + written as usize);
    bytes[..4].copy_from_slice(MAGIC);
    bytes[4..8].copy_from_slice(&format.to_le_bytes());
    bytes[8..16].copy_from_slice(&key.check.to_le_bytes());
    let _ = std::thread::Builder::new().name("slot-programs".into()).spawn(move || {
        let Some(dir) = key.path.parent() else { return };
        if std::fs::create_dir_all(dir).is_err() { return; }
        let part = key.path.with_extension("part");
        if std::fs::write(&part, &bytes).is_ok() {
            let _ = std::fs::rename(&part, &key.path);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_follows_driver_and_sources() {
        let a = fnv(1, &[b"ES 3.2", b"v", b"f"]);
        assert_eq!(a, fnv(1, &[b"ES 3.2", b"v", b"f"]));
        assert_ne!(a, fnv(1, &[b"ES 3.1", b"v", b"f"]));
        assert_ne!(a, fnv(1, &[b"ES 3.2", b"vf", b""]));
        assert_ne!(a, fnv(2, &[b"ES 3.2", b"v", b"f"]));
    }

    #[test]
    fn tidy_starts_again_for_another_driver() {
        let dir = std::env::temp_dir().join(format!("slot-programs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("driver.txt"), "old").unwrap();
        std::fs::write(dir.join("0.bin"), "x").unwrap();
        tidy(&dir, "old");
        assert!(dir.join("0.bin").exists());
        tidy(&dir, "new");
        assert!(!dir.join("0.bin").exists());
        assert_eq!(std::fs::read_to_string(dir.join("driver.txt")).unwrap(), "new");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
