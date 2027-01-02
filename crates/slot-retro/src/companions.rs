//! Files a game reads beside its ROM while it plays: an MSU-1 hack's data
//! and CD soundtrack (Snes9x). They stay where the player put them, often
//! hundreds of megabytes: Android opened them, and the core reads them
//! through libretro's file interface (VFS), which it falls back to when its
//! own open() of "<rom>-3.pcm" beside the cached ROM finds nothing.

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_uint, c_void, CStr};
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

/// The open files, by the name the core looks for.
pub type Companions = HashMap<String, Arc<File>>;

static CURRENT: Mutex<Option<Arc<Companions>>> = Mutex::new(None);

/// The next game's files, before its core opens. Run-Ahead's second core
/// reads the same ones; they are closed with the game.
pub fn set_companions(files: Companions) {
    *CURRENT.lock().unwrap_or_else(PoisonError::into_inner) =
        (!files.is_empty()).then(|| Arc::new(files));
}

pub(crate) fn current() -> Option<Arc<Companions>> {
    CURRENT.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Does the game playing read some?
pub fn has_companions() -> bool { current().is_some() }

/// The game that read them is over (another's may already be set).
pub(crate) fn release(files: &Arc<Companions>) {
    let mut current = CURRENT.lock().unwrap_or_else(PoisonError::into_inner);
    if current.as_ref().is_some_and(|now| Arc::ptr_eq(now, files)) { *current = None; }
}

/// One reading of a file: its own place in it.
struct Reading {
    file: Arc<File>,
    size: i64,
    at: i64,
}

/// retro_vfs_interface, version 1.
#[repr(C)]
struct Interface {
    get_path: Option<unsafe extern "C" fn(*mut c_void) -> *const c_char>,
    open: unsafe extern "C" fn(*const c_char, c_uint, c_uint) -> *mut c_void,
    close: unsafe extern "C" fn(*mut c_void) -> c_int,
    size: unsafe extern "C" fn(*mut c_void) -> i64,
    tell: unsafe extern "C" fn(*mut c_void) -> i64,
    seek: unsafe extern "C" fn(*mut c_void, i64, c_int) -> i64,
    read: unsafe extern "C" fn(*mut c_void, *mut c_void, u64) -> i64,
    write: unsafe extern "C" fn(*mut c_void, *const c_void, u64) -> i64,
    flush: unsafe extern "C" fn(*mut c_void) -> c_int,
    remove: Option<unsafe extern "C" fn(*const c_char) -> c_int>,
    rename: Option<unsafe extern "C" fn(*const c_char, *const c_char) -> c_int>,
}

/// retro_vfs_interface_info.
#[repr(C)]
struct InterfaceInfo {
    version: u32,
    interface: *const Interface,
}

const ACCESS_READ: c_uint = 1;
const VERSION: u32 = 1;

static INTERFACE: Interface = Interface {
    get_path: None, open, close, size, tell, seek, read, write, flush,
    remove: None, rename: None,
};

/// GET_VFS_INTERFACE, for a core whose game has such files.
pub(crate) unsafe fn answer(data: *mut c_void) -> bool {
    let Some(info) = (data as *mut InterfaceInfo).as_mut() else { return false };
    if info.version > VERSION { return false; }
    info.version = VERSION;
    info.interface = &INTERFACE;
    true
}

unsafe fn reading<'a>(handle: *mut c_void) -> Option<&'a mut Reading> { (handle as *mut Reading).as_mut() }

unsafe extern "C" fn open(path: *const c_char, mode: c_uint, _hints: c_uint) -> *mut c_void {
    if path.is_null() || mode != ACCESS_READ { return std::ptr::null_mut(); }
    let path = CStr::from_ptr(path).to_string_lossy();
    let file = Path::new(path.as_ref()).file_name().and_then(|name| name.to_str())
        .and_then(|name| crate::libretro::with_companions(|files| files.get(name).cloned()).flatten());
    let Some((file, size)) = file.and_then(|file| {
        let size = i64::try_from(file.metadata().ok()?.len()).ok()?;
        Some((file, size))
    }) else { return std::ptr::null_mut() };
    Box::into_raw(Box::new(Reading { file, size, at: 0 })) as *mut c_void
}

unsafe extern "C" fn close(handle: *mut c_void) -> c_int {
    if handle.is_null() { return -1; }
    drop(Box::from_raw(handle as *mut Reading));
    0
}

unsafe extern "C" fn size(handle: *mut c_void) -> i64 { reading(handle).map_or(-1, |r| r.size) }

unsafe extern "C" fn tell(handle: *mut c_void) -> i64 { reading(handle).map_or(-1, |r| r.at) }

unsafe extern "C" fn seek(handle: *mut c_void, offset: i64, from: c_int) -> i64 {
    let Some(r) = reading(handle) else { return -1 };
    let base = match from { 0 => 0, 1 => r.at, 2 => r.size, _ => return -1 };
    match base.checked_add(offset) {
        Some(at) if at >= 0 => { r.at = at; at }
        _ => -1,
    }
}

unsafe extern "C" fn read(handle: *mut c_void, into: *mut c_void, len: u64) -> i64 {
    let Some(r) = reading(handle) else { return -1 };
    let Ok(len) = usize::try_from(len) else { return -1 };
    if into.is_null() || len == 0 { return 0; }
    let into = std::slice::from_raw_parts_mut(into as *mut u8, len);
    let mut done = 0;
    while done < len {
        match r.file.read_at(&mut into[done..], (r.at + done as i64) as u64) {
            Ok(0) => break,
            Ok(n) => done += n,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) if done == 0 => return -1,
            Err(_) => break,
        }
    }
    r.at += done as i64;
    done as i64
}

