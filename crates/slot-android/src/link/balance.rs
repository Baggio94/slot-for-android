//! Keeps two linked home consoles at the same frame at the same moment, as
//! GGPO's time sync.
//!
//! Each console measures how far its own frame is past the newest input the
//! other one sent ("its advantage") and tells the other every half second.
//! In step, both see the same advantage. When one started earlier (the Join
//! console, which starts as soon as Host's state arrives), it is ahead by
//! the difference: with Rollback it guessed and corrected the other's input
//! every frame (about 26 rollbacks a second measured on two KONKRs), step by
//! step the other one waited at every frame. The console ahead then waits
//! one frame, once, and both measure again: a short pause at the start of
//! the game, then nothing more unless a console drifts.
//!
//! The newest input of a console is its frame plus its input delay, and the
//! two delays may differ step by step (1 and 5 frames seen on Mario Kart
//! Super Circuit): each report carries its sender's delay, taken out on the
//! other side.
use crate::link::lane::KIND_LANE;

/// The cable packet that carries a console's advantage (quarter frames).
pub const KIND_BALANCE: u8 = KIND_LANE + 1;
pub const BALANCE_PACKET_LEN: usize = 4;
/// Half a second between two reports.
const REPORT_EVERY: u64 = 30;
/// After a wait, both advantages are measured again for this long.
const SETTLE_FRAMES: u64 = 90;
/// Ahead of the middle by a whole frame (quarter frames): wait one frame.
const WAIT_AT_Q: i32 = 4;
/// Averaged over about eight frames, never one late packet.
const AVERAGE: i32 = 8;

/// The advantage (quarter frames) and the sender's input delay (frames).
pub fn balance_packet(advantage_q: i32, delay: u64) -> [u8; BALANCE_PACKET_LEN] {
    let value = advantage_q.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    let bytes = value.to_le_bytes();
    [KIND_BALANCE, bytes[0], bytes[1], delay.min(255) as u8]
}

pub fn read_balance_packet(buf: &[u8]) -> Option<(i32, u64)> {
    if buf.len() != BALANCE_PACKET_LEN || buf[0] != KIND_BALANCE { return None; }
    Some((i32::from(i16::from_le_bytes([buf[1], buf[2]])), u64::from(buf[3])))
}

#[derive(Default)]
pub struct Balance {
    /// This console's advantage, averaged, in quarter frames.
    mine: Option<i32>,
    /// The other console's, as it last told, and its input delay then.
    theirs: Option<(i32, u64)>,
    /// This console's input delay at its last frame.
    delay: u64,
    last_frame: Option<u64>,
    next_report: u64,
    /// No wait before this frame (start, and after each wait).
    quiet_until: u64,
    /// Frames waited, for the five-second link log.
    pub waits: u64,
}

impl Balance {
    pub fn new(frame: u64) -> Self {
        Balance { quiet_until: frame + SETTLE_FRAMES, next_report: frame + REPORT_EVERY, ..Balance::default() }
    }

    /// Once a frame: `frame` about to run, `newest` the newest frame of the
    /// other console's input that arrived, `delay` this console's input delay.
    pub fn observe(&mut self, frame: u64, newest: Option<u64>, delay: u64) {
        if self.last_frame == Some(frame) { return; }
        self.last_frame = Some(frame);
        self.delay = delay;
        let Some(newest) = newest else { return };
        let sample = ((frame as i64 - newest as i64).clamp(-1000, 1000) * 4) as i32;
        self.mine = Some(match self.mine {
            None => sample,
            Some(mine) => (mine * (AVERAGE - 1) + sample) / AVERAGE,
        });
    }

    /// The packet to send now, every half second.
    pub fn report(&mut self, frame: u64) -> Option<[u8; BALANCE_PACKET_LEN]> {
        if frame < self.next_report { return None; }
        let mine = self.mine?;
        self.next_report = frame + REPORT_EVERY;
        Some(balance_packet(mine, self.delay))
    }

