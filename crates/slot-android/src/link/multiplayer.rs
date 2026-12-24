//! Android LAN transport for Slot multiplayer (not an emulation session yet).
//! Wi-Fi association and WifiManager.MulticastLock are the Kotlin host's job.
//! No blocking socket or DNS-SD work may execute on the GLSurfaceView GL thread.
//! On-wire discovery, greeting and TCP frame packing are the fork's GPL code.

use std::io::{self, Read};
use std::fs::File;
use std::path::{Path, PathBuf};
use ring::digest::{Context, SHA256};
use std::net::Ipv4Addr;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::Duration;

use crate::link::lan::{self as link_lan, Advertiser, HostInfo, Multicast};
use crate::link::net::{Cancel, TcpLink, LabGreeting, PeerBios};
use crate::link::trusted::{self as trusted_link, PeerPermission};
use crate::link::kind::LinkKind;

const PORT: u16 = 7211;
const BOUND: Duration = Duration::from_secs(30);

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Role { Host, Join }

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    NoNetwork, NobodyCame, IncompatiblePeer, PeerVanished, Cancelled,
    /// Internet: the relay has no room with the code that was typed (or
    /// this address typed too many wrong ones).
    WrongCode,
    /// Internet: the relay could not be reached, or none is configured.
    NoRelay,
    /// A host answered and said what differs from this console.
    Refused(Difference),
    /// Same Wi-Fi: a host answered, but with another game file (another
    /// dump, or a stale copy): never the same game for slot.
    OtherFile,
}

/// What keeps this console from the host that refused it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Difference {
    /// The host plays the game on this other core.
    Core(slot_store::Core),
    /// The same core, from another version of slot.
    Version,
    /// The same game, from another file (or a version that can't link).
    File,
    /// gpSP: one on the cable, the other on the Wireless Adapter.
    Adapter(LinkKind),
    /// The Neo Geo's BIOS or region, the PC Engine's pad.
    Settings,
}

/// What `host` has that this console (`own`, its core file `core_file`)
/// has not, the first thing to change first.
fn difference(own: &LabGreeting, core_file: &Path, host: &LabGreeting) -> Difference {
    use slot_store::Core;
    if own.backend != host.backend || own.core_sha256 != host.core_sha256 {
        let core = match host.backend {
            1 => Some(Core::Mgba),
            2 => Some(Core::Gpsp),
            3 => Some(Core::Gambatte),
            _ => Core::ALL.iter().copied().filter(|core| core.netplay())
                .find(|core| home_core_recipe(&core_library(*core)) == host.core_sha256),
        };
        return match core {
            Some(core) if !core_file.ends_with(core_library(core)) => Difference::Core(core),
            _ => Difference::Version,
        };
    }
    if own.mode != host.mode {
        return Difference::Adapter(if host.mode == 2 { LinkKind::Wireless } else { LinkKind::Cable });
    }
    if own.game == host.game && own.rom_sha256 == host.rom_sha256 { Difference::Settings }
    else { Difference::File }
}

fn core_library(core: slot_store::Core) -> String { format!("lib{}_libretro.so", core.as_str()) }

/// Where the other console is looked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Network {
    /// Same Wi-Fi: mDNS discovery, the host listens on 7211.
    Local(Ipv4Addr),
    /// Anywhere: both dial the relay; Join brings the host's room code.
    Internet { relay: String, code: Option<String> },
}

pub enum Progress {
    Looking,
    /// Internet host: the relay opened a room. Show and share this code.
    RoomCode(String),
    /// Both devices must explicitly approve transmitting their ROM image
    /// to the other player. Only emitted for mixed-ROM mGBA Cable.
    PeerRomConsent(String),
    /// The link, the other player's cartridge when it differs, and the
    /// BIOS the other player's GBA runs here (mGBA Cable).
    Ready(TcpLink, Option<PathBuf>, PeerBios),
    Failed(Failure),
}

fn report_setup_error(error: &io::Error) {
    report_setup(&format!("KMLB4 setup failure: kind={:?} reason={error}", error.kind()));
}

fn report_setup(message: &str) {
    #[cfg(target_os = "android")]
    crate::game::log_launch_timing(message);
    #[cfg(not(target_os = "android"))]
    eprintln!("Slot: {message}");
}

