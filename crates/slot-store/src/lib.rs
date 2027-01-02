mod atomic;
pub mod cart_shell;
mod core;
pub mod gb;
pub mod gba_video;
mod gb_palette;
pub mod ini;
pub mod n64;
mod packed;
mod platform;
pub mod pokedaisy;
mod ring;
mod scan;
mod slot_state;
mod stamp;
mod systems;
mod theme;

pub use atomic::atomic_write;
pub use cart_shell::{Outline, ShellChoice, ShellFinish};
pub use core::{
    choose_core, core_for, core_for_platform, default_choice, default_core, pokemon_core,
    read_selected_cores, write_default_choice, write_default_core, write_selected_core, Core,
    PokemonCore, DEFAULT_CORE_FILE, SELECTED_CORE_FILE,
};
pub use gb_palette::{GbPalette, TWB64_GAME_COM};
pub use packed::{pack_state, state_len, unpack_state};
pub use platform::{cart_stem, neogeo_bios_name, Platform, NEOGEO_BIOS_SETS};
pub use ring::{StateEntry, StateRing, RING_MAX};
pub use scan::{initial, is_hidden, sort_key, Cart};
pub use slot_state::{
    read_slot_state, write_slot_state, Shader, SlotState, BLUE_LIGHT_MAX, BRIGHTNESS_MAX,
    FF_SPEEDS, FF_SPEED_DEFAULT, UTC_OFFSET_MAX, UTC_OFFSET_MIN, VOLUME_MAX,
};
pub use stamp::{
    civil_from_days, days_from_civil, days_in_month, format_stamp, parse_stamp, stamp_now,
};
pub use systems::{System, SYSTEMS};
pub use theme::Theme;