    pub fn heard(&mut self, theirs: i32, their_delay: u64) {
        self.theirs = Some((theirs, their_delay));
    }

    /// True once when this console is a whole frame ahead of the middle of
    /// the two: it waits that frame, then both measure again.
    pub fn should_wait(&mut self, frame: u64) -> Option<i32> {
        if frame < self.quiet_until { return None; }
        let (Some(mine), Some((theirs, their_delay))) = (self.mine, self.theirs) else { return None };
        // Each advantage counts the other's delay: take both out.
        let mine = mine + 4 * their_delay.min(64) as i32;
        let theirs = theirs + 4 * self.delay.min(64) as i32;
        let ahead_q = (mine - theirs) / 2;
        if ahead_q < WAIT_AT_Q { return None; }
        self.quiet_until = frame + SETTLE_FRAMES;
        self.mine = None;
        self.theirs = None;
        self.waits += 1;
        Some(ahead_q)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `lag`: how far the newest input of the other console is behind this
    /// one's frame; `delay`: this console's input delay.
    fn run(balance: &mut Balance, from: u64, to: u64, lag: i64, delay: u64) {
        for frame in from..to {
            balance.observe(frame, u64::try_from(frame as i64 - lag).ok(), delay);
        }
    }

    fn told(b: &mut Balance, frame: u64) -> (i32, u64) {
        read_balance_packet(&b.report(frame).unwrap()).unwrap()
    }

    #[test]
    fn a_report_reads_back() {
        for value in [-9, 0, 5, 4000] {
            assert_eq!(read_balance_packet(&balance_packet(value, 3)), Some((value, 3)));
        }
        assert_eq!(read_balance_packet(&[KIND_BALANCE, 1, 0]), None);
    }

    #[test]
    fn consoles_in_step_never_wait() {
        let mut a = Balance::new(0);
        run(&mut a, 1, 200, 1, 1);
        a.heard(4, 1);
        assert_eq!(a.should_wait(200), None);
    }

    #[test]
    fn the_console_ahead_waits_one_frame_then_measures_again() {
        let mut join = Balance::new(0);
        let mut host = Balance::new(0);
        run(&mut join, 1, 200, 3, 1);
        run(&mut host, 1, 200, 0, 1);
        let (h, hd) = told(&mut host, 200);
        let (j, jd) = told(&mut join, 200);
        join.heard(h, hd);
        host.heard(j, jd);
        assert_eq!(host.should_wait(200), None, "the console behind runs on");
        assert_eq!(join.should_wait(200), Some(6), "a frame and a half ahead of the middle");
        assert_eq!(join.should_wait(201), None, "once, then it measures again");
        join.heard(0, 1);
        run(&mut join, 201, 400, 3, 1);
        assert_eq!(join.should_wait(250), None, "quiet while it settles");
        assert!(join.should_wait(400).is_some(), "still ahead after settling: one more frame");
        assert_eq!(join.waits, 2);
    }

    #[test]
    fn consoles_in_step_with_other_delays_never_wait() {
        // In step at the same frame; the newest input of each is the
        // other's frame plus its delay (1 here, 5 there), then a frame late.
        let mut a = Balance::new(0);
        let mut b = Balance::new(0);
        run(&mut a, 10, 200, -5 + 1, 1);
        run(&mut b, 10, 200, -1 + 1, 5);
        let (x, xd) = told(&mut a, 200);
        let (y, yd) = told(&mut b, 200);
        a.heard(y, yd);
        b.heard(x, xd);
        assert_eq!(a.should_wait(200), None);
        assert_eq!(b.should_wait(200), None, "a longer delay is not an advance");
    }

    #[test]
    fn nothing_before_the_first_reports() {
        let mut a = Balance::new(0);
        run(&mut a, 1, 200, 5, 1);
        assert_eq!(a.should_wait(200), None, "the other console has not told yet");
        assert_eq!(Balance::new(0).report(100), None, "nothing measured, nothing sent");
    }
}