fn classify(err: &io::Error) -> Failure {
    match err.kind() {
        io::ErrorKind::Interrupted => Failure::Cancelled,
        io::ErrorKind::TimedOut => Failure::NobodyCame,
        _ if err.to_string().contains(crate::link::lan::OTHER_GAME_FILE) => Failure::OtherFile,
        io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
            if err.to_string().contains("code") => Failure::WrongCode,
        _ if err.to_string().contains("relay") => Failure::NoRelay,
        // During the strict KMLB/2 welcome, the Host closes the socket
        // without ACK when ROM/core/BIOS/backend/link mode differs. This
        // arrives on Join as EOF. Never mislabel it as a link that was
        // successfully established and subsequently lost.
        io::ErrorKind::UnexpectedEof | io::ErrorKind::InvalidData =>
            Failure::IncompatiblePeer,
        _ if err.to_string().contains("did not accept the greeting") =>
            Failure::IncompatiblePeer,
        _ => Failure::PeerVanished,
    }
}

#[cfg(test)]
mod failure_classification_tests {
    use super::*;

    #[test]
    fn strict_handshake_refusal_is_reported_as_incompatible_not_peer_lost() {
        for kind in [io::ErrorKind::UnexpectedEof, io::ErrorKind::InvalidData] {
            assert_eq!(classify(&io::Error::new(kind, "host refused greeting")),
                Failure::IncompatiblePeer);
        }
        assert_eq!(classify(&io::Error::other("host did not accept the greeting")),
            Failure::IncompatiblePeer);
        assert_eq!(classify(&io::Error::new(io::ErrorKind::TimedOut, "wait")),
            Failure::NobodyCame);
        assert_eq!(classify(&io::Error::other(crate::link::lan::OTHER_GAME_FILE)),
            Failure::OtherFile);
        assert_eq!(classify(&io::Error::other(format!(
            "{}: host code 2GQ7, this console 2K7J", crate::link::lan::OTHER_GAME_FILE))),
            Failure::OtherFile);
        assert_eq!(classify(&io::Error::new(io::ErrorKind::ConnectionReset, "later")),
            Failure::PeerVanished);
        assert_eq!(classify(&io::Error::new(io::ErrorKind::NotFound, "no room has this code")),
            Failure::WrongCode);
        assert_eq!(classify(&io::Error::new(io::ErrorKind::PermissionDenied,
            "too many wrong codes, wait a few minutes")), Failure::WrongCode);
        assert_eq!(classify(&io::Error::new(io::ErrorKind::ConnectionRefused,
            "Internet relay unreachable: refused")), Failure::NoRelay);
    }
}

/// A canonical GBA ROM header code, not a user-facing filename.
/// Reject wildcards and IDs that could alias another advertised game.
pub fn game_code(raw: &str) -> Option<String> {
    (raw.len() == 4 && raw.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()))
        .then(|| raw.to_owned())
}

/// Keep all identity work off the GL thread. No ROM, core or BIOS bytes
/// are transmitted; a hash mismatch fails before replacing the solo core.
#[derive(Clone, Debug)]
pub struct LinkConfig {
    pub game: String,
    pub rom: PathBuf,
    pub core_file: PathBuf,
    pub bios_file: PathBuf,
    pub backend: Backend,
    pub mode: LinkKind,
    pub trusted_dir: PathBuf,
    /// A home console's BIOS files (Neo Geo: neogeo.zip, aes.zip) and the
    /// settings that change the console both devices run (Neo Geo BIOS and
    /// region, PC Engine pad): the two must match, as the game does.
    pub home_bios: Vec<PathBuf>,
    pub home_options: String,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Backend { MgbaSlotCable, GpspNetpacket, GambatteGameLink, HomeNetplay }

fn sha256_file(path: &Path, max_size: u64) -> io::Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    if size == 0 || size > max_size {
        return Err(io::Error::new(io::ErrorKind::InvalidData,
            "Invalid Multiplayer fingerprint file size"));
    }
    let mut digest = Context::new(&SHA256);
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 { break; }
        digest.update(&buffer[..n]);
    }
    let result = digest.finish();
    let mut hash = [0u8; 32];
    hash.copy_from_slice(result.as_ref());
    Ok(hash)
}

