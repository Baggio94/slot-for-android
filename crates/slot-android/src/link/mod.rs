//! Two players: the link cable over Wi-Fi or the Internet, home-console
//! netplay, rollback and the Multiplayer menu.

pub(crate) mod gb_netlink;
// The original Slot TCP framing and cartridge-specific link selection are
// shared directly; only the Linux Wi-Fi radio driver is replaced on Android.
pub(crate) mod net;
pub(crate) mod trusted;
pub(crate) mod kind;
// Fork's LAN/mDNS wire format remains interoperable across devices.
pub(crate) mod mdns;
pub(crate) mod lan;
// Internet Multiplayer: both consoles dial slot.'s room-code relay.
pub(crate) mod relay;
pub(crate) mod internet;
pub(crate) mod multiplayer;
pub(crate) mod rom;
pub(crate) mod compat;
// Every mGBA Link attempt gets a fresh session namespace, preserving historical
// Host/Join progress and never writing into the solo/RetroArch save root.
pub(crate) mod storage;
// Single-threaded libretro link session adapter: core never runs from a socket worker.
pub(crate) mod play;
// Desync check and resync for an mGBA pair in Cable lockstep.
pub(crate) mod resync;
pub(crate) mod rollback;
pub(crate) mod balance;
pub(crate) mod lane;
// The N64's sticks beside Cable lockstep's buttons.
pub(crate) mod sticks;
// The battery beside the states of cores that leave it out.
pub(crate) mod battery;
// The native Link menu consumes the same transitions as discovery and gameplay.
pub(crate) mod menu;
pub(crate) mod screen;
// Original Slot 3-frame cable input lockstep and paired savestate framing.
// Keep these wire formats byte-compatible with the original Slot.
pub(crate) mod cable;
pub(crate) mod state;
