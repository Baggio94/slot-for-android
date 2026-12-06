//! Native libretro mGBA / gpSP game session. All core calls occur on GLSurfaceView's GL thread.
//! Android's SAF bridge materializes a **bounded private cache** copy of each selected ROM.
#[cfg(test)]
#[path = "game_runahead_tests.rs"]
mod runahead_tests;
use crate::pokemon_flash::pokemon_flash_complete_bank_count;
use slot_retro::{ButtonMask, LibretroCore, RetroCore, LinkChannel};
use crate::link_kind::LinkKind;
use crate::link_play::{Frame as LinkFrame, LinkError, LinkPlay};
use crate::multiplayer::Role;
use slot_store::{atomic_write, Core, Platform, StateEntry, StateRing, stamp_now, format_stamp, RING_MAX};
use crate::thumb;
use crate::retroarch_state;
use crate::rewind::{RewindThread, REWIND_BYTES};
use crate::battery_writer::{BatterySnapshot, BatteryWriter};
use std::path::{Path, PathBuf};
use std::io::{Read, Seek, SeekFrom};
use std::time::{Duration, Instant};

#[cfg(target_os = "android")]
#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(priority: i32, tag: *const std::ffi::c_char,
        text: *const std::ffi::c_char) -> i32;
}

pub(crate) fn log_launch_timing(message: &str) {
    crate::journal('I', message);
    #[cfg(target_os = "android")]
    if let Ok(text) = std::ffi::CString::new(message) {
        unsafe {
            __android_log_write(4, c"SlotKONKR".as_ptr(), text.as_ptr());
        }
    }
    #[cfg(not(target_os = "android"))]
    eprintln!("SlotKONKR: {message}");
}


// A Link core must NEVER become a standalone emulator after End Link,
// peer loss or Android sleep. The private GBA state is a multiplayer-only
// timeline. Resume requires safe Eject followed by a new solo core launch.
fn emulation_may_advance(link_touched: bool, link_active: bool) -> bool {
    !link_touched || link_active
}

const SRAM_PERIOD: Duration = Duration::from_secs(30);
const REWIND_CAPTURE_FRAMES: u8 = 6; // 10 states/second at the original GBA FPS
const UNDO_WINDOW: Duration = Duration::from_secs(30);
/// Frames a paused redraw runs before showing its picture (see
/// `redraw_paused`): enough for every 3.0 core to show its new look.
const PAUSED_REDRAW_FRAMES: usize = 4;

/// Read/reset on the renderer's GL thread only; no extra ROM/core work.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct RunaheadProbe {
    pub calls: u32,
    pub snapshots_us: u64,
    pub speculative_us: u64,
    pub restores_us: u64,
    pub max_us: u64,
    pub failures: u32,
    /// Calls served by the second-instance prediction core.
    pub second_instance_calls: u32,
    /// Preemptive Frames rollbacks (one per button change).
    pub preemptive_rollbacks: u32,
}

/// F8: WALL time spent inside the core and synchronous rewind work or
/// optional battery capture on the GL owner, measured once per real step.
/// Never infer hardware GPU or EGL swap timing from these values.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FrameStepTimings {
    pub core_us: u64,
    pub rewind_work_us: u64,
    pub periodic_battery_us: u64,
}

/// Cartridge header code, not a localized filename: FireRed, LeafGreen,
/// Emerald, Ruby and Sapphire, across original game-code regions.
fn pokemon_gen3_flash_code(code: &[u8; 4]) -> bool {
    [b"BPR", b"BPG", b"BPE", b"AXV", b"AXP"]
        .iter().any(|prefix| code.starts_with(*prefix))
}
/// Drill Dozer has its own cartridge rumble motor. Forcing Game Boy Player
/// rumble for this ROM can interfere with mGBA's one-frame speculative path.
/// Limit the experimental bypass to physical cartridge header V49*, not titles
/// or filenames; gpSP and all other mGBA games retain their current options.
///
/// GBA Video carts (game code M...) show the Game Boy Player screen and wait
/// there forever when mGBA says it is one: they never get it (Siham
/// 2026-11-10, Pokémon Vol. 1), and they have no rumble to lose.
fn drill_dozer_mgba_gbp_bypass(rom: &Path, which: Core, platform: Platform) -> bool {
    if which != Core::Mgba || platform != Platform::Gba { return false; }
    let Ok(mut file) = std::fs::File::open(rom) else { return false; };
    if file.seek(SeekFrom::Start(0xAC)).is_err() { return false; }
    let mut code = [0u8; 4];
    file.read_exact(&mut code).is_ok() && no_game_boy_player(&code)
}
fn no_game_boy_player(code: &[u8; 4]) -> bool {
    let video = code[0] == b'M' && code[1..].iter().all(u8::is_ascii_alphanumeric);
    video || (code.starts_with(b"V49") && code[3].is_ascii_uppercase())
}

/// The core's own PCM rate, never altered except for absurd values. mGBA
/// emits Game Boy / Color audio at 131072Hz: the old 96kHz ceiling played it
/// 27% slow (and, once the queue filled, chopped) in every pacing mode, and
/// made RETROARCH resample it for the wrong rate. AudioTrack takes up to
/// 192kHz on every Android this app supports (minSdk 31).
pub(crate) fn core_sample_rate(reported: i32) -> i32 {
    reported.clamp(8_000, 192_000)
}

/// Gambatte refuses MBC7 cartridges (Kirby Tilt 'n' Tumble, Command
/// Master): their tilt sensor only runs on mGBA.
pub fn gambatte_cannot_run(rom: &Path) -> bool {
    let Ok(mut file) = std::fs::File::open(rom) else { return false; };
    if file.seek(SeekFrom::Start(0x147)).is_err() { return false; }
    let mut cart = [0u8; 1];
    file.read_exact(&mut cart).is_ok() && cart[0] == 0x22
}

/// gpSP emulates no cartridge sensor: Boktai's solar sensor, the tilt
/// of Yoshi Topsy-Turvy and Koro Koro Puzzle, WarioWare: Twisted!'s gyro.
/// These games only run on mGBA.
pub fn gpsp_cannot_run(rom: &Path) -> bool {
    const SENSOR_GAMES: [&[u8; 3]; 6] = [b"U3I", b"U32", b"U33", b"KYG", b"KHP", b"RZW"];
    let Ok(mut file) = std::fs::File::open(rom) else { return false; };
    if file.seek(SeekFrom::Start(0xAC)).is_err() { return false; }
    let mut code = [0u8; 3];
    file.read_exact(&mut code).is_ok() && SENSOR_GAMES.contains(&&code)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Solar { Boktai1, Later }

/// Boktai 1, 2 and 3: cartridges with a solar sensor, which only mGBA
/// emulates.
fn solar_cart(rom: &Path, which: Core, platform: Platform) -> Option<Solar> {
    if which != Core::Mgba || platform != Platform::Gba { return None; }
    let mut file = std::fs::File::open(rom).ok()?;
    file.seek(SeekFrom::Start(0xAC)).ok()?;
    let mut code = [0u8; 4];
    file.read_exact(&mut code).ok()?;
    if code.starts_with(b"U3I") { Some(Solar::Boktai1) }
    else if code.starts_with(b"U32") || code.starts_with(b"U33") { Some(Solar::Later) }
    else { None }
}

/// A Neo Geo Pocket Color game (byte 0x23 of its header is 0x10, 0x00 for
/// the black and white Neo Geo Pocket) or a WonderSwan Color one (the
/// footer's second byte, the console it needs, is 1). Read from the ROM,
/// whatever its file is called.
pub fn colour_cart(platform: Platform, rom: &Path) -> bool {
    let read = |from: SeekFrom| -> std::io::Result<u8> {
        let mut file = std::fs::File::open(rom)?;
        file.seek(from)?;
        let mut byte = [0u8; 1];
        file.read_exact(&mut byte)?;
        Ok(byte[0])
    };
    match platform {
        Platform::Ngp => read(SeekFrom::Start(0x23)).is_ok_and(|b| b == 0x10),
        Platform::Ws => read(SeekFrom::End(-9)).is_ok_and(|b| b & 1 != 0),
        _ => false,
    }
}

/// A WonderSwan game made to be held upright: bit 0 of the flags byte in
/// the footer, the ROM's last 10 bytes (Mednafen reads it there too).
pub fn ws_upright(rom: &Path) -> bool {
    let footer = || -> std::io::Result<[u8; 10]> {
        let mut file = std::fs::File::open(rom)?;
        file.seek(SeekFrom::End(-10))?;
        let mut footer = [0u8; 10];
        file.read_exact(&mut footer)?;
        Ok(footer)
    };
    footer().is_ok_and(|f| f[6] & 1 != 0)
}

/// Tilt and gyro cartridges, which only mGBA emulates: Yoshi Topsy-Turvy
/// and Koro Koro Puzzle (tilt), WarioWare: Twisted! (gyro), and the Game
/// Boy Color MBC7 carts, Kirby Tilt 'n' Tumble's.
fn motion_cart(rom: &Path, which: Core, platform: Platform) -> bool {
    if which != Core::Mgba { return false; }
    let Ok(mut file) = std::fs::File::open(rom) else { return false; };
    match platform {
        Platform::Gba => {
            let mut code = [0u8; 3];
            file.seek(SeekFrom::Start(0xAC)).is_ok() && file.read_exact(&mut code).is_ok()
                && [b"KYG", b"KHP", b"RZW"].contains(&&code)
        }
        Platform::Gb | Platform::Gbc => {
            let mut cart = [0u8; 1];
            file.seek(SeekFrom::Start(0x147)).is_ok() && file.read_exact(&mut cart).is_ok()
                && cart[0] == 0x22
        }
        _ => false,
    }
}

fn sma4_runahead_guard(rom: &Path, platform: Platform) -> bool {
    if platform != Platform::Gba { return false; }
    let Ok(mut file) = std::fs::File::open(rom) else { return false; };
    if file.seek(SeekFrom::Start(0xAC)).is_err() { return false; }
    let mut code = [0u8; 4];
    file.read_exact(&mut code).is_ok()
        && code.starts_with(b"AX4") && code[3].is_ascii_uppercase()
}

fn mgba_flash_runahead_guard(rom: &Path, which: Core, platform: Platform) -> bool {
    // PokeDaisy is mGBA too, and plays the same Flash (mGBA's own file).
    if !matches!(which, Core::Mgba | Core::PokeDaisy) || platform != Platform::Gba { return false; }
    let Ok(mut file) = std::fs::File::open(rom) else { return false; };
    if file.seek(SeekFrom::Start(0xAC)).is_err() { return false; }
    let mut code = [0u8; 4];
    file.read_exact(&mut code).is_ok() && pokemon_gen3_flash_code(&code)
}


/** The active protected state generation is part of the SOLO export path.
 * Link must snapshot and compare this very same path; using the legacy
 * {id}.{core}.retroarch-export path falsely detects concurrent writes and
 * ejects Pokémon on End Link after a legitimate cross-core save migration.
 */
fn active_state_generation(root: &Path, id: &str, which: Core) -> Result<Option<String>, String> {
    let record = root.join(format!("{id}.{}.state-generation.active", which.as_str()));
    let key = match std::fs::read_to_string(&record) {
        Ok(key) => key,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("Cannot read protected state generation: {e}")),
    };
    let prefix = format!("{id}.{}.gen-", which.as_str());
    let valid_nonce = key.strip_prefix(&prefix).is_some_and(|nonce|
        !nonce.is_empty() && nonce.bytes().all(|b| b.is_ascii_digit()));
    if key.len() > 180 || !valid_nonce
        || !key.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')) {
        return Err("Protected state-generation journal is corrupt; refusing stale auto-state".into());
    }
    Ok(Some(key))
}

/// Preserve a rejected FBNeo state and start a new private generation.
/// Android's existing export guard also backs up the original RetroArch
/// auto-state before any new export can replace it.
fn protect_rejected_fbneo_state(root: &Path, id: &str, bytes: &[u8]) -> Result<String, String> {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)
        .map_err(|e| format!("Invalid state backup clock: {e}"))?.as_nanos();
    let key = format!("{id}.{}.gen-{nonce}", Core::FbNeo.as_str());
    let backups = root.join("RetroArchBackups");
    std::fs::create_dir_all(&backups).map_err(|e| e.to_string())?;
    atomic_write(&backups.join(format!("{key}.rejected.state")), bytes)
        .map_err(|e| format!("Cannot preserve rejected FBNeo state: {e}"))?;
    atomic_write(&root.join(format!("{id}.{}.state-export-protected", Core::FbNeo.as_str())),
        b"preserve rejected FBNeo auto-state").map_err(|e| e.to_string())?;
    atomic_write(&root.join(format!("{id}.{}.state-generation.active", Core::FbNeo.as_str())),
        key.as_bytes()).map_err(|e| e.to_string())?;
    Ok(key)
}

/// FBNeo's unserialize writes memory progressively before reporting a
/// short scan. A size mismatch must never reach that callback.
fn fbneo_resume_size_matches(fresh: &[u8], incoming: &[u8]) -> bool {
    !fresh.is_empty() && fresh.len() == incoming.len()
}

/// The game being played's Polaroids and where Android stages RetroArch's
/// manual states for it.
static MANUAL_ADOPT: std::sync::Mutex<Option<(PathBuf, Platform, Core, String, PathBuf)>> = std::sync::Mutex::new(None);
static ADOPTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static ADOPT_AGAIN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Staged RetroArch manual states become Polaroids on a thread of the
/// lowest priority, so neither the launch nor the game waits for them.
pub fn adopt_manual_states_later() {
    use std::sync::atomic::Ordering;
    let Some((root, platform, core, id, staged)) = MANUAL_ADOPT.lock().unwrap_or_else(|e| e.into_inner()).clone()
        else { return };
    let waiting = std::fs::read_dir(&staged).is_ok_and(|mut dir| dir.any(|e| e.is_ok_and(|e|
        e.file_name().to_str().is_some_and(|n| n.ends_with(".rastate")))));
    if !waiting { return; }
    if ADOPTING.swap(true, Ordering::AcqRel) {
        ADOPT_AGAIN.store(true, Ordering::Release);
        return;
    }
    let spawned = std::thread::Builder::new().name("slot-polaroids".into()).spawn(move || {
        // This thread only (Linux: 0 is the calling thread).
        unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 19); }
        loop {
            let ring = StateRing::new(&root, platform, core, &id);
            adopt_retroarch_manual_states(&ring, &staged);
            if !ADOPT_AGAIN.swap(false, Ordering::AcqRel) { break; }
        }
        ADOPTING.store(false, Ordering::Release);
    });
    if spawned.is_err() { ADOPTING.store(false, Ordering::Release); }
}

/// RetroArch's own manual states, staged by Android as <stamp>.rastate and
/// <stamp>.png, become Polaroids. One that is already a Polaroid (a copy slot.
/// sent to RetroArch before the two were linked) takes the new stamp rather
/// than showing twice. A file that cannot be read stays for the next launch.
fn adopt_retroarch_manual_states(ring: &StateRing, staged: &Path) {
    let Ok(dir) = std::fs::read_dir(staged) else { return };
    let mut stamps: Vec<String> = dir.filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".rastate").map(str::to_owned))
        .collect();
    stamps.sort();
    for stamp in stamps {
        let state_path = staged.join(format!("{stamp}.rastate"));
        let thumb_path = staged.join(format!("{stamp}.png"));
        let adopted = std::fs::read(&state_path).map_err(|e| e.to_string())
            .and_then(|bytes| retroarch_state::decode(&bytes))
            .and_then(|state| {
                if state.is_empty() { return Err("empty state".into()); }
                let mut thumb = std::fs::read(&thumb_path).unwrap_or_default();
                for twin in ring.list().map_err(|e| e.to_string())? {
                    // Only a state of the same size can be its twin: no
                    // 33 MB read for every other one.
                    let same_size = std::fs::metadata(&twin.state).is_ok_and(|m| m.len() == state.len() as u64);
                    if same_size && std::fs::read(&twin.state).is_ok_and(|b| b == state) {
                        if thumb.is_empty() {
                            thumb = std::fs::read(&twin.thumb).unwrap_or_default();
                        }
                        ring.remove(&twin.stamp).map_err(|e| e.to_string())?;
                    }
                }
                ring.push(&state, &thumb, &stamp).map_err(|e| e.to_string())
            });
        match adopted {
            Ok(()) => {
                let _ = std::fs::remove_file(&state_path);
                let _ = std::fs::remove_file(&thumb_path);
                log_launch_timing(&format!("RetroArch manual state {stamp} is now a Polaroid"));
            }
            Err(error) => log_launch_timing(&format!(
                "RetroArch manual state {stamp} not adopted: {error}")),
        }
    }
}

fn active_export_filename(root: &Path, id: &str, which: Core) -> Result<String, String> {
    Ok(match active_state_generation(root, id, which)? {
        Some(key) => format!("{key}.retroarch-export.state.auto"),
        None => format!("{id}.{}.retroarch-export.state.auto", which.as_str()),
    })
}

fn export_path_matches_snapshot(path: &Path, expected: &str) -> bool {
    path.file_name().and_then(|name| name.to_str()) == Some(expected)
}

enum PendingUndo {
    Saved { stamp: String, evicted: Option<(String, Vec<u8>, Vec<u8>)> },
    Loaded { prior: Vec<u8> },
}


/// Validated local single-GBA checkpoint recovered from a private Link
/// session. The other player's SRAM and emulator state are NEVER included.
pub struct SoloRejoin {
    pub snapshot: Vec<u8>,
    pub ram: Option<Vec<u8>>,
    pub rtc: Option<Vec<u8>>,
    expected_ram: Option<Vec<u8>>,
    expected_rtc: Option<Vec<u8>>,
    expected_state: Vec<u8>,
    expected_ra_export: Option<Vec<u8>>,
    expected_ra_export_name: String,
}

fn battery_hash(ram: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    ram.hash(&mut hasher);
    hasher.finish()
}

pub struct GameSession {
    /// An incompatible FBNeo auto-state was kept aside; notify on CRT-on.
    resume_refused: bool,
    // Wrapped with the native softcore evaluator for opted-in GBA sessions.
    core: Box<dyn RetroCore>,
    // Optional: only used after the real network handshake, never in solo play.
    link: Option<LinkPlay>,
    // Gambatte's Game Link: the core's own serial socket, no private session.
    game_link: Option<crate::gb_netlink::GameLink>,
    // A linked mGBA state may contain TWO cores, incompatible with solo
    // RetroArch .state files. Never overwrite solo timeline after link use.
    link_touched: bool,
    // NES/SNES/Mega Drive netplay: one console, the other player on port 2.
    // Join keeps its own game here and gets it back when the session ends.
    home_netplay: Option<HomeNetplay>,
    // mGBA Cable with two different BIOS: each GBA's state carries its own
    // player's BIOS checksum, so the two never compare equal.
    link_peer_bios: bool,
    // Isolated mGBA OR gpSP Link core boot. Apart from app-controlled SRAM,
    // libretro's GET_SAVE_DIRECTORY must itself point into this private root.
    // No running solo gpSP may have its save paths redirected in-place.
    linked_boot: Option<Role>,
    // Upstream gpSP serial hardware mode selected before retro_load_game.
    // Changing auto/rfu/mul_poke requires reloading the core, never a
    // cosmetic LinkKind flip after the existing serial port was initialized.
    gpsp_serial: &'static str,
    rom_path: PathBuf,
    rom_stem: String,
    save: PathBuf,
    rtc: PathBuf,
    manual_export_prefix: PathBuf,
    state: PathBuf,
    retroarch_export: PathBuf,
    // Solo only: written when the game was saved in-game during a session
    // ejected without a save state, so an older auto-state never resumes
    // over that newer battery (Auto Save on Eject turned off, then on).
    stale_state: Option<PathBuf>,
    // The battery as of the last auto-state (the session's start, after any
    // resume, or its last Save & Eject / suspend), to tell.
    opening_battery: Option<u64>,
    /// RetroArch's Gambatte predates the Sachen items: export its layout.
    gambatte_legacy_export: bool,
    ring: StateRing,
    rewind: RewindThread,
    rewind_frames: u8,
    frame_count: u32,
    // Presentation-only pixels from speculative frames; save/RA keep the real state.
    runahead_video: Vec<u8>,
    /// Width and height of `runahead_video`.
    runahead_size: (u32, u32),
    // Preserve the libretro state allocation across speculative frames.
    runahead_state: Vec<u8>,
    runahead_unavailable: bool,
    // A failed rollback after speculative frames poisons the current core.
    // Never advance/save it; require explicit unsaved exit or full reinit.
    runahead_rollback_failed: bool,
    runahead_discard_confirm: bool,
    runahead_probe: RunaheadProbe,
    // Second instance: a private prediction copy of the core, booted on
    // first use. The real core is then never rewound for Run-Ahead.
    runahead_secondary_spec: Option<crate::runahead_secondary::Spec>,
    runahead_secondary: Option<Box<dyn RetroCore>>,
    runahead_secondary_unavailable: bool,
    // Preemptive Frames: states at the start of the last real frames.
    preempt: crate::preemptive::Preempt,
    last_step_timings: FrameStepTimings,
    // Keep mGBA speculative frames away from Pokémon Gen III FLASH1M.
    mgba_flash_runahead_guard: bool,
    /// Save & Eject kept the Pokémon save on disk over an empty Flash.
    kept_flash_save: bool,
    sma4_runahead_guard: bool,
    solar: Option<Solar>,
    motion: bool,
    // The light handed to a solar cart; None while the light sensor decides.
    sun_luminance: Option<u8>,
    // AUTO: the minute of day the sun was last set for.
    sun_auto_minutes: Option<u32>,
    palette_live: bool,
    core_kind: Core,
    /// bsnes's own Run-Ahead frames (its `bsnes_run_ahead_frames`), the one
    /// it runs inside the core: slot.'s Run-Ahead cannot rewind bsnes.
    core_runahead: u8,
    /// SNES / Mega Drive: every face button goes to the core as is.
    full_pad: bool,
    /// A WonderSwan game held upright: its Controls are "wsv"'s.
    upright: bool,
    /// A Master System or Mega Drive game played 256 pixels wide
    /// (square_games): 8:7 on narrow screens.
    square_listed: bool,
    /// A Neo Geo Pocket Color or WonderSwan Color game (its overlay's logo).
    colour: bool,
    /// NES, SNES and Mega Drive take a second local player on port 2.
    second_player: bool,
    /// Port 2's buttons as slot. read them (Settings > Controls).
    port2: u16,
    /// Each port's Controls (system, then game): which slot. button plays
    /// which console button. None: the X/Y Buttons setting alone, as before.
    layouts: [Option<crate::controls::Resolved>; 2],
    /// Frame Blending as last given to the core (None: not yet), and the
    /// mixing slot. does itself for cores without an option for it.
    blending: Option<crate::settings::Blending>,
    slot_blending: crate::frame_blend::Mode,
    pending_undo: Option<(Instant, PendingUndo)>,
    /// Solo only: where this game's cheats turned on are kept.
    cheat_file: Option<PathBuf>,
    /// The cheats turned on (kept off during Multiplayer).
    cheats: Vec<crate::cheats::Cheat>,
    last_sram: Instant,
    // F7: owns at most one immutable periodic SRAM/RTC write per solo session.
    battery_writer: Option<BatteryWriter>,
    pub sample_rate: i32,
    pub fps: f64,
    /// Last, so it drops after the core: the player's own PICO-8's save
    /// goes back to the game's (see pico8::SaveBridge).
    pico8_saves: Option<crate::pico8::SaveBridge>,
    /// What the last checkpoint took, part by part, for the eject's line.
    save_parts: String,
}

