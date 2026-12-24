//! Rollback for home-console Multiplayer, as RetroArch's netplay.
//!
//! Step by step (the default), a console waits at each frame until the other
//! player's input for it has arrived. With rollback it runs on: the other
//! player's input is guessed (the last one that arrived, as RetroArch's
//! "simulated input"), the state before that frame is kept, and when the
//! real input comes and differs, the console goes back to that state and
//! runs the frames again with it, without their sound. Only the frame shown
//! last is drawn, so a wrong guess shows as a short jump, not a wait.
//!
//! Purely local: the packets are the same as step by step, so the other
//! console may play either way. The desync check hashes only states whose
//! inputs are all known, which are the same on both consoles.
use std::collections::BTreeMap;
use std::time::Instant;

use slot_retro::{ButtonMask, RetroCore};

use crate::link::battery;
use crate::link::cable::Cable;
use crate::link::resync as link_sync;

/// At most this many frames run ahead of the other player's input
/// (RetroArch keeps up to its input_latency_frames range plus a few).
pub const MAX_FRAMES: u64 = 8;
/// Never fewer, even on a slow core: two frames still hide most jitter.
const MIN_FRAMES: u64 = 2;
/// The frame and the frames run again must fit in one frame of 60 Hz, with
/// room for drawing: frames ahead = this budget / the cost of one frame.
const REPLAY_BUDGET_US: u64 = 12_000;

#[derive(Debug, PartialEq, Eq)]
pub enum RunError {
    /// A state could not be saved or loaded, or a frame lost its input.
    State,
}

pub struct Rollback {
    /// The first frame whose other player's input has not arrived; every
    /// frame before it was run with real inputs.
    confirmed: u64,
    /// The state before each frame from `confirmed` to the current one.
    ring: BTreeMap<u64, Vec<u8>>,
    /// The other player's input each of those frames was run with.
    used: BTreeMap<u64, ButtonMask>,
    /// The other player's last real input: the guess for the next frames.
    guess: ButtonMask,
    /// A frame's cost with its state kept, averaged (microseconds).
    frame_us: u64,
    rollbacks: u64,
    replayed: u64,
    ahead_max: u64,
    /// The states kept have the battery behind them (battery.rs).
    battery: bool,
}

impl Rollback {
    pub fn new(cable: &Cable, battery: bool) -> Self {
        Rollback {
            confirmed: cable.frame(), ring: BTreeMap::new(), used: BTreeMap::new(),
            guess: ButtonMask::default(), frame_us: 1_500,
            rollbacks: 0, replayed: 0, ahead_max: 0, battery,
        }
    }

    pub fn confirmed(&self) -> u64 { self.confirmed }

    /// How many frames may run ahead of the other player's input now.
    pub fn window(&self) -> u64 {
        (REPLAY_BUDGET_US / self.frame_us.max(1)).clamp(MIN_FRAMES, MAX_FRAMES)
    }

    /// For the five-second link log: rollbacks, frames run again, most
    /// frames ahead; then counts again from zero.
    pub fn take_counts(&mut self) -> (u64, u64, u64) {
        let out = (self.rollbacks, self.replayed, self.ahead_max);
        self.rollbacks = 0;
        self.replayed = 0;
        self.ahead_max = 0;
        out
    }

    /// Join took Host's state at `frame`: nothing before it counts now.
    pub fn restart_at(&mut self, frame: u64) {
        self.confirmed = frame;
        self.ring.clear();
        self.used.clear();
    }

    fn note_cost(&mut self, us: u64) {
        self.frame_us = (self.frame_us * 7 + us) / 8;
    }

