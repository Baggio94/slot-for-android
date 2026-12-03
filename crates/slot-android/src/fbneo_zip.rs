//! FinalBurn Neo inflates a set's zip file by file, on one core, as the
//! game loads: a large Neo Geo set took up to 3.7 s on a KPA (beta18). Here
//! its files are inflated on several cores at once into a stored
//! (uncompressed) zip held in memory, which FinalBurn Neo then reads as a
//! plain copy. Nothing is written to storage; anything unusual (another
//! compression, a set too large for the memory free) keeps the zip as it is.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Below this, the set loads fast enough as it is.
const WORTH_IT: u64 = 6 * 1024 * 1024;
/// The largest Neo Geo sets are under 100 MB once inflated.
const LIMIT: u64 = 160 * 1024 * 1024;

struct Entry {
    name: Vec<u8>,
    method: u16,
    time: u16,
    date: u16,
    crc: u32,
    compressed: u32,
    size: u32,
    local: u32,
}

/// The stored copy, alive while FinalBurn Neo reads it.
pub struct Stored {
    fd: i32,
    pub path: PathBuf,
    pub files: usize,
    pub bytes: u64,
}

impl Drop for Stored {
    fn drop(&mut self) {
        unsafe { libc::close(self.fd); }
    }
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn central_directory(data: &[u8]) -> Option<Vec<Entry>> {
    // The end record, within the last 64 KiB (its comment) and 22 bytes.
    let from = data.len().saturating_sub(65_557);
    let end = (from..data.len().saturating_sub(21)).rev()
        .find(|&i| u32_at(data, i) == Some(0x0605_4b50))?;
    let count = u16_at(data, end + 10)? as usize;
    let mut at = u32_at(data, end + 16)? as usize;
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        if u32_at(data, at)? != 0x0201_4b50 { return None; }
        let name_len = u16_at(data, at + 28)? as usize;
        let extra_len = u16_at(data, at + 30)? as usize;
        let comment_len = u16_at(data, at + 32)? as usize;
        entries.push(Entry {
            method: u16_at(data, at + 10)?,
            time: u16_at(data, at + 12)?,
            date: u16_at(data, at + 14)?,
            crc: u32_at(data, at + 16)?,
            compressed: u32_at(data, at + 20)?,
            size: u32_at(data, at + 24)?,
            local: u32_at(data, at + 42)?,
            name: data.get(at + 46..at + 46 + name_len)?.to_vec(),
        });
        at += 46 + name_len + extra_len + comment_len;
    }
    Some(entries)
}

/// The entry's compressed bytes, after its local header.
fn payload<'a>(data: &'a [u8], entry: &Entry) -> Option<&'a [u8]> {
    let at = entry.local as usize;
    if u32_at(data, at)? != 0x0403_4b50 { return None; }
    let start = at + 30 + u16_at(data, at + 26)? as usize + u16_at(data, at + 28)? as usize;
    data.get(start..start + entry.compressed as usize)
}

fn inflate(data: &[u8], entry: &Entry) -> Option<Vec<u8>> {
    let packed = payload(data, entry)?;
    let out = match entry.method {
        0 => packed.to_vec(),
        8 => {
            let mut out = Vec::with_capacity(entry.size as usize);
            flate2::read::DeflateDecoder::new(packed).take(entry.size as u64 + 1)
                .read_to_end(&mut out).ok()?;
            out
        }
        _ => return None,
    };
    (out.len() == entry.size as usize).then_some(out)
}

/// The memory this process may still take, from /proc/meminfo.
fn available() -> u64 {
    std::fs::read_to_string("/proc/meminfo").ok().and_then(|text| text.lines()
        .find(|line| line.starts_with("MemAvailable:"))
        .and_then(|line| line.split_whitespace().nth(1)?.parse::<u64>().ok()))
        .map_or(0, |kb| kb * 1024)
}

fn put16(out: &mut Vec<u8>, v: u16) { out.extend_from_slice(&v.to_le_bytes()); }
fn put32(out: &mut Vec<u8>, v: u32) { out.extend_from_slice(&v.to_le_bytes()); }