/// The SHA256 of the compiled .so cannot be the network identity: macOS
/// AVD uses x86_64 while KONKR uses arm64. Even with identical pinned source
/// and Link behavior, the ELF bytes are necessarily different. KMLB/2
/// authenticates the exact upstream source pin + Slot patch recipe instead,
/// still distinguishing mGBA and gpSP and failing closed on mismatched ROM,
/// BIOS, backend and Cable/RFU mode.
///
/// The source recipe is embedded at compile time from the repository files
/// actually used by CI's pinned core builders. Any change to these patches,
/// build scripts or audio-sidecar logic changes the negotiated identity.
/// This is a compatibility fingerprint, not a cryptographic attestation of
/// the .so binary (which must still be verified when packaging the APK).
fn portable_core_recipe(backend: Backend) -> [u8; 32] {
    let mut digest = Context::new(&SHA256);
    digest.update(b"slot-konkr-KMLB2-cross-ABI-core-recipe-v1");
    let files: &[&[u8]] = match backend {
        Backend::MgbaSlotCable => &[
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/build-mgba-android.sh")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../cores/mgba/build.sh")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../cores/mgba/685023e05-fifo-dma-source-offset.patch")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../cores/mgba/gb-audio-capacitor.patch")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../cores/mgba/gb-audio-stopped-channel.patch")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../cores/mgba/link-mode.patch")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../cores/mgba/zz-gb-link-mode.patch")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../cores/mgba/zz-link-peer-frameskip.patch")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../cores/mgba/zz-link-peer-silence.patch")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../cores/mgba/zz-gb-link-rtc.patch")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/patch-mgba-speculative-audio.py")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/patch-mgba-gb-direct-cable.py")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/patch-mgba-link-peer-bios.py")),
        ],
        Backend::GpspNetpacket => &[
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/build-gpsp-android.sh")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/patch-gpsp-speculative-audio.py")),
        ],
        Backend::GambatteGameLink => &[
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/build-gambatte-android.sh")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../cores/gambatte/netlink-fixes.patch")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../cores/gambatte/netlink-framing.patch")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../cores/gambatte/netlink-answer.patch")),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../cores/gambatte/net_serial_io.h")),
        ],
        // The core's own name is added by the caller: FCEUmm never plays
        // against Nestopia.
        Backend::HomeNetplay => &[
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/build-home-core-android.sh")),
        ],
    };
    for bytes in files {
        digest.update(&(bytes.len() as u64).to_be_bytes());
        digest.update(bytes);
    }
    let mut hash = [0; 32];
    hash.copy_from_slice(digest.finish().as_ref());
    hash
}

/// A home console's core, by its library's name: what both must run.
fn home_core_recipe(library: &str) -> [u8; 32] {
    let mut digest = Context::new(&SHA256);
    digest.update(&portable_core_recipe(Backend::HomeNetplay));
    digest.update(library.as_bytes());
    // Its states travel with the battery (link/battery.rs): an older slot.
    // sends them without.
    if slot_store::Core::ALL.iter().any(|core| core.battery_outside_state()
        && library == core_library(*core)) {
        digest.update(b"battery-beside-state-v1");
    }
    let mut hash = [0; 32];
    hash.copy_from_slice(digest.finish().as_ref());
    hash
}