unsafe extern "C" fn write(_: *mut c_void, _: *const c_void, _: u64) -> i64 { -1 }

unsafe extern "C" fn flush(_: *mut c_void) -> c_int { 0 }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_from_its_own_place() {
        let path = std::env::temp_dir().join(format!("slot-companion-{}", std::process::id()));
        std::fs::write(&path, b"MSU1abcdef").unwrap();
        let file = Arc::new(File::open(&path).unwrap());
        std::fs::remove_file(&path).unwrap();
        let mut one = Reading { file: file.clone(), size: 10, at: 0 };
        let mut two = Reading { file, size: 10, at: 0 };
        let (one, two) = (&mut one as *mut Reading as *mut c_void, &mut two as *mut Reading as *mut c_void);
        let mut out = [0u8; 8];
        let into = out.as_mut_ptr() as *mut c_void;
        unsafe {
            assert_eq!(seek(one, 0, 2), 10);
            assert_eq!(seek(one, -3, 1), 7);
            assert_eq!(read(one, into, 8), 3);
            assert_eq!(&out[..3], b"def");
            assert_eq!((tell(one), read(one, into, 8)), (10, 0));
            assert_eq!((seek(one, -1, 0), tell(one)), (-1, 10));
            assert_eq!(read(two, into, 4), 4);
            assert_eq!(&out[..4], b"MSU1");
            assert_eq!(write(two, into, 1), -1);
        }
    }

    #[test]
    fn only_the_first_version_is_offered() {
        let mut info = InterfaceInfo { version: 7, interface: std::ptr::null() };
        assert!(!unsafe { answer(&mut info as *mut _ as *mut c_void) });
        assert!(info.interface.is_null());
        info.version = 1;
        assert!(unsafe { answer(&mut info as *mut _ as *mut c_void) });
        assert!(!info.interface.is_null());
    }

    #[test]
    fn a_game_over_leaves_the_next_one_its_files() {
        let files = || Companions::from([("a.msu".to_string(), Arc::new(File::open("/dev/null").unwrap()))]);
        set_companions(files());
        let first = current().unwrap();
        set_companions(files());
        release(&first);
        let second = current().expect("the next game's");
        release(&second);
        assert!(current().is_none());
    }
}
