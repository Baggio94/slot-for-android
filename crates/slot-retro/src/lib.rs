mod core;
mod ffi;
pub mod auto_crop;
mod companions;
pub mod hw_render;
mod libretro;
mod link;
mod memory_cheats;
mod mock;
mod rumble;
pub mod sensors;

pub use companions::{has_companions, set_companions, Companions};
pub use core::{AvInfo, ButtonMask, CoreError, InputName, PdHud, RetroCore, Throttle, GBA_H, GBA_W};
pub use ffi::{
    NETPACKET_BROADCAST, NETPACKET_FLUSH_HINT, NETPACKET_RELIABLE, NETPACKET_UNRELIABLE,
    NETPACKET_UNSEQUENCED, DEVICE_JOYPAD, PAD_SIX_BUTTONS,
};
pub use libretro::{set_http_hook, HttpHook, LibretroCore, OPTION_CHEAT, OWN_CODE, OWN_CODE_WHILE, OWN_CODE_WIDE};
pub use memory_cheats::MEMORY_CHEAT;
pub use link::{Link, LinkChannel, LoopbackLink};
pub use mock::MockCore;
pub use rumble::Rumble;