    /// Takes the other player's inputs that arrived: frames run with a wrong
    /// guess are run again from the state before the first of them. The
    /// states that became final are hashed when `due` (desync check).
    pub fn settle(&mut self, cable: &mut Cable, core: &mut dyn RetroCore,
                  due: &dyn Fn(u64) -> bool, hashes: &mut Vec<(u64, u64)>) -> Result<(), RunError> {
        let current = cable.frame();
        let before = self.confirmed;
        let mut wrong = None;
        while self.confirmed < current {
            let frame = self.confirmed;
            let Some(real) = cable.remote_at(frame) else { break };
            if wrong.is_none() && self.used.get(&frame) != Some(&real) { wrong = Some(frame); }
            self.guess = real;
            self.confirmed += 1;
        }
        let after = self.confirmed;
        match wrong {
            None => {
                for frame in before + 1..=after {
                    if !due(frame) { continue; }
                    let hash = if frame == current {
                        link_sync::state_hash(&battery::capture(core, self.battery).map_err(|_| RunError::State)?, self.battery)
                    } else {
                        link_sync::state_hash(self.ring.get(&frame).ok_or(RunError::State)?, self.battery)
                    };
                    hashes.push((frame, hash));
                }
            }
            Some(first) => {
                // States up to the first wrong frame were right.
                for frame in before + 1..=first {
                    if due(frame) {
                        let state = self.ring.get(&frame).ok_or(RunError::State)?;
                        hashes.push((frame, link_sync::state_hash(state, self.battery)));
                    }
                }
                let started = Instant::now();
                let state = self.ring.get(&first).ok_or(RunError::State)?;
                battery::restore(core, state, self.battery).map_err(|_| RunError::State)?;
                for frame in first..current {
                    if frame > first {
                        let hash_it = frame <= after && due(frame);
                        let keep = frame >= after;
                        if hash_it || keep {
                            let state = battery::capture(core, self.battery).map_err(|_| RunError::State)?;
                            if hash_it { hashes.push((frame, link_sync::state_hash(&state, self.battery))); }
                            if keep { self.ring.insert(frame, state); }
                        }
                    }
                    let theirs = cable.remote_at(frame).unwrap_or(self.guess);
                    self.used.insert(frame, theirs);
                    let mine = cable.local_at(frame).ok_or(RunError::State)?;
                    let (p0, p1) = cable.ports(mine, theirs);
                    core.run_frame_linked(p0, p1);
                    self.replayed += 1;
                }
                // The frames run again were heard already, with the guess.
                core.discard_audio();
                self.rollbacks += 1;
                if after == current && due(current) {
                    let state = battery::capture(core, self.battery).map_err(|_| RunError::State)?;
                    hashes.push((current, link_sync::state_hash(&state, self.battery)));
                }
                let frames = current - first;
                if frames > 0 {
                    let us = started.elapsed().as_micros().min(u64::MAX as u128) as u64;
                    self.note_cost(us / frames);
                }
            }
        }
        self.ring = self.ring.split_off(&after);
        self.used = self.used.split_off(&after);
        cable.forget_before(after);
        Ok(())
    }

    /// Runs the current frame: with the other player's real input when it
    /// is here, else with the guess while fewer than `window` frames are
    /// ahead. Ok(false): too far ahead, wait for the other console.
    pub fn run(&mut self, cable: &mut Cable, core: &mut dyn RetroCore,
               due: &dyn Fn(u64) -> bool, hashes: &mut Vec<(u64, u64)>) -> Result<bool, RunError> {
        let current = cable.frame();
        let ahead = current - self.confirmed;
        let real = cable.remote_at(current);
        if real.is_none() && ahead >= self.window() { return Ok(false); }
        let mine = cable.local_at(current).ok_or(RunError::State)?;
        match real {
            Some(theirs) if ahead == 0 => {
                let (p0, p1) = cable.ports(mine, theirs);
                core.run_frame_linked(p0, p1);
                self.guess = theirs;
                self.confirmed = current + 1;
                cable.forget_before(self.confirmed);
                if due(current + 1) {
                    let state = battery::capture(core, self.battery).map_err(|_| RunError::State)?;
                    hashes.push((current + 1, link_sync::state_hash(&state, self.battery)));
                }
            }
            _ => {
                let started = Instant::now();
                let state = battery::capture(core, self.battery).map_err(|_| RunError::State)?;
                self.ring.insert(current, state);
                let theirs = real.unwrap_or(self.guess);
                self.used.insert(current, theirs);
                let (p0, p1) = cable.ports(mine, theirs);
                core.run_frame_linked(p0, p1);
                let us = started.elapsed().as_micros().min(u64::MAX as u128) as u64;
                self.note_cost(us);
                self.ahead_max = self.ahead_max.max(ahead + 1);
            }
        }
        Ok(true)
    }
}