impl LinkConfig {
    fn fingerprint(&self) -> io::Result<LabGreeting> {
        let code = game_code(&self.game).ok_or_else(||
            io::Error::new(io::ErrorKind::InvalidInput, "Invalid Multiplayer GBA header code"))?;
        if self.backend == Backend::MgbaSlotCable && self.mode != LinkKind::Cable {
            return Err(io::Error::new(io::ErrorKind::InvalidInput,
                "mGBA Slot Link supports Cable only"));
        }
        let game: [u8; 4] = code.as_bytes().try_into()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "Invalid game code"))?;
        // mGBA plays a BIOS file only at its exact 16 KiB size, its own
        // built-in BIOS otherwise: announce what it will really run.
        let bios_sha256 = if self.bios_file.metadata().is_ok_and(|m|
            m.is_file() && m.len() == crate::link::net::GBA_BIOS_SIZE as u64) {
            sha256_file(&self.bios_file, 1024 * 1024).map_err(|e|
                io::Error::new(e.kind(), format!("read selected GBA BIOS fingerprint: {e}")))?
        } else { [0u8; 32] };
        // A home console's BIOS and settings: a missing file counts as
        // missing on both sides alike.
        let bios_sha256 = if self.backend == Backend::HomeNetplay
            && (!self.home_bios.is_empty() || !self.home_options.is_empty()) {
            let mut digest = Context::new(&SHA256);
            digest.update(b"slot-home-console-v1");
            for file in &self.home_bios {
                let name = file.file_name().map_or(&[][..], |n| n.as_encoded_bytes());
                digest.update(&(name.len() as u64).to_be_bytes());
                digest.update(name);
                match file.is_file() {
                    true => digest.update(&sha256_file(file, 256 * 1024 * 1024).map_err(|e|
                        io::Error::new(e.kind(), format!("read BIOS fingerprint: {e}")))?),
                    false => digest.update(&[0u8; 32]),
                }
            }
            digest.update(self.home_options.as_bytes());
            let mut hash = [0u8; 32];
            hash.copy_from_slice(digest.finish().as_ref());
            hash
        } else { bios_sha256 };
        // Refuse a missing/empty/unreasonably sized native core. Its ELF
        // digest is deliberately NOT compared across CPU architectures.
        // The pinned source + Slot patches supply a portable identity.
        let metadata = std::fs::metadata(&self.core_file).map_err(|e|
            io::Error::new(e.kind(), format!("inspect native Link core file: {e}")))?;
        if !metadata.is_file() || metadata.len() == 0 || metadata.len() > 64 * 1024 * 1024 {
            return Err(io::Error::new(io::ErrorKind::InvalidData,
                "Invalid Multiplayer native core file"));
        }
        Ok(LabGreeting {
            game,
            backend: match self.backend {
                Backend::MgbaSlotCable => 1, Backend::GpspNetpacket => 2,
                Backend::GambatteGameLink => 3, Backend::HomeNetplay => 4,
            },
            mode: match self.mode {
                LinkKind::Cable => 1, LinkKind::Wireless => 2,
            },
            // A home console's ZIP by its files, as its Link code is: two
            // handhelds' cached copies of one set may be packed differently.
            rom_sha256: match self.backend {
                Backend::HomeNetplay => crate::link::rom::home_zip_sha256(&self.rom)
                    .ok().flatten().map_or_else(|| sha256_file(&self.rom, 256 * 1024 * 1024), Ok),
                _ => sha256_file(&self.rom, 256 * 1024 * 1024),
            }.map_err(|e|
                io::Error::new(e.kind(), format!("read active ROM fingerprint: {e}")))?,
            core_sha256: if self.backend == Backend::HomeNetplay {
                home_core_recipe(&self.core_file.file_name()
                    .map(|name| name.to_string_lossy().into_owned()).unwrap_or_default())
            } else { portable_core_recipe(self.backend) },
            bios_sha256,
        })
    }
}

/// How long an Internet host keeps its room open for the friend to type the
/// code. Far longer than on Wi-Fi: the code travels by message first.
const INTERNET_BOUND: Duration = Duration::from_secs(10 * 60);

fn connect(role: Role, network: &Network, config: &LinkConfig,
           cancel: &Cancel, ui: &Sender<Progress>, approval: &Receiver<PeerPermission>)
    -> io::Result<(TcpLink, Option<PathBuf>, PeerBios)> {
    let local = match network {
        Network::Local(local) => *local,
        Network::Internet { relay, code } => {
            let fingerprint = config.fingerprint().map_err(|e|
                io::Error::new(e.kind(), format!("prepare Link ROM/core/BIOS fingerprint: {e}")))?;
            let cancelled = || cancel.is_cancelled();
            let link = match role {
                Role::Host => {
                    let stream = crate::link::relay::host(relay, INTERNET_BOUND, &cancelled,
                        &mut |code| { let _ = ui.send(Progress::RoomCode(code.to_owned())); })?;
                    TcpLink::host_lab_on(stream, &fingerprint, crate::link::net::RELAYED_GREET_WAIT)?
                }
                Role::Join => {
                    let code = code.as_deref().ok_or_else(|| io::Error::new(
                        io::ErrorKind::InvalidInput, "a room code is needed to join"))?;
                    let stream = crate::link::relay::join(relay, code, &cancelled)?;
                    TcpLink::join_lab_on(stream, &fingerprint, crate::link::net::RELAYED_GREET_WAIT)?
                }
            };
            return finish_setup(link, role, &fingerprint, config, cancel, ui, approval);
        }
    };
    if local.is_unspecified() || local.is_loopback() || local.is_multicast()
        || local.is_link_local() || local.is_broadcast() {
        return Err(io::Error::new(io::ErrorKind::AddrNotAvailable,
            "no usable Wi-Fi IPv4 address"));
    }
    let fingerprint = config.fingerprint().map_err(|e|
        io::Error::new(e.kind(), format!("prepare Link ROM/core/BIOS fingerprint: {e}")))?;
    // The code the other console must find, for the log of both.
    report_setup(&format!("KMLB4 Wi-Fi {role:?}: game code {}",
        crate::link::compat::discovery_key(&config.game)));
    let link = match role {
        Role::Host => {
            // Validate multicast and join the correct interface before announcing.
            let wire = Multicast::open(local)?;
            let info = HostInfo {
                instance: link_lan::instance_name(),
                addr: local, port: PORT, game: crate::link::compat::discovery_key(&config.game).to_owned(),
            };
            let mut advert: Option<Advertiser> = None;
            // Bind TCP before publishing mDNS, so discovery never races the listener.
            // New Lab v2 handshake is isolated from legacy SLOT/1 on Beta5.
            let result = TcpLink::host_lab_greeted_until(
                &local.to_string(), PORT, BOUND, cancel, &fingerprint,
                || advert = Some(Advertiser::start_with(Box::new(wire), info)),
            );
            drop(advert); // Publish DNS-SD goodbye on both success and failure.
            result
        }
        Role::Join => {
            let mut wire = Multicast::open(local)?;
            link_lan::find(&mut wire, crate::link::compat::discovery_key(&config.game), cancel, BOUND, |addr| {
                TcpLink::join_lab_greeted(addr.into(), &fingerprint)
            })
        }
    }?;
    finish_setup(link, role, &fingerprint, config, cancel, ui, approval)
}