struct HomeNetplay {
    // Join's own game, restored when the session ends; None on Host.
    own: Option<Vec<u8>>,
}

/// Testable strict recovery used by both mGBA and gpSP after a Link
/// boot failure. Opening the core does not prove its solo save-state loaded.
fn restore_solo_checkpoint_to_core(core: &mut dyn RetroCore,
                                    saved: &[u8]) -> Result<(), String> {
    crate::linked_storage::validate_solo_snapshot(saved)?;
    core.unserialize(saved).map_err(|e|
        format!("Refusing unsafe solo recovery: saved state rejected by core: {e}"))?;
    let verified = core.serialize().map_err(|e|
        format!("Cannot verify restored solo state: {e}"))?;
    crate::linked_storage::validate_solo_snapshot(&verified)
}

/// Preserve original Slot turbo in TURBO mode; in A/B mode Y acts as A
/// and X as B, *in addition to* both original buttons. Applied equally to
/// real and speculative Run-Ahead frames so input prediction never diverges.
fn xy_buttons(buttons: ButtonMask, turbo: bool, frame: u32) -> ButtonMask {
    if turbo { return buttons.turbo(frame); }
    let mut mapped = buttons.without_turbo().0;
    if buttons.0 & ButtonMask::Y != 0 { mapped |= ButtonMask::A; }
    if buttons.0 & ButtonMask::X != 0 { mapped |= ButtonMask::B; }
    ButtonMask(mapped)
}

/// A Save & Eject's state from this size up (the player's own PICO-8's
/// 33 MB) is written off the screen's thread: the eject plays at once, and
/// the next launch and the save's copy (SAVE_SYNC) wait for it.
const BIG_STATE: usize = 4 << 20;
static STATE_WRITER: std::sync::Mutex<Option<std::thread::JoinHandle<Result<(), String>>>> =
    std::sync::Mutex::new(None);
static STATE_WRITES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A Save & Eject's state is still being written.
pub fn state_writes_pending() -> bool { STATE_WRITES.load(std::sync::atomic::Ordering::Acquire) }

/// Runs `then` once the eject's state is on disk, with how it went: at
/// once when it was written in place.
pub fn after_state_writes(then: impl FnOnce(Result<(), String>) + Send + 'static) {
    let writer = STATE_WRITER.lock().unwrap_or_else(|e| e.into_inner()).take();
    let Some(writer) = writer else { then(Ok(())); return };
    std::thread::spawn(move || {
        let done = writer.join().unwrap_or_else(|_| Err("the state writer stopped".into()));
        then(done);
        STATE_WRITES.store(false, std::sync::atomic::Ordering::Release);
    });
}

/// A launch reads the states the last eject wrote: never before they're whole.
fn await_state_writes() {
    // A writer nobody waits on yet: joined here.
    let left = STATE_WRITER.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(writer) = left {
        if let Ok(Err(error)) = writer.join() {
            log_launch_timing(&format!("Save & Eject's state not written: {error}"));
        }
        STATE_WRITES.store(false, std::sync::atomic::Ordering::Release);
    }
    let started = Instant::now();
    while state_writes_pending() && started.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The cached cart under its game name, for a core that names its own
/// battery file after the ROM (bsnes). A hard link, or a copy.
/// Geolith's geolith_system_type for Settings > Systems > Neo Geo > BIOS
/// (0 Auto, 1 AES, 2 MVS, 3 Universe BIOS): the AES only with aes.zip.
pub(crate) fn neogeo_system(choice: u8, aes_zip: bool) -> &'static str {
    match choice {
        0 | 1 if aes_zip => "aes",
        3 => "uni",
        _ => "mvs",
    }
}

/// Geolith's colours (geolith_palette, its declared default). Geolith only
/// builds its colour tables when this option is answered: unanswered, every
/// colour stays 0 and the picture is black (RetroArch always answers it).
pub(crate) const GEOLITH_PALETTE: &str = "resnet";

/// Geolith's region (geolith_region) for Settings > Systems > Neo Geo >
/// Region (0 Europe, 1 USA, 2 Japan).
pub(crate) fn geolith_region(region: u8) -> &'static str {
    match region { 1 => "us", 2 => "jp", _ => "eu" }
}

/// Whether a BIOS archive holds the AES's own BIOS for a region (neo-po.bin
/// in Japan, neo-epo.bin elsewhere) and the 000-lo.lo every BIOS needs, as
/// FinalBurn Neo's neogeo.zip does. A ZIP keeps its file names in plain
/// text in its directory.
pub(crate) fn holds_aes_bios(zip: &[u8], japan: bool) -> bool {
    let has = |name: &[u8]| zip.windows(name.len()).any(|w| w.eq_ignore_ascii_case(name));
    has(b"000-lo.lo") && has(if japan { b"neo-po.bin" } else { b"neo-epo.bin" })
}

/// The system folder handed to Geolith: links to the BIOS folder's
/// neogeo.zip and aes.zip, aes.zip being neogeo.zip itself when only that
/// one is there and it holds the AES BIOS (Siham's: Geolith starts on the
/// AES and found no aes.zip, 2026-11-28). Returns it and whether it has an
/// AES BIOS.
fn geolith_system_dir(storage: &Path, bios: &Path, japan: bool) -> std::io::Result<(PathBuf, bool)> {
    let dir = storage.join("CoreLinks").join("geolith-system");
    std::fs::create_dir_all(&dir)?;
    let neogeo = bios.join("neogeo.zip");
    let own_aes = bios.join("aes.zip");
    let aes_from = if own_aes.is_file() { Some(own_aes) }
        else if std::fs::read(&neogeo).is_ok_and(|zip| holds_aes_bios(&zip, japan)) { Some(neogeo.clone()) }
        else { None };
    for (name, target) in [("neogeo.zip", neogeo.is_file().then_some(neogeo.clone())), ("aes.zip", aes_from.clone())] {
        let link = dir.join(name);
        let _ = std::fs::remove_file(&link);
        if let Some(target) = target {
            std::os::unix::fs::symlink(std::fs::canonicalize(&target)?, &link)?;
        }
    }
    Ok((dir, aes_from.is_some()))
}

/// The save directory handed to FinalBurn Neo: a folder whose "fbneo" is
/// a link to the core's own Saves folder (outside Saves, so nothing that
/// copies saves walks it twice).
fn fbneo_save_dir(storage: &Path, core_root: &Path) -> std::io::Result<PathBuf> {
    let dir = storage.join("CoreLinks").join("fbneo-saves");
    std::fs::create_dir_all(&dir)?;
    let link = dir.join("fbneo");
    let target = std::fs::canonicalize(core_root)?;
    if std::fs::read_link(&link).ok().as_deref() != Some(target.as_path()) {
        match std::fs::symlink_metadata(&link) {
            Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(&link)?,
            Ok(_) => std::fs::remove_file(&link)?,
            Err(_) => {}
        }
        std::os::unix::fs::symlink(&target, &link)?;
    }
    Ok(dir)
}

fn named_rom_alias(storage: &Path, rom: &Path, rom_stem: &str, fbneo: bool) -> Result<PathBuf, String> {
    let dir = storage.join("RomNames");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot prepare ROM name: {e}"))?;
    let ext = rom.extension().and_then(|e| e.to_str()).unwrap_or("sfc");
    let alias = dir.join(format!("{rom_stem}.{ext}"));
    match std::fs::remove_file(&alias) {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(format!("Cannot replace ROM alias: {e}")),
    }
    // FBNeo identifies the set by the supplied filename and opens the ZIP
    // itself. Android can deny hard links (SELinux); a private symlink
    // preserves that filename without copying a second large archive.
    if fbneo {
        if let Ok(target) = std::fs::canonicalize(rom) {
            if std::os::unix::fs::symlink(&target, &alias).is_ok() {
                if std::fs::File::open(&alias).is_ok() { return Ok(alias); }
                std::fs::remove_file(&alias).map_err(|e| format!("Cannot remove unreadable ROM alias: {e}"))?;
            }
        }
    }
    std::fs::hard_link(rom, &alias)
        .or_else(|_| std::fs::copy(rom, &alias).map(|_| ()))
        .map_err(|e| format!("Cannot prepare ROM name: {e}"))?;
    Ok(alias)
}

/// SNES and Mega Drive pads use X and Y (and L/R) as real buttons; the
/// X/Y Buttons setting (turbo or a second A/B) is for the two-button ones.
fn pad_buttons(full_pad: bool, buttons: ButtonMask, turbo: bool, frame: u32) -> ButtonMask {
    if full_pad { buttons } else { xy_buttons(buttons, turbo, frame) }
}

impl GameSession {
    pub fn open(rom: &Path, core_file: &Path, storage: &Path,
                which: Core, platform: Platform, resume_state: bool,
                rom_stem: &str, gb_palette: Option<&str>,
                colour_correction: bool,
                achievements: Option<&slot_achievements::Service>) -> Result<Self, String> {
        Self::open_internal(rom, core_file, storage, which, platform, resume_state,
            rom_stem, gb_palette, colour_correction, achievements, None, "auto", None, None,
            &crate::link_net::PeerBios::Same)
    }

    /// Slot upstream treats GBA Cable/Wireless as a gpSP core option fixed
    /// at ROM load. For link-mode switches, reload the core with the selected
    /// official gpsp_serial option and restore the saved solo timeline.
    pub fn open_gpsp_serial(rom: &Path, core_file: &Path, storage: &Path,
                            rom_stem: &str, colour_correction: bool,
                            achievements: Option<&slot_achievements::Service>,
                            serial: &'static str) -> Result<Self, String> {
        if !matches!(serial, "auto" | "rfu" | "mul_poke" | "mul_aw1" | "mul_aw2") {
            return Err("Unsupported gpSP GBA serial mode".into());
        }
        Self::open_internal(rom, core_file, storage, Core::Gpsp, Platform::Gba,
            true, rom_stem, None, colour_correction, achievements, None, serial, None, None,
            &crate::link_net::PeerBios::Same)
    }

    /// A post-Link solo rebuild must not consume an old RetroArch auto-state,
    /// pre-Link checkpoint or one-shot cross-core guard before the live local
    /// GBA snapshot has been verified and durably promoted.
    pub fn open_gpsp_solo_unresumed(rom: &Path, core_file: &Path, storage: &Path,
                                   rom_stem: &str, colour_correction: bool,
                                   achievements: Option<&slot_achievements::Service>,
                                   serial: &'static str) -> Result<Self, String> {
        if !matches!(serial, "auto" | "rfu" | "mul_poke" | "mul_aw1" | "mul_aw2") {
            return Err("Unsupported gpSP solo serial mode".into());
        }
        Self::open_internal(rom, core_file, storage, Core::Gpsp, Platform::Gba,
            false, rom_stem, None, colour_correction, achievements, None, serial, None, None,
            &crate::link_net::PeerBios::Same)
    }

    /// Reopen a *fresh* two-console mGBA instance (two GBAs, or two Game
    /// Boys). The libretro link options must be set BEFORE retro_load_game;
    /// an existing solo core cannot switch.
    /// Never pass RetroAchievements to this experimental dual-instance session.
    pub fn open_mgba_linked(rom: &Path, core_file: &Path, storage: &Path,
                            platform: Platform, rom_stem: &str,
                            gb_palette: Option<&str>, colour_correction: bool,
                            role: Role, solo_state: &[u8],
                            peer_rom: Option<&Path>,
                            peer_bios: &crate::link_net::PeerBios) -> Result<Self, String> {
        // Fail BEFORE any filesystem writes or a dropped solo core if the
        // source state cannot fit as a valid single-console Link seed.
        crate::linked_storage::validate_solo_snapshot(solo_state)?;
        Self::open_internal(rom, core_file, storage, Core::Mgba, platform,
            false, rom_stem, gb_palette, colour_correction, None, Some(role), "auto",
            Some(solo_state), peer_rom, peer_bios)
    }

    /// gpSP requires a NEW libretro instance whose GET_SAVE_DIRECTORY is
    /// private from the moment retro_load_game runs. Merely redirecting
    /// GameSession.save/.rtc on a live solo core does not isolate libretro's
    /// own cached directory pointer or potential core-side battery writes.
    pub fn open_gpsp_linked(rom: &Path, core_file: &Path, storage: &Path,
                            rom_stem: &str, colour_correction: bool,
                            role: Role, solo_state: &[u8],
                            serial: &'static str) -> Result<Self, String> {
        if !matches!(serial, "auto" | "rfu" | "mul_poke" | "mul_aw1" | "mul_aw2") {
            return Err("Unsupported gpSP Link serial mode".into());
        }
        crate::linked_storage::validate_solo_snapshot(solo_state)?;
        Self::open_internal(rom, core_file, storage, Core::Gpsp, Platform::Gba,
            false, rom_stem, None, colour_correction, None, Some(role), serial,
            Some(solo_state), None, &crate::link_net::PeerBios::Same)
    }

