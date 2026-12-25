//! Per-frame emulation side of the original Slot link protocol.
//! The socket worker owns blocking I/O. This adapter only polls packets on
//! GLSurfaceView's GL thread, where libretro, RA evaluation and graphics live.
//! Inspired by Slot emu.rs BeginCable/BeginLink paths (GPL-3.0-or-later).

use slot_retro::{ButtonMask, Link, LinkChannel, RetroCore, NETPACKET_RELIABLE};
use std::time::{Duration, Instant};

use crate::link::cable::{self as cable, Cable};
use crate::link::kind::LinkKind;
use crate::link::balance::{self as link_balance, Balance};
use crate::link::lane::{self as link_lane, Lane};
use crate::link::sticks::{self as link_sticks, Sticks};
use crate::link::state as link_state;
use crate::link::battery;
use crate::link::resync::{self as link_sync, Sync};
use crate::link::multiplayer::Role;
use crate::link::rollback::Rollback;

const MAX_RECEIVE_PER_FRAME: usize = 256;
/// Internet links send a round-trip PING every this many frames.
const PING_EVERY_FRAMES: u64 = 30;
// Mupen64Plus-Next's state is 16.8 MB (its 8 MB of RAM and more).
const MAX_INITIAL_STATE: usize = 20 * 1024 * 1024;
const MAX_FUTURE_FRAMES: u64 = 256;
// Original Slot cable::state_packets emits at most 60,000 state bytes per
// TCP frame (plus one kind byte). Reject larger or malformed packets before
// they reach Cable::accept, which tolerates duplicate *old input frames*.
const MAX_STATE_CHUNK_PACKET: usize = 60_001;

/// The last states compared (diagnostic build only).
static DIAG: std::sync::Mutex<Vec<(u64, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());

fn report(detail: &str) {
    #[cfg(target_os = "android")]
    crate::game::log_launch_timing(detail);
    #[cfg(not(target_os = "android"))]
    eprintln!("Slot: {detail}");
}

fn valid_cable_packet_shape(packet: &[u8]) -> bool {
    match packet.first() {
        Some(0) => cable::decode(packet).is_some(),
        Some(1 | 2) => (2..=MAX_STATE_CHUNK_PACKET).contains(&packet.len()),
        Some(3) => packet.len() == 1,
        Some(&link_lane::KIND_LANE) => packet.len() == link_lane::LANE_PACKET_LEN,
        Some(&link_balance::KIND_BALANCE) => packet.len() == link_balance::BALANCE_PACKET_LEN,
        Some(&link_sticks::KIND_STICKS) => packet.len() == link_sticks::STICKS_PACKET_LEN,
        _ => false,
    }
}


const INITIAL_STATE_TIMEOUT: Duration = Duration::from_secs(12);
/// The first state crosses the Internet on someone's home upload speed.
const INTERNET_INITIAL_STATE_TIMEOUT: Duration = Duration::from_secs(60);

/// Set by the runtime just before an Internet (relayed) link begins and
/// cleared for a Wi-Fi one. Only one link exists at a time; the flag picks
/// the Internet input-delay ceiling and first-state allowance.
static INTERNET_PROFILE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn set_internet_profile(internet: bool) {
    INTERNET_PROFILE.store(internet, std::sync::atomic::Ordering::Release);
}

fn internet_profile() -> bool {
    INTERNET_PROFILE.load(std::sync::atomic::Ordering::Acquire)
}