/// Everything after the greeting is the same on Wi-Fi and over the Internet.
fn finish_setup(mut link: TcpLink, role: Role, fingerprint: &LabGreeting,
                config: &LinkConfig, cancel: &Cancel, ui: &Sender<Progress>,
                approval: &Receiver<PeerPermission>)
    -> io::Result<(TcpLink, Option<PathBuf>, PeerBios)> {
    let fingerprint = fingerprint.clone();
    let peer_path = stage_mgba_peer(&mut link, &fingerprint, config,
        role == Role::Host, cancel, ui, approval)?;
    let peer_bios = if config.backend == Backend::MgbaSlotCable {
        let cache = config.rom.parent().ok_or_else(|| io::Error::new(
            io::ErrorKind::InvalidInput, "Own ROM has no private cache folder"))?
            .join("link-peer-cache");
        link.exchange_mgba_peer_bios(&fingerprint, &config.bios_file, &cache, cancel)?
    } else { PeerBios::Same };
    Ok((link, peer_path, peer_bios))
}

/// A new KMLB/4 session cannot become READY until the remote cartridge
/// has been fully exchanged, SHA-verified and published inside the private
/// app cache. The GL thread never hashes, copies or downloads ROM data.
fn stage_mgba_peer(link: &mut TcpLink, local: &LabGreeting,
                   config: &LinkConfig, is_host: bool, cancel: &Cancel,
                   ui: &Sender<Progress>, approval: &Receiver<PeerPermission>)
    -> io::Result<Option<PathBuf>> {
    if config.backend == Backend::MgbaSlotCable &&
        link.peer_identity().is_some_and(|peer| peer.game != local.game) {
        // A14: cryptographic proof BEFORE consent; neither ROM is sent at
        // this stage. Trusted keys are installation-specific, not LAN IPs.
        let identity = trusted_link::authenticate_peer(link, &config.trusted_dir,
            local, is_host, cancel)?;
        let trusted = trusted_link::is_trusted(&config.trusted_dir, &identity.public_key)?;
        let mut remember = false;
        if !trusted {
            ui.send(Progress::PeerRomConsent(identity.label)).map_err(|_|
                io::Error::new(io::ErrorKind::Interrupted,
                    "UI no longer accepts peer ROM consent"))?;
            let deadline = std::time::Instant::now() + Duration::from_secs(60);
            loop {
                if cancel.is_cancelled() || std::time::Instant::now() >= deadline {
                    return Err(io::Error::new(io::ErrorKind::Interrupted,
                        "Peer ROM consent timed out or was cancelled"));
                }
                match approval.recv_timeout(Duration::from_millis(200)) {
                    Ok(PeerPermission::AllowOnce) => break,
                    Ok(PeerPermission::Remember) => { remember = true; break; },
                    Ok(PeerPermission::Reject) |
                    Err(mpsc::RecvTimeoutError::Disconnected) =>
                        return Err(io::Error::new(io::ErrorKind::Interrupted,
                            "Local ROM exchange was not authorized")),
                    Err(mpsc::RecvTimeoutError::Timeout) => (),
                }
            }
        }
        let transferred = link.exchange_mgba_peer_rom(local, &config.rom, cancel)?;
        // Never persist trust merely for opening a socket or clicking a
        // button. The signed peer MUST complete the verified ROM exchange.
        if remember {
            trusted_link::remember_peer(&config.trusted_dir, &identity.public_key)?;
        }
        return Ok(transferred);
    }
    match config.backend {
        Backend::MgbaSlotCable => link.exchange_mgba_peer_rom(local, &config.rom, cancel),
        Backend::GpspNetpacket | Backend::GambatteGameLink | Backend::HomeNetplay => Ok(None),
    }
}