    fn open_internal(rom: &Path, core_file: &Path, storage: &Path,
                     which: Core, platform: Platform, resume_state: bool,
                     rom_stem: &str, gb_palette: Option<&str>,
                     colour_correction: bool,
                     achievements: Option<&slot_achievements::Service>,
                     linked_boot: Option<Role>,
                     gpsp_serial: &'static str,
                     linked_resume: Option<&[u8]>,
                     peer_rom: Option<&Path>,
                     peer_bios: &crate::link_net::PeerBios) -> Result<Self, String> {
        // The last eject's big state, written off the screen's thread, first.
        await_state_writes();
        let opening_at = Instant::now();
        // gpSP is GBA-only; mGBA also links two Game Boys.
        if linked_boot.is_some() && ((platform != Platform::Gba && which != Core::Mgba) ||
            resume_state || achievements.is_some()) ||
            (linked_boot.is_some() != linked_resume.is_some()) {
            return Err("Invalid isolated Multiplayer boot configuration".into());
        }
        // The pinned bsnes exposes no game memory, so no achievement can ever
        // trigger: it runs without RetroAchievements and shows none of its
        // notices, as RetroArch with that core (Snes9x keeps them).
        let achievements = achievements.filter(|_| which != Core::Bsnes);
        // PokeDaisy plays with RetroAchievements as mGBA does, in slot.'s
        // softcore (its companion's FLY or PC anywhere would end hardcore).
        if peer_rom.is_some() && (linked_boot.is_none() || which != Core::Mgba) {
            return Err("A remote cartridge is only valid inside mGBA Cable Link".into());
        }
        if let Some(peer) = peer_rom {
            let wanted = if platform == Platform::Gba { "gba" } else { "gb" };
            if !peer.is_file() || peer.extension().and_then(|v|v.to_str()) != Some(wanted)
                || !peer.to_string_lossy().contains("/link-peer-cache/") {
                return Err("Unverified remote ROM cache location".into());
            }
        }
        // The other player's own BIOS (or none) for its GBA in mGBA Cable.
        let peer_bios_option = match peer_bios {
            crate::link_net::PeerBios::Same => None,
            _ if linked_boot.is_none() || which != Core::Mgba || platform != Platform::Gba =>
                return Err("A remote BIOS is only valid inside GBA mGBA Cable Link".into()),
            crate::link_net::PeerBios::BuiltIn => Some("hle".to_owned()),
            crate::link_net::PeerBios::File(path) => {
                let sized = path.metadata().is_ok_and(|m|
                    m.is_file() && m.len() == crate::link_net::GBA_BIOS_SIZE as u64);
                if !sized || !path.to_string_lossy().contains("/link-peer-cache/") {
                    return Err("Unverified remote BIOS cache location".into());
                }
                Some(path.to_str().ok_or("Remote BIOS path is not UTF-8")?.to_owned())
            }
        };
        if !rom.exists() || !core_file.exists() {
            return Err(format!("ROM cache or {} core missing", which.text()));
        }
        let root = storage.join("Saves");
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let id = rom.file_stem().and_then(|v| v.to_str())
            .filter(|v| !v.is_empty() && v.bytes().all(|c| c.is_ascii_hexdigit()))
            .ok_or_else(|| "Unsafe ROM cache file name".to_owned())?;
        // Canonical private layout matches RetroArch's per-core filenames.
        // The opaque ROM URI hash is retained for internal cache / state-ring IDs.
        if rom_stem.is_empty() || rom_stem.chars().count() > 200 ||
            rom_stem == "." || rom_stem == ".." ||
            rom_stem.chars().any(|c| c == '/' || c == '\\' || c.is_control()) {
            return Err("Unsafe ROM save filename".into());
        }
        let solo_core_root = root.join(which.text());
        // Every Link attempt starts from live SOLO progress and gets a
        // unique private save timeline. Existing pre-a6 Multiplayer
        // Host/Join files and every earlier session remain untouched.
        let core_root = if let Some(role) = linked_boot {
            let name = if role == Role::Host { "host" } else { "join" };
            crate::linked_storage::fresh_session_for_core(&root, which.text(), id, name)
                .map_err(|e| format!("Cannot allocate private Link session: {e}"))?
        } else { solo_core_root.clone() };
        std::fs::create_dir_all(&core_root).map_err(|e| e.to_string())?;
        // PokeDaisy's in-game save is mGBA's own file (the same emulator);
        // its save states and its companion's settings stay in its folder.
        let battery_root = if which == Core::PokeDaisy && linked_boot.is_none() {
            let mgba = root.join(Core::Mgba.text());
            std::fs::create_dir_all(&mgba).map_err(|e| e.to_string())?;
            mgba
        } else { core_root.clone() };
        let save = battery_root.join(format!("{rom_stem}.srm"));
        let rtc = battery_root.join(format!("{rom_stem}.rtc"));
        if linked_boot.is_some() {
            // Preserve the exact pre-Link solo SRAM/RTC and state identity in
            // the unique private session. Check the original files have not
            // changed before promoting any Link gameplay to SOLO.
            for (ext, target) in [("srm", &save), ("rtc", &rtc)] {
                let source = solo_core_root.join(format!("{rom_stem}.{ext}"));
                crate::linked_storage::copy_solo_battery(&source, target)
                    .map_err(|e| format!("Cannot seed private Link {ext}: {e}"))?;
                let baseline = core_root.join(format!("{rom_stem}.prelink.{ext}"));
                crate::linked_storage::copy_solo_battery(&source, &baseline)
                    .map_err(|e| format!("Cannot stage Link baseline {ext}: {e}"))?;
            }
            if let Some(snapshot) = linked_resume {
                atomic_write(&core_root.join("prelink.state"), snapshot)
                    .map_err(|e| format!("Cannot stage Link state baseline: {e}"))?;
            }
            // A13r3: compare the generation that SOLO will actually promote,
            // not a stale legacy export abandoned by cross-core migration.
            let ra_name = active_export_filename(&root, id, which)?;
            atomic_write(&core_root.join("prelink.retroarch-export-target.name"),
                ra_name.as_bytes()).map_err(|e|
                format!("Cannot stage Link RetroArch generation identity: {e}"))?;
            let ra_before = root.join(&ra_name);
            log_launch_timing(&format!(
                "Link export generation checkpoint: {}", if ra_name.contains(".gen-") {
                    "protected" } else { "standard" }));
            match std::fs::read(&ra_before) {
                Ok(data) => {
                    if data.is_empty() || data.len() > crate::linked_storage::MAX_SOLO_SNAPSHOT {
                        return Err("Existing RetroArch export exceeds Link rollback limit".into());
                    }
                    atomic_write(&core_root.join("prelink.retroarch-export.state.auto"), &data)
                        .map_err(|e| format!("Cannot stage Link RetroArch baseline: {e}"))?;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(e) => return Err(format!("Cannot inspect Link RetroArch baseline: {e}")),
            }
        }
        // Save states belong to their specific emulator core. Incompatible
        // mGBA/gpSP states must never be deserialized in the other core.
        // Legacy single-core .state files are still readable by mGBA only.
        let state_root = if linked_boot.is_some() { &core_root } else { &root };
        let mut state = state_root.join(format!("{id}.{}.state", which.as_str()));
        let mut retroarch_export = state_root.join(format!("{id}.{}.retroarch-export.state.auto", which.as_str()));
        // A cross-core SRAM import intentionally skips a possibly older
        // save-state. Its next Save & Eject must write a NEW generation,
        // never overwrite the ignored state or its RetroArch auto export.
        let generation_record = root.join(format!("{id}.{}.state-generation.active", which.as_str()));
        let generation_export_guard = root.join(format!("{id}.{}.state-export-protected", which.as_str()));
        let retroarch_import = state_root.join(format!("{id}.{}.retroarch-import.state.auto", which.as_str()));
        let manual_dir = state_root.join("ManualExports");
        std::fs::create_dir_all(&manual_dir).map_err(|e| e.to_string())?;
        let manual_export_prefix = manual_dir.join(format!("{id}.{}", which.as_str()));
        let ring = StateRing::new(
            if linked_boot.is_some() { core_root.as_path() } else { storage },
            platform, which, id);
        // RetroArch's manual states become Polaroids off the launch, on a
        // low-priority thread (beta17.1: four PICO-8 states held Splore
        // back 6 s); Android hands over the ones it brings in afterwards.
        {
            let staged = root.join("ManualImports").join(format!("{id}.{}", which.as_str()));
            let ring_root = if linked_boot.is_some() { core_root.clone() } else { storage.to_path_buf() };
            *MANUAL_ADOPT.lock().unwrap_or_else(|e| e.into_inner()) = linked_boot.is_none()
                .then(|| (ring_root, platform, which, id.to_string(), staged));
            adopt_manual_states_later();
        }
        // mGBA's libretro core looks for gba_bios.bin / gb_bios.bin /
        // gbc_bios.bin in RETRO_ENVIRONMENT_GET_SYSTEM_DIRECTORY.
        // Keep the user-selected SAF folder external and read-only: Android
        // has already staged only allowed BIOS files into this private folder.
        let bios = storage.join("BIOS");
        std::fs::create_dir_all(&bios).map_err(|e| e.to_string())?;
        // Both Neo Geo cores need a BIOS: neogeo.zip (Geolith's AES can do
        // with aes.zip alone). Say which, rather than "the core refused".
        // Geolith reads its system and region in retro_init, before the
        // options below are set: they go with the core's opening, and its
        // AES BIOS may be neogeo.zip's own.
        let extras = crate::settings::CoreExtras::current();
        let (system_dir, geolith_aes) = if which == Core::Geolith {
            geolith_system_dir(storage, &bios, extras.neogeo_region == 2)
                .map_err(|e| format!("Cannot prepare the Neo Geo BIOS: {e}"))?
        } else { (bios.clone(), false) };
        if platform == Platform::NeoGeo && !bios.join("neogeo.zip").is_file()
            && !(which == Core::Geolith && neogeo_system(extras.neogeo_bios, geolith_aes) == "aes") {
            return Err("Neo Geo needs neogeo.zip (BIOS folder or next to the games)".into());
        }
        // Gambatte decides on the boot ROM in retro_init, before the
        // options below are set.
        let init_options = match which {
            Core::Gambatte => vec![("gambatte_gb_bootloader".to_string(), "enabled".to_string())],
            Core::Geolith => vec![
                ("geolith_system_type".to_string(), neogeo_system(extras.neogeo_bios, geolith_aes).to_string()),
                ("geolith_region".to_string(), geolith_region(extras.neogeo_region).to_string()),
                ("geolith_palette".to_string(), GEOLITH_PALETTE.to_string()),
            ],
            _ => Vec::new(),
        };
        // FinalBurn Neo keeps a game's NVRAM (<set>.fs) and memory card
        // (<set>.memcard) in <save directory>/fbneo/, as in RetroArch: that
        // folder is Saves/FinalBurn Neo itself, so they sit beside every
        // other core's save (Share Saves, RomM, backups).
        let save_dir = if which == Core::FbNeo && linked_boot.is_none() {
            fbneo_save_dir(storage, &core_root).unwrap_or_else(|_| core_root.clone())
        } else { core_root.clone() };
        let core_open_at = Instant::now();
        let mut core = LibretroCore::open_with_options(core_file, &system_dir, &save_dir, &init_options)
            .map_err(|e| e.to_string())?;
        let core_open_ms = core_open_at.elapsed().as_millis();
        // Home consoles hand over frames of varying size (SNES hi-res, MD
        // H32/H40): keep each as it is instead of the GBA canvas.
        // PokeDaisy's canvas is the panel's shape at a whole game scale.
        core.set_native_video(!platform.handheld() || which == Core::PokeDaisy);
        // Exact upstream Slot libretro options for colour and Game Boy palettes.
        // Read only the 336-byte header: never read the entire cached ROM.
        // Game Boy carts only: byte 0x143 of a NES, SNES or Mega Drive ROM
        // is game data and once let SELECT+L2/R2 switch "palettes" there.
        let dmg_only = matches!(platform, Platform::Gb | Platform::Gbc) && which != Core::Gpsp
            && std::fs::File::open(rom).and_then(|mut file| {
                let mut header = [0u8; 0x150];
                file.read_exact(&mut header)?;
                Ok(header[0x143] & 0x80 == 0)
            }).unwrap_or(false);
        let palette_live = dmg_only && gb_palette.is_some();
        let solar = solar_cart(rom, which, platform);
        let motion = motion_cart(rom, which, platform);
        slot_retro::sensors::set_light_wanted(false);
        slot_retro::sensors::set_tilt_inverted(platform != Platform::Gba);
        match which {
            Core::Mgba => {
                if let Some(role) = linked_boot {
                    core.set_option("mgba_link", "on");
                    core.set_option("mgba_link_player", if role == Role::Host { "0" } else { "1" });
                    if let Some(path) = peer_rom {
                        core.set_option("mgba_link_peer_rom", path.to_str()
                            .ok_or("Remote ROM path is not UTF-8")?);
                    }
                    // Unset: the other player's GBA uses this console's BIOS
                    // (the two are the same). See scripts/patch-mgba-link-peer-bios.py.
                    if let Some(value) = peer_bios_option.as_deref() {
                        core.set_option("mgba_link_peer_bios", value);
                    }
                } else {
                    core.set_option("mgba_link", "off");
                }
                core.set_option("mgba_use_bios", "ON");
                core.set_option("mgba_skip_bios", "OFF");
                core.set_option("mgba_sgb_borders", "OFF");
                // Drill Dozer's built-in rumble is not Game Boy Player
                // hardware. Keep normal mGBA behavior for all other ROMs.
                let force_gbp = !drill_dozer_mgba_gbp_bypass(rom, which, platform);
                core.set_option("mgba_force_gbp", if force_gbp { "ON" } else { "OFF" });
                if !force_gbp {
                    log_launch_timing("Drill Dozer or GBA Video on mGBA: Game Boy Player OFF");
                }
                if let Some(name) = gb_palette.filter(|_| dmg_only) {
                    core.set_option("mgba_gb_model", "Game Boy");
                    core.set_option("mgba_gb_colors_preset", "0");
                    core.set_option("mgba_gb_colors", name);
                } else {
                    core.set_option("mgba_gb_model", "Autodetect");
                    core.set_option("mgba_gb_colors_preset", "1");
                    core.set_option("mgba_gb_colors", "GBC Dark Green →A");
                }
                core.set_option("mgba_color_correction",
                    if colour_correction { "Auto" } else { "OFF" });
            }
            // PokeDaisy is mGBA 0.10.5 with its companion over it: mGBA's
            // own options as slot. sets them (no Link), then its canvas
            // for this panel with EXPAND, the map out to the screen's edges.
            Core::PokeDaisy => {
                core.set_option("mgba_use_bios", "ON");
                core.set_option("mgba_skip_bios", "OFF");
                core.set_option("mgba_sgb_borders", "OFF");
                if let Some(name) = gb_palette.filter(|_| dmg_only) {
                    core.set_option("mgba_gb_model", "Game Boy");
                    core.set_option("mgba_gb_colors_preset", "0");
                    core.set_option("mgba_gb_colors", name);
                } else {
                    core.set_option("mgba_gb_model", "Autodetect");
                    core.set_option("mgba_gb_colors_preset", "1");
                    core.set_option("mgba_gb_colors", "GBC Dark Green →A");
                }
                core.set_option("mgba_color_correction",
                    if colour_correction { "Auto" } else { "OFF" });
                let (w, h) = crate::runtime::panel_size();
                core.set_option("pokedaisy_panel", &format!("{w}x{h}"));
                // ZOOM, EXPAND or ORIGINAL, as this game was last shown.
                core.set_option("pokedaisy_aspect",
                    &crate::pokedaisy_view::view_for(storage, rom_stem).option());
                // INTRO: the start-up screens in ORIGINAL or EXPAND.
                core.set_option("pokedaisy_intro", crate::pokedaisy_view::intro_option(
                    crate::pokedaisy_view::intro_expands(storage, rom_stem)));
            }
            Core::Gpsp => {
                // Replicate official Slot/fork's core.rs: this option must
                // precede core.load(), and reloading is necessary to switch.
                core.set_option("gpsp_serial", gpsp_serial);
                core.set_option("gpsp_bios", "auto");
                core.set_option("gpsp_boot_mode", "bios");
                core.set_option("gpsp_color_correction",
                    if colour_correction { "enabled" } else { "disabled" });
            }
            Core::Gambatte => {
                // Same choices as mGBA: the GB/GBC boot ROM when the user
                // supplied one, GBC colours for DMG carts unless a Slot
                // palette is picked, and GBC colour correction on request.
                core.set_option("gambatte_gb_hwmode", "Auto");
                core.set_option("gambatte_gb_bootloader", "enabled");
                core.set_option("gambatte_up_down_allowed", "disabled");
                // RetroArch's default. Without a value Gambatte reads 0
                // and rumble carts (Pokémon Pinball) never vibrate.
                core.set_option("gambatte_rumble_level", "10");
                match gb_palette.and_then(crate::gb_core_switch::gambatte_palette) {
                    Some(name) => {
                        core.set_option("gambatte_gb_colorization", "internal");
                        core.set_option("gambatte_gb_internal_palette", name);
                        if let Some(twb64) = gb_palette.and_then(crate::gb_core_switch::gambatte_twb64) {
                            core.set_option("gambatte_gb_palette_twb64_1", twb64);
                        }
                    }
                    None => core.set_option("gambatte_gb_colorization", "GBC"),
                }
                core.set_option("gambatte_gbc_color_correction",
                    if colour_correction { "GBC only" } else { "disabled" });
            }
            // The home console cores run on their own defaults, exactly as
            // RetroArch starts them: region, palette and pads automatic.
            // On a near-square screen the NES hides its overscan lines.
            Core::Fceumm | Core::Nestopia => {
                if let Some(lines) = crate::video_mode::nes_overscan_lines(crate::runtime::panel_size()) {
                    let key = if which == Core::Fceumm { "fceumm" } else { "nestopia" };
                    core.set_option(&format!("{key}_overscan_v_top"), lines);
                    core.set_option(&format!("{key}_overscan_v_bottom"), lines);
                }
            }
            Core::Snes9x => {}
            Core::Bsnes => {
                // States made before 3.2.3 ran the DSP chips at low level (the
                // core's own fallback): keep it, so they still load. RetroArch's
                // default (HLE) is lighter but not state-compatible.
                core.set_option("bsnes_coprocessor_prefer_hle", "OFF");
                // RetroArch's defaults: the core's own fallback blurs the
                // picture (hi-res blending) and applies its hotfixes.
                core.set_option("bsnes_blur_emulation", "OFF");
                core.set_option("bsnes_hotfixes", "OFF");
            }
            Core::GenesisPlusGx => {
                // Sega CD and the lock-on adapters are not carts slot. shows.
                core.set_option("genesis_plus_gx_lock_on", "disabled");
                // Sega boot ROMs are optional. Follow core defaults even when
                // firmware was imported or fetched: avoid Gearsystem's Sonic
                // cold-boot freeze and BIOS mapping on resumed states.
                core.set_option("genesis_plus_gx_bios", "disabled");
            }
            // fake-08 needs no options: its defaults are PICO-8's.
            Core::Picodrive | Core::Fake08 => {}
            // Splore fetches through slot. (cores/pico8real has no HTTP of its own).
            Core::Pico8 => {
                crate::pico8::install_http();
                core.set_option("pico8_boot", if crate::pico8::splore() { "splore" } else { "cart" });
            }
            Core::Gearsystem => {
                core.set_option("gearsystem_bios_gg", "Disabled");
                core.set_option("gearsystem_bios_sms", "Disabled");
            }
            Core::Neopop => {}
            // RetroArch's "auto" gives 48 kHz on this output; slot. answers no
            // target rate, so the core fell back to 44.1 kHz.
            Core::Race => core.set_option("race_audio_samplerate", "48000"),
            // A game held upright is turned on screen, its buttons with it
            // (Beetle Cygne's own Auto mapping); never SELECT to rotate.
            Core::BeetleCygne => {
                core.set_option("wswan_rotate_display", if ws_upright(rom) { "portrait" } else { "landscape" });
                core.set_option("wswan_rotate_keymap", "auto");
                core.set_option("wswan_60hz_mode", if crate::runtime::handheld_core_60hz(75.47) {
                    "enabled"
                } else { "disabled" });
            }
            // A Lynx game held upright is turned on screen, its buttons
            // with it: both cores' own Auto, as RetroArch starts them.
            // SELECT turns the screen by hand in Beetle Lynx's Manual
            // mode only; slot. never maps SELECT for the Lynx.
            // Handy at 60 Hz, as RetroArch starts it, unless the screen
            // itself runs at the Lynx's 75 Hz (left unset, Handy takes 75).
            Core::Handy => {
                core.set_option("handy_rot", "Auto");
                core.set_option("handy_refresh_rate", if crate::runtime::handheld_core_60hz(75.0) {
                    "60"
                } else { "75" });
            }
            Core::BeetleLynx => core.set_option("lynx_rot_screen", "auto"),
            // PokeMini runs on its own defaults, as RetroArch starts it (the
            // cart's rumble on the device), its LCD Filter the player's
            // (Settings > Systems > Pokemon mini), and its LCD drawn at the
            // scale that leaves the screen a whole multiple (KPA: 5x, then
            // x2), else 4x as RetroArch.
            // FinalBurn Neo finds the set's BIOS in neogeo.zip (the game's
            // folder, then system/); a BIOS it lacks falls back to the
            // set's own DIP switch (MVS), as in RetroArch.
            Core::FbNeo => {
                let aes = bios.join("aes.zip").is_file();
                let extras = crate::settings::CoreExtras::current();
                core.set_option("fbneo-neogeo-mode",
                    crate::settings::fbneo_neogeo_mode(extras.neogeo_bios, extras.neogeo_region, aes));
                // Each game its own memory card, as Geolith's (the AES saves
                // its games there).
                core.set_option("fbneo-memcard-mode", "per-game");
                // RetroArch's defaults, which FinalBurn Neo only takes when
                // asked: 4-point sound and FM, 32-bit colours, high scores.
                core.set_option("fbneo-sample-interpolation", "4-point 3rd order");
                core.set_option("fbneo-fm-interpolation", "4-point 3rd order");
                core.set_option("fbneo-allow-depth-32", "enabled");
                core.set_option("fbneo-hiscores", "enabled");
            }
            // Geolith reads aes.zip for the AES, neogeo.zip for the MVS and
            // the Universe BIOS; AES without aes.zip starts on the MVS.
            Core::Geolith => {
                core.set_option("geolith_system_type", neogeo_system(extras.neogeo_bios, geolith_aes));
                core.set_option("geolith_region", geolith_region(extras.neogeo_region));
                core.set_option("geolith_palette", GEOLITH_PALETTE);
            }
            // 224 lines, as the SNES and the NES with their overscan hidden
            // (Siham 2026-11-27).
            Core::BeetlePceFast => {
                core.set_option("pce_fast_initial_scanline", "11");
                core.set_option("pce_fast_last_scanline", "234");
            }
            Core::BeetlePce => {
                core.set_option("pce_initial_scanline", "11");
                core.set_option("pce_last_scanline", "234");
                // No side overscan (the core's own fallback; "auto" would
                // change the frame's width under the PC Engine overlays).
                core.set_option("pce_h_overscan", "disabled");
                // RetroArch's defaults for its sound: the CoreGrafx PSG and
                // the lightest resampler (the core's fallbacks: auto and 3).
                core.set_option("pce_psgrevision", "HuC6280A");
                core.set_option("pce_resamp_quality", "0");
            }
            Core::PokeMini => {
                let scale = crate::video_mode::pokemini_scale(crate::runtime::panel_size());
                core.set_option("pokemini_video_scale", &format!("{scale}x"));
                core.set_option("pokemini_60hz_mode", if crate::runtime::handheld_core_60hz(72.0) {
                    "enabled"
                } else { "disabled" });
                // The cart's rumble at RetroArch's level (left unset: 0, none).
                core.set_option("pokemini_rumble_lv", "10");
            }
        }
        // The 3.0 systems' own options from Settings > Systems (sprite
        // limit, language, palettes, the Pokemon mini's LCD).
        for (key, value) in crate::settings::CoreExtras::current().options(platform, which) {
            core.set_option(key, value);
        }
        // rcheevos shares ONE evaluator, protected against cross-console
        // memory reads. GB=4 / GBA=5 / GBC=6 use their own libretro maps.
        // Speculative frames never reach it (including GB/GBC Run-Ahead).
        let console = platform.system().retroachievements;
        // Second-instance Run-Ahead boots its copy from these, solo only.
        let runahead_secondary_spec = linked_boot.is_none().then(|| crate::runahead_secondary::Spec {
            core_file: core_file.to_path_buf(),
            system_dir: bios.clone(),
            scratch_dir: storage.join("RunAheadInstance"),
            rom: rom.to_path_buf(),
            options: core.options(),
            primary_id: core.instance_id(),
            native_video: !platform.handheld() || which == Core::PokeDaisy,
        });
        // A system slot. has no RetroAchievements for (PICO-8: 0) is never
        // wrapped. The Neo Geo's sets are RetroAchievements' Arcade ones,
        // made on FinalBurn Neo's memory; Geolith's .neo (rcheevos 12.4
        // hash) reads the same RAM once its words are swapped (slot-retro
        // home_map 27), softcore as everywhere (Siham 2026-11-28).
        let ra_core = console != 27 || matches!(which, Core::FbNeo | Core::Geolith);
        let mut core: Box<dyn RetroCore> = match achievements {
            Some(service) if slot_achievements::supported_console(console) && ra_core =>
                service.wrap_for_console(Box::new(core), console),
            _ => Box::new(core),
        };
        // bsnes keeps its battery itself, named after the ROM file and
        // written to the save directory when the game unloads, as in
        // RetroArch. Hand it the cart under its own name, so the file is
        // Saves/bsnes/<game>.srm like every other core's. Handy (.eeprom),
        // PokeMini (.eep), Beetle NeoPop (.flash) and RACE (.ngf) name
        // theirs the same way, as in RetroArch; fake-08 (.p8d.txt, the
        // game's first cartdata, and .p8key, its id) by slot.'s patch.
        // 3.0-rc1 let NeoPop and RACE name their flash after the cached ROM
        // file: that save becomes the game's own once.
        if linked_boot.is_none() {
            if let (Some(ext), Some(cached)) = (match which {
                Core::Neopop => Some("flash"), Core::Race => Some("ngf"), _ => None,
            }, rom.file_stem().and_then(|s| s.to_str())) {
                let old = core_root.join(format!("{cached}.{ext}"));
                let new = core_root.join(format!("{rom_stem}.{ext}"));
                if cached != rom_stem && old.is_file() && !new.exists() {
                    let _ = std::fs::rename(&old, &new);
                }
            }
        }
        // FinalBurn Neo knows a Neo Geo game by its set's file name
        // (mslug.zip), Geolith names its saves after the file: both get the
        // cart's own name too.
        let alias_at = Instant::now();
        let named_rom = if matches!(which, Core::Bsnes | Core::Handy | Core::PokeMini
                | Core::Neopop | Core::Race | Core::Fake08 | Core::FbNeo | Core::Geolith)
            && linked_boot.is_none() {
            Some(named_rom_alias(storage, rom, rom_stem, which == Core::FbNeo)?)
        } else { None };
        let alias_ms = alias_at.elapsed().as_millis();
        // The player's own PICO-8 plays the game's save: fake-08's with Share
        // Core Saves, else its own (Saves/PICO-8).
        let pico8_saves = (which == Core::Pico8 && linked_boot.is_none() && !crate::pico8::splore())
            .then(|| crate::pico8::SaveBridge::open(
                &root.join(if crate::gb_core_switch::sharing() { Core::Fake08 } else { Core::Pico8 }.text()),
                &core_root.join("pico-8"), rom_stem));
        // A Neo Geo Pocket core reads its flash file as the game loads: the
        // other core's newer one is written its way first (Share Core Saves).
        let carried_flash = platform == Platform::Ngp && linked_boot.is_none()
            && crate::gb_core_switch::sharing() && match
            crate::gb_core_switch::carry_ngp_flash(&root, rom_stem, which, rom) {
            Ok(carried) => carried,
            Err(error) => {
                crate::log_warn(&format!("flash carry from the other core skipped: {error}"));
                false
            }
        };
        let cheat_stage_at = Instant::now();
        // FinalBurn Neo turns <system>/fbneo/cheats/<set>.ini into options
        // as the game loads: the set's cheats are written there first.
        if which == Core::FbNeo {
            let loaded = named_rom.as_deref().unwrap_or(rom);
            if let Some(set) = loaded.file_stem().and_then(|s| s.to_str()) {
                if let Err(error) = crate::cheats::stage_fbneo(&system_dir, set) {
                    crate::log_warn(&format!("FinalBurn Neo cheats not written: {error}"));
                }
            }
        }
        let cheat_stage_ms = cheat_stage_at.elapsed().as_millis();
        let core_load_at = Instant::now();
        core.load(named_rom.as_deref().unwrap_or(rom)).map_err(|e| e.to_string())?;
        if which == Core::FbNeo {
            log_launch_timing(&format!("FBNeo launch: open={core_open_ms}ms, ROM alias={alias_ms}ms, cheats={cheat_stage_ms}ms, load ROM={}ms",
                core_load_at.elapsed().as_millis()));
        }
        let load_ms = opening_at.elapsed().as_millis();
        let restore_started = Instant::now();
        // With Share Saves, a GB/GBC cart switched between mGBA and Gambatte
        // brings its newer battery along; that core's older state must not resume.
        let carried_battery = carried_flash || linked_boot.is_none() && crate::gb_core_switch::sharing() && match
            crate::gb_core_switch::carry_battery_for(&root, rom_stem, which, platform, Some(rom)) {
            Ok(carried) => carried,
            Err(error) => {
                crate::log_warn(&format!("battery carry from the other core skipped: {error}"));
                false
            }
        };
        // Share Core Saves off: a Pokemon game PokeDaisy now plays by default
        // finds the other core's save the first time (carry_first_battery).
        let carried_battery = carried_battery || linked_boot.is_none() && !crate::gb_core_switch::sharing()
            && match crate::gb_core_switch::carry_first_battery(&root, rom_stem, which, platform) {
            Ok(carried) => carried,
            Err(error) => {
                crate::log_warn(&format!("battery carry to PokeDaisy skipped: {error}"));
                false
            }
        };
        if carried_battery {
            log_launch_timing(&format!(
                "{}: newer battery from the other GB core, save state not resumed", which.text()));
        }
        let ram = std::fs::read(&save).or_else(|err| {
            if linked_boot.is_none() && err.kind() == std::io::ErrorKind::NotFound {
                // Migrate the pre-0.0.7 hashed cache non-destructively.
                std::fs::read(root.join(format!("{id}.{}.srm", which.as_str())))
                    .or_else(|_| {
                        if which == Core::Mgba {
                            std::fs::read(root.join(format!("{id}.srm")))
                        } else { Err(err) }
                    })
            } else { Err(err) }
        });
        // What the launch line says came back, for a save that "didn't load".
        let mut sram_note = String::from("none");
        let mut state_note = String::from(if resume_state { "none" } else { "off" });
        let mut resume_refused = false;
        if let Ok(ram) = ram {
            sram_note = format!("{} bytes", ram.len());
            if let Err(error) = core.load_save_ram(&ram) {
                // Never continue with blank RAM and subsequently export it
                // over a verified shared save from the OTHER emulator.
                let marker = root.join(format!("{id}.{}.skip-resume.once", which.as_str()));
                if linked_boot.is_some() || marker.is_file() {
                    // A fresh Link session must never continue with blank
                    // battery data when the exact solo SRAM copy was refused.
                    // Abandon this isolated attempt and restore the solo core.
                    return Err(format!("Core rejected required GBA SRAM; originals preserved: {error}"));
                }
                crate::log_warn(&format!("SRAM restore skipped: {error}"));
                sram_note = format!("refused ({error})");
            }
        }
        if let Ok(bytes) = std::fs::read(&rtc) {
            if let Err(error) = core.load_rtc(&bytes) {
                crate::log_warn(&format!("RTC restore skipped: {error}"));
                sram_note.push_str(&format!(", RTC refused ({error})"));
            } else {
                sram_note.push_str(", RTC");
            }
        }
        // Both Link cores start from this player's exact live SOLO snapshot
        // and private SRAM/RTC. mGBA wraps it as a two-GBA SLK1 container;
        // gpSP restores the original single-GBA state in a NEW sandboxed
        // core with the desired serial mode already set before ROM load.
        // Neither may silently restart at the title screen on a bad state.
        if let Some(solo) = linked_resume {
            if which == Core::Mgba {
                // Another cartridge or another BIOS: this console's state
                // fits only its own GBA. The other player's GBA starts fresh
                // and receives that player's own state in the exchange.
                let own_half_only = peer_rom.is_some() || peer_bios_option.is_some();
                let combined = if own_half_only {
                    let fresh = core.serialize().map_err(|e|
                        format!("Cannot capture the fresh Link pair: {e}"))?;
                    let player = if linked_boot == Some(Role::Host) { 0 } else { 1 };
                    crate::link_state::with_local_player(&fresh, player, solo)
                        .ok_or("Cannot restore own state without modifying peer cartridge")?
                } else { crate::link_state::pair(solo) };
                core.unserialize(&combined).map_err(|error|
                    format!("Cannot restore live solo game into Link engine: {error}"))?;
                let verified = core.serialize().map_err(|error|
                    format!("Cannot verify new SLK1 link session: {error}"))?;
                if !crate::link_state::is_pair(&verified) {
                    return Err("mGBA Link restored without two-GBA SLK1 state".into());
                }
                log_launch_timing(if own_half_only {
                    "mGBA Link: distinct ROMs or BIOS, own solo state only; private peer kept fresh"
                } else {
                    "mGBA Link: loaded live solo progress into isolated SLK1 pair"
                });
            } else {
                core.unserialize(solo).map_err(|error|
                    format!("Cannot restore live gpSP progress into private Link core: {error}"))?;
                let verified = core.serialize().map_err(|error|
                    format!("Cannot verify private gpSP Link restore: {error}"))?;
                crate::linked_storage::validate_solo_snapshot(&verified)?;
                log_launch_timing("gpSP Link: loaded solo progress into private libretro save directory");
            }
        }
        // Switching GBA emulation cores can import a newer battery save from
        // the other core. A stale same-core .state.auto would roll progress
        // backwards despite correct SRAM syncing. Kotlin stages a one-shot
        // marker ONLY when the imported save comes from the other core.
        let skip_resume_marker = root.join(format!("{id}.{}.skip-resume.once", which.as_str()));
        // The same guard after a session that saved in-game but ejected
        // without a state: the old auto-state is older than the battery.
        let stale_state = root.join(format!("{id}.{}.state-stale.once", which.as_str()));
        // Link sessions never consume a pending solo mGBA/gpSP
        // cross-core guard; it belongs exclusively to solo resume.
        // mGBA and PokeDaisy run one battery: the other one saved since
        // this core's states were made, so they are older than the save.
        let shares_battery = linked_boot.is_none() && Core::pokedaisy_system(platform)
            && matches!(which, Core::Mgba | Core::PokeDaisy);
        if shares_battery {
            if crate::gb_core_switch::battery_changed_hands(&save, which) && !stale_state.exists() {
                atomic_write(&stale_state, &[1])
                    .map_err(|e| format!("Cannot set aside the older save states: {e}"))?;
                log_launch_timing(&format!(
                    "{}: the save changed under the other core, its states not resumed", which.text()));
            }
            if let Err(error) = crate::gb_core_switch::mark_battery_holder(&save, which) {
                crate::log_warn(&format!("battery holder not noted: {error}"));
            }
        }
        let cross_core_import = linked_boot.is_none()
            && (skip_resume_marker.exists() || stale_state.exists());
        if cross_core_import {
            use std::time::{SystemTime, UNIX_EPOCH};
            let nonce = SystemTime::now().duration_since(UNIX_EPOCH)
                .map_err(|e| format!("Invalid system clock for state generation: {e}"))?
                .as_nanos();
            let key = format!("{id}.{}.gen-{nonce}", which.as_str());
            state = root.join(format!("{key}.state"));
            retroarch_export = root.join(format!("{key}.retroarch-export.state.auto"));
            // Fail closed BEFORE consuming the legacy one-shot guard: if
            // storage is unavailable the user cannot accidentally overwrite
            // old states or resume the wrong historical timeline.
            atomic_write(&generation_export_guard, b"preserve previous auto-state")
                .map_err(|e| format!("Cannot guard existing RetroArch states: {e}"))?;
            atomic_write(&generation_record, key.as_bytes())
                .map_err(|e| format!("Cannot record protected save-state generation: {e}"))?;
            for marker in [&skip_resume_marker, &stale_state] {
                if marker.exists() {
                    std::fs::remove_file(marker)
                        .map_err(|e| format!("Cannot clear cross-core resume guard: {e}"))?;
                }
            }
            log_launch_timing("Cross-core SRAM selected: new immutable state generation; old auto states protected");
        } else if linked_boot.is_none() {
            if let Some(key) = active_state_generation(&root, id, which)? {
                state = root.join(format!("{key}.state"));
                retroarch_export = root.join(format!("{key}.retroarch-export.state.auto"));
            }
        }
        let gambatte_legacy_export = which == Core::Gambatte && std::fs::read(&retroarch_import)
            .ok().and_then(|bytes| retroarch_state::decode(&bytes).ok())
            .is_some_and(|raw| crate::gambatte_state::lacks_sachen(&raw));
        if resume_state && (cross_core_import || carried_battery) {
            state_note = String::from("set aside, the save is newer");
        }
        if resume_state && linked_boot.is_none() && !cross_core_import && !carried_battery {
            // Prefer a successfully decoded RetroArch auto state, then the
            // Slot private state. A compressed/unrecognized external file is
            // kept intact and is NEVER interpreted as raw emulator memory.
            let external = std::fs::read(&retroarch_import)
                .ok().and_then(|bytes| match retroarch_state::decode(&bytes) {
                    // An older RetroArch Gambatte's state gets today's layout.
                    Ok(raw) if gambatte_legacy_export =>
                        Some(crate::gambatte_state::add_sachen(&raw).unwrap_or(raw)),
                    Ok(raw) => Some(raw),
                    Err(error) => {
                        crate::log_warn(&format!("external {} savestate skipped: {error}", which.text()));
                        None
                    }
                });
            let local = || std::fs::read(&state).or_else(|err| {
                if which == Core::Mgba && err.kind() == std::io::ErrorKind::NotFound {
                    std::fs::read(root.join(format!("{id}.state")))
                } else {
                    Err(err)
                }
            }).ok();
            // Re-entering solo after mGBA Link must resume the *fresh*
            // solo snapshot preserved before switching cores. Older
            // RetroArch imports must not silently roll back that timeline.
            let marker = state.with_extension("prefer-solo-after-link.once");
            let prefer_private = marker.is_file();
            let from_retroarch = external.is_some();
            let (chosen, used_private) = if state != root.join(format!("{id}.{}.state", which.as_str()))
                && generation_export_guard.is_file() {
                // A state deliberately skipped during SharedGBA migration
                // cannot reappear through an old external RetroArch auto.
                // Android lifts the guard once that old auto-state is backed
                // up and the generation's own state has reached RetroArch.
                (std::fs::read(&state).ok(), false)
            } else if prefer_private {
                match local() {
                    Some(bytes) => (Some(bytes), true),
                    None => (external, false),
                }
            } else { (external.or_else(local), false) };
            let source = if from_retroarch && !used_private { "RetroArch" } else { "slot." };
            if let Some(bytes) = chosen {
                // Keep all other cores' existing resume policy. FBNeo's raw
                // scan has no self-describing layout and may partially mutate
                // the freshly loaded game before refusing an older state.
                if which == Core::FbNeo {
                    let fresh = core.serialize().unwrap_or_else(|e| {
                        crate::log_warn(&format!("Cannot verify FBNeo state size: {e}"));
                        Vec::new()
                    });
                    log_launch_timing(&format!("FBNeo resume: incoming {} bytes, expected {} bytes",
                        bytes.len(), fresh.len()));
                    if !fbneo_resume_size_matches(&fresh, &bytes) {
                        let key = protect_rejected_fbneo_state(&root, id, &bytes)?;
                        state = root.join(format!("{key}.state"));
                        retroarch_export = root.join(format!("{key}.retroarch-export.state.auto"));
                        resume_refused = true;
                        state_note = format!("{source}'s refused ({} bytes; expected {})", bytes.len(), fresh.len());
                        crate::log_warn("FBNeo state size mismatch; original preserved, no memory restored");
                    } else {
                        // FBNeo writes these files when its core unloads.
                        // Preserve the on-disk battery and memory card before
                        // attempting a restore, so a failed scan cannot replace
                        // them during the clean reload.
                        let persistent = ["fs", "memcard"].into_iter().map(|ext| {
                            let path = save_dir.join("fbneo").join(format!("{rom_stem}.{ext}"));
                            let bytes = match std::fs::read(&path) {
                                Ok(bytes) => Some(bytes),
                                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                                Err(e) => return Err(format!("Cannot protect FBNeo save: {e}")),
                            };
                            Ok((path, bytes))
                        }).collect::<Result<Vec<_>, String>>()?;
                        match core.unserialize(&bytes) {
                            Ok(()) => state_note = format!("{source}'s, {} bytes", bytes.len()),
                            Err(error) => {
                                protect_rejected_fbneo_state(&root, id, &bytes)?;
                                crate::log_warn(&format!("FBNeo resume refused; reopening clean: {error}"));
                                // Best effort to restore the known fresh core
                                // before its destructor; never run it again.
                                let _ = core.unserialize(&fresh);
                                drop(core);
                                for (path, data) in persistent {
                                    match data {
                                        Some(bytes) => atomic_write(&path, &bytes).map_err(|e| e.to_string())?,
                                        None => match std::fs::remove_file(&path) {
                                            Ok(()) => (),
                                            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                                            Err(e) => return Err(e.to_string()),
                                        },
                                    }
                                }
                                let mut session = Self::open_internal(rom, core_file, storage, which,
                                    platform, false, rom_stem, gb_palette, colour_correction, achievements,
                                    linked_boot, gpsp_serial, linked_resume, peer_rom, peer_bios)?;
                                session.resume_refused = true;
                                return Ok(session);
                            }
                        }
                    }
                } else { match core.unserialize(&bytes) {
                    Ok(()) if used_private => {
                        std::fs::remove_file(&marker).map_err(|e|
                            format!("Cannot clear one-shot solo-state guard: {e}"))?;
                        state_note = format!("slot.'s, {} bytes", bytes.len());
                    }
                    Ok(()) => state_note = format!("{source}'s, {} bytes", bytes.len()),
                    Err(error) => {
                        crate::log_warn(&format!("{} state resume skipped: {error}", which.text()));
                        state_note = format!("{source}'s refused ({error}, {} bytes)", bytes.len());
                    }
                } }
            }
        }
        log_launch_timing(&format!(
            "Core init + ROM: {load_ms}ms, SRAM/RTC/state restore: {}ms, resume={resume_state}, total: {}ms; \
             {}: save {sram_note}; state {state_note}",
            restore_started.elapsed().as_millis(), opening_at.elapsed().as_millis(), which.text()
        ));
        let sample_rate = core.av_info().sample_rate.round() as i32;
        let fps = core.av_info().fps.clamp(30.0, 120.0);
        let flash_guard = mgba_flash_runahead_guard(rom, which, platform);
        let sma4_guard = sma4_runahead_guard(rom, platform);
        if flash_guard && linked_boot.is_none() {
            log_launch_timing("mGBA Flash safety: Run-Ahead OFF for Pokemon Gen III, including after End Link; gpSP unchanged");
        }
        if sma4_guard {
            log_launch_timing("Super Mario Advance 4: Run-Ahead OFF for mGBA/gpSP to protect SRAM");
        }
        // A worker only owns immutable copies of SOLO battery files. Private
        // Link sessions retain their existing synchronous checkpointing.
        // Thread startup failure safely falls back to the old GL writes.
        let battery_writer = if linked_boot.is_none() {
            match BatteryWriter::spawn() {
                Ok(worker) => Some(worker),
                Err(error) => {
                    log_launch_timing(&format!(
                        "F7 async battery unavailable; using synchronous writes: {error}"));
                    None
                }
            }
        } else { None };
        let opening_battery = core.save_ram_verified().ok().flatten().map(|ram| battery_hash(&ram));
        let mut session = Self {
            resume_refused,
            stale_state: linked_boot.is_none().then_some(stale_state), opening_battery,
            core, link: None, game_link: None, link_touched: false, home_netplay: None,
            link_peer_bios: peer_bios_option.is_some(), linked_boot, gpsp_serial,
            rom_path: rom.to_path_buf(), rom_stem: rom_stem.to_owned(),
            save, rtc, manual_export_prefix, state, retroarch_export,
            gambatte_legacy_export, ring,
            rewind: RewindThread::spawn(REWIND_BYTES), rewind_frames: 0,
            frame_count: 0, palette_live, core_kind: which, core_runahead: 0,
            full_pad: matches!(platform, Platform::Snes | Platform::Md | Platform::Ws | Platform::NeoGeo),
            upright: which == Core::BeetleCygne && ws_upright(rom),
            square_listed: crate::square_games::listed(platform, rom),
            colour: colour_cart(platform, rom),
            // The Game Gear, Neo Geo Pocket and WonderSwan have no second
            // pad: their link cable is another console.
            second_player: !platform.handheld() && !matches!(platform,
                Platform::Gg | Platform::Ngp | Platform::Ws | Platform::Lynx | Platform::Pokemini
                | Platform::Pico8),
            port2: 0, layouts: [None, None],
            blending: None, slot_blending: crate::frame_blend::Mode::Off,
            runahead_video: Vec::new(), runahead_size: (0, 0), runahead_state: Vec::new(),
            // bsnes shows the frame before an unserialize on the first run
            // after it, so a predicted picture would be stale: no Run-Ahead.
            // The player's own PICO-8: a 33 MB state, none while Splore downloads.
            // fake-08's state holds its Lua heap: too heavy to run ahead for PICO-8's games.
            runahead_unavailable: matches!(which, Core::Bsnes | Core::Pico8 | Core::Fake08),
            runahead_rollback_failed: false,
            runahead_discard_confirm: false,
            runahead_probe: RunaheadProbe::default(),
            runahead_secondary_spec, runahead_secondary: None,
            runahead_secondary_unavailable: false,
            preempt: crate::preemptive::Preempt::default(),
            last_step_timings: FrameStepTimings::default(),
            mgba_flash_runahead_guard: flash_guard,
            kept_flash_save: false,
            sma4_runahead_guard: sma4_guard,
            solar, motion, sun_luminance: None, sun_auto_minutes: None,
            pending_undo: None, last_sram: Instant::now(), battery_writer,
            cheat_file: linked_boot.is_none()
                .then(|| crate::cheats::saved_path(storage, platform, rom_stem)),
            cheats: Vec::new(),
            sample_rate: core_sample_rate(sample_rate),
            fps,
            pico8_saves,
            save_parts: String::new(),
        };
        // The handheld's default sun until the runtime applies this game's own.
        let light = slot_retro::sensors::available() & slot_retro::sensors::ILLUMINANCE != 0;
        session.set_sun(crate::emulation::default_sun(light));
        if let Some(path) = session.cheat_file.as_ref() {
            session.cheats = crate::cheats::read_saved(path);
            if !session.cheats.is_empty() {
                log_launch_timing(&format!("Cheats: {} turned on", session.cheats.len()));
                session.apply_cheats();
            }
        }
        Ok(session)
    }

    /// What the last checkpoint took, part by part (the eject's line).
    pub fn take_save_parts(&mut self) -> String { std::mem::take(&mut self.save_parts) }

    /// The cheats turned on for this game.
    pub fn cheats(&self) -> &[crate::cheats::Cheat] { &self.cheats }

    /// The cheats the core offers as its own options (FinalBurn Neo: the
    /// set's .ini), one per value that is not off.
    pub fn option_cheats(&self) -> Option<crate::cheats::Source> {
        let cheats: Vec<crate::cheats::Cheat> = self.core.option_cheats().into_iter()
            .flat_map(|(key, name, values)| {
                let several = values.len() > 2;
                values.into_iter().skip(1).map(move |value| crate::cheats::Cheat {
                    desc: if several { format!("{name}: {}", crate::cheats::option_value_label(&value)) }
                        else { name.clone() },
                    code: format!("{}{key}={value}", slot_retro::OPTION_CHEAT),
                })
            })
            .collect();
        (!cheats.is_empty()).then(|| crate::cheats::Source { label: "FinalBurn Neo".into(), cheats })
    }

    /// Cheats belong to a solo game (Multiplayer boots a private one).
    pub fn takes_cheats(&self) -> bool { self.cheat_file.is_some() }

    /// Turn on these cheats (and off every other), kept for the next start.
    pub fn set_cheats(&mut self, cheats: Vec<crate::cheats::Cheat>) -> Result<(), String> {
        let path = self.cheat_file.clone().ok_or("No cheats during Multiplayer")?;
        crate::cheats::write_saved(&path, &cheats).map_err(|e| e.to_string())?;
        self.cheats = cheats;
        self.apply_cheats();
        Ok(())
    }

    /// Hand the cheats to the core (and Run-Ahead's copy): none while
    /// another console plays along, or the two would drift apart.
    fn apply_cheats(&mut self) {
        let codes: Vec<String> = if self.cheat_file.is_none() || self.in_multiplayer() {
            Vec::new()
        } else {
            self.cheats.iter().map(|cheat| cheat.code.clone()).collect()
        };
        self.core.set_cheats(&codes);
        if let Some(copy) = self.runahead_secondary.as_mut() { copy.set_cheats(&codes); }
        self.runahead_video.clear();
        self.preempt.clear();
    }

    /// The second local player's buttons for the next frames. Ignored by
    /// Game Boy games and during Multiplayer, where port 2 is the other
    /// console's.
    pub fn set_port2(&mut self, buttons: u16) {
        self.port2 = if self.second_player { buttons } else { 0 };
    }

    /// Both ports' Controls, resolved by the runtime for this game.
    pub fn set_layouts(&mut self, layouts: [crate::controls::Resolved; 2]) {
        self.layouts = layouts.map(Some);
    }

    pub fn has_layouts(&self) -> bool { self.layouts[0].is_some() }

    /// What L1/R1 do on Port 1 where the console has no such buttons.
    pub fn shoulder_role(&self) -> Option<crate::controls::ShoulderRole> {
        self.layouts[0].as_ref().and_then(|layout| layout.shoulders)
    }

    /// Port 1's C / Z role, where C and Z are spare (as L1 / R1's).
    pub fn cz_role(&self) -> Option<crate::controls::ShoulderRole> {
        self.layouts[0].as_ref().and_then(|layout| layout.cz)
    }

    /// slot.'s buttons on `port` as the core reads them on `frame`.
    fn pad(&self, port: usize, buttons: ButtonMask, turbo: bool, frame: u32) -> ButtonMask {
        // PokeDaisy's own keys reach it as they are: X its companion, Y and
        // L3 its quick menu (no turbo or second A / B on X and Y), L1 / R1
        // its companion's tabs, on the Game Boy too (whose game ignores them).
        if self.core_kind == Core::PokeDaisy && port == 0 {
            let own = buttons.0 & (ButtonMask::X | ButtonMask::Y | ButtonMask::L3
                | ButtonMask::L | ButtonMask::R);
            let rest = self.pad_mapped(port, ButtonMask(buttons.0 & !own), turbo, frame);
            return ButtonMask(rest.0 | own);
        }
        self.pad_mapped(port, buttons, turbo, frame)
    }

    fn pad_mapped(&self, port: usize, buttons: ButtonMask, turbo: bool, frame: u32) -> ButtonMask {
        match &self.layouts[port] {
            Some(layout) => ButtonMask(layout.apply(buttons.0, frame)),
            // Without Controls the core gets slot.'s buttons as they are,
            // but never C or Z: their bits are L2 and R2 to a core.
            None => pad_buttons(self.full_pad,
                ButtonMask(buttons.0 & !(crate::controls::bit::C | crate::controls::bit::Z)),
                turbo, frame),
        }
    }

    /// Port 2 as the core gets it on `frame`: turbo and X/Y like port 1.
    fn port2_at(&self, turbo: bool, frame: u32) -> ButtonMask {
        if !self.second_player || self.in_multiplayer() || self.port2 == 0 {
            return ButtonMask::default();
        }
        self.pad(1, ButtonMask(self.port2), turbo, frame)
    }

    /// Both ports, as Preemptive Frames compares them.
    fn both_ports(&self, buttons: u16) -> u32 {
        let port2 = if self.second_player && !self.in_multiplayer() { self.port2 } else { 0 };
        u32::from(buttons) | u32::from(port2) << 16
    }

    /// False while cable lockstep is awaiting the other player. The caller
    /// must not subtract an emulated-frame budget until this returns true.
    pub fn advance(&mut self, buttons: u16, turbo: bool, record_rewind: bool) -> bool {
        self.last_step_timings = FrameStepTimings::default();
        if self.runahead_rollback_failed { return false; }
        // A suspended or ended Multiplayer session must not fall through
        // to core.run_frame() merely because self.link became None. This
        // also handles Android onPause outside the Multiplayer overlay.
        if !emulation_may_advance(self.link_touched, self.link.is_some()) {
            return false;
        }
        if self.game_link.as_ref().is_some_and(|link| !link.may_run()) { return false; }
        self.runahead_video.clear();
        self.follow_light_sensor();
        if self.link.is_none() && !self.preempt_before_frame(buttons, turbo) { return false; }
        let pressed = ButtonMask(buttons);
        let mapped = self.pad(0, pressed, turbo, self.frame_count);
        let port2 = self.port2_at(turbo, self.frame_count);
        self.core.set_port2(port2);
        let core_started = Instant::now();
        let advanced = if let Some(link) = self.link.as_mut() {
            matches!(link.frame(self.core.as_mut(), mapped), LinkFrame::Advanced)
        } else {
            self.core.run_frame(mapped);
            true
        };
        self.last_step_timings.core_us = core_started.elapsed().as_micros() as u64;
        if !advanced { return false; }
        self.frame_count = self.frame_count.wrapping_add(1);
        // The player's own PICO-8's state is 33 MB: no rewind history.
        if record_rewind && !self.in_multiplayer() && self.core_kind != Core::Pico8 {
            self.rewind_frames += 1;
            if self.rewind_frames >= REWIND_CAPTURE_FRAMES {
                self.rewind_frames = 0;
                // Original XOR/LZ4 history; never export it to RetroArch.
                let capture_started = Instant::now();
                if let Ok(snapshot) = self.core.serialize() {
                    self.rewind.push(snapshot);
                }
                self.last_step_timings.rewind_work_us =
                    capture_started.elapsed().as_micros() as u64;
            }
        } else { self.rewind_frames = 0; }
        if self.last_sram.elapsed() >= SRAM_PERIOD && !self.netplay_guest() {
            let battery_started = Instant::now();
            self.save_sram();
            self.last_step_timings.periodic_battery_us =
                battery_started.elapsed().as_micros() as u64;
        }
        true
    }

    pub(crate) fn last_step_timings(&self) -> FrameStepTimings {
        self.last_step_timings
    }

    /// The pinned mGBA libretro core is SINGLE-PLAYER (it ignores controller
    /// port 1 and never registers a netpacket interface). gpSP is the ONLY
    /// installed core with genuine GBA serial/RFU netpacket callbacks. Both
    /// Cable and Wireless therefore use gpSP's network interface, never the
    /// simulated two-input single-core path used by original Slot tests.
    pub fn begin_multiplayer(&mut self, role: Role, mode: LinkKind,
                             transport: Box<dyn LinkChannel>) -> Result<(), String> {
        if self.link.is_some() { return Err("Already linked".into()); }
        if self.link_touched {
            return Err("Relaunch cartridge before another link".into());
        }
        // Both cores are booted in immutable fresh private Link sessions.
        // For gpSP that includes libretro's GET_SAVE_DIRECTORY, not only
        // Slot's own SRAM/RTC writers. Refuse an in-place solo gpSP Link.
        let Some(boot_role) = self.linked_boot else {
            return Err("Reopen the core in a private Link session before connecting".into());
        };
        if boot_role != role {
            return Err("Private Link session role does not match network role".into());
        }
        match self.core_kind {
            Core::Mgba => {
                if mode != LinkKind::Cable || self.core.supports_netpacket() {
                    return Err("mGBA Link requires Cable lockstep".into());
                }
                let state = self.core.serialize().map_err(|e| e.to_string())?;
                if !crate::link_state::is_pair(&state) {
                    return Err("mGBA Link core did not initialize an SLK1 two-GBA state".into());
                }
            }
            Core::Gpsp => {
                if !self.core.supports_netpacket() {
                    return Err("gpSP did not register GBA serial/RFU netpacket callbacks".into());
                }
            }
            other => return Err(format!("{} has no Slot Link support", other.text())),
        }
        let mut link = LinkPlay::begin(self.core.as_mut(), role, mode, transport)?;
        if self.link_peer_bios { link = link.without_bios_check(); }
        // mGBA's Cable lockstep: the console ahead waits a frame once, rather
        // than the other one waiting at every frame (Mario Kart: 202 waits
        // in two minutes on one side).
        if self.core_kind == Core::Mgba { link = link.with_balance(); }
        self.link = Some(link);
        self.link_touched = true;
        self.runahead_video.clear();
        self.preempt.clear();
        self.rewind_frames = 0;
        self.pending_undo = None;
        Ok(())
    }

    /// Gambatte keeps playing its own solo game; Game Link only plugs the
    /// core's serial port into the other console. Run-Ahead, rewind and
    /// states stay off meanwhile: a replayed frame would resend its bytes.
    pub fn begin_game_link(&mut self, role: Role, host: std::net::Ipv4Addr,
                           transport: Box<dyn LinkChannel>) -> Result<(), String> {
        if self.core_kind != Core::Gambatte { return Err("Game Link needs Gambatte".into()); }
        if self.in_multiplayer() || self.link.is_some() { return Err("Already linked".into()); }
        if self.runahead_rollback_failed { return Err("Unsafe Run-Ahead state; Link blocked".into()); }
        self.game_link = Some(crate::gb_netlink::GameLink::begin(
            self.core.as_mut(), role, host, transport));
        if !self.cheats.is_empty() { self.apply_cheats(); }
        self.runahead_video.clear();
        self.preempt.clear();
        self.rewind_frames = 0;
        self.pending_undo = None;
        Ok(())
    }

    /// NES, SNES and Mega Drive play like RetroArch netplay: both devices
    /// run the same console from Host's state, Host's buttons on port 1 and
    /// Join's on port 2. Host keeps playing its own game; Join's game is
    /// saved first and comes back when the session ends.
    pub fn begin_home_netplay(&mut self, role: Role,
                              transport: Box<dyn LinkChannel>) -> Result<(), String> {
        if !self.core_kind.netplay() {
            return Err(format!("{} has no Multiplayer", self.core_kind.text()));
        }
        if self.in_multiplayer() || self.link.is_some() { return Err("Already linked".into()); }
        if self.runahead_rollback_failed { return Err("Unsafe Run-Ahead state; Link blocked".into()); }
        // Both sides keep a durable copy of their own progress first.
        self.save_for_eject(true)?;
        let own = match role {
            Role::Host => None,
            Role::Join => Some(self.core.serialize().map_err(|e| e.to_string())?),
        };
        let link = LinkPlay::begin(self.core.as_mut(), role, LinkKind::Cable, transport)?
            .without_bios_check()
            .with_home_lan_policy()
            // Always on since 3.3.0 (Siham 2026-12-06): run ahead of the
            // other player's input and correct, as RetroArch's netplay.
            .with_rollback(true)
            .with_fast_lane()
            .with_balance();
        self.link = Some(link);
        self.home_netplay = Some(HomeNetplay { own });
        if !self.cheats.is_empty() { self.apply_cheats(); }
        self.runahead_video.clear();
        self.preempt.clear();
        self.rewind_frames = 0;
        self.pending_undo = None;
        Ok(())
    }

    /// Join is playing Host's game: nothing of it may reach Join's saves.
    fn netplay_guest(&self) -> bool {
        self.home_netplay.as_ref().is_some_and(|net| net.own.is_some())
    }

    pub fn home_netplay(&self) -> bool { self.home_netplay.is_some() }

    /// A second local player plays now: a home console game outside
    /// Multiplayer (Settings > Controls, Port 2).
    pub fn takes_port2(&self) -> bool { self.second_player && !self.in_multiplayer() }

    /// A WonderSwan game held upright (turned on screen).
    pub fn upright(&self) -> bool { self.upright }

    /// A Neo Geo Pocket Color or WonderSwan Color game.
    pub fn colour(&self) -> bool { self.colour }
    /// One of the games played 256 pixels wide (square_games).
    pub fn square_listed(&self) -> bool { self.square_listed }

    /// A home console game whose port 2 is the other console's right now.
    pub fn port2_is_remote(&self) -> bool { self.second_player && self.in_multiplayer() }

    fn in_multiplayer(&self) -> bool {
        self.link_touched || self.linked_boot.is_some() || self.game_link.is_some()
            || self.home_netplay.is_some()
    }

    pub fn link_fault(&self) -> Option<LinkError> {
        self.link.as_ref().and_then(|link| link.fault())
            .or_else(|| self.game_link.as_ref().and_then(|link| link.fault()))
    }

    pub fn linked(&self) -> bool { self.link.is_some() || self.game_link.is_some() }

    /// Multiplayer: true once after a frame waited to fall back in step
    /// with the other console (its time is given up, not caught up).
    pub fn take_link_balance_wait(&mut self) -> bool {
        self.link.as_mut().is_some_and(|link| link.take_balance_wait())
    }

    /// Multiplayer: the input delay (frames) and last round trip (ms).
    pub fn link_net_status(&self) -> Option<(u64, Option<f64>)> {
        self.link.as_ref().and_then(|link| link.net_status())
    }

    /// Keep the connected gameplay session alive while a native overlay
    /// is open. The peer stops at its next emulation callback without
    /// sending any artificial GBA serial packets.
    pub fn set_link_paused(&mut self, paused: bool) {
        if let Some(link) = self.link.as_mut() { link.set_local_paused(paused); }
        if let Some(link) = self.game_link.as_mut() { link.set_local_paused(paused); }
    }

    /// An ended link must never become a local solo timeline. Eject and
    /// reopen the ROM to reinitialize both save and emulation state safely.
    pub fn requires_relaunch(&self) -> bool {
        self.link_touched && self.link.is_none()
    }

    pub fn core_kind(&self) -> Core { self.core_kind }
    pub fn resume_refused(&self) -> bool { self.resume_refused }
    pub fn loaded_serial(&self) -> &'static str { self.gpsp_serial }
    pub fn rom_path(&self) -> &Path { &self.rom_path }
    pub fn rom_stem(&self) -> &str { &self.rom_stem }
    pub fn is_link_sandbox(&self) -> bool { self.linked_boot.is_some() || self.link_touched }

    /// After an attempted Link boot fails, the newly loaded solo core may
    /// have silently ignored an old/unreadable state during open_internal().
    /// Require an explicit successful deserialize of the live pre-Link bytes
    /// before calling the solo timeline recovered. No ROM title reset, no
    /// fallback to an arbitrary external RetroArch auto-state.
    pub fn restore_checkpoint_after_link_failure(&mut self,
                                                  saved: &[u8]) -> Result<(), String> {
        if self.linked_boot.is_some() || self.link_touched {
            return Err("Cannot restore a solo checkpoint inside a Link session".into());
        }
        // A previous real-frame battery copy cannot land after recovery.
        self.flush_periodic_battery();
        restore_solo_checkpoint_to_core(self.core.as_mut(), saved)?;
        // Clear presentation/input time travel from any pre-recovery state.
        self.runahead_video.clear();
        self.preempt.clear();
        self.rewind_frames = 0;
        self.pending_undo = None;
        Ok(())
    }

    /// Save the solo state before replacing the entire libretro core with
    /// the linked dual-GBA engine. Abort rather than discard solo progress.
    pub fn preserve_solo_for_link(&mut self) -> Result<Vec<u8>, String> {
        if self.runahead_rollback_failed { return Err("Unsafe Run-Ahead state; Link checkpoint blocked".into()); }
        if self.linked_boot.is_some() || self.link_touched {
            return Err("Only a clean solo game can start mGBA Link".into());
        }
        // A periodic save must not complete after this Link checkpoint and
        // replace the fresh solo state with an earlier battery generation.
        self.flush_periodic_battery();
        // A13: never seed a Pokémon Cable session from a malformed FLASH1M
        // image. The in-memory core can differ from the verified disk save,
        // so check it BEFORE writing the checkpoint or dropping the solo core.
        let battery = self.core.save_ram_verified()
            .map_err(|e| format!("Cannot read active battery before Link: {e}"))?;
        self.ensure_pokemon_flash(battery.as_deref(), "before Link")?;
        let bytes = self.core.serialize().map_err(|e| e.to_string())?;
        crate::linked_storage::validate_solo_snapshot(&bytes)?;
        atomic_write(&self.state, &bytes).map_err(|e| format!("Cannot preserve solo state: {e}"))?;
        if let Some(data) = battery {
            atomic_write(&self.save, &data).map_err(|e| format!("Cannot preserve solo SRAM: {e}"))?;
        }
        if let Some(data) = self.core.save_rtc() {
            atomic_write(&self.rtc, &data).map_err(|e| format!("Cannot preserve solo RTC: {e}"))?;
        }
        // One-time recovery preference. It leaves the RetroArch import file
        // intact and is cleared only after successful private state restore.
        atomic_write(&self.state.with_extension("prefer-solo-after-link.once"), b"1")
            .map_err(|e| format!("Cannot record solo recovery guard: {e}"))?;
        Ok(bytes)
    }

    /// Capture the player's own live GBA BEFORE the transport or core is
    /// destroyed. mGBA's SLK1 container has both consoles; only the local
    /// role may be extracted. gpSP already has one local GBA.
    fn ensure_pokemon_flash(&self, ram: Option<&[u8]>, stage: &str) -> Result<(), String> {
        if !self.mgba_flash_runahead_guard { return Ok(()); }
        let Some(bytes) = ram else {
            return Err(format!("Pokémon FLASH1M unavailable {stage}; solo save protected"));
        };
        if pokemon_flash_complete_bank_count(bytes) == 0 {
            log_launch_timing(&format!("Pokémon FLASH1M rejected {stage}: no complete checksum-valid save bank"));
            return Err(format!("Pokémon FLASH1M invalid {stage}; solo save protected"));
        }
        Ok(())
    }

    pub fn prepare_solo_rejoin(&mut self) -> Result<SoloRejoin, String> {
        let role = self.linked_boot.ok_or("Not a private multiplayer game")?;
        if !self.link_touched { return Err("Link was never started".into()); }
        let full = self.core.serialize().map_err(|e| format!("Cannot capture Link progress: {e}"))?;
        let snapshot = if self.core_kind == Core::Mgba {
            let player = if role == Role::Host { 0 } else { 1 };
            crate::link_state::local(&full, player)
                .ok_or("Cannot extract local mGBA from SLK1 pair")?
        } else { full };
        crate::linked_storage::validate_solo_snapshot(&snapshot)?;
        let ram = self.core.save_ram_verified()
            .map_err(|e| format!("Cannot read active Link battery: {e}"))?;
        // A13: a corrupt local Link player must never become the solo save,
        // even when its SLK1 snapshot itself deserializes correctly.
        self.ensure_pokemon_flash(ram.as_deref(), "after Link")?;
        let rtc = self.core.save_rtc();
        let root = self.save.parent().ok_or("No private Link save root")?;
        let baseline = |name: &str| -> Result<Option<Vec<u8>>, String> {
            match std::fs::read(root.join(name)) {
                Ok(data) => Ok(Some(data)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(format!("Cannot read Link baseline {name}: {e}")),
            }
        };
        let expected_ram = baseline(&format!("{}.prelink.srm", self.rom_stem))?;
        let expected_rtc = baseline(&format!("{}.prelink.rtc", self.rom_stem))?;
        let expected_state = std::fs::read(root.join("prelink.state"))
            .map_err(|e| format!("Missing pre-Link solo checkpoint: {e}"))?;
        crate::linked_storage::validate_solo_snapshot(&expected_state)?;
        let expected_ra_export = baseline("prelink.retroarch-export.state.auto")?;
        let expected_ra_export_name = std::fs::read_to_string(
            root.join("prelink.retroarch-export-target.name"))
            .map_err(|e| format!("Missing pre-Link RetroArch export identity: {e}"))?;
        if expected_ra_export_name.len() > 220 ||
            !expected_ra_export_name.ends_with(".retroarch-export.state.auto") ||
            !expected_ra_export_name.bytes().all(|b|
                b.is_ascii_alphanumeric() || b == b'.' || b == b'-') {
            return Err("Invalid pre-Link RetroArch generation identity".into());
        }
        // Always preserve the final native local snapshot in the isolated
        // private history even if a later solo recovery fails.
        atomic_write(&root.join("last-local-gba.state"), &snapshot)
            .map_err(|e| format!("Cannot preserve recovered Link state: {e}"))?;
        if let Some(ref bytes) = ram {
            atomic_write(&self.save, bytes)
                .map_err(|e| format!("Cannot preserve recovered Link SRAM: {e}"))?;
        }
        if let Some(ref bytes) = rtc {
            atomic_write(&self.rtc, bytes)
                .map_err(|e| format!("Cannot preserve recovered Link RTC: {e}"))?;
        }
        Ok(SoloRejoin { snapshot, ram, rtc, expected_ram, expected_rtc,
            expected_state, expected_ra_export, expected_ra_export_name })
    }

    /// The rebuilt core must be an ordinary single-GBA SOLO context.
    /// No link-specific state, netpacket callback, RA evaluator or network
    /// transport is carried into it. Verify the exact live checkpoint.
    pub fn restore_local_after_link(&mut self, rejoin: &SoloRejoin) -> Result<(), String> {
        if self.linked_boot.is_some() || self.link_touched || self.link.is_some() {
            return Err("Refusing to resume Link data in non-solo core".into());
        }
        self.ensure_pokemon_flash(rejoin.ram.as_deref(), "while restoring solo")?;
        restore_solo_checkpoint_to_core(self.core.as_mut(), &rejoin.snapshot)?;
        if let Some(ram) = rejoin.ram.as_deref() {
            self.core.load_save_ram(ram)
                .map_err(|e| format!("Core rejected local Link SRAM: {e}"))?;
        }
        if let Some(rtc) = rejoin.rtc.as_deref() {
            self.core.load_rtc(rtc)
                .map_err(|e| format!("Core rejected local Link RTC: {e}"))?;
        }
        self.runahead_video.clear();
        self.preempt.clear();
        self.rewind_frames = 0;
        self.pending_undo = None;
        Ok(())
    }

    /// Atomically switch the saved SOLO progress to its just-detached local
    /// GBA only when its pre-Link baseline is still untouched. Immutable
    /// before/after backup generations survive a crash or future conflict.
    pub fn commit_rejoined_solo(&mut self, rejoin: &SoloRejoin)
        -> Result<std::path::PathBuf, String> {
        if self.linked_boot.is_some() || self.link_touched || self.link.is_some() {
            return Err("A Link sandbox cannot promote itself to SOLO".into());
        }
        // If another worker really changed the active generation, still
        // refuse all publication. Only the false legacy-vs-generation
        // mismatch is fixed. This runs before ANY promotion writes.
        if !export_path_matches_snapshot(&self.retroarch_export,
            &rejoin.expected_ra_export_name) {
            return Err("Active RetroArch save generation changed during Link; original solo save protected".into());
        }
        // No publication to SOLO unless the new core has the exact local
        // FLASH and at least one complete generation after the transition.
        let battery = self.core.save_ram_verified()
            .map_err(|e| format!("Cannot verify active battery before promotion: {e}"))?;
        self.ensure_pokemon_flash(battery.as_deref(), "before promotion")?;
        let resumed = self.core.serialize()
            .map_err(|e| format!("Cannot verify resumed solo state: {e}"))?;
        crate::linked_storage::validate_solo_snapshot(&resumed)?;
        if let Some(expected) = rejoin.ram.as_deref() {
            if battery.as_deref() != Some(expected) {
                return Err("Recovered solo SRAM differs from Link original; refusing promotion".into());
            }
        }
        let compressed = retroarch_state::encode(&resumed)
            .map_err(|e| format!("Cannot encode resumed RetroArch state: {e}"))?;
        let backup_root = self.save.parent()
            .and_then(|d| d.parent())
            .ok_or("Missing Slot Saves root")?
            .join("LinkPromotions");
        let promotions = [
            crate::linked_storage::PromotionFile {
                path: self.save.as_path(), expected: rejoin.expected_ram.as_deref(),
                after: rejoin.ram.as_deref(),
            },
            crate::linked_storage::PromotionFile {
                path: self.rtc.as_path(), expected: rejoin.expected_rtc.as_deref(),
                after: rejoin.rtc.as_deref(),
            },
            crate::linked_storage::PromotionFile {
                path: self.state.as_path(), expected: Some(&rejoin.expected_state),
                after: Some(&resumed),
            },
            crate::linked_storage::PromotionFile {
                path: self.retroarch_export.as_path(),
                expected: rejoin.expected_ra_export.as_deref(),
                after: Some(&compressed),
            },
        ];
        let backup = crate::linked_storage::promote_player_files(&backup_root, &promotions)?;
        // A stale RetroArch external auto-state might still exist. Always
        // prefer newly promoted private progress at least on the next launch.
        atomic_write(&self.state.with_extension("prefer-solo-after-link.once"), b"1")
            .map_err(|e| format!("Link progress committed but resume guard failed: {e}"))?;
        self.last_sram = Instant::now();
        Ok(backup)
    }

    pub fn wireless_capable(&self) -> bool {
        self.core_kind == Core::Gpsp && self.core.supports_netpacket()
    }

    pub fn end_multiplayer(&mut self) {
        if let Some(mut link) = self.link.take() {
            link.end(self.core.as_mut());
        }
        if let Some(mut link) = self.game_link.take() {
            link.end(self.core.as_mut());
        }
        if let Some(net) = self.home_netplay.take() {
            if let Some(own) = net.own {
                if let Err(error) = self.core.unserialize(&own) {
                    // The core still holds Host's game: it must never reach
                    // Join's battery, state or RetroArch files. Stop it as an
                    // ended Link: no frame runs and nothing is saved until the
                    // cartridge is relaunched, which resumes Join's own game
                    // as saved when the session began.
                    log_launch_timing(&format!(
                        "Netplay: own game not restored ({error}); eject to resume it"));
                    self.link_touched = true;
                }
            }
        }
        if !self.cheats.is_empty() { self.apply_cheats(); }
        self.runahead_video.clear();
        self.preempt.clear();
        self.rewind_frames = 0;
    }

    pub fn mgba_flash_runahead_blocked(&self) -> bool { self.mgba_flash_runahead_guard }
    /// True once after Save & Eject kept the in-game save on disk.
    pub fn take_kept_flash_save(&mut self) -> bool { std::mem::take(&mut self.kept_flash_save) }
    pub fn sma4_runahead_blocked(&self) -> bool { self.sma4_runahead_guard }

    /// True only after prediction has mutated the core and full restoration
    /// failed. Treat all save paths as unsafe until a fresh session is loaded.
    pub fn runahead_rollback_failed(&self) -> bool { self.runahead_rollback_failed }
    /// The game ended itself (libretro's SHUTDOWN): it is ejected.
    pub fn shut_down(&self) -> bool { self.core.shut_down() }

    /// Require two deliberate Exit actions before discarding a poisoned
    /// in-memory session. Do not touch existing on-disk checkpoints.
    pub fn confirm_rollback_discard(&mut self) -> bool {
        if !self.runahead_rollback_failed { return false; }
        if self.runahead_discard_confirm { true }
        else { self.runahead_discard_confirm = true; false }
    }

    /// bsnes: slot.'s Run-Ahead setting given to the core's own Run-Ahead,
    /// never while two play together. Called once a frame; the core reads
    /// it at its next frame.
    pub fn drive_core_runahead(&mut self, frames: u8) {
        if self.core_kind != Core::Bsnes { return; }
        let frames = if self.in_multiplayer() || self.link.is_some() { 0 } else { frames.min(4) };
        if frames == self.core_runahead { return; }
        self.core_runahead = frames;
        let value = if frames == 0 { "OFF".to_owned() } else { frames.to_string() };
        self.core.set_option("bsnes_run_ahead_frames", &value);
        log_launch_timing(&format!("bsnes Run-Ahead (in the core): {value}"));
    }

    pub fn runahead_supported(&self) -> bool {
        // PokeDaisy rebuilds its map past the screen's edges after every
        // state load: never a speculative frame (its redraw is held_redraw).
        self.core_kind != Core::PokeDaisy
            && !self.mgba_flash_runahead_guard && !self.sma4_runahead_guard
            && !self.in_multiplayer()
            && self.link.is_none() && !self.runahead_unavailable
            && self.core.speculative_audio_supported()
    }

    /// Reset after each telemetry interval without touching persistent game state.
    pub(crate) fn take_runahead_probe(&mut self) -> RunaheadProbe {
        std::mem::take(&mut self.runahead_probe)
    }

    /// Roll back both standard libretro state and core-specific transient
    /// audio: gpSP's sound ring, or mGBA's converter/filter/queue sidecar.
    pub fn prepare_runahead(&mut self, buttons: u16, turbo: bool, frames: u8) {
        let started = Instant::now();
        self.runahead_video.clear();
        if frames == 0 || frames > 2 || self.runahead_rollback_failed || self.mgba_flash_runahead_guard ||
            self.sma4_runahead_guard ||
            self.runahead_unavailable || self.in_multiplayer() { return; }
        if self.prepare_runahead_second_instance(buttons, turbo, frames) { return; }
        if !self.core.speculative_audio_supported() {
            self.runahead_probe.failures += 1;
            self.runahead_unavailable = true;
            log_launch_timing("Run-Ahead disabled: core has no safe speculative audio support");
            return;
        }
        if let Err(error) = self.core.serialize_into(&mut self.runahead_state) {
            self.runahead_probe.failures += 1;
            self.runahead_unavailable = true;
            log_launch_timing(&format!("Run-Ahead disabled: serialize failed: {error}"));
            return;
        }
        if let Err(error) = self.core.capture_speculative_audio() {
            self.runahead_probe.failures += 1;
            self.runahead_unavailable = true;
            log_launch_timing(&format!("Run-Ahead disabled: audio snapshot failed: {error}"));
            return;
        }
        let snapshot_us = started.elapsed().as_micros() as u64;
        let predicted = Instant::now();
        let pressed = ButtonMask(buttons);
        // Turbo flips every three REAL frames. Each predicted frame must
        // sample its own future phase; reusing one mask for all offsets
        // predicts incorrect key presses across a three-frame boundary.
        for future in 0..frames {
            let frame = self.frame_count.wrapping_add(u32::from(future));
            let mapped = self.pad(0, pressed, turbo, frame);
            let port2 = self.port2_at(turbo, frame);
            self.core.set_port2(port2);
            self.core.run_speculative_frame(mapped);
            // Discard predicted audio without reallocating libretro's buffer.
            self.core.discard_audio();
        }
        self.runahead_video.extend_from_slice(self.core.video_xrgb8888());
        self.runahead_size = self.core.video_size();
        let speculative_us = predicted.elapsed().as_micros() as u64;
        let restore_started = Instant::now();
        let restored = self.core.restore_speculative_state(&self.runahead_state)
            .and_then(|_| self.core.restore_speculative_audio());
        let restore_us = restore_started.elapsed().as_micros() as u64;
        self.runahead_probe.calls = self.runahead_probe.calls.saturating_add(1);
        self.runahead_probe.snapshots_us += snapshot_us;
        self.runahead_probe.speculative_us += speculative_us;
        self.runahead_probe.restores_us += restore_us;
        self.runahead_probe.max_us = self.runahead_probe.max_us.max(
            started.elapsed().as_micros() as u64);
        if let Err(error) = restored {
            self.runahead_probe.failures += 1;
            // A speculative frame HAS mutated the core. Disabling Run-Ahead
            // alone would continue gameplay and silently overwrite a valid
            // save with the wrong timeline. Fail CLOSED: freeze the session,
            // reject every automatic/export/manual/periodic save and only
            // allow a separately confirmed discard without writing.
            self.runahead_video.clear();
            self.runahead_unavailable = true;
            self.runahead_rollback_failed = true;
            log_launch_timing(&format!(
                "Run-Ahead ROLLBACK FAILED: session quarantined, ALL saves disabled: {error}"));
        }

    }

    /// RetroArch "second instance" Run-Ahead. Returns false when the copy is
    /// unavailable, so the caller uses the single-instance path instead.
    /// The real core is only serialized, never rewound: a failure here can
    /// never corrupt the real timeline.
    fn prepare_runahead_second_instance(&mut self, buttons: u16, turbo: bool, frames: u8) -> bool {
        if self.runahead_secondary_unavailable { return false; }
        let started = Instant::now();
        if self.runahead_secondary.is_none() {
            let Some(spec) = self.runahead_secondary_spec.as_ref() else {
                self.runahead_secondary_unavailable = true;
                return false;
            };
            let battery = self.core.save_ram_verified().ok().flatten();
            match crate::runahead_secondary::open(spec, battery.as_deref()) {
                Ok(copy) => {
                    log_launch_timing(&format!(
                        "Run-Ahead second instance ready in {}ms", started.elapsed().as_millis()));
                    self.runahead_secondary = Some(copy);
                    if !self.cheats.is_empty() { self.apply_cheats(); }
                    if self.solar.is_some() {
                        let luminance = self.sun_luminance.unwrap_or_else(||
                            crate::emulation::lux_luminance(slot_retro::sensors::illuminance()));
                        if let Some(copy) = self.runahead_secondary.as_mut() { copy.set_sun(luminance); }
                    }
                }
                Err(error) => {
                    self.runahead_secondary_unavailable = true;
                    log_launch_timing(&format!(
                        "Run-Ahead second instance unavailable, using single instance: {error}"));
                    return false;
                }
            }
        }
        if let Err(error) = self.core.serialize_into(&mut self.runahead_state) {
            self.runahead_probe.failures += 1;
            self.runahead_unavailable = true;
            log_launch_timing(&format!("Run-Ahead disabled: serialize failed: {error}"));
            return true;
        }
        let snapshot_us = started.elapsed().as_micros() as u64;
        let predicted = Instant::now();
        let pressed = ButtonMask(buttons);
        // Turbo flips every three REAL frames; each predicted frame samples
        // its own future phase, exactly like the single-instance path.
        let mut inputs = [(ButtonMask::default(), ButtonMask::default()); 2];
        for future in 0..usize::from(frames) {
            let frame = self.frame_count.wrapping_add(future as u32);
            inputs[future] = (self.pad(0, pressed, turbo, frame),
                self.port2_at(turbo, frame));
        }
        let copy = self.runahead_secondary.as_deref_mut().expect("booted above");
        match crate::runahead_secondary::predict(copy, &self.runahead_state,
            &inputs[..usize::from(frames)]) {
            Ok((video, size)) => {
                self.runahead_video.extend_from_slice(video);
                self.runahead_size = size;
            }
            Err(error) => {
                // Only the copy is affected: drop it and keep playing.
                self.runahead_probe.failures += 1;
                self.runahead_secondary = None;
                self.runahead_secondary_unavailable = true;
                log_launch_timing(&format!(
                    "Run-Ahead second instance stopped, using single instance: {error}"));
                return false;
            }
        }
        let speculative_us = predicted.elapsed().as_micros() as u64;
        self.runahead_probe.calls = self.runahead_probe.calls.saturating_add(1);
        self.runahead_probe.second_instance_calls =
            self.runahead_probe.second_instance_calls.saturating_add(1);
        self.runahead_probe.snapshots_us += snapshot_us;
        self.runahead_probe.speculative_us += speculative_us;
        self.runahead_probe.max_us = self.runahead_probe.max_us.max(
            started.elapsed().as_micros() as u64);
        true
    }

    /// RetroArch "Preemptive Frames" instead of Run-Ahead: `frames` real
    /// frames are kept and replayed when the buttons change. 0 turns it off.
    /// The Run-Ahead guards apply: Pokémon FLASH1M, SMA4, Link, and cores
    /// whose audio cannot be rolled back.
    pub fn set_preemptive_frames(&mut self, frames: u8) {
        let allowed = !self.runahead_rollback_failed && !self.runahead_unavailable
            && self.core_kind != Core::PokeDaisy
            && !self.mgba_flash_runahead_guard && !self.sma4_runahead_guard
            && !self.in_multiplayer()
            && self.core.speculative_audio_supported();
        self.preempt.set_frames(if allowed { usize::from(frames) } else { 0 });
    }

    /// Before each real solo frame: replay the window with the new buttons
    /// if they changed, then keep the state this frame starts from. False
    /// only when a rollback failed and the session was quarantined.
    fn preempt_before_frame(&mut self, buttons: u16, turbo: bool) -> bool {
        let n = self.preempt.frames();
        if n == 0 || self.in_multiplayer() { return true; }
        let input = (self.both_ports(buttons), turbo);
        if self.preempt.needs_rollback(input) {
            let started = Instant::now();
            // The replayed frames rewrite the last n frames with the new
            // buttons; their audio was already played and is dropped. The
            // Run-Ahead audio sidecar is NOT restored afterwards: it holds
            // the old timeline's sound channels, and restoring it would
            // silence a sound the new buttons just started (a GB jump sound
            // heard frames late). After the replay the core's audio already
            // belongs to the new timeline, as in RetroArch.
            // gpSP zeroes its mixer ring on every load: the sound already
            // mixed for the coming frames was lost at each button change (a
            // cut while playing). The ring kept with the window's first
            // state goes back right after that state, before the replay.
            let pressed = ButtonMask(buttons);
            let first = self.frame_count.wrapping_sub(n as u32);
            let mut replayed = self.core.restore_speculative_state(self.preempt.state(0))
                .and_then(|_| self.core.restore_audio_sidecar(self.preempt.audio(0)));
            for k in 0..n {
                if replayed.is_err() { break; }
                if k > 0 {
                    replayed = self.core.serialize_into(self.preempt.state_mut(k))
                        .and_then(|_| self.core.capture_audio_sidecar(self.preempt.audio_mut(k)).map(|_| ()));
                }
                if replayed.is_err() { break; }
                let frame = first.wrapping_add(k as u32);
                let port2 = self.port2_at(turbo, frame);
                self.core.set_port2(port2);
                let mapped = self.pad(0, pressed, turbo, frame);
                self.core.run_speculative_frame(mapped);
                self.core.discard_audio();
            }
            let elapsed_us = started.elapsed().as_micros() as u64;
            self.runahead_probe.preemptive_rollbacks =
                self.runahead_probe.preemptive_rollbacks.saturating_add(1);
            self.runahead_probe.restores_us += elapsed_us;
            self.runahead_probe.max_us = self.runahead_probe.max_us.max(elapsed_us);
            if let Err(error) = replayed {
                // The core is somewhere inside the window: fail closed
                // exactly like a failed Run-Ahead rollback.
                self.runahead_probe.failures += 1;
                self.runahead_unavailable = true;
                self.runahead_rollback_failed = true;
                self.preempt.set_frames(0);
                log_launch_timing(&format!(
                    "Preemptive Frames ROLLBACK FAILED: session quarantined, ALL saves disabled: {error}"));
                return false;
            }
        }
        let started = Instant::now();
        let kept = self.core.serialize_into(self.preempt.push(input))
            .and_then(|_| self.core.capture_audio_sidecar(self.preempt.last_audio_mut()).map(|_| ()));
        if let Err(error) = kept {
            self.runahead_probe.failures += 1;
            self.runahead_unavailable = true;
            self.preempt.set_frames(0);
            log_launch_timing(&format!("Preemptive Frames disabled: serialize failed: {error}"));
            return true;
        }
        self.runahead_probe.calls = self.runahead_probe.calls.saturating_add(1);
        self.runahead_probe.snapshots_us += started.elapsed().as_micros() as u64;
        true
    }

    /// The paused picture with a look option the core draws itself (colour
    /// correction, frame blending, GB palette) just changed: a few frames
    /// run as Run-Ahead runs its frames (no achievements, no sound) from a
    /// snapshot that is then put back, so the game doesn't move a frame.
    /// A few, as one isn't always enough: a core can take an option a frame
    /// late, or draw its screen only every few frames (PokeMini's LCD Mode),
    /// and slot.'s Frame Blending mixes a picture with the one before. Every
    /// frame but the last goes to `before_last`; the last stays in view
    /// until play resumes. False when the core can't roll back safely: the
    /// change shows on resume.
    pub fn redraw_paused(&mut self, mut before_last: impl FnMut(&[u8], (u32, u32))) -> bool {
        // PokeDaisy never runs ahead, but a paused Game Boy game may run a
        // few frames and come back for a palette: no Flash to keep there.
        let pokedaisy_once = self.core_kind == Core::PokeDaisy && !self.mgba_flash_runahead_guard
            && !self.sma4_runahead_guard && !self.in_multiplayer() && self.link.is_none()
            && !self.runahead_unavailable && self.core.speculative_audio_supported();
        if !(self.runahead_supported() || pokedaisy_once) || self.runahead_rollback_failed { return false; }
        if self.core.serialize_into(&mut self.runahead_state).is_err()
            || self.core.capture_speculative_audio().is_err() { return false; }
        self.core.set_frame_skip(false);
        self.core.set_port2(ButtonMask::default());
        for frame in 0..PAUSED_REDRAW_FRAMES {
            self.core.run_speculative_frame(ButtonMask(0));
            if frame + 1 < PAUSED_REDRAW_FRAMES {
                before_last(self.core.video_xrgb8888(), self.core.video_size());
            }
        }
        self.core.discard_audio();
        self.runahead_video.clear();
        self.runahead_video.extend_from_slice(self.core.video_xrgb8888());
        self.runahead_size = self.core.video_size();
        let restored = self.core.restore_speculative_state(&self.runahead_state)
            .and_then(|_| self.core.restore_speculative_audio());
        if let Err(error) = restored {
            // As a failed Run-Ahead rollback: the core has moved on, so no
            // save may be written from this timeline.
            self.runahead_video.clear();
            self.runahead_unavailable = true;
            self.runahead_rollback_failed = true;
            log_launch_timing(&format!(
                "Paused redraw ROLLBACK FAILED: session quarantined, ALL saves disabled: {error}"));
            return false;
        }
        true
    }

    pub fn rewind_step(&mut self) -> bool {
        if self.runahead_rollback_failed || self.in_multiplayer() { return false; }
        self.runahead_video.clear();
        self.preempt.clear();
        // Rewind is a real state restoration: finish any older disk snapshot
        // once before moving the core backward in time.
        self.flush_periodic_battery();
        let Some(previous) = self.rewind.pop() else { return false; };
        if let Err(error) = self.core.unserialize(&previous) {
            // A failed state restore must never silently eject the cartridge.
            // Leave the game alive and surface a diagnostic for real-device QA.
            log_launch_timing(&format!(
                "Rewind state restore was refused; staying in game: {error}"));
            return false;
        }
        // Match original Slot's rewind: force frame rendering (never inherit
        // an FF/speculative frame-skip state) before refreshing the picture.
        self.core.set_frame_skip(false);
        self.core.set_port2(ButtonMask::default());
        self.core.run_frame(ButtonMask(0));
        let _ = self.core.take_audio();
        self.rewind_frames = 0;
        true
    }

    pub fn can_change_gb_palette(&self) -> bool {
        self.palette_live
    }

    pub fn set_gb_palette(&mut self, name: &str) {
        if self.palette_live && self.core_kind == Core::Gambatte {
            self.set_gb_palette_mode(true, name);
        } else if self.palette_live {
            self.set_core_option("mgba_gb_colors_preset", "0");
            self.set_core_option("mgba_gb_colors", name);
        }
    }

    /// The 3.0 systems' own options changed in game: the core takes them
    /// at its next frame, without restarting.
    pub fn apply_core_extras(&mut self, extras: crate::settings::CoreExtras, platform: Platform) {
        for (key, value) in extras.options(platform, self.core_kind) {
            self.set_core_option(key, value);
        }
    }

    /// Live option change on the real core, mirrored to the second-instance
    /// prediction copy so predicted pictures keep the same colours.
    fn set_core_option(&mut self, key: &str, value: &str) {
        self.core.set_option(key, value);
        if let Some(spec) = self.runahead_secondary_spec.as_mut() { spec.set_option(key, value); }
        if let Some(copy) = self.runahead_secondary.as_mut() { copy.set_option(key, value); }
    }

    /// The finger on the picture, for PokeDaisy's touch (libretro's
    /// pointer), on the real core and its Run-Ahead copy alike.
    pub fn set_pointer(&mut self, x: i16, y: i16, pressed: bool) {
        self.core.set_pointer(x, y, pressed);
        if let Some(copy) = self.runahead_secondary.as_mut() { copy.set_pointer(x, y, pressed); }
    }

    /// PokeDaisy's view (ZOOM's steps, EXPAND, ORIGINAL): the core lays
    /// out its canvas again at its next frame, without restarting.
    pub fn set_pokedaisy_view(&mut self, view: crate::pokedaisy_view::View) {
        if self.core_kind == Core::PokeDaisy {
            self.set_core_option("pokedaisy_aspect", &view.option());
        }
    }

    /// PokeDaisy's INTRO: the start-up screens in EXPAND or ORIGINAL.
    pub fn set_pokedaisy_intro(&mut self, expand: bool) {
        if self.core_kind == Core::PokeDaisy {
            self.set_core_option("pokedaisy_intro", crate::pokedaisy_view::intro_option(expand));
        }
    }

    /// The view PokeDaisy's companion picked since the last call.
    pub fn take_pokedaisy_view(&mut self) -> Option<crate::pokedaisy_view::View> {
        if self.core_kind != Core::PokeDaisy { return None; }
        self.core.take_pd_view().as_deref().and_then(crate::pokedaisy_view::View::parse)
    }

    /// PokeDaisy's companion is over the game (its quick menu, a core
    /// that draws it into the picture).
    pub fn pokedaisy_menu(&self) -> bool {
        self.core_kind == Core::PokeDaisy && self.core.pd_menu()
    }

    /// PokeDaisy's HUD, when it changed: slot. draws it over the picture.
    pub fn take_pokedaisy_hud(&mut self) -> Option<slot_retro::PdHud> {
        if self.core_kind != Core::PokeDaisy { return None; }
        self.core.take_pd_hud()
    }

    /// Fast-forward or rewind, for PokeDaisy (its map past the edges).
    pub fn set_throttle(&mut self, throttle: slot_retro::Throttle) {
        if self.core_kind == Core::PokeDaisy { self.core.set_throttle(throttle); }
    }

    /// PokeDaisy's paused game drawn again as it is, without running it: a
    /// view, a colour or a shader changed in slot.'s menu shows at once.
    /// The game doesn't move, so its save can't change. False for any
    /// other core.
    pub fn redraw_held(&mut self) -> bool {
        if self.core_kind != Core::PokeDaisy || self.runahead_rollback_failed { return false; }
        self.core.set_hold(true);
        self.core.set_frame_skip(false);
        self.core.run_speculative_frame(ButtonMask(0));
        self.core.set_hold(false);
        self.core.discard_audio();
        self.runahead_video.clear();
        true
    }

    /// Per-game GB palette enable/disable is applied through the core's live
    /// options, without restarting libretro or touching ROM SRAM/RTC.
    pub fn set_gb_palette_mode(&mut self, enabled: bool, name: &str) {
        if !self.palette_live { return; }
        if self.core_kind == Core::Gambatte {
            match crate::gb_core_switch::gambatte_palette(name).filter(|_| enabled) {
                Some(palette) => {
                    self.set_core_option("gambatte_gb_colorization", "internal");
                    if let Some(twb64) = crate::gb_core_switch::gambatte_twb64(name) {
                        self.set_core_option("gambatte_gb_palette_twb64_1", twb64);
                    }
                    self.set_core_option("gambatte_gb_internal_palette", palette);
                }
                None => self.set_core_option("gambatte_gb_colorization", "GBC"),
            }
            return;
        }
        self.set_core_option("mgba_gb_colors_preset", if enabled { "0" } else { "1" });
        // Off: the game's own GBC colours, or the palette a game mGBA has
        // none for starts with (as at boot).
        self.set_core_option("mgba_gb_colors", if enabled { name } else { "GBC Dark Green →A" });
    }

    /// Frame Blending, as slot. original: the Game Boy cores mix frames
    /// themselves (gpSP has no Ghosting: Mix instead); the others leave
    /// it to slot. (slot_blending). Calls with an unchanged value cost nothing.
    pub fn set_frame_blending(&mut self, blending: crate::settings::Blending) {
        use crate::settings::Blending::{Ghosting, Mix, Off};
        if self.blending == Some(blending) { return; }
        self.blending = Some(blending);
        let option = match (self.core_kind, blending) {
            (Core::Mgba, Off) => Some(("mgba_interframe_blending", "OFF")),
            (Core::Mgba, Mix) => Some(("mgba_interframe_blending", "mix")),
            (Core::Mgba, Ghosting) => Some(("mgba_interframe_blending", "lcd_ghosting")),
            (Core::Gambatte, Off) => Some(("gambatte_mix_frames", "disabled")),
            (Core::Gambatte, Mix) => Some(("gambatte_mix_frames", "mix")),
            (Core::Gambatte, Ghosting) => Some(("gambatte_mix_frames", "lcd_ghosting")),
            (Core::Gpsp, Off) => Some(("gpsp_frame_mixing", "disabled")),
            (Core::Gpsp, _) => Some(("gpsp_frame_mixing", "enabled")),
            _ => None,
        };
        match option {
            Some((key, value)) => {
                self.slot_blending = crate::frame_blend::Mode::Off;
                self.set_core_option(key, value);
            }
            None => self.slot_blending = match blending {
                Off => crate::frame_blend::Mode::Off,
                Mix => crate::frame_blend::Mode::Mix,
                Ghosting => crate::frame_blend::Mode::Ghosting,
            },
        }
    }

    /// The mixing slot. does before the picture is drawn (NES, SNES, Mega Drive).
    pub fn slot_blending(&self) -> crate::frame_blend::Mode {
        // PokeDaisy's companion is no LCD: never blended.
        if self.core_kind == Core::PokeDaisy && self.core.pd_menu() {
            return crate::frame_blend::Mode::Off;
        }
        self.slot_blending
    }

    pub fn set_colour_correction(&mut self, enabled: bool) {
        let (key, value) = match self.core_kind {
            Core::Mgba | Core::PokeDaisy => ("mgba_color_correction",
                if enabled { "Auto" } else { "OFF" }),
            Core::Gpsp => ("gpsp_color_correction",
                if enabled { "enabled" } else { "disabled" }),
            Core::Gambatte => ("gambatte_gbc_color_correction",
                if enabled { "GBC only" } else { "disabled" }),
            // A TV console's colours need no LCD correction.
            _ => return,
        };
        self.set_core_option(key, value);
    }

    pub fn solar(&self) -> bool { self.solar.is_some() }

    /// A tilt or gyro cartridge: its Sensitivity row and shortcuts.
    pub fn motion(&self) -> bool { self.motion }

    /// A game whose own row the sun shortcuts (L3 / R3, SELECT + L2 / R2)
    /// set: Boktai's sun, or a motion game's sensitivity.
    pub fn dial(&self) -> bool { self.solar() || self.motion }

    /// The highest manual sun of this solar game, one per gauge bar.
    pub fn sun_top(&self) -> u8 {
        crate::emulation::sun_top(self.solar == Some(Solar::Boktai1))
    }

    /// Boktai's sun, live: mGBA reads it the next time the game samples
    /// its solar sensor. SENSOR follows the light sensor every frame,
    /// AUTO the clock.
    pub fn set_sun(&mut self, sun: u8) {
        let Some(solar) = self.solar else { return };
        let luminance = crate::emulation::sun_luminance(sun, solar == Solar::Boktai1);
        self.sun_auto_minutes = (sun == crate::emulation::SUN_AUTO).then(||
            crate::emulation::LOCAL_MINUTES.load(std::sync::atomic::Ordering::Relaxed));
        slot_retro::sensors::set_light_wanted(luminance.is_none());
        self.sun_luminance = luminance;
        self.give_sun(luminance.unwrap_or_else(||
            crate::emulation::lux_luminance(slot_retro::sensors::illuminance())));
    }

    fn give_sun(&mut self, luminance: u8) {
        self.core.set_sun(luminance);
        if let Some(copy) = self.runahead_secondary.as_mut() { copy.set_sun(luminance); }
    }

    fn follow_light_sensor(&mut self) {
        if self.solar.is_some() && self.sun_luminance.is_none() {
            self.give_sun(crate::emulation::lux_luminance(slot_retro::sensors::illuminance()));
        }
        if let Some(minutes) = self.sun_auto_minutes {
            let now = crate::emulation::LOCAL_MINUTES.load(std::sync::atomic::Ordering::Relaxed);
            if now != minutes { self.set_sun(crate::emulation::SUN_AUTO); }
        }
    }

    pub fn rumble_strength(&self) -> u16 {
        self.core.rumble().strength()
    }

    pub fn take_rumble_peak(&self) -> u16 {
        self.core.rumble().take_peak()
    }

    pub fn rewind_fill(&self) -> u8 {
        self.rewind.fill()
    }

    pub fn frame(&self) -> &[u8] {
        if !self.runahead_video.is_empty() { &self.runahead_video }
        else { self.core.video_xrgb8888() }
    }

    /// Width and height of [`Self::frame`].
    pub fn frame_size(&self) -> (u32, u32) {
        if !self.runahead_video.is_empty() { self.runahead_size }
        else { self.core.video_size() }
    }

    /// The core's display aspect (0 when it reports none).
    pub fn display_aspect(&self) -> f32 {
        self.core.display_aspect()
    }

    pub fn take_audio(&mut self) -> Vec<i16> {
        self.core.take_audio()
    }

    /// Caller consumed the REAL frame's PCM (or muted fast-forward PCM).
    /// Return its allocation to the libretro host before the next frame.
    /// Audio stays owned by the core during speculative Run-Ahead.
    pub fn recycle_audio(&mut self, audio: Vec<i16>) {
        self.core.recycle_audio(audio);
    }

    /// Build immutable real-core data on GL, but never do the 30-second
    /// fsync/rename on a frame callback. No speculative data crosses to disk.
    fn periodic_battery_snapshot(&self) -> Result<BatterySnapshot, String> {
        if self.runahead_rollback_failed {
            return Err("Unsafe Run-Ahead timeline; periodic save blocked".into());
        }
        let ram = self.core.save_ram_verified()
            .map_err(|error| format!("Active battery snapshot: {error}"))?;
        if ram.as_ref().is_some_and(|bytes| self.pokemon_flash_would_regress(bytes)) {
            return Err("Pokémon Flash save incomplete; prior checkpoint protected".into());
        }
        Ok(BatterySnapshot {
            save: self.save.clone(), rtc_path: self.rtc.clone(),
            ram, rtc: self.core.save_rtc(),
        })
    }

    /// Order all earlier optional writes before any newer mandatory write.
    /// Errors are logged; a fresh checked checkpoint below must still be
    /// attempted, because it can repair an earlier storage failure.
    fn flush_periodic_battery(&mut self) {
        if let Some(writer) = self.battery_writer.as_mut() {
            if let Err(error) = writer.flush() {
                log_launch_timing(&format!(
                    "F7 periodic checkpoint failed before mandatory save: {error}"));
            }
        }
    }

    fn save_sram(&mut self) -> bool {
        if let Some(writer) = self.battery_writer.as_mut() {
            // Poll only every ~30 seconds; one pending snapshot maximum.
            // When disk is slow, skip this OPTIONAL generation, never wait
            // for an fsync on the GL callback or enqueue stale copies.
            if let Err(error) = writer.poll() {
                log_launch_timing(&format!("F7 periodic battery write failed: {error}"));
            }
            if writer.busy() {
                // Storage is still busy: throttle the next non-blocking poll
                // rather than querying the channel on every emulated frame.
                self.last_sram = Instant::now();
                return false;
            }
            let snapshot = match self.periodic_battery_snapshot() {
                Ok(snapshot) => snapshot,
                Err(error) => {
                    self.last_sram = Instant::now();
                    log_launch_timing(&format!("F7 battery snapshot rejected: {error}"));
                    return false;
                }
            };
            let has_data = snapshot.ram.is_some() || snapshot.rtc.is_some();
            if !has_data {
                self.last_sram = Instant::now();
                return false;
            }
            let outcome = self.battery_writer.as_mut()
                .expect("writer previously verified").enqueue(snapshot);
            match outcome {
                Ok(()) => {
                    self.last_sram = Instant::now();
                    true
                }
                Err(error) => {
                    // A failed worker must not silently disable 30-second
                    // checkpoints for the rest of the session. Join it first
                    // (no stale concurrent write), then use the proven sync
                    // implementation until this game is closed.
                    log_launch_timing(&format!(
                        "F7 battery writer unavailable, falling back to sync: {error}"));
                    self.battery_writer.take();
                    match self.save_sram_checked() {
                        Ok(written) => written,
                        Err(error) => {
                            log_launch_timing(&format!(
                                "Battery/RTC fallback write failed: {error}"));
                            false
                        }
                    }
                }
            }
        } else {
            // No worker can be started, or the core is a private Link sandbox.
            match self.save_sram_checked() {
                Ok(written) => written,
                Err(error) => {
                    log_launch_timing(&format!("Battery/RTC periodic write failed: {error}"));
                    false
                }
            }
        }
    }

    /// A Pokémon Gen III image with no complete bank only threatens a save
    /// when the file on disk holds a complete one. A new game that was never
    /// saved in-game (erased 0xFF Flash) has nothing to protect: refusing it
    /// made every Save & Eject fail with "Couldn't save".
    fn pokemon_flash_would_regress(&self, bytes: &[u8]) -> bool {
        self.mgba_flash_runahead_guard && pokemon_flash_complete_bank_count(bytes) == 0
            && std::fs::read(&self.save)
                .is_ok_and(|disk| pokemon_flash_complete_bank_count(&disk) > 0)
    }

    /// The battery and RTC are independent persistent files. The legacy
    /// boolean used OR, so a successful RTC could hide a failed battery write.
    /// Return every attempted file write's error to callers that must retain
    /// the session (Save & Eject); none means the cartridge has no such file.
    /// The state in the layout of the RetroArch core that will load it.
    fn for_retroarch(&self, state: Vec<u8>) -> Vec<u8> {
        if !self.gambatte_legacy_export { return state; }
        crate::gambatte_state::strip_sachen(&state).unwrap_or(state)
    }

    fn save_sram_checked(&mut self) -> Result<bool, String> {
        // Mandatory suspend/eject: wait for all older periodic generations
        // before writing fresh SRAM/RTC and optionally a matching state.
        self.flush_periodic_battery();
        if self.runahead_rollback_failed {
            return Err("Run-Ahead rollback failed; unsafe timeline cannot be saved".into());
        }
        let mut wrote = false;
        let mut error: Option<String> = None;
        match self.core.save_ram_verified()
            .map_err(|e| format!("Active battery snapshot: {e}"))? {
            // A state from before the first in-game save holds an empty
            // Flash: keep the save on disk as it is and let the cart eject.
            // Refusing here left no way out of the game (issue #103).
            Some(bytes) if self.pokemon_flash_would_regress(&bytes) => {
                log_launch_timing("Pokémon Flash has no complete save; the save on disk is kept");
                self.kept_flash_save = true;
            }
            // The same bytes as on disk already (3.2 perf): nothing to
            // write, the save is there and whole.
            Some(bytes) if std::fs::read(&self.save).is_ok_and(|disk| disk == bytes) => wrote = true,
            Some(bytes) => match atomic_write(&self.save, &bytes) {
                Ok(()) => wrote = true,
                Err(err) => error = Some(format!("Battery save: {err}")),
            },
            None => {}
        }
        if let Some(bytes) = self.core.save_rtc() {
            if std::fs::read(&self.rtc).is_ok_and(|disk| disk == bytes) {
                wrote = true;
            } else { match atomic_write(&self.rtc, &bytes) {
                Ok(()) => wrote = true,
                Err(err) => {
                    let reason = format!("RTC save: {err}");
                    if let Some(previous) = error.as_mut() {
                        previous.push_str("; ");
                        previous.push_str(&reason);
                    } else { error = Some(reason); }
                }
            } }
        }
        self.last_sram = Instant::now();
        error.map_or(Ok(wrote), Err)
    }

    /// Mandatory ejection checkpoint: do not drop the only live core if its
    /// primary battery/RTC/state/export cannot be persisted. This never
    /// rewrites a corrupt battery over a known-good file. An absent battery
    /// on a ROM that does not implement SRAM is not an I/O failure.
    pub fn save_for_eject(&mut self, with_state: bool) -> Result<bool, String> {
        self.save_checkpoint(with_state, false)
    }

    /// Save & Eject: as save_for_eject, but a big state (BIG_STATE) is
    /// written off this thread; the caller hands what follows it to
    /// after_state_writes.
    pub fn save_for_eject_in_background(&mut self, with_state: bool) -> Result<bool, String> {
        self.save_checkpoint(with_state, true)
    }

    fn save_checkpoint(&mut self, with_state: bool, background: bool) -> Result<bool, String> {
        // A failed Link's private pair is not a valid solo timeline.
        // Preserve the immutable pre-Link solo checkpoint rather than
        // replacing good SRAM/RTC/auto-state with a damaged sandbox.
        if self.requires_relaunch() {
            log_launch_timing("Eject after failed Link: discarding private sandbox without native save");
            return Ok(false);
        }
        if self.netplay_guest() {
            // Join's own game was saved when the session began.
            return Ok(false);
        }
        if self.runahead_rollback_failed {
            return Err("Run-Ahead rollback failed; exit without saving instead".into());
        }
        let battery_at = Instant::now();
        let battery = self.save_sram_checked()?;
        self.save_parts = format!("battery {}ms", battery_at.elapsed().as_millis());
        if self.core.shut_down() {
            // A game that shut itself down has nothing to resume: the next
            // launch starts it afresh (older auto-states are kept).
            self.retire_auto_state();
            return Ok(battery);
        }
        if !with_state && !self.in_multiplayer() {
            self.mark_state_stale_if_saved();
        }
        if !with_state || self.in_multiplayer() {
            return Ok(battery);
        }
        let capture_at = Instant::now();
        let data = match self.core.serialize() {
            // A core with nothing to keep (a game that failed to load sits
            // on its error page) leaves the older state as it was, and the
            // cart comes out (beta18.1: Save and Eject could never end).
            Err(error) if error.to_string().contains("core reports no state") => {
                log_launch_timing(&format!("Eject without a state: {error}; the older state kept"));
                return Ok(battery);
            }
            other => other.map_err(|e| format!("Auto state capture: {e}"))?,
        };
        let capture_ms = capture_at.elapsed().as_millis();
        // Its picture beside it, for Sync States with RomM (3.0): what the
        // state shows in RomM. Only with the sync on; never fails the save.
        let syncing = crate::runtime::ROMM_STATES.load(std::sync::atomic::Ordering::Acquire) == 2;
        let png = syncing.then(|| thumb::png_fit(self.core.video_xrgb8888(), self.core.video_size(),
            self.core.display_aspect())).flatten();
        let mut picture = self.retroarch_export.clone().into_os_string();
        picture.push(".png");
        let picture = PathBuf::from(picture);
        let data_len = data.len();
        let big = background && data.len() >= BIG_STATE;
        let container = retroarch_state::encode(&self.for_retroarch(data.clone()))
            .map_err(|e| format!("RetroArch state encoding: {e}"))?;
        let (state, export) = (self.state.clone(), self.retroarch_export.clone());
        let write = move || -> Result<(), String> {
            atomic_write(&state, &data).map_err(|e| format!("Auto state write: {e}"))?;
            atomic_write(&export, &container).map_err(|e| format!("RetroArch state export: {e}"))?;
            if let Some(png) = png {
                if let Err(error) = atomic_write(&picture, &png) {
                    crate::log_warn(&format!("state picture not kept: {error}"));
                }
            }
            Ok(())
        };
        let prepared_ms = capture_at.elapsed().as_millis() - capture_ms;
        let write_at = Instant::now();
        if big {
            STATE_WRITES.store(true, std::sync::atomic::Ordering::Release);
            let writer = std::thread::spawn(write);
            *STATE_WRITER.lock().unwrap_or_else(|e| e.into_inner()) = Some(writer);
        } else {
            write()?;
        }
        self.save_parts.push_str(&format!(", state {} KB: capture {capture_ms}ms, picture and container {prepared_ms}ms, \
            write {}", data_len / 1024,
            if big { "in the background".to_string() } else { format!("{}ms", write_at.elapsed().as_millis()) }));
        // The auto-state now matches this battery.
        if self.stale_state.is_some() {
            self.opening_battery = self.core.save_ram_verified().ok().flatten().map(|ram| battery_hash(&ram));
        }
        Ok(true)
    }

    /// Ejected without a state after saving in-game: the auto-state on disk
    /// is older than the battery, so the next resume must not bring it back.
    fn mark_state_stale_if_saved(&mut self) {
        if self.stale_state.is_none() { return; }
        let now = self.core.save_ram_verified().ok().flatten().map(|ram| battery_hash(&ram));
        if now.is_none() || now == self.opening_battery { return; }
        self.retire_auto_state();
    }

    /// The auto-state on disk won't resume: the next launch starts a new one.
    fn retire_auto_state(&mut self) {
        let Some(marker) = self.stale_state.as_ref() else { return };
        match atomic_write(marker, b"battery newer than the auto-state") {
            Ok(()) => log_launch_timing("The older auto-state won't resume"),
            Err(error) => log_launch_timing(&format!("Stale auto-state guard not written: {error}")),
        }
    }

    pub fn save(&mut self, with_state: bool) -> bool {
        // Suspend/Android lifecycle also requires a fully durable generation
        // before requesting RetroArch SAF export. It must not treat an RTC
        // success as proof that SRAM/state writes succeeded.
        match self.save_for_eject(with_state) {
            Ok(saved) => saved,
            Err(error) => {
                log_launch_timing(&format!(
                    "Save failed; keeping existing on-disk checkpoint: {error}"));
                false
            }
        }
    }
    /// Original Slot ring: 10 timestamped states per ROM/core, each with
    /// a 240×160 PNG thumbnail. Independent from RetroArch's manual slots.
    pub fn save_manual(&mut self) -> Result<String, String> {
        if self.runahead_rollback_failed { return Err("Unsafe Run-Ahead state; manual save blocked".into()); }
        if self.in_multiplayer() { return Err("Save States unavailable for Multiplayer sessions".into()); }
        let state = self.core.serialize().map_err(|e|e.to_string())?;
        let preview = thumb::png_fit(self.core.video_xrgb8888(), self.core.video_size(),
            self.core.display_aspect()).unwrap_or_default();
        let entries = self.ring.list().map_err(|e|e.to_string())?;
        let mut seconds = slot_store::parse_stamp(&stamp_now()).ok_or("Invalid system clock")?;
        let mut stamp = format_stamp(seconds);
        while entries.iter().any(|e|e.stamp==stamp) {
            seconds+=1;
            stamp=format_stamp(seconds);
        }
        let evicted = if entries.len()>=RING_MAX {
            entries.last().and_then(|item|
                self.ring.read(&item.stamp).ok()
                    .map(|(state, thumb)|(item.stamp.clone(),state,thumb)))
        } else {None};
        self.ring.push(&state, &preview, &stamp).map_err(|e|e.to_string())?;
        self.pending_undo = Some((Instant::now(), PendingUndo::Saved {
            stamp: stamp.clone(), evicted
        }));
        // Keep Slot's Polaroid history private. The Android storage worker
        // publishes a distinct, verified RetroArch .stateN after this returns.
        let encoded = retroarch_state::encode(&self.for_retroarch(state.clone()))?;
        let export = std::path::PathBuf::from(format!(
            "{}.{}.rastate", self.manual_export_prefix.display(), stamp
        ));
        atomic_write(&export, &encoded).map_err(|error|
            format!("Polaroid saved, manual RetroArch export failed: {error}"))?;
        if !preview.is_empty() {
            let thumb = PathBuf::from(format!("{}.{}.png", self.manual_export_prefix.display(), stamp));
            if let Err(error) = atomic_write(&thumb, &preview) {
                log_launch_timing(&format!("Polaroid picture not staged for RetroArch: {error}"));
            }
        }
        Ok(stamp)
    }

    pub fn history(&self) -> Vec<StateEntry> {
        self.ring.list().unwrap_or_default()
    }

    pub fn load_manual(&mut self, stamp:&str) -> Result<(), String> {
        if self.runahead_rollback_failed { return Err("Run-Ahead state unsafe; restart from disk".into()); }
        if self.in_multiplayer() { return Err("Load State unavailable during Multiplayer".into()); }
        let (bytes, _) = self.ring.read(stamp).map_err(|e|e.to_string())?;
        let prior = self.core.serialize().map_err(|e|e.to_string())?;
        // Ensure a queued newer-generation battery write cannot race with
        // this explicit time-travel restore (the game state may move back).
        self.flush_periodic_battery();
        self.preempt.clear();
        self.core.unserialize(&bytes).map_err(|e|e.to_string())?;
        self.pending_undo=Some((Instant::now(), PendingUndo::Loaded {prior}));
        Ok(())
    }

    pub fn load_latest(&mut self)->Result<(),String> {
        let newest=self.history().into_iter().next()
            .ok_or_else(||"No saved states yet".to_owned())?;
        self.load_manual(&newest.stamp)
    }

    pub fn delete_manual(&mut self, stamp:&str)->Result<(),String> {
        if self.in_multiplayer() { return Err("Save States unavailable during Multiplayer".into()); }
        self.ring.remove(stamp).map_err(|e|e.to_string())
    }

    /// Ok(Some(stamp)) when the undo removed the Polaroid just saved.
    pub fn undo_manual(&mut self)->Result<Option<String>,String> {
        if self.runahead_rollback_failed { return Err("Run-Ahead state unsafe; restart from disk".into()); }
        if self.in_multiplayer() { return Err("Undo unavailable during Multiplayer".into()); }
        let Some((since,_))=&self.pending_undo else { return Err("Nothing to undo".into())};
        if since.elapsed()>UNDO_WINDOW {
            self.pending_undo=None;
            return Err("Undo expired (30 seconds)".into());
        }
        // An undo may restore an earlier memory timeline.
        self.flush_periodic_battery();
        let (_, pending)=self.pending_undo.take().unwrap();
        self.preempt.clear();
        match pending {
            PendingUndo::Loaded {prior} =>
                self.core.unserialize(&prior).map(|()| None).map_err(|e|e.to_string()),
            PendingUndo::Saved {stamp,evicted} => {
                self.ring.remove(&stamp).map_err(|e|e.to_string())?;
                if let Some((name,state,thumb))=evicted {
                    self.ring.push(&state,&thumb,&name).map_err(|e|e.to_string())?;
                }
                Ok(Some(stamp))
            }
        }
    }

    pub fn undo_available(&self)->bool {
        !self.in_multiplayer() && self.pending_undo.as_ref().is_some_and(|(at,_)|at.elapsed()<=UNDO_WINDOW)
    }

}

impl Drop for GameSession {
    fn drop(&mut self) {
        // Ejection, Android lifecycle teardown and failed launches must tell
        // the remote console the link ended, not leave an orphaned TCP session.
        self.end_multiplayer();
    }
}

#[cfg(test)]
mod pokemon_flash_guard_tests {
    use super::*;
    #[test]
    fn game_boy_audio_keeps_its_131072hz_rate() {
        assert_eq!(core_sample_rate(131_072), 131_072, "mGBA GB/GBC");
        assert_eq!(core_sample_rate(65_536), 65_536, "mGBA GBA, gpSP");
        assert_eq!(core_sample_rate(1_000_000), 192_000);
        assert_eq!(core_sample_rate(0), 8_000);
    }
    #[test]
    fn flash_guard_accepts_complete_checksum_banks_and_rejects_partial_erase() {
        fn write_sector(image: &mut [u8], physical: usize, section: usize, counter: u32) {
            let at = physical * 4096;
            let s = &mut image[at..at + 4096];
            s.fill(0);
            s[0] = section as u8;
            s[0xFF4..0xFF6].copy_from_slice(&(section as u16).to_le_bytes());
            s[0xFF8..0xFFC].copy_from_slice(&0x0801_2025u32.to_le_bytes());
            s[0xFFC..0x1000].copy_from_slice(&counter.to_le_bytes());
            let checksum = section as u16;
            s[0xFF6..0xFF8].copy_from_slice(&checksum.to_le_bytes());
        }
        let mut image = vec![0xFF; 128 * 1024];
        assert_eq!(pokemon_flash_complete_bank_count(&image), 0);
        for i in 0..14 {
            write_sector(&mut image, i, i, 22);
            write_sector(&mut image, 14+i, i, 21);
        }
        assert_eq!(pokemon_flash_complete_bank_count(&image), 2);
        image[0] ^= 0x01;
        assert_eq!(pokemon_flash_complete_bank_count(&image), 1);
        image[14 * 4096 + 0xFF8] = 0xff;
        assert_eq!(pokemon_flash_complete_bank_count(&image), 0);
        image.truncate(65536);
        assert_eq!(pokemon_flash_complete_bank_count(&image), 0);
    }

    #[test]
    fn drill_dozer_disables_only_forced_mgba_gbp_rumble() {
        let dir = std::env::temp_dir().join(format!("slot-drill-dozer-gbp-{}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("game-renamed-unrelated.gba");
        for code in [*b"V49E", *b"V49J", *b"V49P"] {
            let mut rom = vec![0u8; 192];
            rom[0xAC..0xB0].copy_from_slice(&code);
            std::fs::write(&path, rom).unwrap();
            assert!(drill_dozer_mgba_gbp_bypass(&path, Core::Mgba, Platform::Gba));
            assert!(!drill_dozer_mgba_gbp_bypass(&path, Core::Gpsp, Platform::Gba));
            assert!(!drill_dozer_mgba_gbp_bypass(&path, Core::Mgba, Platform::Gb));
        }
        for code in [*b"AX4E", *b"BPGE", *b"V48E", *b"V49-"] {
            let mut rom = vec![0u8; 192];
            rom[0xAC..0xB0].copy_from_slice(&code);
            std::fs::write(&path, rom).unwrap();
            assert!(!drill_dozer_mgba_gbp_bypass(&path, Core::Mgba, Platform::Gba));
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn mario_advance_four_blocks_speculative_frames_for_both_gba_cores() {
        let dir = std::env::temp_dir().join(format!("slot-sma4-guard-{}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("patched-e-reader-rom.gba");
        for code in [*b"AX4E",*b"AX4P",*b"AX4J"] {
            let mut rom = vec![0u8; 192];
            rom[0xAC..0xB0].copy_from_slice(&code);
            std::fs::write(&path, &rom).unwrap();
            assert!(sma4_runahead_guard(&path, Platform::Gba));
            assert!(!sma4_runahead_guard(&path, Platform::Gb));
        }
        for code in [*b"AMAE",*b"AXVE",*b"AXPE",*b"    "] {
            let mut rom = vec![0u8; 192];
            rom[0xAC..0xB0].copy_from_slice(&code);
            std::fs::write(&path, &rom).unwrap();
            assert!(!sma4_runahead_guard(&path, Platform::Gba));
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn per_rom_guard_is_mgba_pokemon_gen3_only() {
        for code in [*b"BPRE",*b"BPGE",*b"BPGJ",*b"BPEE",*b"AXVE",*b"AXPJ"] {
            assert!(pokemon_gen3_flash_code(&code), "{code:?}");
        }
        for code in [*b"AFZE",*b"AWRE",*b"BRBE",*b"    "] {
            assert!(!pokemon_gen3_flash_code(&code), "{code:?}");
        }
        let dir = std::env::temp_dir().join(format!("slot-flash-guard-{}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("renamed-localized-game.gba");
        let mut rom = vec![0u8; 192];
        rom[0xAC..0xB0].copy_from_slice(b"BPGE");
        std::fs::write(&path, &rom).unwrap();
        assert!(mgba_flash_runahead_guard(&path, Core::Mgba, Platform::Gba));
        assert!(!mgba_flash_runahead_guard(&path, Core::Gpsp, Platform::Gba));
        assert!(!mgba_flash_runahead_guard(&path, Core::Mgba, Platform::Gb));
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod a13r3_generation_rejoin_tests {
    use super::*;
    use std::fs;

    fn fixture() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("slot-a13r3-rejoin-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&dir).unwrap();
        dir
    }

    #[test]
    fn retroarch_manual_states_become_polaroids_without_twins() {
        let root = fixture();
        let ring = StateRing::new(&root, Platform::Gba, Core::Mgba, "game");
        ring.push(b"slot-made", b"slot-png", "2026-10-30_10-00-00").unwrap();
        let staged = root.join("ManualImports/game.mgba");
        fs::create_dir_all(&staged).unwrap();
        // A copy slot. sent before links existed, and RetroArch's own state.
        fs::write(staged.join("2026-10-30_10-00-03.rastate"),
            retroarch_state::encode(b"slot-made").unwrap()).unwrap();
        fs::write(staged.join("2026-10-31_09-00-00.rastate"),
            retroarch_state::encode(b"retroarch-made").unwrap()).unwrap();
        fs::write(staged.join("2026-10-31_09-00-00.png"), b"ra-png").unwrap();
        fs::write(staged.join("2026-10-31_09-30-00.rastate"), b"#RZIPv2#unreadable").unwrap();
        adopt_retroarch_manual_states(&ring, &staged);
        let stamps: Vec<_> = ring.list().unwrap().into_iter().map(|e| e.stamp).collect();
        assert_eq!(stamps, ["2026-10-31_09-00-00", "2026-10-30_10-00-03"]);
        assert_eq!(ring.read("2026-10-31_09-00-00").unwrap(),
            (b"retroarch-made".to_vec(), b"ra-png".to_vec()));
        assert_eq!(ring.read("2026-10-30_10-00-03").unwrap(),
            (b"slot-made".to_vec(), b"slot-png".to_vec()));
        assert!(staged.join("2026-10-31_09-30-00.rastate").is_file(), "kept for a later try");
        assert!(!staged.join("2026-10-31_09-00-00.rastate").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn protected_generations_round_trip_for_every_core() {
        let root = fixture();
        let id = "a371cbb437f277426a3303a7e7cd83e6f38f0f426ff3b1f827ecc11fa3e25742";
        for core in Core::ALL {
            let record = root.join(format!("{id}.{}.state-generation.active", core.as_str()));
            let key = format!("{id}.{}.gen-1792007598729624196", core.as_str());
            fs::write(&record, &key).unwrap();
            assert_eq!(active_state_generation(&root, id, core).unwrap(), Some(key));
            for invalid in [
                format!("{id}.{}.gen-", core.as_str()),
                format!("{id}.{}.gen-a1", core.as_str()),
                format!("{id}.{}.gen-../1", core.as_str()),
                format!("{id}.{}.gen-1\n", core.as_str()),
                "another-game.mgba.gen-1".to_owned(),
            ] {
                fs::write(&record, invalid).unwrap();
                assert!(active_state_generation(&root, id, core).is_err());
            }
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn protected_retroarch_export_checkpoint_uses_active_generation() {
        let root = fixture();
        let id = "a371cbb437f277426a3303a7e7cd83e6f38f0f426ff3b1f827ecc11fa3e25742";
        let plain = format!("{id}.mgba.retroarch-export.state.auto");
        assert_eq!(active_export_filename(&root, id, Core::Mgba).unwrap(), plain);
        let key = format!("{id}.mgba.gen-1792007598729624196");
        fs::write(root.join(format!("{id}.mgba.state-generation.active")), &key).unwrap();
        let name = active_export_filename(&root, id, Core::Mgba).unwrap();
        assert_eq!(name, format!("{key}.retroarch-export.state.auto"));
        assert!(export_path_matches_snapshot(&root.join(&name), &name));
        assert!(!export_path_matches_snapshot(&root.join(&plain), &name));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn generation_switch_during_link_remains_fail_closed() {
        let root = fixture();
        let id = "abe34";
        let record = root.join(format!("{id}.mgba.state-generation.active"));
        let first = format!("{id}.mgba.gen-11111");
        fs::write(&record, &first).unwrap();
        let expected = active_export_filename(&root, id, Core::Mgba).unwrap();
        fs::write(&record, format!("{id}.mgba.gen-22222")).unwrap();
        let actual = active_export_filename(&root, id, Core::Mgba).unwrap();
        assert!(!export_path_matches_snapshot(&root.join(&actual), &expected));
        fs::write(&record, "../other").unwrap();
        assert!(active_export_filename(&root, id, Core::Mgba).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod solo_recovery_tests {
    use super::*;
    use slot_retro::{AvInfo, CoreError};

    struct CheckpointCore {
        state: Vec<u8>,
        reject_restore: bool,
        corrupt_verification: bool,
    }
    impl RetroCore for CheckpointCore {
        fn load(&mut self, _: &Path) -> Result<(), CoreError> { Ok(()) }
        fn run_frame(&mut self, _: ButtonMask) {}
        fn video_xrgb8888(&self) -> &[u8] { &[] }
        fn take_audio(&mut self) -> Vec<i16> { vec![] }
        fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
            if self.corrupt_verification { Ok(vec![0; 8]) }
            else { Ok(self.state.clone()) }
        }
        fn unserialize(&mut self, data: &[u8]) -> Result<(), CoreError> {
            if self.reject_restore {
                return Err(CoreError::State("wrong core state".into()));
            }
            self.state = data.to_vec();
            Ok(())
        }
        fn save_ram(&self) -> Option<Vec<u8>> { None }
        fn load_save_ram(&mut self, _: &[u8]) -> Result<(), CoreError> { Ok(()) }
        fn av_info(&self) -> AvInfo {
            AvInfo { fps: 59.7275, sample_rate: 32768.0 }
        }
    }

    #[test]
    fn fbneo_old_state_size_is_refused_before_deserialize() {
        let fresh = vec![0; 415_819];
        assert!(!fbneo_resume_size_matches(&fresh, &vec![0; 414_123]));
        assert!(!fbneo_resume_size_matches(&fresh, &vec![0; 350_215]));
        assert!(fbneo_resume_size_matches(&fresh, &vec![0; 415_819]));
        assert!(!fbneo_resume_size_matches(&[], &[]));
    }

    #[test]
    fn rejected_fbneo_state_gets_a_new_generation_without_overwriting_old_state() {
        let root = std::env::temp_dir().join(format!("slot-fbneo-rejected-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let id = "test";
        let old = root.join(format!("{id}.{}.state", Core::FbNeo.as_str()));
        std::fs::write(&old, b"old").unwrap();
        let key = protect_rejected_fbneo_state(&root, id, b"rejected").unwrap();
        assert_eq!(std::fs::read(old).unwrap(), b"old");
        assert_eq!(active_state_generation(&root, id, Core::FbNeo).unwrap(), Some(key.clone()));
        assert_eq!(std::fs::read(root.join("RetroArchBackups").join(format!("{key}.rejected.state"))).unwrap(), b"rejected");
        assert!(root.join(format!("{id}.{}.state-export-protected", Core::FbNeo.as_str())).is_file());
        assert!(!root.join(format!("{key}.state")).exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn failed_link_reopens_exact_solo_checkpoint_never_empty_title_state() {
        let mut core = CheckpointCore {
            state: vec![0xA1; 0x800], reject_restore: false,
            corrupt_verification: false,
        };
        let original = vec![0xB2; 0x800];
        restore_solo_checkpoint_to_core(&mut core, &original).unwrap();
        assert_eq!(core.state, original);
        let mut paired = original.clone();
        paired[..4].copy_from_slice(b"SLK1");
        assert!(restore_solo_checkpoint_to_core(&mut core, &paired).is_err());
        assert_eq!(core.state, original);
    }

    #[test]
    fn rejected_or_invalidly_serialized_checkpoint_must_report_failure() {
        let saved = vec![0xBA; 0x800];
        let mut core = CheckpointCore {
            state: vec![0x11; 0x800], reject_restore: true,
            corrupt_verification: false,
        };
        assert!(restore_solo_checkpoint_to_core(&mut core, &saved).is_err());
        assert_eq!(core.state, vec![0x11; 0x800]);
        core.reject_restore = false;
        core.corrupt_verification = true;
        assert!(restore_solo_checkpoint_to_core(&mut core, &saved).is_err(),
            "successful unserialize without valid serialization is not recovery");
    }
}

#[cfg(test)]
mod xy_mapping_tests {
    use super::*;
    #[test]
    fn ended_link_never_falls_through_to_solo_frames_after_android_sleep() {
        assert!(emulation_may_advance(false, false), "normal solo works");
        assert!(emulation_may_advance(true, true), "active Cable/RFU link works");
        assert!(!emulation_may_advance(true, false),
            "End Link, Wi-Fi loss or onPause must freeze the linked core");
    }

    #[test]
    fn classic_turbo_keeps_the_original_slot_x_y_behavior() {
        for frame in 0..12 {
            let buttons = ButtonMask(ButtonMask::X | ButtonMask::Y);
            assert_eq!(xy_buttons(buttons, true, frame), buttons.turbo(frame));
        }
    }
    #[test]
    fn ab_mode_maps_y_to_a_and_x_to_b_without_losing_original_buttons() {
        let y = xy_buttons(ButtonMask(ButtonMask::Y), false, 0);
        let x = xy_buttons(ButtonMask(ButtonMask::X), false, 3);
        assert_eq!(y.0, ButtonMask::A);
        assert_eq!(x.0, ButtonMask::B);
        let both = xy_buttons(ButtonMask(ButtonMask::A | ButtonMask::B |
            ButtonMask::X | ButtonMask::Y | ButtonMask::RIGHT), false, 5);
        assert_eq!(both.0, ButtonMask::A | ButtonMask::B | ButtonMask::RIGHT);
    }

    #[test]
    fn gba_video_and_drill_dozer_are_not_told_of_a_game_boy_player() {
        assert!(super::no_game_boy_player(b"MPAE"));
        assert!(super::no_game_boy_player(b"MCNF"));
        assert!(super::no_game_boy_player(b"V49E"));
        assert!(!super::no_game_boy_player(b"AXVE"));
        assert!(!super::no_game_boy_player(b"M\0\0\0"));
    }
}

#[cfg(test)]
mod neogeo_bios_tests {
    #[test]
    fn fbneo_named_alias_keeps_set_name_and_tracks_the_current_cache() {
        let root = std::env::temp_dir().join(format!("slot-fbneo-alias-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let first = root.join("first-hash.zip");
        let second = root.join("second-hash.zip");
        std::fs::write(&first, b"first").unwrap();
        std::fs::write(&second, b"second").unwrap();
        let alias = super::named_rom_alias(&root, &first, "mslug", true).unwrap();
        assert_eq!(alias.file_name().unwrap().to_str(), Some("mslug.zip"));
        assert_eq!(std::fs::read(&alias).unwrap(), b"first");
        assert_eq!(super::named_rom_alias(&root, &second, "mslug", true).unwrap(), alias);
        assert_eq!(std::fs::read(&alias).unwrap(), b"second");
        assert_eq!(std::fs::read(&first).unwrap(), b"first");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fbneo_saves_land_in_its_own_saves_folder() {
        let storage = std::env::temp_dir().join(format!("slot-fbneo-saves-{}", std::process::id()));
        let core_root = storage.join("Saves").join("FinalBurn Neo");
        std::fs::create_dir_all(&core_root).unwrap();
        let dir = super::fbneo_save_dir(&storage, &core_root).unwrap();
        std::fs::create_dir_all(dir.join("fbneo")).unwrap();
        std::fs::write(dir.join("fbneo").join("mslug.fs"), b"nvram").unwrap();
        assert_eq!(std::fs::read(core_root.join("mslug.fs")).unwrap(), b"nvram");
        // Again: the link stays.
        assert_eq!(super::fbneo_save_dir(&storage, &core_root).unwrap(), dir);
        assert!(core_root.join("mslug.fs").is_file());
        let _ = std::fs::remove_dir_all(&storage);
    }

    #[test]
    fn geolith_takes_the_aes_bios_from_neogeo_zip() {
        let storage = std::env::temp_dir().join(format!("slot-geolith-sys-{}", std::process::id()));
        let bios = storage.join("BIOS");
        std::fs::create_dir_all(&bios).unwrap();
        std::fs::write(bios.join("neogeo.zip"), b"PK..neo-epo.bin..000-lo.lo..").unwrap();
        let (dir, aes) = super::geolith_system_dir(&storage, &bios, false).unwrap();
        assert!(aes);
        assert_eq!(std::fs::read(dir.join("aes.zip")).unwrap(), b"PK..neo-epo.bin..000-lo.lo..");
        assert!(dir.join("neogeo.zip").is_file());
        // The player's own aes.zip wins.
        std::fs::write(bios.join("aes.zip"), b"own").unwrap();
        let (dir, aes) = super::geolith_system_dir(&storage, &bios, true).unwrap();
        assert!(aes);
        assert_eq!(std::fs::read(dir.join("aes.zip")).unwrap(), b"own");
        // An MVS-only neogeo.zip gives no AES.
        std::fs::remove_file(bios.join("aes.zip")).unwrap();
        std::fs::write(bios.join("neogeo.zip"), b"PK..sp-s2.sp1..000-lo.lo..").unwrap();
        let (dir, aes) = super::geolith_system_dir(&storage, &bios, false).unwrap();
        assert!(!aes);
        assert!(!dir.join("aes.zip").exists());
        let _ = std::fs::remove_dir_all(&storage);
    }

    use super::neogeo_system;

    #[test]
    fn finalburn_neo_s_neogeo_zip_holds_the_aes_bios() {
        // Names as a ZIP's directory keeps them.
        let fbneo = b"PK\x01\x02....sp-s2.sp1....neo-epo.bin....neo-po.bin....000-lo.lo....sfix.sfix";
        assert!(super::holds_aes_bios(fbneo, false));
        assert!(super::holds_aes_bios(fbneo, true));
        let mvs_only = b"PK\x01\x02....sp-s2.sp1....000-lo.lo....sfix.sfix";
        assert!(!super::holds_aes_bios(mvs_only, false));
        assert!(!super::holds_aes_bios(b"PK....NEO-EPO.BIN", false));
        assert_eq!(super::geolith_region(2), "jp");
        assert_eq!(super::geolith_region(0), "eu");
    }

    #[test]
    fn geolith_starts_the_aes_only_with_aes_zip() {
        // Auto and AES: the AES with aes.zip, else the MVS.
        assert_eq!(neogeo_system(0, true), "aes");
        assert_eq!(neogeo_system(0, false), "mvs");
        assert_eq!(neogeo_system(1, true), "aes");
        assert_eq!(neogeo_system(1, false), "mvs");
        assert_eq!(neogeo_system(2, true), "mvs");
        assert_eq!(neogeo_system(3, false), "uni");
    }
}
