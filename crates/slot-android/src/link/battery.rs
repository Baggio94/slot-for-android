//! The battery beside the state, for cores whose states leave it out.
//!
//! Join plays Host's game from Host's state. The states of Genesis Plus GX,
//! PicoDrive and Mupen64Plus-Next hold the console but not the cartridge's
//! save (nor the N64's Controller Paks): with its own save, Join's console
//! would read other records or files than Host's and drift apart, and what
//! the game wrote meanwhile would stay in Join's battery after the session.
//! For these cores the state that travels, the ones rollback keeps and
//! Join's own game all have the battery behind them.
//!
//! The core's state, the battery, then the battery's length (u32 LE): zero
//! for a cartridge without one, the same on both consoles.
//!
//! It travels zlib packed: an N64's is 17 MB, one or two once packed, and
//! would keep both players waiting on a slow Wi-Fi.
use std::borrow::Cow;
use std::io::{Read, Write};

use slot_retro::{CoreError, RetroCore};

const LENGTH: usize = 4;
const LENGTH_SENT: usize = 8;

/// The core's state, with its battery behind it when `battery`.
pub fn capture(core: &mut dyn RetroCore, battery: bool) -> Result<Vec<u8>, CoreError> {
    let mut state = core.serialize()?;
    if battery {
        let save = core.whole_battery().unwrap_or_default();
        let len = u32::try_from(save.len())
            .map_err(|_| CoreError::State("battery too large".into()))?;
        state.reserve_exact(save.len() + LENGTH);
        state.extend_from_slice(&save);
        state.extend_from_slice(&len.to_le_bytes());
    }
    Ok(state)
}

/// Loads what [capture] made with the same `battery`.
pub fn restore(core: &mut dyn RetroCore, bytes: &[u8], battery: bool) -> Result<(), CoreError> {
    if !battery { return core.unserialize(bytes); }
    let (state, save) = split(bytes)
        .ok_or_else(|| CoreError::State("state without its battery".into()))?;
    core.unserialize(state)?;
    if save.is_empty() { return Ok(()); }
    core.load_whole_battery(save)
}

/// What travels for a [capture] made with the same `battery`: its size (u64
/// LE), then the capture zlib packed. Other cores' states stay as older
/// versions of slot. send them.
pub fn packed(state: &[u8], battery: bool) -> Cow<'_, [u8]> {
    if !battery { return Cow::Borrowed(state); }
    let mut zlib = flate2::write::ZlibEncoder::new((state.len() as u64).to_le_bytes().to_vec(),
        flate2::Compression::fast());
    // Writing to a Vec cannot fail.
    let _ = zlib.write_all(state);
    Cow::Owned(zlib.finish().unwrap_or_default())
}

/// The [capture] in what the other console sent: None when it is damaged
/// or larger than `limit`.
pub fn unpacked(sent: Vec<u8>, battery: bool, limit: usize) -> Option<Vec<u8>> {
    if !battery { return Some(sent); }
    let (size, zlib) = sent.split_first_chunk::<LENGTH_SENT>()?;
    let size = usize::try_from(u64::from_le_bytes(*size)).ok().filter(|size| *size <= limit)?;
    let mut state = Vec::with_capacity(size);
    flate2::read::ZlibDecoder::new(zlib)
        .take(size as u64 + 1).read_to_end(&mut state).ok()?;
    (state.len() == size).then_some(state)
}

fn split(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (rest, len) = bytes.split_at_checked(bytes.len().checked_sub(LENGTH)?)?;
    let len = u32::from_le_bytes(len.try_into().ok()?) as usize;
    rest.split_at_checked(rest.len().checked_sub(len)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_with_its_battery_travels_packed_and_comes_whole() {
        let state: Vec<u8> = (0..2_000_000u32).map(|i| if i % 4096 < 400 { (i * 7) as u8 } else { 0 }).collect();
        let sent = packed(&state, true).into_owned();
        assert!(sent.len() < state.len() / 4, "{} bytes", sent.len());
        assert!(unpacked(sent.clone(), true, 20 << 20).is_some_and(|got| got == state));
        // Never more memory than a state may take, nor a cut one.
        assert!(unpacked(sent.clone(), true, 1 << 20).is_none());
        assert!(unpacked(sent[..sent.len() / 2].to_vec(), true, 20 << 20).is_none());
        // Without a battery beside it, a state travels as it always has.
        assert_eq!(packed(&state[..64], false).as_ref(), &state[..64]);
    }
}