#[cfg(test)]
mod cross_abi_fingerprint_tests {
    use super::*;

    #[test]
    fn mac_x86_and_konkr_arm64_match_source_recipe_but_not_unrelated_cores() {
        let root = std::env::temp_dir().join(format!(
            "slot-a6-portable-link-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&root).unwrap();
        let rom = root.join("game.gba");
        let bios = root.join("gba_bios.bin");
        let mac = root.join("mac-x86_64.so");
        let konkr = root.join("konkr-arm64.so");
        std::fs::write(&rom, b"exact same cartridge").unwrap();
        std::fs::write(&bios, vec![0x5A; crate::link::net::GBA_BIOS_SIZE]).unwrap();
        std::fs::write(&mac, b"ELF-for-x86_64").unwrap();
        std::fs::write(&konkr, b"ELF-for-arm64-different-bytes").unwrap();
        let left = LinkConfig {
            game: "BPRE".into(), rom: rom.clone(), core_file: mac,
            bios_file: bios.clone(), backend: Backend::MgbaSlotCable,
            mode: LinkKind::Cable,
            trusted_dir: root.join("trusted-devices"),
            home_bios: Vec::new(), home_options: String::new(),
        };
        let mut right = left.clone();
        right.core_file = konkr;
        let host = left.fingerprint().unwrap();
        let join = right.fingerprint().unwrap();
        assert_eq!(host, join, "different Android ABIs must negotiate one pinned core source");
        assert_ne!(portable_core_recipe(Backend::MgbaSlotCable),
            portable_core_recipe(Backend::GpspNetpacket));
        right.backend = Backend::GpspNetpacket;
        assert_ne!(host, right.fingerprint().unwrap());
        right.backend = Backend::MgbaSlotCable;
        right.mode = LinkKind::Wireless;
        assert!(right.fingerprint().is_err(), "mGBA cannot advertise unsupported RFU");
        right.mode = LinkKind::Cable;
        std::fs::write(&rom, b"modified or hacked ROM").unwrap();
        assert_ne!(host.rom_sha256, left.fingerprint().unwrap().rom_sha256);
        std::fs::write(&rom, b"exact same cartridge").unwrap();
        std::fs::write(&bios, vec![0xA5; crate::link::net::GBA_BIOS_SIZE]).unwrap();
        assert_ne!(host.bios_sha256, left.fingerprint().unwrap().bios_sha256);
        // mGBA ignores a BIOS file of any other size: it plays its built-in
        // BIOS, and the greeting says so.
        std::fs::write(&bios, b"not a BIOS").unwrap();
        assert_eq!(left.fingerprint().unwrap().bios_sha256, [0; 32]);
        std::fs::remove_dir_all(root).unwrap();
    }
}

/// Status is polled by the GL engine; the worker never accesses libretro,
/// RetroAchievements, GL, Android UI or save files.
pub struct LinkStarter {
    events: Receiver<Progress>,
    consent: Sender<PeerPermission>,
    cancel: Cancel,
    // Report unexpected worker exit exactly once, rather than spinner forever.
    done: bool,
}

impl LinkStarter {
    pub fn spawn(role: Role, local: Ipv4Addr, config: LinkConfig) -> io::Result<Self> {
        Self::spawn_on(role, Network::Local(local), config)
    }

    pub fn spawn_on(role: Role, network: Network, config: LinkConfig) -> io::Result<Self> {
        if game_code(&config.game).is_none() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Invalid GBA Link code"));
        }
        let (tx, events) = mpsc::channel();
        let (consent, approval) = mpsc::channel();
        let cancel = Cancel::new();
        let worker_cancel = cancel.clone();
        thread::spawn(move || {
            let _ = tx.send(Progress::Looking);
            let result = connect(role, &network, &config, &worker_cancel, &tx, &approval);
            if let Err(ref error) = result { report_setup_error(error); }
            let report = match result {
                Ok((link, remote, bios)) if !worker_cancel.is_cancelled() =>
                    Progress::Ready(link, remote, bios),
                Ok(_) => Progress::Failed(Failure::Cancelled),
                Err(e) if e.kind() == io::ErrorKind::AddrNotAvailable =>
                    Progress::Failed(Failure::NoNetwork),
                Err(e) => Progress::Failed(match (crate::link::net::refused_by(&e), config.fingerprint()) {
                    (Some(host), Ok(own)) => Failure::Refused(difference(&own, &config.core_file, host)),
                    _ => classify(&e),
                }),
            };
            let _ = tx.send(report);
        });
        Ok(Self { events, consent, cancel, done: false })
    }

    pub fn poll(&mut self) -> Option<Progress> {
        if self.done { return None; }
        match self.events.try_recv() {
            Ok(event) => {
                self.done = matches!(&event, Progress::Ready(..) | Progress::Failed(_));
                Some(event)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.done = true;
                Some(Progress::Failed(Failure::PeerVanished))
            }
        }
    }

    pub fn approve_peer_rom(&self, decision: PeerPermission) {
        let _ = self.consent.send(decision);
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
        let _ = self.consent.send(PeerPermission::Reject);
    }
}

impl Drop for LinkStarter {
    fn drop(&mut self) { self.cancel(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dropped_network_worker_fails_once_instead_of_spinning_forever() {
        let (tx, events) = mpsc::channel::<Progress>();
        let (consent, _approval) = mpsc::channel();
        let mut starter = LinkStarter { events, consent, cancel: Cancel::new(), done: false };
        assert!(starter.poll().is_none(), "an idle worker may still connect");
        drop(tx);
        assert!(matches!(starter.poll(), Some(Progress::Failed(Failure::PeerVanished))));
        assert!(starter.poll().is_none(), "terminal failure must occur once");
    }

    #[test]
    fn completed_network_worker_cannot_trigger_duplicate_errors() {
        let (tx, events) = mpsc::channel::<Progress>();
        assert!(tx.send(Progress::Looking).is_ok());
        assert!(tx.send(Progress::Failed(Failure::Cancelled)).is_ok());
        drop(tx);
        let (consent, _approval) = mpsc::channel();
        let mut starter = LinkStarter { events, consent, cancel: Cancel::new(), done: false };
        assert!(matches!(starter.poll(), Some(Progress::Looking)));
        assert!(matches!(starter.poll(), Some(Progress::Failed(Failure::Cancelled))));
        assert!(starter.poll().is_none(),
            "worker channel closing after a terminal status is not another failure");
    }

    #[test]
    fn accepts_only_exact_rom_header_codes() {
        assert_eq!(game_code("BPRE"), Some("BPRE".into()));
        assert_eq!(game_code("AMAE"), Some("AMAE".into()));
        for bad in ["", "GAME BOY", "bpre", "BP RE", "A", "ABCD!", "😀"] {
            assert!(game_code(bad).is_none(), "{bad}");
        }
    }

    fn test_config(code: &str) -> LinkConfig {
        LinkConfig { game: code.into(), rom: PathBuf::from("unused.gba"),
            core_file: PathBuf::from("unused.so"),
            bios_file: PathBuf::from("unused.bin"), backend: Backend::MgbaSlotCable,
            mode: LinkKind::Cable, trusted_dir: PathBuf::from("unused-trust"),
            home_bios: Vec::new(), home_options: String::new() }
    }

    #[test]
    fn neo_geo_bios_and_settings_must_match_as_the_game_does() {
        // 3.2.2: two devices on the same set but another neogeo.zip, or
        // AES against MVS, would run two different consoles.
        let root = std::env::temp_dir().join(format!("slot-home-bios-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let rom = root.join("mslug.zip");
        let core = root.join("libfbneo_libretro.so");
        let bios = root.join("neogeo.zip");
        std::fs::write(&rom, b"the same set").unwrap();
        std::fs::write(&core, b"ELF").unwrap();
        std::fs::write(&bios, b"one BIOS").unwrap();
        let config = LinkConfig { game: "2ABC".into(), rom, core_file: core,
            bios_file: PathBuf::new(), backend: Backend::HomeNetplay, mode: LinkKind::Cable,
            trusted_dir: root.join("trust"), home_bios: vec![bios.clone(), root.join("aes.zip")],
            home_options: "fbneo-neogeo-mode=AES_EUR".into() };
        let first = config.fingerprint().unwrap();
        assert_eq!(first.bios_sha256, config.fingerprint().unwrap().bios_sha256);
        assert_ne!(first.bios_sha256, [0; 32]);
        let mut mvs = config.clone();
        mvs.home_options = "fbneo-neogeo-mode=MVS_EUR".into();
        assert_ne!(first.bios_sha256, mvs.fingerprint().unwrap().bios_sha256);
        std::fs::write(&bios, b"another BIOS").unwrap();
        assert_ne!(first.bios_sha256, config.fingerprint().unwrap().bios_sha256);
        std::fs::write(root.join("aes.zip"), b"an AES BIOS").unwrap();
        std::fs::write(&bios, b"one BIOS").unwrap();
        assert_ne!(first.bios_sha256, config.fingerprint().unwrap().bios_sha256);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A host and a Join that differ, over a real socket: what Join says.
    fn refusal(host: &LinkConfig, join: &LinkConfig) -> Difference {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let (host, own) = (host.fingerprint().unwrap(), join.fingerprint().unwrap());
        let waiting = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            assert!(TcpLink::host_lab_on(stream, &host, Duration::from_secs(5)).is_err());
        });
        let error = TcpLink::join_lab_greeted(addr, &own).err().expect("refused");
        waiting.join().unwrap();
        difference(&own, &join.core_file, crate::link::net::refused_by(&error).expect("said why"))
    }

    #[test]
    fn join_is_told_what_the_host_has() {
        use slot_store::Core;
        let dir = std::env::temp_dir().join(format!("slot-refused-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let core = |core: Core| file(&core_library(core), b"core");
        let game = LinkConfig {
            game: "BPRE".into(), rom: file("a.gba", b"rom"), core_file: core(Core::Gpsp),
            bios_file: PathBuf::new(), backend: Backend::GpspNetpacket, mode: LinkKind::Cable,
            trusted_dir: PathBuf::new(), home_bios: Vec::new(), home_options: String::new(),
        };
        let mgba = LinkConfig { core_file: core(Core::Mgba), backend: Backend::MgbaSlotCable, ..game.clone() };
        assert_eq!(refusal(&mgba, &game), Difference::Core(Core::Mgba));
        assert_eq!(refusal(&game, &mgba), Difference::Core(Core::Gpsp));
        let wireless = LinkConfig { mode: LinkKind::Wireless, ..game.clone() };
        assert_eq!(refusal(&wireless, &game), Difference::Adapter(LinkKind::Wireless));
        let other = LinkConfig { rom: file("b.gba", b"another dump"), ..game.clone() };
        assert_eq!(refusal(&other, &game), Difference::File);
        // Two home cores share a backend: known by their recipe.
        let nes = LinkConfig { game: "2ABC".into(), core_file: core(Core::Fceumm),
            backend: Backend::HomeNetplay, ..game.clone() };
        let nestopia = LinkConfig { core_file: core(Core::Nestopia), ..nes.clone() };
        assert_eq!(refusal(&nestopia, &nes), Difference::Core(Core::Nestopia));
        let six = LinkConfig { home_options: "pce six=true".into(), ..nes.clone() };
        assert_eq!(refusal(&six, &nes), Difference::Settings);
        // The same core of another slot.: nothing to choose, only to update.
        let own = nes.fingerprint().unwrap();
        let host = LabGreeting { core_sha256: [7; 32], ..own.clone() };
        assert_eq!(difference(&own, &nes.core_file, &host), Difference::Version);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn connection_never_uses_loopback_or_unspecified_wifi() {
        for local in [Ipv4Addr::LOCALHOST, Ipv4Addr::UNSPECIFIED,
                      Ipv4Addr::new(224,0,0,251), Ipv4Addr::BROADCAST] {
            let (tx, _events) = mpsc::channel();
            let (_consent, approval) = mpsc::channel();
            let err = connect(Role::Host, &Network::Local(local), &test_config("BPRE"),
                &Cancel::new(), &tx, &approval).err().unwrap();
            assert_eq!(err.kind(), io::ErrorKind::AddrNotAvailable);
        }
    }
}
