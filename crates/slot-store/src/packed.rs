//! slot.'s own save states, compressed on the storage in RetroArch's RZIP
//! container (libretro-common's rzip_stream.c, version 1: independent zlib
//! chunks), so RetroArch's tools and slot.'s Android side read them too. A
//! state written before 3.5.0 is the core's bytes as they are: it reads back
//! unchanged.
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::path::Path;

use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};

const HEAD: usize = 20;
const MARK: &[u8; 8] = b"#RZIPv\x01#";
/// RetroArch's own chunk.
const CHUNK: usize = 128 * 1024;
const MAX_CHUNK: usize = 64 * 1024 * 1024;
const MAX_STATE: usize = 65 * 1024 * 1024;
/// Under a storage block, compressing frees nothing.
const MIN: usize = 4096;
/// Under this many chunks, one thread is as quick.
const MANY: usize = 8;

/// The state as it goes to the storage: compressed when that is smaller.
pub fn pack_state(state: &[u8]) -> Vec<u8> {
    if state.len() < MIN || state.len() > MAX_STATE { return state.to_vec(); }
    let chunks: Vec<&[u8]> = state.chunks(CHUNK).collect();
    // zlib's fastest level: a PICO-8 state (33 MB) goes down to a third.
    let Ok(packed) = in_parallel(&chunks, |chunk| {
        let mut out = ZlibEncoder::new(Vec::with_capacity(chunk.len() / 2), Compression::fast());
        out.write_all(chunk)?;
        out.finish()
    }) else { return state.to_vec() };
    let size = HEAD + packed.iter().map(|c| c.len() + 4).sum::<usize>();
    if size >= state.len() { return state.to_vec(); }
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(MARK);
    out.extend_from_slice(&(CHUNK as u32).to_le_bytes());
    out.extend_from_slice(&(state.len() as u64).to_le_bytes());
    for chunk in packed {
        out.extend_from_slice(&(chunk.len() as u32).to_le_bytes());
        out.extend_from_slice(&chunk);
    }
    out
}

/// The core's state out of what the storage holds.
pub fn unpack_state(stored: Vec<u8>) -> Result<Vec<u8>> {
    if stored.len() < HEAD || &stored[..8] != MARK { return Ok(stored); }
    let bad = |what: &str| Error::new(ErrorKind::InvalidData, format!("compressed state: {what}"));
    let block = u32::from_le_bytes(stored[8..12].try_into().unwrap()) as usize;
    let total = u64::from_le_bytes(stored[12..HEAD].try_into().unwrap());
    if block == 0 || block > MAX_CHUNK { return Err(bad("invalid chunk size")); }
    if total == 0 || total > MAX_STATE as u64 { return Err(bad("invalid size")); }
    let total = total as usize;
    let mut chunks = Vec::with_capacity(total.div_ceil(block).min(stored.len() / 4));
    let (mut at, mut made) = (HEAD, 0);
    while made < total {
        let head = stored.get(at..at + 4).ok_or_else(|| bad("cut short"))?;
        let len = u32::from_le_bytes(head.try_into().unwrap()) as usize;
        at += 4;
        let expected = block.min(total - made);
        chunks.push((stored.get(at..at.saturating_add(len)).ok_or_else(|| bad("cut short"))?, expected));
        at += len;
        made += expected;
    }
    if at != stored.len() { return Err(bad("data after its end")); }
    let parts = in_parallel(&chunks, |&(chunk, expected)| {
        let mut out = Vec::with_capacity(expected);
        // One byte more than expected, to see a chunk that holds too much;
        // reading to the end checks zlib's checksum.
        ZlibDecoder::new(chunk).take(expected as u64 + 1).read_to_end(&mut out)?;
        if out.len() != expected { return Err(bad("a chunk of the wrong size")); }
        Ok(out)
    })?;
    Ok(parts.concat())
}

/// How big the state in this file is once out of its compression, without
/// reading more than the file's head.
pub fn state_len(path: &Path) -> Result<u64> {
    let mut file = std::fs::File::open(path)?;
    let mut head = [0; HEAD];
    match file.read_exact(&mut head) {
        Ok(()) if &head[..8] == MARK => Ok(u64::from_le_bytes(head[12..].try_into().unwrap())),
        Ok(()) => Ok(file.metadata()?.len()),
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => Ok(file.metadata()?.len()),
        Err(e) => Err(e),
    }
}

/// `work` on every item, in order, on up to four cores when there are many.
fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> Result<R> + Sync) -> Result<Vec<R>> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(4);
    if items.len() < MANY || threads < 2 { return items.iter().map(work).collect(); }
    let work = &work;
    std::thread::scope(|scope| {
        let parts: Vec<_> = items.chunks(items.len().div_ceil(threads))
            .map(|part| scope.spawn(move || part.iter().map(work).collect::<Result<Vec<R>>>()))
            .collect();
        let mut out = Vec::with_capacity(items.len());
        for part in parts {
            out.extend(part.join().map_err(|_| Error::other("compressed state: a worker stopped"))??);
        }
        Ok(out)
    })
}
