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
use slot_retro::{CoreError, RetroCore};

const LENGTH: usize = 4;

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

fn split(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (rest, len) = bytes.split_at_checked(bytes.len().checked_sub(LENGTH)?)?;
    let len = u32::from_le_bytes(len.try_into().ok()?) as usize;
    rest.split_at_checked(rest.len().checked_sub(len)?)
}