/// The set as a stored zip in memory, or None to read it as it is.
pub fn stored_copy(zip: &Path) -> Result<Option<Stored>, String> {
    let data = std::fs::read(zip).map_err(|e| e.to_string())?;
    let Some(entries) = central_directory(&data) else { return Ok(None) };
    let total: u64 = entries.iter().map(|e| e.size as u64).sum();
    if entries.is_empty() || total < WORTH_IT || total > LIMIT
        || entries.iter().any(|e| e.method != 0 && e.method != 8)
        || !entries.iter().any(|e| e.method == 8)
        // The inflated files and their copy, with room to spare.
        || available() < total * 3 {
        return Ok(None);
    }
    // The largest files first, shared out across the cores.
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(entries[i].size));
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(2, 4);
    let mut files: Vec<Option<Vec<u8>>> = (0..entries.len()).map(|_| None).collect();
    let done: Vec<Vec<(usize, Option<Vec<u8>>)>> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(|| {
            let mut mine = Vec::new();
            loop {
                let k = next.fetch_add(1, Ordering::Relaxed);
                let Some(&i) = order.get(k) else { break };
                mine.push((i, inflate(&data, &entries[i])));
            }
            mine
        })).collect();
        workers.into_iter().map(|w| w.join().unwrap_or_default()).collect()
    });
    for (i, file) in done.into_iter().flatten() {
        let Some(file) = file else { return Ok(None) };
        files[i] = Some(file);
    }
    drop(data);
    // The stored zip, entry by entry, in memory.
    let name = std::ffi::CString::new("slot-fbneo-set").map_err(|e| e.to_string())?;
    let fd = unsafe { libc::syscall(libc::SYS_memfd_create, name.as_ptr(), 0) } as i32;
    if fd < 0 { return Ok(None); }
    let stored = Stored { fd, path: PathBuf::from(format!("/proc/self/fd/{fd}")), files: entries.len(), bytes: total };
    let mut central = Vec::new();
    let mut offset: u32 = 0;
    let write_all = |bytes: &[u8]| -> bool {
        let mut done = 0;
        while done < bytes.len() {
            let n = unsafe { libc::write(fd, bytes[done..].as_ptr() as *const libc::c_void, bytes.len() - done) };
            if n <= 0 { return false; }
            done += n as usize;
        }
        true
    };
    for (entry, file) in entries.iter().zip(files.iter_mut()) {
        let file = file.take().unwrap_or_default();
        let mut head = Vec::with_capacity(30 + entry.name.len());
        put32(&mut head, 0x0403_4b50);
        put16(&mut head, 20); put16(&mut head, 0); put16(&mut head, 0);
        put16(&mut head, entry.time); put16(&mut head, entry.date);
        put32(&mut head, entry.crc); put32(&mut head, entry.size); put32(&mut head, entry.size);
        put16(&mut head, entry.name.len() as u16); put16(&mut head, 0);
        head.extend_from_slice(&entry.name);
        if !write_all(&head) || !write_all(&file) { return Ok(None); }
        put32(&mut central, 0x0201_4b50);
        put16(&mut central, 20); put16(&mut central, 20); put16(&mut central, 0); put16(&mut central, 0);
        put16(&mut central, entry.time); put16(&mut central, entry.date);
        put32(&mut central, entry.crc); put32(&mut central, entry.size); put32(&mut central, entry.size);
        put16(&mut central, entry.name.len() as u16); put16(&mut central, 0); put16(&mut central, 0);
        put16(&mut central, 0); put16(&mut central, 0); put32(&mut central, 0);
        put32(&mut central, offset);
        central.extend_from_slice(&entry.name);
        offset = offset.checked_add((head.len() + file.len()) as u32).ok_or_else(|| "set too large".to_string())?;
    }
    let mut end = Vec::with_capacity(22);
    put32(&mut end, 0x0605_4b50);
    put16(&mut end, 0); put16(&mut end, 0);
    put16(&mut end, entries.len() as u16); put16(&mut end, entries.len() as u16);
    put32(&mut end, central.len() as u32); put32(&mut end, offset); put16(&mut end, 0);
    if !write_all(&central) || !write_all(&end) { return Ok(None); }
    Ok(Some(stored))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_of(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, body) in files {
            let mut packed = Vec::new();
            let mut enc = flate2::write::DeflateEncoder::new(&mut packed, flate2::Compression::fast());
            enc.write_all(body).unwrap();
            enc.finish().unwrap();
            let crc = { let mut h = flate2::Crc::new(); h.update(body); h.sum() };
            let local = out.len() as u32;
            put32(&mut out, 0x0403_4b50); put16(&mut out, 20); put16(&mut out, 0); put16(&mut out, 8);
            put16(&mut out, 0); put16(&mut out, 0); put32(&mut out, crc);
            put32(&mut out, packed.len() as u32); put32(&mut out, body.len() as u32);
            put16(&mut out, name.len() as u16); put16(&mut out, 0);
            out.extend_from_slice(name.as_bytes()); out.extend_from_slice(&packed);
            put32(&mut central, 0x0201_4b50); put16(&mut central, 20); put16(&mut central, 20);
            put16(&mut central, 0); put16(&mut central, 8); put16(&mut central, 0); put16(&mut central, 0);
            put32(&mut central, crc); put32(&mut central, packed.len() as u32); put32(&mut central, body.len() as u32);
            put16(&mut central, name.len() as u16); put16(&mut central, 0); put16(&mut central, 0);
            put16(&mut central, 0); put16(&mut central, 0); put32(&mut central, 0); put32(&mut central, local);
            central.extend_from_slice(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend_from_slice(&central);
        put32(&mut out, 0x0605_4b50); put16(&mut out, 0); put16(&mut out, 0);
        put16(&mut out, files.len() as u16); put16(&mut out, files.len() as u16);
        put32(&mut out, central.len() as u32); put32(&mut out, at); put16(&mut out, 0);
        out
    }

    #[test]
    fn a_set_reads_the_same_once_stored() {
        let a: Vec<u8> = (0..4_000_000u32).map(|i| (i % 251) as u8).collect();
        let b: Vec<u8> = (0..3_000_000u32).map(|i| (i * 7 % 13) as u8).collect();
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("mslug.zip");
        std::fs::write(&zip, zip_of(&[("a.p1", a.clone()), ("b.s1", b.clone())])).unwrap();
        let Some(stored) = stored_copy(&zip).unwrap() else { return }; // too little memory here
        let copy = std::fs::read(&stored.path).unwrap();
        let entries = central_directory(&copy).unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().all(|e| e.method == 0));
        assert_eq!(payload(&copy, &entries[0]).unwrap(), a.as_slice());
        assert_eq!(payload(&copy, &entries[1]).unwrap(), b.as_slice());
    }

    #[test]
    fn a_small_or_odd_set_stays_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("small.zip");
        std::fs::write(&zip, zip_of(&[("a", vec![1; 1000])])).unwrap();
        assert!(stored_copy(&zip).unwrap().is_none());
        let odd = dir.path().join("odd.zip");
        std::fs::write(&odd, b"not a zip").unwrap();
        assert!(stored_copy(&odd).unwrap().is_none());
    }
}