// A delayed Mac AVD can miss 60 GL callbacks in ~1 second while TCP is still
// healthy. Use wall-clock time, NOT callback count; never invent peer input.
const CABLE_INPUT_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LinkError {
    Disconnected,
    PeerEnded,
    BiosMismatch,
    InvalidState,
    Timeout,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Frame {
    Advanced,
    Waiting,
    Failed(LinkError),
}

/// Diagnostic-only link pacing counters. No gameplay timing or packet
/// scheduling is changed by these measurements. Log every five seconds so
/// AudioTrack underruns can be correlated with network and core bottlenecks.
struct LinkPacing {
    started: Instant,
    attempts: u64,
    advanced: u64,
    paused: u64,
    seeding: u64,
    waiting_input: u64,
    long_calls_16ms: u64,
    long_calls_33ms: u64,
    max_call_us: u64,
    core_total_us: u64,
    core_max_us: u64,
    core_calls: u64,
    packets: u64,
    stall_started: Option<Instant>,
    stall_events: u64,
    max_stall_ms: u64,
    delay_min: Option<u64>,
    delay_max: u64,
    delay_changes: u64,
    last_delay: Option<u64>,
}
impl LinkPacing {
    fn new() -> Self {
        Self { started: Instant::now(), attempts: 0, advanced: 0,
            paused: 0, seeding: 0, waiting_input: 0,
            long_calls_16ms: 0, long_calls_33ms: 0, max_call_us: 0,
            core_total_us: 0, core_max_us: 0, core_calls: 0, packets: 0,
            stall_started: None, stall_events: 0, max_stall_ms: 0,
            delay_min: None, delay_max: 0, delay_changes: 0, last_delay: None }
    }
}

pub struct LinkPlay {
    wire: Box<dyn LinkChannel>,
    cable: Option<Cable>,
    mode: LinkKind,
    net: Link,
    error: Option<LinkError>,
    local_paused: bool,
    state_bytes: usize,
    // Exactly ONE initial state transfer is legal for each TCP Link role.
    // Later state packets could overwrite a running peer or grow unbounded
    // if repeated KIND_STATE_END resets the per-transfer byte counter.
    state_final_received: bool,
    // On linked mGBA, Host must import Join's own battery-backed GBA
    // before sending the authoritative paired state. Never seed a guest
    // with Host's blank peer cartridge.
    awaiting_join_seed: bool,
    started: Instant,
    pacing: LinkPacing,
    // Track an actual contiguous missing-input interval. Unlike the five-
    // second diagnostic window this survives reporting boundaries.
    waiting_for_input_since: Option<Instant>,
    last_poll_at: Instant,
    // The current Cable frame had to wait for the peer's input. Adaptive
    // delay reacts to these waits; pauses and local GL gaps never count.
    // Cable starts at upstream's 3-frame delay, then adapts (cable.rs).
    // Wireless passes bytes through the core's registered netpacket ABI.
    stalled_for_input: bool,
    // A GBA state carries its BIOS checksum; other consoles' states don't,
    // and in an mGBA Cable pair with two different BIOS each GBA carries
    // its own player's.
    bios_checked: bool,
    // mGBA pair and home consoles: desync check every two seconds, resync
    // from Host's state.
    sync: Option<Sync>,
    /// Host gave up checking: three resyncs in a row (a core whose state
    /// holds bytes that differ while the game is the same). The other's
    /// hashes are then let go.
    sync_off: bool,
    /// The frame of the last resync and how many came close together.
    last_resync: Option<u64>,
    close_resyncs: u32,
    initial_state_timeout: Duration,
    /// Internet: measure the round trip (PING/PONG) to set the input delay.
    internet: bool,
    next_ping_frame: u64,
    /// Home consoles, when chosen: frames run ahead with a guessed input.
    rollback: Option<Rollback>,
    /// An mGBA pair: two consoles' states joined in one (SLK1).
    pair: bool,
    /// Home consoles: inputs also over UDP, repeated (link_lane.rs).
    lane: Option<Lane>,
    lane_inputs: Vec<(u64, u16)>,
    /// Home consoles: the console ahead waits a frame (link_balance.rs).
    balance: Option<Balance>,
    /// A frame just waited by `balance`: the runtime drops its time.
    balance_waited: bool,
    /// The N64: both players' sticks beside their buttons (link/sticks.rs).
    sticks: Option<Sticks>,
    /// States travel with the battery the core leaves out (battery.rs).
    battery: bool,
}

impl LinkPlay {
    /// Home consoles: rollback instead of waiting at every frame. Not for
    /// an mGBA pair, whose two consoles' states are joined.
    pub fn with_rollback(mut self, on: bool) -> Self {
        if on && !self.pair {
            if let Some(cable) = self.cable.as_mut() {
                cable.use_rollback();
                self.rollback = Some(Rollback::new(cable, self.battery));
                report("Link rollback: on, the other player's input is guessed and corrected");
            }
        }
        self
    }

    #[cfg(test)]
    pub fn rollback_on(&self) -> bool { self.rollback.is_some() }

    /// Home consoles and an mGBA pair: both kept at the same frame at the
    /// same moment (link_balance.rs).
    pub fn with_balance(mut self) -> Self {
        if let Some(cable) = self.cable.as_ref() { self.balance = Some(Balance::new(cable.frame())); }
        self
    }

    /// True once after a frame waited to fall back in step with the other
    /// console: that frame's time is given up, not caught up.
    pub fn take_balance_wait(&mut self) -> bool {
        std::mem::take(&mut self.balance_waited)
    }

    /// Home consoles: open the fast lane (UDP) next to the TCP link and tell
    /// the other console its port. Without a socket address, or when the
    /// lane cannot open, TCP carries everything as before.
    pub fn with_fast_lane(mut self) -> Self {
        if self.pair || self.cable.is_none() { return self; }
        let Some(peer) = self.wire.peer_addr() else { return self };
        let host = self.cable.as_ref().is_some_and(|cable| cable.player() == 0);
        match Lane::open(host, peer, self.internet) {
            Ok((lane, packet)) => {
                self.wire.send(NETPACKET_RELIABLE, &packet);
                self.lane = Some(lane);
            }
            Err(error) => report(&format!("Link fast lane: not opened ({error}); TCP only")),
        }
        self
    }

    /// For a console whose state has no GBA BIOS checksum to compare, or an
    /// mGBA Cable pair whose two GBAs each keep their own player's BIOS.
    pub fn without_bios_check(mut self) -> Self {
        self.bios_checked = false;
        self
    }

    /// Only home-console LAN sessions use the faster delay recovery.
    /// No new packets or protocol version, and no GBA/Internet policy change.
    pub fn with_home_lan_policy(mut self) -> Self {
        if !self.internet {
            if let Some(cable) = self.cable.as_mut() { cable.use_home_lan_policy(); }
        }
        self
    }

    /// Host sends the authoritative core state before receiving frame inputs.
    /// The guest restores this state before running any linked frame.
    pub fn begin(
        core: &mut dyn RetroCore,
        role: Role,
        mode: LinkKind,
        wire: Box<dyn LinkChannel>,
    ) -> Result<Self, String> {
        Self::begin_with(core, role, mode, wire, false)
    }

    /// [begin], the battery beside the states for a core that leaves it out
    /// of them (slot_store::Core::battery_outside_state).
    pub fn begin_with(
        core: &mut dyn RetroCore,
        role: Role,
        mode: LinkKind,
        mut wire: Box<dyn LinkChannel>,
        battery: bool,
    ) -> Result<Self, String> {
        let net = core.net();
        net.clear();
        net.set_active(false);
        // Original Slot's Cable fallback models two joypads in a single
        // libretro core. gpSP actually emulates a SECOND GBA through its
        // netpacket interface and needs its serial mode to exchange data;
        // its Cable and Wireless paths must BOTH use netpacket, not lockstep.
        // Keep the original Cable simulation only for upstream mock tests;
        // GameSession rejects any unsupported real core before reaching here.
        let mut awaiting_join_seed = false;
        let mut pair = false;
        let mut sync = None;
        let cable = match mode {
            LinkKind::Cable if !core.supports_netpacket() => {
                let player = if role == Role::Host { 0 } else { 1 };
                let mut c = Cable::new(player);
                if internet_profile() { c.allow_internet_delay(); }
                // Both devices start with their *own* cartridge progress.
                // mGBA's private SLK1 pair contains a blank remote GBA;
                // exchange Join's local half first, then Host combines
                // player 0 + player 1. Upstream single-state mocks retain
                // the old authoritative Host-only protocol.
                let state = battery::capture(core, battery).map_err(|e| e.to_string())?;
                if state.len() > MAX_INITIAL_STATE {
                    return Err("Link state exceeds the safe transport limit".into());
                }
                if link_state::is_pair(&state) {
                    pair = true;
                    sync = Some(Sync::new(role == Role::Host));
                    if role == Role::Host {
                        if link_state::local(&state, 0).is_none() {
                            return Err("Invalid mGBA Host SLK1 state".into());
                        }
                        awaiting_join_seed = true;
                    } else {
                        let own = link_state::local(&state, 1)
                            .ok_or("Invalid mGBA Join SLK1 state")?;
                        if own.len() < 0x400 || own.len() > MAX_INITIAL_STATE / 2 {
                            return Err("Unsafe mGBA Join state size".into());
                        }
                        for packet in cable::state_packets(&own) {
                            wire.send(NETPACKET_RELIABLE, &packet);
                        }
                    }
                } else {
                    // Home consoles (3.2.3): the same desync check as an
                    // mGBA pair, over the whole state, as RetroArch's CRC.
                    sync = Some(Sync::new(role == Role::Host));
                }
                if !link_state::is_pair(&state) && role == Role::Host {
                    // Host starts from a load of what it sends, as Join does:
                    // a load also resets what a state leaves out, such as
                    // Genesis Plus GX's pads, on both consoles alike.
                    battery::restore(core, &state, battery).map_err(|e| e.to_string())?;
                    for packet in cable::state_packets(&battery::packed(&state, battery)) {
                        wire.send(NETPACKET_RELIABLE, &packet);
                    }
                }
                Some(c)
            }
            LinkKind::Cable | LinkKind::Wireless => {
                if !core.try_start_link(if role == Role::Host { 0 } else { 1 }) {
                    return Err("Emulation core refused the GBA Link peer in its current serial mode".into());
                }
                net.set_active(true);
                None
            }
        };
        Ok(Self {
            wire, cable, mode, net, error: None, local_paused: false, state_bytes: 0,
            state_final_received: false, awaiting_join_seed, started: Instant::now(),
            pacing: LinkPacing::new(),
            waiting_for_input_since: None,
            last_poll_at: Instant::now(),
            stalled_for_input: false,
            bios_checked: true,
            sync,
            sync_off: false,
            last_resync: None,
            close_resyncs: 0,
            initial_state_timeout: if internet_profile() {
                INTERNET_INITIAL_STATE_TIMEOUT
            } else { INITIAL_STATE_TIMEOUT },
            internet: internet_profile(),
            next_ping_frame: 0,
            rollback: None,
            pair,
            lane: None,
            lane_inputs: Vec::new(),
            balance: None,
            balance_waited: false,
            sticks: None,
            battery,
        })
    }

    #[cfg(test)]
    pub fn mode(&self) -> LinkKind { self.mode }

    /// The N64: sticks go with the buttons (lockstep only: no rollback, no
    /// UDP fast lane, which carries buttons alone).
    pub fn with_sticks(mut self) -> Self {
        self.sticks = Some(Sticks::default());
        self
    }

    /// This console's sticks for the frames it sends next (with_sticks).
    pub fn hold_sticks(&mut self, axes: [i16; 4]) {
        if let Some(sticks) = self.sticks.as_mut() { sticks.hold(axes); }
    }

    /// Cable lockstep: the input delay in frames, and the last round trip
    /// (Internet only), for the player to see.
    pub fn net_status(&self) -> Option<(u64, Option<f64>)> {
        self.cable.as_ref().map(|cable| (cable.delay(), cable.last_rtt_ms()))
    }

    /// The overlay does not advance libretro frames, so the UI must be able
    /// to observe a remote END or TCP loss without calling frame().
    pub fn fault(&self) -> Option<LinkError> {
        self.error.or_else(|| {
            if self.wire.peer_ended() {
                Some(LinkError::PeerEnded)
            } else if self.wire.is_closed() {
                Some(LinkError::Disconnected)
            } else {
                None
            }
        })
    }

    /// Pause changes are transport controls, never gpSP RFU payloads or
    /// mGBA Cable input frames. Only send when the state actually changes.
    pub fn set_local_paused(&mut self, paused: bool) {
        if self.local_paused != paused {
            // A menu interaction is intentional, not a peer-input timeout.
            self.waiting_for_input_since = None;
            self.local_paused = paused;
            self.wire.set_paused(paused);
        }
    }


    /// A pending packet must never block a GPU frame. The emulation is held
    /// at the exact same frame until both input masks are available.
    pub fn frame(&mut self, core: &mut dyn RetroCore, buttons: ButtonMask) -> Frame {
        let started = Instant::now();
        let gap = started.saturating_duration_since(self.last_poll_at);
        self.last_poll_at = started;
        if gap > Duration::from_millis(500) && self.waiting_for_input_since.is_some() {
            // The Android GL thread itself did not run during this interval
            // (backgrounding, Mac AVD suspension or device scheduling).
            // Don't count local inactivity as proof that the peer vanished;
            // TCP reader/writer still report real EOF/broken pipes directly.
            self.waiting_for_input_since = None;
            self.stalled_for_input = false;
            let detail = format!("Link local GL scheduling gap: {gap:?}; suspended input deadline reset");
            #[cfg(target_os = "android")]
            crate::game::log_launch_timing(&detail);
            #[cfg(not(target_os = "android"))]
            eprintln!("Slot: {detail}");
        }
        let paused = self.local_paused || self.wire.peer_paused();
        let startup = self.awaiting_join_seed || self.cable.as_ref()
            .is_some_and(|cable| !cable.armed());
        let result = self.advance_core_frame(core, buttons);
        let micros = started.elapsed().as_micros().min(u64::MAX as u128) as u64;
        let pacing = &mut self.pacing;
        if let Some(delay) = self.cable.as_ref().map(Cable::delay) {
            pacing.delay_min = Some(pacing.delay_min.map_or(delay, |old| old.min(delay)));
            pacing.delay_max = pacing.delay_max.max(delay);
            if pacing.last_delay.replace(delay).is_some_and(|old| old != delay) {
                pacing.delay_changes += 1;
            }
        }
        pacing.attempts += 1;
        pacing.max_call_us = pacing.max_call_us.max(micros);
        if micros > 16_667 { pacing.long_calls_16ms += 1; }
        if micros > 33_333 { pacing.long_calls_33ms += 1; }
        match result {
            Frame::Advanced => {
                pacing.advanced += 1;
                if let Some(since) = pacing.stall_started.take() {
                    pacing.stall_events += 1;
                    pacing.max_stall_ms = pacing.max_stall_ms.max(
                        since.elapsed().as_millis().min(u64::MAX as u128) as u64);
                }
            }
            Frame::Waiting => {
                if paused { pacing.paused += 1; }
                else if startup { pacing.seeding += 1; }
                else { pacing.waiting_input += 1; }
                pacing.stall_started.get_or_insert_with(Instant::now);
            }
            Frame::Failed(_) => { pacing.stall_started = None; }
        }
        if pacing.started.elapsed() >= Duration::from_secs(5) {
            let seconds = pacing.started.elapsed().as_secs_f64();
            let avg_core_us = if pacing.core_calls == 0 { 0 }
                else { pacing.core_total_us / pacing.core_calls };
            let report = format!(
                "Link pacing: mode={:?} input_delay={} callbacks={} advanced={} effective_emu_fps={:.1} wait_peer={} wait_setup={} wait_paused={} stall_events={} max_stall_ms={} rx_pkts={} core_us_avg={} core_us_max={} link_call_us_max={} calls_over_16ms={} calls_over_33ms={} delay_min={} delay_max={} delay_changes={}",
                self.mode, self.cable.as_ref().map_or(0, Cable::delay),
                pacing.attempts, pacing.advanced,
                pacing.advanced as f64 / seconds,
                pacing.waiting_input, pacing.seeding, pacing.paused,
                pacing.stall_events, pacing.max_stall_ms, pacing.packets,
                avg_core_us, pacing.core_max_us, pacing.max_call_us,
                pacing.long_calls_16ms, pacing.long_calls_33ms,
                pacing.delay_min.unwrap_or(0), pacing.delay_max, pacing.delay_changes);
            let report = match self.lane.as_mut() {
                Some(lane) => {
                    let line = format!("{report} lane={:?} lane_datagrams={} lane_first={}",
                        lane.route(), lane.datagrams, lane.first);
                    lane.datagrams = 0;
                    lane.first = 0;
                    line
                }
                None => report,
            };
            let report = match self.balance.as_mut() {
                Some(balance) => {
                    let line = format!("{report} balance_waits={}", balance.waits);
                    balance.waits = 0;
                    line
                }
                None => report,
            };
            let report = match self.rollback.as_mut().map(Rollback::take_counts) {
                Some((rollbacks, replayed, ahead_max)) => format!(
                    "{report} rollbacks={rollbacks} replayed={replayed} ahead_max={ahead_max}"),
                None => report,
            };
            #[cfg(target_os = "android")]
            crate::game::log_launch_timing(&report);
            #[cfg(not(target_os = "android"))]
            eprintln!("Slot: {report}");
            *pacing = LinkPacing::new();
        }
        result
    }

    fn advance_core_frame(&mut self, core: &mut dyn RetroCore, buttons: ButtonMask) -> Frame {
        if let Some(error) = self.error { return Frame::Failed(error); }
        if self.wire.peer_ended() { return self.fail(LinkError::PeerEnded); }
        if self.wire.is_closed() { return self.fail(LinkError::Disconnected); }
        // The network reader updates peer_paused even if this core has not
        // advanced a frame for an arbitrarily long pause-menu interaction.
        // Do not pump RFU or sample Cable input until BOTH peers resume.
        if self.local_paused || self.wire.peer_paused() {
            self.waiting_for_input_since = None;
            self.stalled_for_input = false;
            return Frame::Waiting;
        }

        for _ in 0..MAX_RECEIVE_PER_FRAME {
            let Some(packet) = self.wire.try_recv() else { break };
            self.pacing.packets += 1;
            if let Some(cable) = self.cable.as_mut() {
                if cable::is_ping_packet(&packet) {
                    // Internet round-trip probe: answer a PING at once; a
                    // PONG is ours coming back.
                    if let Some(pong) = cable::pong_for(&packet) {
                        self.wire.send(NETPACKET_RELIABLE, &pong);
                    } else if let Some(stamp) = cable::pong_stamp(&packet) {
                        let now = self.started.elapsed().as_micros().min(u64::MAX as u128) as u64;
                        let rtt = Duration::from_micros(now.saturating_sub(stamp));
                        if let Some(target) = cable.note_rtt(rtt) {
                            report(&format!("Link Internet: round trip {} ms, input delay target {target} frames",
                                rtt.as_millis()));
                        }
                    }
                    continue;
                }
                if let Some((port, token)) = link_lane::read_lane_packet(&packet) {
                    if let Some(lane) = self.lane.as_mut() { lane.peer_said(port, token); }
                    continue;
                }
                if let Some((theirs, their_delay)) = link_balance::read_balance_packet(&packet) {
                    if let Some(balance) = self.balance.as_mut() { balance.heard(theirs, their_delay); }
                    continue;
                }
                if let Some((frame, axes)) = link_sticks::decode(&packet) {
                    if frame > cable.frame().saturating_add(MAX_FUTURE_FRAMES) {
                        return self.fail(LinkError::InvalidState);
                    }
                    if let Some(sticks) = self.sticks.as_mut() { sticks.heard(frame, axes); }
                    continue;
                }
                if link_sync::is_sync_packet(&packet) && self.sync_off {
                    continue;
                }
                if link_sync::is_sync_packet(&packet) {
                    let current = cable.frame();
                    let accepted = self.sync.as_mut()
                        .is_some_and(|sync| sync.accept(&packet, current));
                    if !accepted { return self.fail(LinkError::InvalidState); }
                    continue;
                }
                // A bad kind, empty chunk, trailing bytes on READY, or an
                // oversized state fragment is a protocol error, not a
                // packet to ignore while the emulators drift apart.
                if !valid_cable_packet_shape(&packet) {
                    return self.fail(LinkError::InvalidState);
                }
                if packet.first() == Some(&3) && self.awaiting_join_seed {
                    // Host cannot be READY until the guest's own GBA state
                    // has been incorporated into the initial SLK1 pair.
                    return self.fail(LinkError::InvalidState);
                }
                if matches!(packet.first(), Some(1 | 2)) {
                    // A second state stream, or any state packet after the
                    // first END, is not part of Cable lockstep. Reject even
                    // when the peer keeps the TCP connection alive.
                    if self.state_final_received ||
                        (cable.primed() && !self.awaiting_join_seed) {
                        return self.fail(LinkError::InvalidState);
                    }
                    self.state_bytes = self.state_bytes.saturating_add(packet.len().saturating_sub(1));
                    if self.state_bytes > MAX_INITIAL_STATE { return self.fail(LinkError::InvalidState); }
                }
                let completed = matches!(packet.first(), Some(2));
                if let Some((frame, _)) = cable::decode(&packet) {
                    if frame > cable.frame().saturating_add(MAX_FUTURE_FRAMES) {
                        return self.fail(LinkError::InvalidState);
                    }
                }
                cable.accept(&packet);
                if completed {
                    self.state_final_received = true;
                    self.state_bytes = 0;
                }
            } else {
                self.net.push_inbound(packet);
            }
        }
        if let (Some(cable), Some(lane)) = (self.cable.as_mut(), self.lane.as_mut()) {
            lane.tick();
            self.lane_inputs.clear();
            lane.receive(&mut self.lane_inputs);
            let limit = cable.frame().saturating_add(MAX_FUTURE_FRAMES);
            for &(frame, mask) in &self.lane_inputs {
                if frame <= limit && cable.armed() && cable.accept_remote(frame, ButtonMask(mask)) {
                    lane.first += 1;
                }
            }
        }
        if let Some(cable) = self.cable.as_mut() {
            if self.awaiting_join_seed {
                if let Some(join_state) = cable.take_state() {
                    self.state_bytes = 0;
                    let host_state = match core.serialize() {
                        Ok(state) => state,
                        Err(_) => return self.fail(LinkError::InvalidState),
                    };
                    if self.bios_checked && !link_state::same_bios(&host_state, &join_state) {
                        return self.fail(LinkError::BiosMismatch);
                    }
                    let combined = match link_state::combine_players(&host_state, &join_state) {
                        Some(state) => state,
                        None => return self.fail(LinkError::InvalidState),
                    };
                    // On a failed restore the patched core rolls BOTH
                    // GBAs back. Never send a potentially invalid pair.
                    if core.unserialize(&combined).is_err() {
                        return self.fail(LinkError::InvalidState);
                    }
                    for packet in cable::state_packets(&combined) {
                        self.wire.send(NETPACKET_RELIABLE, &packet);
                    }
                    self.awaiting_join_seed = false;
                }
                if self.awaiting_join_seed {
                    if self.started.elapsed() >= self.initial_state_timeout {
                        return self.fail(LinkError::Timeout);
                    }
                    return Frame::Waiting;
                }
            }
            if let Some(state) = cable.take_state() {
                let Some(state) = battery::unpacked(state, self.battery, MAX_INITIAL_STATE) else {
                    return self.fail(LinkError::InvalidState);
                };
                let local = match core.serialize() {
                    Ok(local) => local,
                    Err(_) => return self.fail(LinkError::InvalidState),
                };
                if self.bios_checked && !link_state::same_bios(&state, &local) {
                    return self.fail(LinkError::BiosMismatch);
                }
                if battery::restore(core, &state, self.battery).is_err() {
                    return self.fail(LinkError::InvalidState);
                }
                cable.prime();
                self.wire.send(NETPACKET_RELIABLE, &cable::ready_packet());
            }
            // Host is primed at construction but MUST NOT advance until
            // Join acknowledges the final combined SLK1 restore.
            if !cable.armed() {
                if self.started.elapsed() >= self.initial_state_timeout {
                    return self.fail(LinkError::Timeout);
                }
                return Frame::Waiting;
            }
            // TCP is reliable and in-order. Sampling is idempotent while
            // stalled, so send each frame ONCE. A retransmission on every GL
            // callback previously filled the bounded write/receive queues
            // whenever the other device was briefly suspended.
            let packets = cable.sample_adaptive(buttons);
            if !packets.is_empty() {
                for packet in &packets {
                    // The N64's sticks for that frame go just before its
                    // buttons: whoever has the buttons has the sticks.
                    if let (Some(sticks), Some((frame, _))) = (self.sticks.as_mut(), cable::decode(packet)) {
                        self.wire.send(NETPACKET_RELIABLE, &sticks.sent(frame));
                    }
                    self.wire.send(NETPACKET_RELIABLE, packet);
                }
                if self.wire.is_closed() { return self.fail(LinkError::Disconnected); }
            }
            if let Some(lane) = self.lane.as_mut() {
                // The last inputs again by UDP: once per new frame, and
                // every 20 ms while this console waits (one may be lost).
                if !packets.is_empty() || lane.resend_due() {
                    if let Some((first, masks)) = cable.sent_tail(link_lane::REPEAT) {
                        lane.send(first, &masks);
                    }
                }
            }
            if self.internet && cable.frame() >= self.next_ping_frame {
                // Twice a second: the stamp is this side's link clock.
                self.next_ping_frame = cable.frame() + PING_EVERY_FRAMES;
                let stamp = self.started.elapsed().as_micros().min(u64::MAX as u128) as u64;
                self.wire.send(NETPACKET_RELIABLE, &cable::ping_packet(stamp));
            }
            if let Some(balance) = self.balance.as_mut() {
                let frame = cable.frame();
                balance.observe(frame, cable.newest_remote(), cable.delay());
                if let Some(packet) = balance.report(frame) {
                    self.wire.send(NETPACKET_RELIABLE, &packet);
                }
                if let Some(ahead_q) = balance.should_wait(frame) {
                    self.balance_waited = true;
                    report(&format!("Link balance: one frame waited, {:.2} frames ahead of the other console",
                        f64::from(ahead_q) / 4.0));
                    return Frame::Waiting;
                }
            }
            if self.rollback.is_some() {
                return self.rollback_frame(core);
            }
            if let Some(sync) = self.sync.as_mut() {
                let frame = cable.frame();
                if sync.resync_now(frame) {
                    if sync.host() {
                        let Ok(state) = battery::capture(core, self.battery) else {
                            return self.fail(LinkError::InvalidState);
                        };
                        // Host loads what it sends, as at the start: a load
                        // also resets what a state leaves out (the N64's
                        // compiled code), or the two would drift apart again.
                        if self.battery && battery::restore(core, &state, true).is_err() {
                            return self.fail(LinkError::InvalidState);
                        }
                        for packet in link_sync::resync_packets(&battery::packed(&state, self.battery)) {
                            self.wire.send(NETPACKET_RELIABLE, &packet);
                        }
                        sync.resynced(frame);
                        self.last_resync = Some(frame);
                        report(&format!("Link resync: sent the state at frame {frame} ({} bytes)", state.len()));
                    } else if let Some(state) = sync.take_state() {
                        let Some(state) = battery::unpacked(state, self.battery, MAX_INITIAL_STATE) else {
                            return self.fail(LinkError::InvalidState);
                        };
                        if battery::restore(core, &state, self.battery).is_err() {
                            return self.fail(LinkError::InvalidState);
                        }
                        sync.resynced(frame);
                        self.last_resync = Some(frame);
                        report(&format!("Link resync: took Host's state at frame {frame}"));
                    } else {
                        // Wait at this frame until Host's whole pair is here.
                        let since = *self.waiting_for_input_since.get_or_insert_with(Instant::now);
                        if since.elapsed() >= CABLE_INPUT_TIMEOUT {
                            return self.fail(LinkError::Timeout);
                        }
                        return Frame::Waiting;
                    }
                }
            }
            if let Some((p0, p1)) = cable.ready() {
                self.waiting_for_input_since = None;
                if let Some(sticks) = self.sticks.as_mut() {
                    let frame = cable.frame();
                    let (mine, theirs) = sticks.at(frame);
                    let me = usize::from(cable.player() == 1);
                    core.set_analog(me, mine);
                    core.set_analog(1 - me, theirs);
                    sticks.forget_before(frame);
                }
                let core_started = Instant::now();
                core.run_frame_linked(p0, p1);
                // Do not advance remote input counters after the native GB
                // serial scheduler aborted a partially completed paired frame.
                if core.link_step_fault() {
                    let detail = "mGBA GB/GBC Link: incomplete native frame; ending unsafe lockstep session";
                    #[cfg(target_os = "android")]
                    crate::game::log_launch_timing(detail);
                    #[cfg(not(target_os = "android"))]
                    eprintln!("Slot: {detail}");
                    return self.fail(LinkError::InvalidState);
                }
                let us = core_started.elapsed().as_micros().min(u64::MAX as u128) as u64;
                self.pacing.core_calls += 1;
                self.pacing.core_total_us = self.pacing.core_total_us.saturating_add(us);
                self.pacing.core_max_us = self.pacing.core_max_us.max(us);
                cable.advance_adaptive(std::mem::take(&mut self.stalled_for_input));
                let frame = cable.frame();
                let mut hashes = Vec::new();
                if self.sync.as_ref().is_some_and(|sync| sync.due(frame)) {
                    if let Ok(state) = battery::capture(core, self.battery) {
                        hashes.push((frame, link_sync::state_hash(&state, self.battery)));
                        if self.battery {
                            let mut kept = DIAG.lock().unwrap();
                            kept.push((frame, state));
                            if kept.len() > 3 { kept.remove(0); }
                        }
                    }
                }
                self.check_sync(&hashes, frame);
                Frame::Advanced
            } else {
                self.stalled_for_input = true;
                let since = *self.waiting_for_input_since.get_or_insert_with(Instant::now);
                if since.elapsed() >= CABLE_INPUT_TIMEOUT {
                    self.fail(LinkError::Timeout)
                } else {
                    Frame::Waiting
                }
            }
        } else {
            core.pump_link();
            self.flush();
            let core_started = Instant::now();
            core.run_frame(buttons);
            let us = core_started.elapsed().as_micros().min(u64::MAX as u128) as u64;
            self.pacing.core_calls += 1;
            self.pacing.core_total_us = self.pacing.core_total_us.saturating_add(us);
            self.pacing.core_max_us = self.pacing.core_max_us.max(us);
            core.pump_link();
            self.flush();
            Frame::Advanced
        }
    }

    /// Sends this console's hashes, and when the two consoles' hashes
    /// differ, Host plans a resync (or stops checking a core whose states
    /// never compare). `frame` is the current one.
    fn check_sync(&mut self, hashes: &[(u64, u64)], frame: u64) {
        let Some(sync) = self.sync.as_mut() else { return };
        for &(at, hash) in hashes {
            let packet = sync.record(at, hash);
            self.wire.send(NETPACKET_RELIABLE, &packet);
        }
        if let Some(at) = sync.mismatch() {
            if let Some((_, state)) = DIAG.lock().unwrap().iter().find(|(f, _)| *f == at) {
                let role = if sync.host() { "host" } else { "join" };
                for dir in ["/sdcard/Android/data/fyi.slot.konkr.beta/files", "/sdcard/slot-tests", "/sdcard/Download"] {
                    let _ = std::fs::create_dir_all(dir);
                    let path = format!("{dir}/desync-{at}-{role}.bin");
                    match std::fs::write(&path, state) {
                        Ok(()) => { report(&format!("Link desync state kept: {path}")); break; }
                        Err(e) => report(&format!("Link desync state not kept: {path}: {e}")),
                    }
                }
            }
            report(&format!("Link desync: the two consoles' states differ at frame {at} (resyncs before: {})",
                sync.resyncs()));
            // Again within two checks of the last resync: the
            // states may never match byte for byte (not the game).
            let close = self.last_resync.is_some_and(|last| at <= last + 2 * link_sync::CHECK_EVERY);
            self.close_resyncs = if close { self.close_resyncs + 1 } else { 0 };
            if sync.host() && self.close_resyncs >= 3 {
                report("Link desync check stopped: this core's states differ even right after a resync");
                self.sync = None;
                self.sync_off = true;
            } else if let Some(packet) = sync.plan(frame) {
                self.wire.send(NETPACKET_RELIABLE, &packet);
            }
        }
    }

    /// Waiting for the other console: its input, or Host's state.
    fn wait_for_peer(&mut self) -> Frame {
        self.stalled_for_input = true;
        let since = *self.waiting_for_input_since.get_or_insert_with(Instant::now);
        if since.elapsed() >= CABLE_INPUT_TIMEOUT {
            self.fail(LinkError::Timeout)
        } else {
            Frame::Waiting
        }
    }

    /// Rollback (home consoles): take the inputs that arrived, run again
    /// what was guessed wrong, then run this frame ahead if the window allows.
    fn rollback_frame(&mut self, core: &mut dyn RetroCore) -> Frame {
        let (Some(cable), Some(rollback)) = (self.cable.as_mut(), self.rollback.as_mut()) else {
            return self.fail(LinkError::InvalidState);
        };
        let sync = self.sync.as_ref();
        let due = |frame: u64| sync.is_some_and(|sync| sync.due(frame));
        let mut hashes = Vec::new();
        let core_started = Instant::now();
        if rollback.settle(cable, core, &due, &mut hashes).is_err() {
            return self.fail(LinkError::InvalidState);
        }
        let current = cable.frame();
        let confirmed = rollback.confirmed();
        self.check_sync(&hashes, current);
        hashes.clear();
        // A resync frame: both consoles stop there until every input before
        // it is known, so Host's state there is final; Join then takes it.
        if self.sync.as_ref().is_some_and(|sync| sync.resync_now(current)) {
            if confirmed < current { return self.wait_for_peer(); }
            let Some(sync) = self.sync.as_mut() else { return self.fail(LinkError::InvalidState) };
            if sync.host() {
                let Ok(state) = battery::capture(core, self.battery) else { return self.fail(LinkError::InvalidState) };
                // Host loads what it sends, as at the start.
                if self.battery && battery::restore(core, &state, true).is_err() {
                    return self.fail(LinkError::InvalidState);
                }
                for packet in link_sync::resync_packets(&battery::packed(&state, self.battery)) {
                    self.wire.send(NETPACKET_RELIABLE, &packet);
                }
                sync.resynced(current);
                report(&format!("Link resync: sent the state at frame {current} ({} bytes)", state.len()));
            } else if let Some(state) = sync.take_state() {
                let Some(state) = battery::unpacked(state, self.battery, MAX_INITIAL_STATE) else {
                    return self.fail(LinkError::InvalidState);
                };
                if battery::restore(core, &state, self.battery).is_err() { return self.fail(LinkError::InvalidState); }
                sync.resynced(current);
                if let Some(rollback) = self.rollback.as_mut() { rollback.restart_at(current); }
                report(&format!("Link resync: took Host's state at frame {current}"));
            } else {
                return self.wait_for_peer();
            }
            self.last_resync = Some(current);
        }
        let (Some(cable), Some(rollback)) = (self.cable.as_mut(), self.rollback.as_mut()) else {
            return self.fail(LinkError::InvalidState);
        };
        let sync = self.sync.as_ref();
        let due = |frame: u64| sync.is_some_and(|sync| sync.due(frame));
        match rollback.run(cable, core, &due, &mut hashes) {
            Err(_) => self.fail(LinkError::InvalidState),
            Ok(false) => self.wait_for_peer(),
            Ok(true) => {
                self.waiting_for_input_since = None;
                let us = core_started.elapsed().as_micros().min(u64::MAX as u128) as u64;
                self.pacing.core_calls += 1;
                self.pacing.core_total_us = self.pacing.core_total_us.saturating_add(us);
                self.pacing.core_max_us = self.pacing.core_max_us.max(us);
                cable.advance_adaptive(std::mem::take(&mut self.stalled_for_input));
                let frame = cable.frame();
                self.check_sync(&hashes, frame);
                Frame::Advanced
            }
        }
    }

    fn flush(&mut self) {
        for _ in 0..MAX_RECEIVE_PER_FRAME {
            let Some(packet) = self.net.take_outbound() else { break };
            self.wire.send(NETPACKET_RELIABLE, &packet);
        }
    }

    fn fail(&mut self, error: LinkError) -> Frame {
        if self.error != Some(error) {
            let elapsed = self.waiting_for_input_since.map_or(0, |t| t.elapsed().as_millis());
            let frame = self.cable.as_ref().map(Cable::frame);
            let detail = format!("Link fault: kind={error:?} mode={:?} frame={frame:?} input_wait_ms={elapsed} peer_paused={} local_paused={} rx_packets_window={}",
                self.mode, self.wire.peer_paused(), self.local_paused, self.pacing.packets);
            #[cfg(target_os = "android")]
            crate::game::log_launch_timing(&detail);
            #[cfg(not(target_os = "android"))]
            eprintln!("Slot: {detail}");
        }
        self.error = Some(error);
        Frame::Failed(error)
    }

    pub fn end(&mut self, core: &mut dyn RetroCore) {
        if self.cable.is_none() {
            core.stop_link();
        }
        self.wire.send_end();
        self.net.clear();
        self.net.set_active(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};
    use std::sync::atomic::{AtomicBool, Ordering};
    use slot_retro::MockCore;

    struct Wire {
        recv: Arc<Mutex<VecDeque<Vec<u8>>>>,
        send: Arc<Mutex<VecDeque<Vec<u8>>>>,
    }
    impl LinkChannel for Wire {
        fn send(&mut self, _flags: i32, buf: &[u8]) {
            self.send.lock().unwrap().push_back(buf.to_vec());
        }
        fn try_recv(&mut self) -> Option<Vec<u8>> {
            self.recv.lock().unwrap().pop_front()
        }
    }
    fn pair() -> (Box<dyn LinkChannel>, Box<dyn LinkChannel>) {
        let a = Arc::new(Mutex::new(VecDeque::new()));
        let b = Arc::new(Mutex::new(VecDeque::new()));
        (Box::new(Wire { recv: a.clone(), send: b.clone() }),
         Box::new(Wire { recv: b, send: a }))
    }

    #[test]
    fn cable_waits_for_real_wall_clock_timeout_without_retransmitting_duplicate_frames() {
        let inbound = Arc::new(Mutex::new(VecDeque::from([cable::ready_packet().to_vec()])));
        let outbound = Arc::new(Mutex::new(VecDeque::<Vec<u8>>::new()));
        let wire: Box<dyn LinkChannel> = Box::new(Wire {
            recv: inbound, send: outbound.clone(),
        });
        let mut core = MockCore::new();
        let mut link = LinkPlay::begin(&mut core, Role::Host, LinkKind::Cable, wire).unwrap();
        // Three pre-seeded neutral frames never need remote input.
        for _ in 0..cable::DELAY {
            assert_eq!(link.frame(&mut core, ButtonMask(1)), Frame::Advanced);
        }
        let before = core.serialize().unwrap();
        // The remote becomes temporarily non-responsive while TCP is alive.
        assert_eq!(link.frame(&mut core, ButtonMask(1)), Frame::Waiting);
        let count = outbound.lock().unwrap().len();
        for _ in 0..360 {
            assert_eq!(link.frame(&mut core, ButtonMask(3)), Frame::Waiting,
                "Six seconds worth of GL polls must not trigger the old 60-poll timeout");
        }
        assert_eq!(core.serialize().unwrap(), before,
            "Never invent another player's missing Cable input");
        assert_eq!(outbound.lock().unwrap().len(), count,
            "Never resend the same missing frame on every GL callback");
        link.waiting_for_input_since =
            Some(Instant::now() - CABLE_INPUT_TIMEOUT - Duration::from_millis(1));
        assert_eq!(link.frame(&mut core, ButtonMask(4)),
            Frame::Failed(LinkError::Timeout));
        assert_eq!(core.serialize().unwrap(), before);
        assert_eq!(outbound.lock().unwrap().len(), count);
    }

    #[test]
    fn resuming_a_suspended_gl_thread_does_not_mistake_local_sleep_for_peer_loss() {
        let inbound = Arc::new(Mutex::new(VecDeque::from([cable::ready_packet().to_vec()])));
        let outbound = Arc::new(Mutex::new(VecDeque::<Vec<u8>>::new()));
        let wire: Box<dyn LinkChannel> = Box::new(Wire { recv: inbound, send: outbound });
        let mut core = MockCore::new();
        let mut link = LinkPlay::begin(&mut core, Role::Host, LinkKind::Cable, wire).unwrap();
        for _ in 0..cable::DELAY {
            assert_eq!(link.frame(&mut core, ButtonMask(0)), Frame::Advanced);
        }
        assert_eq!(link.frame(&mut core, ButtonMask(0)), Frame::Waiting);
        let original = core.serialize().unwrap();
        link.waiting_for_input_since = Some(Instant::now() - Duration::from_secs(11));
        link.last_poll_at = Instant::now() - Duration::from_secs(11);
        assert_eq!(link.frame(&mut core, ButtonMask(0)), Frame::Waiting);
        assert_eq!(core.serialize().unwrap(), original);
        assert!(link.waiting_for_input_since.is_some());
        assert!(link.waiting_for_input_since.unwrap().elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn cable_pause_clears_missing_input_deadline_without_advancing_the_game() {
        let inbound = Arc::new(Mutex::new(VecDeque::from([cable::ready_packet().to_vec()])));
        let sent = Arc::new(Mutex::new(VecDeque::<Vec<u8>>::new()));
        let wire: Box<dyn LinkChannel> = Box::new(Wire { recv: inbound, send: sent });
        let mut core = MockCore::new();
        let mut link = LinkPlay::begin(&mut core, Role::Host, LinkKind::Cable, wire).unwrap();
        for _ in 0..cable::DELAY {
            assert_eq!(link.frame(&mut core, ButtonMask(0)), Frame::Advanced);
        }
        assert_eq!(link.frame(&mut core, ButtonMask(0)), Frame::Waiting);
        let before = core.serialize().unwrap();
        link.set_local_paused(true);
        link.waiting_for_input_since =
            Some(Instant::now() - CABLE_INPUT_TIMEOUT - Duration::from_millis(1));
        assert_eq!(link.frame(&mut core, ButtonMask(0)), Frame::Waiting);
        assert!(link.waiting_for_input_since.is_none());
        link.set_local_paused(false);
        assert_eq!(link.frame(&mut core, ButtonMask(0)), Frame::Waiting);
        assert!(link.waiting_for_input_since.is_some());
        assert_eq!(core.serialize().unwrap(), before);
    }

    #[test]
    fn pause_menu_stops_netpacket_frames_until_both_players_resume() {
        struct PausableWire {
            sent_local: Arc<AtomicBool>,
            remote: Arc<AtomicBool>,
        }
        impl LinkChannel for PausableWire {
            fn send(&mut self,_flags:i32,_buf:&[u8]){}
            fn try_recv(&mut self)->Option<Vec<u8>>{None}
            fn set_paused(&mut self,paused:bool){self.sent_local.store(paused,Ordering::SeqCst);}
            fn peer_paused(&self)->bool{self.remote.load(Ordering::SeqCst)}
        }
        let remote=Arc::new(AtomicBool::new(false));
        let local=Arc::new(AtomicBool::new(false));
        let mut core=NetworkCore::new();
        let mut link=LinkPlay::begin(&mut core,Role::Host,LinkKind::Wireless,
            Box::new(PausableWire{sent_local:local.clone(),remote:remote.clone()})).unwrap();
        assert_eq!(link.frame(&mut core,ButtonMask(0)),Frame::Advanced);
        let saved=core.serialize().unwrap();
        link.set_local_paused(true);
        assert!(local.load(Ordering::SeqCst));
        for _ in 0..90 {assert_eq!(link.frame(&mut core,ButtonMask(1)),Frame::Waiting);}
        assert_eq!(core.serialize().unwrap(),saved,"local menu must never run the core");
        link.set_local_paused(false);
        remote.store(true,Ordering::SeqCst);
        for _ in 0..90 {assert_eq!(link.frame(&mut core,ButtonMask(2)),Frame::Waiting);}
        assert_eq!(core.serialize().unwrap(),saved,"remote menu must never run the core");
        remote.store(false,Ordering::SeqCst);
        assert_eq!(link.frame(&mut core,ButtonMask(3)),Frame::Advanced);
        assert_ne!(core.serialize().unwrap(),saved,"both returning to game must resume frames");
    }

    #[test]
    fn pause_overlay_observes_remote_end_without_advancing_the_core() {
        let (wire, _closed, ended, _sent_end) = fault_wire();
        let mut core = NetworkCore::new();
        let mut link = LinkPlay::begin(&mut core, Role::Host, LinkKind::Wireless, wire).unwrap();
        link.set_local_paused(true);
        let before = core.serialize().unwrap();
        ended.store(true, Ordering::SeqCst);
        assert_eq!(link.fault(), Some(LinkError::PeerEnded));
        assert_eq!(core.serialize().unwrap(), before);
        assert_eq!(link.frame(&mut core, ButtonMask(0)), Frame::Failed(LinkError::PeerEnded));
        assert_eq!(core.serialize().unwrap(), before);
    }

    // Simulated transport controls let us prove a lost peer NEVER advances
    // either core after failure, even when its socket worker lags a frame.
    struct FaultWire {
        disconnected: Arc<AtomicBool>,
        peer_ended: Arc<AtomicBool>,
        sent_end: Arc<AtomicBool>,
    }
    impl LinkChannel for FaultWire {
        fn send(&mut self, _flags: i32, _buf: &[u8]) {}
        fn try_recv(&mut self) -> Option<Vec<u8>> { None }
        fn is_closed(&self) -> bool { self.disconnected.load(Ordering::SeqCst) }
        fn peer_ended(&self) -> bool { self.peer_ended.load(Ordering::SeqCst) }
        fn send_end(&mut self) { self.sent_end.store(true, Ordering::SeqCst); }
    }
    fn fault_wire() -> (Box<dyn LinkChannel>, Arc<AtomicBool>, Arc<AtomicBool>, Arc<AtomicBool>) {
        let disconnected = Arc::new(AtomicBool::new(false));
        let peer_ended = Arc::new(AtomicBool::new(false));
        let sent_end = Arc::new(AtomicBool::new(false));
        (Box::new(FaultWire {
            disconnected: disconnected.clone(),
            peer_ended: peer_ended.clone(),
            sent_end: sent_end.clone(),
        }), disconnected, peer_ended, sent_end)
    }

    // Exercises the actual gpSP path, not the original mGBA single-core
    // lockstep simulator. Both visual Cable and Wireless share netpacket.
    struct NetworkCore {
        inner: MockCore,
        channel: Link,
        received: usize,
        began: bool,
        ended: bool,
    }
    impl NetworkCore {
        fn new() -> Self {
            Self { inner: MockCore::new(), channel: Link::default(),
                   received: 0, began: false, ended: false }
        }
    }
    impl RetroCore for NetworkCore {
        fn load(&mut self, path: &std::path::Path) -> Result<(), slot_retro::CoreError> {
            self.inner.load(path)
        }
        fn run_frame(&mut self, input: ButtonMask) {
            self.inner.run_frame(input);
            if self.channel.is_active() {
                self.channel.push_outbound(vec![0x47, input.0 as u8]);
            }
        }
        fn video_xrgb8888(&self) -> &[u8] { self.inner.video_xrgb8888() }
        fn take_audio(&mut self) -> Vec<i16> { self.inner.take_audio() }
        fn serialize(&mut self) -> Result<Vec<u8>, slot_retro::CoreError> {
            self.inner.serialize()
        }
        fn unserialize(&mut self, data: &[u8]) -> Result<(), slot_retro::CoreError> {
            self.inner.unserialize(data)
        }
        fn save_ram(&self) -> Option<Vec<u8>> { self.inner.save_ram() }
        fn load_save_ram(&mut self, data: &[u8]) -> Result<(), slot_retro::CoreError> {
            self.inner.load_save_ram(data)
        }
        fn av_info(&self) -> slot_retro::AvInfo { self.inner.av_info() }
        fn net(&self) -> Link { self.channel.clone() }
        fn supports_netpacket(&self) -> bool { true }
        fn start_link(&mut self, _client_id: u16) { self.began = true; }
        fn try_start_link(&mut self, _client_id: u16) -> bool {
            self.began = true;
            self.channel.set_active(true);
            true
        }
        fn pump_link(&mut self) {
            while self.channel.take_inbound().is_some() { self.received += 1; }
        }
        fn stop_link(&mut self) { self.ended = true; }
    }

    // Minimal dual-GBA adapter: snapshots are real SLK1 containers with
    // distinct player bytes, but no native mGBA is needed for protocol tests.
    struct PairedCore {
        state: Vec<u8>,
        steps: usize,
    }
    impl PairedCore {
        fn new(progress: u8, bios: u32) -> Self {
            let mut single = vec![progress; 0x800];
            single[4..8].copy_from_slice(&bios.to_le_bytes());
            Self { state: link_state::pair(&single), steps: 0 }
        }
    }
    impl RetroCore for PairedCore {
        fn load(&mut self, _: &std::path::Path) -> Result<(), slot_retro::CoreError> { Ok(()) }
        fn run_frame(&mut self, _: ButtonMask) { self.steps += 1; }
        fn run_frame_linked(&mut self, _: ButtonMask, _: ButtonMask) { self.steps += 1; }
        fn video_xrgb8888(&self) -> &[u8] { &[] }
        fn take_audio(&mut self) -> Vec<i16> { Vec::new() }
        fn serialize(&mut self) -> Result<Vec<u8>, slot_retro::CoreError> {
            Ok(self.state.clone())
        }
        fn unserialize(&mut self, state: &[u8]) -> Result<(), slot_retro::CoreError> {
            if link_state::local(state, 0).is_none()
                || link_state::local(state, 1).is_none() {
                return Err(slot_retro::CoreError::State("not a pair".into()));
            }
            self.state = state.to_vec();
            Ok(())
        }
        fn save_ram(&self) -> Option<Vec<u8>> { None }
        fn load_save_ram(&mut self, _: &[u8]) -> Result<(), slot_retro::CoreError> { Ok(()) }
        fn av_info(&self) -> slot_retro::AvInfo {
            slot_retro::AvInfo { fps: 60.0, sample_rate: 32768.0 }
        }
    }

    // A home console: one state, the frame count, plus `noise` bytes that
    // differ between two consoles playing the same game (none for a core
    // whose states compare).
    struct HomeCore { frame: u64, noise: Vec<u8> }
    impl RetroCore for HomeCore {
        fn load(&mut self, _: &std::path::Path) -> Result<(), slot_retro::CoreError> { Ok(()) }
        fn run_frame(&mut self, _: ButtonMask) { self.frame += 1; }
        fn run_frame_linked(&mut self, _: ButtonMask, _: ButtonMask) { self.frame += 1; }
        fn video_xrgb8888(&self) -> &[u8] { &[] }
        fn take_audio(&mut self) -> Vec<i16> { Vec::new() }
        fn serialize(&mut self) -> Result<Vec<u8>, slot_retro::CoreError> {
            let mut out = self.frame.to_le_bytes().to_vec();
            out.extend_from_slice(&self.noise);
            Ok(out)
        }
        fn unserialize(&mut self, state: &[u8]) -> Result<(), slot_retro::CoreError> {
            let bytes: [u8; 8] = state.get(..8).and_then(|b| b.try_into().ok())
                .ok_or_else(|| slot_retro::CoreError::State("short".into()))?;
            self.frame = u64::from_le_bytes(bytes);
            Ok(())
        }
        fn save_ram(&self) -> Option<Vec<u8>> { None }
        fn load_save_ram(&mut self, _: &[u8]) -> Result<(), slot_retro::CoreError> { Ok(()) }
        fn av_info(&self) -> slot_retro::AvInfo {
            slot_retro::AvInfo { fps: 60.0, sample_rate: 32768.0 }
        }
    }

    #[test]
    fn a_home_console_that_drifts_apart_is_brought_back_to_hosts_state() {
        let (host_wire, guest_wire) = pair();
        let (mut host, mut guest) = (HomeCore { frame: 0, noise: vec![] }, HomeCore { frame: 0, noise: vec![] });
        let mut h = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable, host_wire).unwrap();
        let mut g = LinkPlay::begin(&mut guest, Role::Join, LinkKind::Cable, guest_wire).unwrap();
        let mut drifted = false;
        for _ in 0..4000 {
            assert!(!matches!(h.frame(&mut host, ButtonMask(1)), Frame::Failed(_)));
            assert!(!matches!(g.frame(&mut guest, ButtonMask(2)), Frame::Failed(_)));
            if !drifted && guest.frame == 50 { guest.frame += 1000; drifted = true; }
            if g.sync.as_ref().unwrap().resyncs() == 1 { break; }
        }
        assert!(drifted);
        assert_eq!(h.sync.as_ref().unwrap().resyncs(), 1);
        for _ in 0..600 {
            h.frame(&mut host, ButtonMask(1));
            g.frame(&mut guest, ButtonMask(2));
        }
        assert_eq!(g.sync.as_ref().unwrap().resyncs(), 1, "no second resync once together");
        assert!(host.frame.abs_diff(guest.frame) <= crate::link::cable::MAX_DELAY + 1);
    }

    #[test]
    fn states_that_never_compare_stop_the_check_and_the_game_goes_on() {
        let (host_wire, guest_wire) = pair();
        let (mut host, mut guest) = (HomeCore { frame: 0, noise: vec![1] }, HomeCore { frame: 0, noise: vec![2] });
        let mut h = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable, host_wire).unwrap();
        let mut g = LinkPlay::begin(&mut guest, Role::Join, LinkKind::Cable, guest_wire).unwrap();
        for _ in 0..3000 {
            assert!(!matches!(h.frame(&mut host, ButtonMask(1)), Frame::Failed(_)), "Host failed");
            assert!(!matches!(g.frame(&mut guest, ButtonMask(2)), Frame::Failed(_)), "Join failed");
        }
        assert!(h.sync_off && h.sync.is_none(), "Host stopped checking");
        assert!(host.frame > 2000 && guest.frame > 2000, "the game went on");
    }

    /// A console whose state is every input it was given: two consoles end
    /// on the same history only when both ran the same inputs.
    struct InputCore {
        frame: u64,
        acc: u64,
        history: std::collections::BTreeMap<u64, u64>,
        audio: usize,
        /// This console goes its own way at this frame, every time it runs it.
        drift_at: Option<u64>,
        /// The two ports' sticks (an N64's), played into `acc` too.
        analog: [[i16; 4]; 2],
    }
    impl InputCore {
        fn new() -> Self {
            InputCore { frame: 0, acc: 1, history: Default::default(), audio: 0, drift_at: None, analog: [[0; 4]; 2] }
        }
    }
    impl RetroCore for InputCore {
        fn load(&mut self, _: &std::path::Path) -> Result<(), slot_retro::CoreError> { Ok(()) }
        fn run_frame(&mut self, input: ButtonMask) { self.run_frame_linked(input, ButtonMask(0)); }
        fn run_frame_linked(&mut self, p0: ButtonMask, p1: ButtonMask) {
            self.acc = self.acc.wrapping_mul(0x100_0000_01b3) ^ (u64::from(p0.0) << 16 | u64::from(p1.0));
            for (port, axes) in self.analog.iter().enumerate() {
                for (at, axis) in axes.iter().enumerate() {
                    self.acc = self.acc.wrapping_mul(31) ^ (u64::from(*axis as u16) << (port * 4 + at));
                }
            }
            self.frame += 1;
            if self.drift_at == Some(self.frame) { self.acc ^= 0xdead; }
            self.history.insert(self.frame, self.acc);
            self.audio += 1;
        }
        fn set_analog(&mut self, port: usize, axes: [i16; 4]) {
            if let Some(slot) = self.analog.get_mut(port) { *slot = axes; }
        }
        fn video_xrgb8888(&self) -> &[u8] { &[] }
        fn take_audio(&mut self) -> Vec<i16> { let n = std::mem::take(&mut self.audio); vec![0; n] }
        fn serialize(&mut self) -> Result<Vec<u8>, slot_retro::CoreError> {
            let mut out = self.frame.to_le_bytes().to_vec();
            out.extend_from_slice(&self.acc.to_le_bytes());
            Ok(out)
        }
        fn unserialize(&mut self, state: &[u8]) -> Result<(), slot_retro::CoreError> {
            if state.len() != 16 { return Err(slot_retro::CoreError::State("size".into())); }
            self.frame = u64::from_le_bytes(state[..8].try_into().unwrap());
            self.acc = u64::from_le_bytes(state[8..].try_into().unwrap());
            Ok(())
        }
        fn save_ram(&self) -> Option<Vec<u8>> { None }
        fn load_save_ram(&mut self, _: &[u8]) -> Result<(), slot_retro::CoreError> { Ok(()) }
        fn av_info(&self) -> slot_retro::AvInfo {
            slot_retro::AvInfo { fps: 60.0, sample_rate: 32768.0 }
        }
    }

    /// A link whose packets arrive `lag` turns after they were sent.
    struct LateWire {
        recv: Arc<Mutex<VecDeque<(u64, Vec<u8>)>>>,
        send: Arc<Mutex<VecDeque<(u64, Vec<u8>)>>>,
        clock: Arc<std::sync::atomic::AtomicU64>,
        lag: Arc<std::sync::atomic::AtomicU64>,
        addr: Option<std::net::SocketAddr>,
    }
    impl LinkChannel for LateWire {
        fn peer_addr(&self) -> Option<std::net::SocketAddr> { self.addr }
        fn send(&mut self, _flags: i32, buf: &[u8]) {
            let at = self.clock.load(Ordering::Relaxed) + self.lag.load(Ordering::Relaxed);
            self.send.lock().unwrap().push_back((at, buf.to_vec()));
        }
        fn try_recv(&mut self) -> Option<Vec<u8>> {
            let now = self.clock.load(Ordering::Relaxed);
            let mut queue = self.recv.lock().unwrap();
            if queue.front().is_some_and(|(at, _)| *at <= now) { queue.pop_front().map(|(_, p)| p) } else { None }
        }
    }
    type Clock = Arc<std::sync::atomic::AtomicU64>;
    fn late_pair(lag: u64) -> (Box<dyn LinkChannel>, Box<dyn LinkChannel>, Clock, Clock) {
        let a = Arc::new(Mutex::new(VecDeque::new()));
        let b = Arc::new(Mutex::new(VecDeque::new()));
        let clock: Clock = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let lag: Clock = Arc::new(std::sync::atomic::AtomicU64::new(lag));
        let addr = None;
        (Box::new(LateWire { recv: a.clone(), send: b.clone(), clock: clock.clone(), lag: lag.clone(), addr }),
         Box::new(LateWire { recv: b, send: a, clock: clock.clone(), lag: lag.clone(), addr }), clock, lag)
    }

    /// The same, with a socket address: the fast lane opens on loopback.
    fn late_pair_on_loopback(lag: u64) -> (Box<dyn LinkChannel>, Box<dyn LinkChannel>, Clock) {
        let a = Arc::new(Mutex::new(VecDeque::new()));
        let b = Arc::new(Mutex::new(VecDeque::new()));
        let clock: Clock = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let lag: Clock = Arc::new(std::sync::atomic::AtomicU64::new(lag));
        let addr = Some("127.0.0.1:9".parse().unwrap());
        (Box::new(LateWire { recv: a.clone(), send: b.clone(), clock: clock.clone(), lag: lag.clone(), addr }),
         Box::new(LateWire { recv: b, send: a, clock: clock.clone(), lag, addr }), clock)
    }

    fn host_press(turn: u64) -> ButtonMask { ButtonMask(((turn / 7) % 5) as u16) }
    fn guest_press(turn: u64) -> ButtonMask { ButtonMask((((turn / 11) % 3) as u16) << 4) }

    /// Both histories agree on every frame both consoles have confirmed.
    fn same_history(host: &InputCore, guest: &InputCore, upto: u64) {
        assert!(upto > 100, "the game went on ({upto} frames confirmed)");
        for frame in 1..=upto {
            assert_eq!(host.history.get(&frame), guest.history.get(&frame), "frame {frame}");
        }
    }

    fn play(h: &mut LinkPlay, host: &mut InputCore, g: &mut LinkPlay, guest: &mut InputCore,
            clock: &Clock, turns: std::ops::Range<u64>) -> (u64, u64) {
        let (mut ran_h, mut ran_g) = (0, 0);
        for turn in turns {
            clock.fetch_add(1, Ordering::Relaxed);
            match h.frame(host, host_press(turn)) {
                Frame::Failed(e) => panic!("Host failed {e:?}"),
                Frame::Advanced => ran_h += 1,
                Frame::Waiting => {}
            }
            match g.frame(guest, guest_press(turn)) {
                Frame::Failed(e) => panic!("Join failed {e:?}"),
                Frame::Advanced => ran_g += 1,
                Frame::Waiting => {}
            }
        }
        (ran_h, ran_g)
    }

    fn confirmed(link: &LinkPlay) -> u64 {
        link.rollback.as_ref().map_or_else(|| link.cable.as_ref().unwrap().frame(), Rollback::confirmed)
    }

    #[test]
    fn rollback_runs_on_through_a_slow_link_and_both_consoles_play_the_same_game() {
        let (host_wire, guest_wire, clock, _) = late_pair(6);
        let (mut host, mut guest) = (InputCore::new(), InputCore::new());
        let mut h = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable, host_wire).unwrap().with_rollback(true);
        let mut g = LinkPlay::begin(&mut guest, Role::Join, LinkKind::Cable, guest_wire).unwrap().with_rollback(true);
        assert!(h.rollback_on() && g.rollback_on());
        // Read as it goes: the session's own report takes them every 5 s,
        // which a busy machine may need for all the turns.
        let (mut ran_h, mut ran_g) = (0, 0);
        let (mut rollbacks, mut replayed, mut ahead) = (0, 0, 0);
        for from in (0..1500).step_by(100) {
            let ran = play(&mut h, &mut host, &mut g, &mut guest, &clock, from..from + 100);
            let counts = h.rollback.as_mut().unwrap().take_counts();
            (ran_h, ran_g) = (ran_h + ran.0, ran_g + ran.1);
            (rollbacks, replayed, ahead) = (rollbacks + counts.0, replayed + counts.1, ahead.max(counts.2));
        }
        assert!(rollbacks > 0 && replayed > 0 && ahead > 1, "guesses were corrected ({rollbacks}, {replayed}, {ahead})");
        // Six turns each way: step by step would wait most turns.
        assert!(ran_h > 1300 && ran_g > 1300, "ran {ran_h} and {ran_g} of 1500");
        same_history(&host, &guest, confirmed(&h).min(confirmed(&g)));
        assert_eq!(h.sync.as_ref().unwrap().resyncs(), 0, "no desync found");
        assert_eq!(g.sync.as_ref().unwrap().resyncs(), 0);
    }

    /// Join runs `head` frames while Host does not (it started later), then
    /// both play on; Join's rollbacks over the last 600 turns.
    fn join_ahead_rollbacks(balance: bool, head: u64) -> (u64, u64) {
        let (host_wire, guest_wire, clock, _) = late_pair(1);
        let (mut host, mut guest) = (InputCore::new(), InputCore::new());
        let mut h = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable, host_wire).unwrap().with_rollback(true);
        let mut g = LinkPlay::begin(&mut guest, Role::Join, LinkKind::Cable, guest_wire).unwrap().with_rollback(true);
        if balance { h = h.with_balance(); g = g.with_balance(); }
        play(&mut h, &mut host, &mut g, &mut guest, &clock, 0..200);
        for turn in 200..200 + head {
            clock.fetch_add(1, Ordering::Relaxed);
            assert!(!matches!(g.frame(&mut guest, guest_press(turn)), Frame::Failed(_)));
        }
        play(&mut h, &mut host, &mut g, &mut guest, &clock, 200 + head..800);
        g.rollback.as_mut().unwrap().take_counts();
        play(&mut h, &mut host, &mut g, &mut guest, &clock, 800..1400);
        same_history(&host, &guest, confirmed(&h).min(confirmed(&g)));
        assert_eq!(h.sync.as_ref().unwrap().resyncs(), 0, "no desync found");
        let (rollbacks, _, _) = g.rollback.as_mut().unwrap().take_counts();
        let waits = g.balance.as_ref().map_or(0, |b| b.waits) + h.balance.as_ref().map_or(0, |b| b.waits);
        (rollbacks, waits)
    }

    #[test]
    fn the_console_that_started_first_falls_back_in_step() {
        let (without, _) = join_ahead_rollbacks(false, 3);
        let (with, waits) = join_ahead_rollbacks(true, 3);
        assert!(without > 50, "Join ahead corrects Host's input all along ({without})");
        assert!(waits >= 1, "a frame was waited");
        assert!(with * 4 < without, "in step, far fewer rollbacks ({with} vs {without})");
        let (_, waits) = join_ahead_rollbacks(true, 0);
        assert!(waits <= 1, "consoles in step hardly ever wait ({waits})");
    }

    #[test]
    fn two_n64s_play_the_same_game_with_both_players_sticks() {
        let (host_wire, guest_wire, clock, _) = late_pair(3);
        let (mut host, mut guest) = (InputCore::new(), InputCore::new());
        let mut h = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable, host_wire).unwrap().with_sticks();
        let mut g = LinkPlay::begin(&mut guest, Role::Join, LinkKind::Cable, guest_wire).unwrap().with_sticks();
        let mut moved = 0;
        for turn in 0..900u64 {
            clock.fetch_add(1, Ordering::Relaxed);
            // Each player's stick wanders, whole and in between.
            let wave = |at: u64| ((at % 200) as i32 * 327 - 32_700) as i16;
            h.hold_sticks([wave(turn), -wave(turn / 2), 0, 0x7fff]);
            g.hold_sticks([0, wave(turn * 3), -0x7fff, wave(turn)]);
            assert!(!matches!(h.frame(&mut host, host_press(turn)), Frame::Failed(_)));
            assert!(!matches!(g.frame(&mut guest, guest_press(turn)), Frame::Failed(_)));
            if host.analog[0][0] != 0 && host.analog[1][1] != 0 { moved += 1; }
        }
        assert!(moved > 100, "both sticks reached the game ({moved})");
        assert_eq!(host.analog[0][3], guest.analog[0][3], "Host's stick on port 1 on both");
        same_history(&host, &guest, h.cable.as_ref().unwrap().frame().min(g.cable.as_ref().unwrap().frame()));
        assert_eq!(h.sync.as_ref().unwrap().resyncs(), 0, "no desync found");
    }

    /// A console whose states leave its battery out (N64, PicoDrive): the
    /// frame count and the last input are the state, the battery is apart.
    struct CartCore {
        frame: u64,
        seen: u64,
        battery: Vec<u8>,
        /// Frames since the last load: not in the state, as an N64's
        /// compiled code; `timing` is how much the game depends on it.
        since_load: u64,
        timing: u64,
    }
    impl RetroCore for CartCore {
        fn load(&mut self, _: &std::path::Path) -> Result<(), slot_retro::CoreError> { Ok(()) }
        fn run_frame(&mut self, _: ButtonMask) { self.frame += 1; }
        fn run_frame_linked(&mut self, p0: ButtonMask, p1: ButtonMask) {
            self.frame += 1;
            // The game reads its record, and writes one now and then.
            self.since_load += 1;
            self.seen = self.seen.wrapping_mul(31) + self.timing * self.since_load + u64::from(self.battery[0]) + u64::from(p0.0 ^ p1.0);
            if self.frame % 50 == 0 { self.battery[1] = self.seen as u8; }
        }
        fn video_xrgb8888(&self) -> &[u8] { &[] }
        fn take_audio(&mut self) -> Vec<i16> { Vec::new() }
        fn serialize(&mut self) -> Result<Vec<u8>, slot_retro::CoreError> {
            Ok([self.frame.to_le_bytes(), self.seen.to_le_bytes()].concat())
        }
        fn unserialize(&mut self, state: &[u8]) -> Result<(), slot_retro::CoreError> {
            let (a, b) = state.split_at_checked(8).filter(|_| state.len() == 16)
                .ok_or_else(|| slot_retro::CoreError::State("not this core's state".into()))?;
            self.frame = u64::from_le_bytes(a.try_into().unwrap());
            self.seen = u64::from_le_bytes(b.try_into().unwrap());
            self.since_load = 0;
            Ok(())
        }
        // As PicoDrive and Genesis Plus GX: the save file's battery is not
        // the whole one.
        fn save_ram(&self) -> Option<Vec<u8>> { None }
        fn load_save_ram(&mut self, _: &[u8]) -> Result<(), slot_retro::CoreError> {
            Err(slot_retro::CoreError::Unsupported("nothing written yet".into()))
        }
        fn whole_battery(&self) -> Option<Vec<u8>> { Some(self.battery.clone()) }
        fn load_whole_battery(&mut self, data: &[u8]) -> Result<(), slot_retro::CoreError> {
            self.battery.copy_from_slice(data);
            Ok(())
        }
        fn av_info(&self) -> slot_retro::AvInfo {
            slot_retro::AvInfo { fps: 60.0, sample_rate: 32768.0 }
        }
    }

    #[test]
    fn after_a_resync_an_n64_game_stays_the_same_on_both_consoles() {
        let (host_wire, guest_wire, clock, _) = late_pair(3);
        let mut host = CartCore { frame: 40, seen: 5, battery: vec![7, 1], since_load: 0, timing: 1 };
        let mut guest = CartCore { frame: 90, seen: 8, battery: vec![9, 4], since_load: 0, timing: 1 };
        let mut h = LinkPlay::begin_with(&mut host, Role::Host, LinkKind::Cable, host_wire, true).unwrap();
        let mut g = LinkPlay::begin_with(&mut guest, Role::Join, LinkKind::Cable, guest_wire, true).unwrap();
        for turn in 0..1500u64 {
            clock.fetch_add(1, Ordering::Relaxed);
            // Something only Join's console has.
            if turn == 300 { guest.seen ^= 1; }
            assert!(!matches!(h.frame(&mut host, host_press(turn)), Frame::Failed(_)));
            assert!(!matches!(g.frame(&mut guest, guest_press(turn)), Frame::Failed(_)));
        }
        assert_eq!(h.sync.as_ref().unwrap().resyncs(), 1, "brought back once, and for good");
        assert_eq!(host.frame - host.since_load, guest.frame - guest.since_load, "both loaded the same frame");
    }

    #[test]
    fn join_plays_with_hosts_battery_and_gets_their_own_back() {
        for rollback in [false, true] {
            for (hosts, joins) in [([7, 1], [9, 4]), ([7, 1], [0, 0]), ([0, 0], [9, 4])] {
                let (host_wire, guest_wire, clock, _) = late_pair(3);
                let mut host = CartCore { frame: 40, seen: 5, battery: hosts.to_vec(), since_load: 0, timing: 0 };
                let mut guest = CartCore { frame: 90, seen: 8, battery: joins.to_vec(), since_load: 0, timing: 0 };
                let own = battery::capture(&mut guest, true).unwrap();
                let mut h = LinkPlay::begin_with(&mut host, Role::Host, LinkKind::Cable, host_wire, true)
                    .unwrap().with_rollback(rollback);
                let mut g = LinkPlay::begin_with(&mut guest, Role::Join, LinkKind::Cable, guest_wire, true)
                    .unwrap().with_rollback(rollback);
                for turn in 0..900u64 {
                    clock.fetch_add(1, Ordering::Relaxed);
                    assert!(!matches!(h.frame(&mut host, host_press(turn)), Frame::Failed(_)));
                    assert!(!matches!(g.frame(&mut guest, guest_press(turn)), Frame::Failed(_)));
                }
                assert!(host.frame > 400, "they play");
                assert_eq!(h.sync.as_ref().unwrap().resyncs(), 0, "same records, no drift");
                assert_eq!(guest.battery[0], hosts[0], "Join reads Host's records");
                battery::restore(&mut guest, &own, true).unwrap();
                assert_eq!((guest.frame, guest.battery), (90, joins.to_vec()), "Join's own game is whole");
            }
        }
    }

    #[test]
    fn step_by_step_waits_on_the_same_slow_link_and_plays_the_same_game() {
        let (host_wire, guest_wire, clock, _) = late_pair(6);
        let (mut host, mut guest) = (InputCore::new(), InputCore::new());
        let mut h = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable, host_wire).unwrap().with_rollback(false);
        let mut g = LinkPlay::begin(&mut guest, Role::Join, LinkKind::Cable, guest_wire).unwrap();
        assert!(!h.rollback_on());
        let (ran_h, _) = play(&mut h, &mut host, &mut g, &mut guest, &clock, 0..1500);
        assert!(ran_h < 1300, "step by step had to wait ({ran_h})");
        same_history(&host, &guest, confirmed(&h).min(confirmed(&g)));
    }

    #[test]
    fn a_rollback_console_and_a_step_by_step_one_play_together() {
        let (host_wire, guest_wire, clock, _) = late_pair(3);
        let (mut host, mut guest) = (InputCore::new(), InputCore::new());
        let mut h = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable, host_wire).unwrap().with_rollback(true);
        let mut g = LinkPlay::begin(&mut guest, Role::Join, LinkKind::Cable, guest_wire).unwrap();
        play(&mut h, &mut host, &mut g, &mut guest, &clock, 0..1200);
        same_history(&host, &guest, confirmed(&h).min(confirmed(&g)));
        assert_eq!(h.sync.as_ref().unwrap().resyncs(), 0);
    }

    #[test]
    fn with_rollback_a_drift_is_still_found_and_brought_back_to_hosts_state() {
        let (host_wire, guest_wire, clock, _) = late_pair(4);
        let (mut host, mut guest) = (InputCore::new(), InputCore::new());
        let mut h = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable, host_wire).unwrap().with_rollback(true);
        let mut g = LinkPlay::begin(&mut guest, Role::Join, LinkKind::Cable, guest_wire).unwrap().with_rollback(true);
        // Join's console goes its own way (a core that is not deterministic).
        guest.drift_at = Some(150);
        let mut turn = 0;
        while g.sync.as_ref().unwrap().resyncs() == 0 {
            play(&mut h, &mut host, &mut g, &mut guest, &clock, turn..turn + 1);
            turn += 1;
            assert!(turn < 2000, "the drift was found");
        }
        let from = g.last_resync.unwrap();
        play(&mut h, &mut host, &mut g, &mut guest, &clock, turn..turn + 800);
        assert_eq!(g.sync.as_ref().unwrap().resyncs(), 1, "no second resync once together");
        let upto = confirmed(&h).min(confirmed(&g));
        for frame in from + 1..=upto {
            assert_eq!(host.history.get(&frame), guest.history.get(&frame), "frame {frame}");
        }
    }

    #[test]
    fn the_fast_lane_brings_inputs_before_a_slow_tcp_and_both_play_the_same_game() {
        // TCP holds every packet 20 turns (a lost segment sent again).
        let (host_wire, guest_wire, clock) = late_pair_on_loopback(20);
        let (mut host, mut guest) = (InputCore::new(), InputCore::new());
        let mut h = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable, host_wire).unwrap().with_fast_lane();
        let mut g = LinkPlay::begin(&mut guest, Role::Join, LinkKind::Cable, guest_wire).unwrap().with_fast_lane();
        assert!(h.lane.is_some() && g.lane.is_some());
        let mut ran_h = 0;
        for turn in 0..1500 {
            // Loopback datagrams are there at once; give the kernel a moment.
            if turn % 50 == 0 { std::thread::sleep(Duration::from_millis(1)); }
            ran_h += play(&mut h, &mut host, &mut g, &mut guest, &clock, turn..turn + 1).0;
        }
        let (h_first, g_first) = (h.lane.as_ref().unwrap().first, g.lane.as_ref().unwrap().first);
        assert!(h_first > 500 && g_first > 500, "inputs came first by the lane ({h_first}, {g_first})");
        assert!(ran_h > 1300, "step by step did not wait for TCP ({ran_h} of 1500)");
        same_history(&host, &guest, confirmed(&h).min(confirmed(&g)));
        assert_eq!(h.sync.as_ref().unwrap().resyncs(), 0);
    }

    #[test]
    fn rollback_is_not_for_an_mgba_pair() {
        let (host_wire, _guest_wire) = pair();
        let mut host = PairedCore::new(0x11, 0xBAAE187F);
        let h = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable, host_wire).unwrap().with_rollback(true);
        assert!(!h.rollback_on());
    }

    #[test]
    fn mga_link_merges_distinct_host_and_join_saves_before_first_frame() {
        let (host_wire, guest_wire) = pair();
        let (mut host, mut guest) = (PairedCore::new(0x11, 0xBAAE187F),
                                      PairedCore::new(0x22, 0xBAAE187F));
        let mut h = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable, host_wire).unwrap();
        // Never advance Host's blank peer before Join supplies its GBA.
        assert_eq!(h.frame(&mut host, ButtonMask(1)), Frame::Waiting);
        assert_eq!(host.steps, 0);
        let mut g = LinkPlay::begin(&mut guest, Role::Join, LinkKind::Cable, guest_wire).unwrap();
        assert_eq!(h.frame(&mut host, ButtonMask(2)), Frame::Waiting);
        assert_eq!(host.steps, 0);
        let host_local = link_state::local(&host.state, 0).unwrap();
        let guest_local = link_state::local(&host.state, 1).unwrap();
        assert_eq!(host_local[12], 0x11);
        assert_eq!(guest_local[12], 0x22);
        // Join must restore the combined pair before receiving any frame.
        assert_eq!(g.frame(&mut guest, ButtonMask(3)), Frame::Advanced);
        assert_eq!(g.state_bytes, 0);
        assert_eq!(h.frame(&mut host, ButtonMask(4)), Frame::Advanced);
        assert_eq!(host.state, guest.state);
        assert_eq!(host.steps, 1);
        assert_eq!(guest.steps, 1);
    }

    #[test]
    fn real_tcp_mgba_link_preserves_two_distinct_solo_states_and_stops_on_end() {
        use crate::link::net::{Cancel, LabGreeting, TcpLink};
        use std::net::{SocketAddr, TcpListener};
        use std::thread;

        // Exercise actual KMLB/2 + framed TCP + reader/writer threads +
        // Slot's paired-GBA seed exchange and lockstep in ONE test.
        // This does not require a Mac AVD, physical KONKR or a ROM.
        let reserved = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let address: SocketAddr = reserved.local_addr().unwrap();
        drop(reserved);
        let fingerprint = LabGreeting {
            game: *b"AMAE", backend: 1, mode: 1,
            rom_sha256: [0x11; 32], core_sha256: [0x22; 32],
            bios_sha256: [0x33; 32],
        };
        let host_identity = fingerprint.clone();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let server = thread::spawn(move || TcpLink::host_lab_greeted_until(
            "127.0.0.1", address.port(), Duration::from_secs(5),
            &Cancel::new(), &host_identity, || { let _ = ready_tx.send(()); },
        ).unwrap());
        ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();

        let guest_wire = TcpLink::join_lab_greeted(address, &fingerprint).unwrap();
        let host_wire = server.join().unwrap();
        let mut host = PairedCore::new(0x11, 0xBAAE187F);
        let mut guest = PairedCore::new(0x22, 0xBAAE187F);
        let mut h = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable,
            Box::new(host_wire)).unwrap();
        let mut g = LinkPlay::begin(&mut guest, Role::Join, LinkKind::Cable,
            Box::new(guest_wire)).unwrap();
        assert_eq!(host.steps, 0);
        assert_eq!(guest.steps, 0);
        let end = Instant::now() + Duration::from_secs(4);
        while Instant::now() < end && (host.steps == 0 || guest.steps == 0) {
            let a = h.frame(&mut host, ButtonMask(0x01));
            let b = g.frame(&mut guest, ButtonMask(0x02));
            assert!(!matches!(a, Frame::Failed(_)), "Host link failed: {a:?}");
            assert!(!matches!(b, Frame::Failed(_)), "Join link failed: {b:?}");
            thread::sleep(Duration::from_millis(5));
        }
        assert!(host.steps >= 1 && guest.steps >= 1,
            "real TCP peers must both advance after transferring two solo saves");
        assert_eq!(link_state::local(&host.state, 0).unwrap()[12], 0x11);
        assert_eq!(link_state::local(&host.state, 1).unwrap()[12], 0x22);
        assert_eq!(host.state, guest.state);

        g.end(&mut guest);
        // TCP END is delivered asynchronously. Wait for the reader worker to
        // observe it *before* asserting the no-more-frames invariant: valid
        // frames already in flight before End are not unsynchronised solo.
        let stop = Instant::now() + Duration::from_secs(3);
        while Instant::now() < stop &&
            !h.wire.peer_ended() && !h.wire.is_closed() {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(h.wire.peer_ended() || h.wire.is_closed(),
            "TCP End must reach the Host reader");
        let before = host.steps;
        assert!(matches!(h.frame(&mut host, ButtonMask(0)),
            Frame::Failed(LinkError::PeerEnded | LinkError::Disconnected)));
        assert_eq!(host.steps, before, "Host must not run a solo frame after End");
    }

    #[test]
    fn cable_wire_packet_shapes_match_upstream_and_reject_unknown_kinds() {
        assert!(valid_cable_packet_shape(&cable::encode(0, ButtonMask(0))));
        assert!(valid_cable_packet_shape(&cable::ready_packet()));
        assert!(cable::state_packets(&vec![7u8; 60_000]).iter()
            .all(|p| valid_cable_packet_shape(p)));
        assert!(!valid_cable_packet_shape(&[]));
        assert!(!valid_cable_packet_shape(&[0]));
        assert!(!valid_cable_packet_shape(&[3, 0]));
        assert!(!valid_cable_packet_shape(&[4]));
        assert!(!valid_cable_packet_shape(&[1]));
        assert!(!valid_cable_packet_shape(&[2]));
        assert!(!valid_cable_packet_shape(&vec![1u8; MAX_STATE_CHUNK_PACKET + 1]));
    }

    #[test]
    fn malformed_cable_packets_cannot_mutate_or_advance_mgba() {
        for malformed in [
            vec![0u8], vec![3, 0], vec![0xFF], vec![1], vec![2],
            vec![1u8; MAX_STATE_CHUNK_PACKET + 1],
        ] {
            let received = Arc::new(Mutex::new(VecDeque::from([malformed])));
            let sent = Arc::new(Mutex::new(VecDeque::new()));
            let wire: Box<dyn LinkChannel> = Box::new(Wire {recv: received, send: sent});
            let mut core = PairedCore::new(0x44, 0xBAAE187F);
            let before = core.state.clone();
            let mut link = LinkPlay::begin(
                &mut core, Role::Join, LinkKind::Cable, wire).unwrap();
            assert_eq!(link.frame(&mut core, ButtonMask(1)),
                Frame::Failed(LinkError::InvalidState));
            assert_eq!(core.state, before);
            assert_eq!(core.steps, 0);
        }
    }

    #[test]
    fn duplicate_initial_state_end_is_rejected_without_replacing_live_cartridges() {
        let inbound = Arc::new(Mutex::new(VecDeque::<Vec<u8>>::new()));
        let outbound = Arc::new(Mutex::new(VecDeque::<Vec<u8>>::new()));
        let wire: Box<dyn LinkChannel> = Box::new(Wire {
            recv: inbound.clone(), send: outbound,
        });
        let mut host = PairedCore::new(0x11, 0xBAAE187F);
        let before = host.state.clone();
        let mut link = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable, wire).unwrap();
        let guest = PairedCore::new(0x22, 0xBAAE187F);
        let guest_state = link_state::local(&guest.state, 1).unwrap();
        let initial = cable::state_packets(&guest_state);
        assert_eq!(initial.len(), 1, "fixture must use one final packet");
        let mut queue = inbound.lock().unwrap();
        queue.push_back(initial[0].clone());
        queue.push_back(initial[0].clone());
        drop(queue);
        assert_eq!(link.frame(&mut host, ButtonMask(0)),
            Frame::Failed(LinkError::InvalidState));
        assert_eq!(host.steps, 0);
        assert_eq!(host.state, before,
            "a repeated initial STATE_END cannot rewrite both GBAs");
        assert_eq!(link.frame(&mut host, ButtonMask(0)),
            Frame::Failed(LinkError::InvalidState));
    }

    #[test]
    fn mga_link_rejects_guest_with_different_bios_without_replacing_host() {
        let (host_wire, guest_wire) = pair();
        let (mut host, mut guest) = (PairedCore::new(0x11, 0xBAAE187F),
                                      PairedCore::new(0x22, 0xA6473709));
        let before = host.state.clone();
        let mut h = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable, host_wire).unwrap();
        let _g = LinkPlay::begin(&mut guest, Role::Join, LinkKind::Cable, guest_wire).unwrap();
        assert_eq!(h.frame(&mut host, ButtonMask(0)), Frame::Failed(LinkError::BiosMismatch));
        assert_eq!(host.state, before);
        assert_eq!(host.steps, 0);
    }

    #[test]
    fn a_pair_that_drifts_apart_is_brought_back_to_hosts() {
        let (host_wire, guest_wire) = pair();
        let (mut host, mut guest) = (PairedCore::new(0x11, 0xBAAE187F),
                                      PairedCore::new(0x22, 0xBAAE187F));
        let mut h = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable, host_wire).unwrap();
        let mut g = LinkPlay::begin(&mut guest, Role::Join, LinkKind::Cable, guest_wire).unwrap();
        let mut drifted = false;
        for _ in 0..4000 {
            let a = h.frame(&mut host, ButtonMask(1));
            let b = g.frame(&mut guest, ButtonMask(2));
            assert!(!matches!(a, Frame::Failed(_)), "Host failed: {a:?}");
            assert!(!matches!(b, Frame::Failed(_)), "Join failed: {b:?}");
            if !drifted && guest.steps == 50 {
                // Something only Join's pair has: a silent desync.
                let last = guest.state.len() - 1;
                guest.state[last] ^= 0x5A;
                drifted = true;
            }
            if h.sync.as_ref().unwrap().resyncs() == 1 && g.sync.as_ref().unwrap().resyncs() == 1 {
                break;
            }
        }
        assert!(drifted);
        assert_eq!(h.sync.as_ref().unwrap().resyncs(), 1, "Host resent its pair once");
        assert_eq!(g.sync.as_ref().unwrap().resyncs(), 1, "Join took it once");
        assert_eq!(host.state, guest.state, "both hold Host's pair again");
        // And they stay together: no second resync.
        for _ in 0..600 {
            h.frame(&mut host, ButtonMask(1));
            g.frame(&mut guest, ButtonMask(2));
        }
        assert_eq!(g.sync.as_ref().unwrap().resyncs(), 1);
        assert_eq!(host.state, guest.state);
    }

    #[test]
    fn mga_link_pairs_two_bios_when_each_gba_keeps_its_own_players() {
        // One console with the official BIOS, the other with a DS dump (or
        // none): each GBA's state carries its own player's BIOS checksum.
        let (host_wire, guest_wire) = pair();
        let (mut host, mut guest) = (PairedCore::new(0x11, 0xBAAE187F),
                                      PairedCore::new(0x22, 0xA6473709));
        let mut h = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable, host_wire)
            .unwrap().without_bios_check();
        assert_eq!(h.frame(&mut host, ButtonMask(1)), Frame::Waiting);
        let mut g = LinkPlay::begin(&mut guest, Role::Join, LinkKind::Cable, guest_wire)
            .unwrap().without_bios_check();
        assert_eq!(h.frame(&mut host, ButtonMask(2)), Frame::Waiting);
        assert_eq!(link_state::local(&host.state, 0).unwrap()[12], 0x11);
        assert_eq!(link_state::local(&host.state, 1).unwrap()[12], 0x22);
        assert_eq!(g.frame(&mut guest, ButtonMask(3)), Frame::Advanced);
        assert_eq!(h.frame(&mut host, ButtonMask(4)), Frame::Advanced);
        assert_eq!(host.state, guest.state);
        assert_eq!((host.steps, guest.steps), (1, 1));
    }

    #[test]
    fn gpsp_netpacket_carries_both_cable_and_wireless_without_input_replay() {
        for mode in [LinkKind::Cable, LinkKind::Wireless] {
            let (hw, gw) = pair();
            let (mut host, mut guest) = (NetworkCore::new(), NetworkCore::new());
            let mut h = LinkPlay::begin(&mut host, Role::Host, mode, hw).unwrap();
            let mut g = LinkPlay::begin(&mut guest, Role::Join, mode, gw).unwrap();
            assert!(host.began && guest.began);
            assert_eq!(h.mode(), mode);
            assert_eq!(g.mode(), mode);
            assert_eq!(h.frame(&mut host, ButtonMask(10)), Frame::Advanced);
            assert_eq!(g.frame(&mut guest, ButtonMask(11)), Frame::Advanced);
            assert_eq!(guest.received, 1, "mode={mode:?} must deliver host netpacket");
            assert_eq!(h.frame(&mut host, ButtonMask(12)), Frame::Advanced);
            assert_eq!(host.received, 1, "mode={mode:?} must deliver guest netpacket");
            h.end(&mut host);
            g.end(&mut guest);
            assert!(host.ended && guest.ended);
        }
    }

    #[test]
    fn host_and_guest_share_exact_snapshot_before_linked_frames() {
        let mut host = MockCore::new();
        let mut guest = MockCore::new();
        for _ in 0..9 { host.run_frame(ButtonMask(0)); }
        let (host_wire, guest_wire) = pair();
        let mut h = LinkPlay::begin(&mut host, Role::Host, LinkKind::Cable, host_wire).unwrap();
        let mut g = LinkPlay::begin(&mut guest, Role::Join, LinkKind::Cable, guest_wire).unwrap();
        assert_eq!(g.frame(&mut guest, ButtonMask(1)), Frame::Advanced);
        assert_eq!(h.frame(&mut host, ButtonMask(2)), Frame::Advanced);
        assert_eq!(host.serialize().unwrap(), guest.serialize().unwrap());
        for _ in 0..3 {
            let _ = g.frame(&mut guest, ButtonMask(1));
            let _ = h.frame(&mut host, ButtonMask(2));
        }
        assert_eq!(host.serialize().unwrap(), guest.serialize().unwrap());
        h.end(&mut host);
        g.end(&mut guest);
    }

    #[test]
    fn lost_gpsp_peer_never_advances_after_disconnect_in_either_serial_mode() {
        for mode in [LinkKind::Cable, LinkKind::Wireless] {
            let (wire, closed, _peer_ended, sent_end) = fault_wire();
            let mut core = NetworkCore::new();
            let mut link = LinkPlay::begin(&mut core, Role::Join, mode, wire).unwrap();
            assert!(core.channel.is_active());
            assert_eq!(link.frame(&mut core, ButtonMask(1)), Frame::Advanced);
            let before = core.serialize().unwrap();
            closed.store(true, Ordering::SeqCst);
            for _ in 0..3 {
                assert_eq!(link.frame(&mut core, ButtonMask(2)),
                    Frame::Failed(LinkError::Disconnected));
                assert_eq!(core.serialize().unwrap(), before,
                    "a disconnected gpSP {mode:?} core must not emulate a solo frame");
            }
            link.end(&mut core);
            assert!(core.ended);
            assert!(sent_end.load(Ordering::SeqCst));
            assert!(!core.channel.is_active());
        }
    }

    #[test]
    fn ended_mgba_peer_keeps_both_cartridges_unchanged_until_safe_eject() {
        let (wire, _closed, peer_ended, sent_end) = fault_wire();
        let mut core = PairedCore::new(0x42, 0xBAAE187F);
        let mut link = LinkPlay::begin(&mut core, Role::Host, LinkKind::Cable, wire).unwrap();
        let before = core.serialize().unwrap();
        assert_eq!(link.frame(&mut core, ButtonMask(1)), Frame::Waiting);
        peer_ended.store(true, Ordering::SeqCst);
        assert_eq!(link.frame(&mut core, ButtonMask(1)),
            Frame::Failed(LinkError::PeerEnded));
        assert_eq!(link.frame(&mut core, ButtonMask(1)),
            Frame::Failed(LinkError::PeerEnded));
        assert_eq!(core.serialize().unwrap(), before);
        assert_eq!(core.steps, 0);
        link.end(&mut core);
        assert!(sent_end.load(Ordering::SeqCst));
    }

    #[test]
    fn empty_network_does_not_advance_guest_or_serialize_bad_state() {
        let mut core = MockCore::new();
        let (wire, _other) = pair();
        let mut link = LinkPlay::begin(&mut core, Role::Join, LinkKind::Cable, wire).unwrap();
        let before = core.serialize().unwrap();
        assert_eq!(link.frame(&mut core, ButtonMask(1)), Frame::Waiting);
        assert_eq!(before, core.serialize().unwrap());
    }
}
