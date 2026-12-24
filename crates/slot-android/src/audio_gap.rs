//! A game the device can't keep at full speed makes less sound than the
//! speaker plays, which ran dry over and over: a crackle. While that lasts,
//! and only then, each frame's sound is made longer without changing its
//! pitch: a stretch of a few milliseconds is played twice, joined where the
//! wave looks the same. A game at full speed is never touched.

use std::time::Instant;

/// At 48 kHz (ra_sync::OUTPUT_RATE): the join's crossfade, 5 ms, and the
/// lengths that may be repeated, 2.5 to 10 ms.
const JOIN: usize = 240;
const SHORTEST: usize = 120;
const LONGEST: usize = 480;
/// How long the game's speed is averaged over.
const WINDOW_S: f64 = 0.4;
/// Slower than this, the sound no longer keeps up (Dynamic Rate Control
/// makes up half a percent by itself).
const SLOW: f64 = 1.03;
const STEADY: f64 = 1.005;
/// Below two thirds of full speed a wave repeated more sounds worse than
/// the gaps it would fill.
const MOST: f64 = 1.5;
/// A longer wait is a pause, not a slow game.
const PAUSE_S: f64 = 0.3;

#[derive(Debug, Default)]
pub struct GapFill {
    real_s: f64,
    played_s: f64,
    /// Output frames still to add.
    owed: f64,
    active: bool,
    /// When the last picture's work began, and the game time it ran.
    began: Option<Instant>,
    ran_s: f64,
    waited_s: f64,
    mono: Vec<f32>,
}

impl GapFill {
    pub fn reset(&mut self) {
        self.real_s = 0.0;
        self.played_s = 0.0;
        self.owed = 0.0;
        self.active = false;
        self.waited_s = 0.0;
    }

    /// A picture's work begins: `alone` when the game plays at its own
    /// speed, neither linked nor in Fast Forward.
    pub fn begin(&mut self, now: Instant, alone: bool) {
        let elapsed = self.began.replace(now).map(|at| (now - at).as_secs_f64());
        let ran = std::mem::take(&mut self.ran_s);
        match elapsed {
            // A picture without a frame of the game (120 Hz screens): its
            // time counts with the next one's.
            Some(elapsed) if alone && ran <= 0.0 => self.waited_s += elapsed,
            Some(elapsed) if alone => {
                let waited = std::mem::take(&mut self.waited_s);
                self.observe(waited + elapsed, ran);
            }
            _ => self.reset(),
        }
    }

    /// The game ran `game_s` of its time for this picture.
    pub fn ran(&mut self, game_s: f64) { self.ran_s = game_s; }

    /// `elapsed_s` went by, in which the game ran `played_s` of its time.
    pub fn observe(&mut self, elapsed_s: f64, played_s: f64) {
        if !(0.0..PAUSE_S).contains(&elapsed_s) { return self.reset(); }
        let keep = (1.0 - elapsed_s / WINDOW_S).max(0.0);
        self.real_s = self.real_s * keep + elapsed_s;
        self.played_s = self.played_s * keep + played_s;
    }

    /// How many times slower than real time the game runs (1.0: full speed).
    fn slowness(&self) -> f64 {
        // Not known before a good part of the window went by.
        if self.real_s < WINDOW_S / 2.0 || self.played_s <= 0.0 { return 1.0; }
        self.real_s / self.played_s
    }

    /// One frame's interleaved stereo `pcm`, made longer into `out` when the
    /// game is slow and its sound runs out (`queued` of `capacity` frames
    /// wait before the speaker). False: play `pcm` as it is.
    pub fn stretch(&mut self, pcm: &[i16], queued: usize, capacity: usize, out: &mut Vec<i16>) -> bool {
        let slowness = self.slowness();
        self.active = if self.active {
            slowness > STEADY && queued * 4 <= capacity * 3
        } else {
            slowness > SLOW && queued * 2 < capacity
        };
        let frames = pcm.len() / 2;
        if !self.active || frames < SHORTEST * 2 + JOIN {
            self.owed = 0.0;
            return false;
        }
        // A little more than what is missing: the queue fills up again.
        self.owed = (self.owed + frames as f64 * (slowness.min(MOST) - 1.0 + SLOW - 1.0))
            .min(LONGEST as f64 * 2.0);
        if self.owed < SHORTEST as f64 { return false; }
        self.mono.clear();
        self.mono.extend(pcm.chunks_exact(2).map(|p| f32::from(p[0]) + f32::from(p[1])));
        // About what is owed: always the shortest one would never catch up.
        let longest = LONGEST.min(frames - JOIN).min((self.owed * 1.5) as usize).max(SHORTEST);
        let shortest = ((self.owed * 0.6) as usize).clamp(SHORTEST, (longest * 3 / 4).max(SHORTEST));
        let Some((at, length)) = best_repeat(&self.mono, shortest, longest) else { return false };
        out.clear();
        out.reserve(pcm.len() + length * 2);
        out.extend_from_slice(&pcm[..at * 2]);
        // From what follows `at` into what followed one `length` before.
        let back = at - length;
        for i in 0..JOIN {
            let gain = (i as f32 + 0.5) / JOIN as f32;
            for side in 0..2 {
                let (next, again) = (f32::from(pcm[(at + i) * 2 + side]), f32::from(pcm[(back + i) * 2 + side]));
                out.push((next + (again - next) * gain).round() as i16);
            }
        }
        out.extend_from_slice(&pcm[(back + JOIN) * 2..frames * 2]);
        self.owed -= length as f64;
        true
    }
}

/// Where (`at`) and how far back (`length`) the wave goes on most alike.
fn best_repeat(mono: &[f32], shortest: usize, longest: usize) -> Option<(usize, usize)> {
    let last = mono.len().checked_sub(JOIN)?;
    let mut best: Option<(f32, usize, usize)> = None;
    for length in (shortest..=longest.min(last)).step_by(2) {
        // The start, the middle and the end of the frame.
        for at in [length, (length + last) / 2, last] {
            let (next, again) = (&mono[at..at + JOIN], &mono[at - length..at - length + JOIN]);
            let (mut both, mut energy) = (0.0f32, 1.0f32);
            for (a, b) in next.iter().zip(again).step_by(2) {
                both += a * b;
                energy += a * a + b * b;
            }
            // 1 for the same wave, 0 for unrelated ones.
            let alike = 2.0 * both / energy;
            if best.is_none_or(|(score, ..)| alike > score) { best = Some((alike, at, length)); }
        }
    }
    best.map(|(_, at, length)| (at, length))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;
    const FRAME: usize = 800;

    fn tone(hz: f64, from: usize) -> Vec<i16> {
        (from..from + FRAME).flat_map(|n| {
            let v = ((n as f64 / RATE * hz * std::f64::consts::TAU).sin() * 12_000.0) as i16;
            [v, v / 2]
        }).collect()
    }

    /// A game at `speed`, its queue drained in real time: what was played,
    /// and how many times the speaker found nothing.
    fn play(speed: f64, hz: f64, fill: bool) -> (Vec<i16>, usize) {
        let (mut gap, mut out, mut heard) = (GapFill::default(), Vec::new(), Vec::new());
        let (mut queued, mut dry) = (768.0f64, 0);
        let step = FRAME as f64 / RATE;
        for n in 0..300 {
            gap.observe(step / speed, step);
            queued -= FRAME as f64 / speed;
            if queued < 0.0 {
                // The first quarter second is needed to notice.
                if n > 30 { dry += 1; }
                queued = 0.0;
            }
            let pcm = tone(hz, n * FRAME);
            let longer = fill && gap.stretch(&pcm, queued as usize, 1_536, &mut out);
            let made = if longer { &out } else { &pcm };
            queued += made.len() as f64 / 2.0;
            heard.extend_from_slice(made);
        }
        (heard, dry)
    }

    #[test]
    fn a_game_at_full_speed_is_never_touched() {
        for speed in [1.0, 0.996, 1.01] {
            let (heard, _) = play(speed, 440.0, true);
            assert_eq!(heard, (0..300).flat_map(|n| tone(440.0, n * FRAME)).collect::<Vec<_>>());
        }
        // One late frame with the queue still full changes nothing either.
        let (mut gap, mut out) = (GapFill::default(), Vec::new());
        for _ in 0..20 { gap.observe(1.0 / 60.0, 1.0 / 60.0); }
        gap.observe(3.0 / 60.0, 1.0 / 60.0);
        assert!(!gap.stretch(&tone(440.0, 0), 1_000, 1_536, &mut out));
    }

    #[test]
    fn a_slow_game_plays_without_gaps() {
        for speed in [0.95, 0.85, 0.75] {
            let (_, dry_before) = play(speed, 440.0, false);
            let (heard, dry) = play(speed, 440.0, true);
            assert!(dry_before > 200, "the gaps there were: {dry_before}");
            assert!(dry <= 3, "{dry} gaps left at {speed}");
            let longer = heard.len() as f64 / (300 * FRAME * 2) as f64;
            assert!((longer * speed - 1.0).abs() < 0.04, "{longer} at {speed}");
        }
    }

    #[test]
    fn the_pitch_stays_and_no_join_clicks() {
        for hz in [220.0, 440.0, 1_000.0] {
            let (heard, _) = play(0.8, hz, true);
            let left: Vec<f64> = heard.chunks_exact(2).map(|p| f64::from(p[0])).collect();
            let rises = left.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f64;
            let heard_hz = rises / (left.len() as f64 / RATE);
            assert!((heard_hz / hz - 1.0).abs() < 0.02, "{hz} Hz became {heard_hz}");
            let steepest = 12_000.0 * std::f64::consts::TAU * hz / RATE;
            let jump = left.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
            assert!(jump < steepest * 1.35 + 40.0, "a jump of {jump} at {hz} Hz ({steepest})");
        }
    }

    #[test]
    fn a_faster_screen_does_not_look_like_a_slow_game() {
        for hz in [59.5, 60.0, 90.0, 120.0, 144.0, 165.0] {
            let (mut gap, mut out) = (GapFill::default(), Vec::new());
            let (start, period) = (Instant::now(), FRAME as f64 / RATE);
            let (mut debt, mut queued) = (0.0, 900.0f64);
            for n in 0..2_000 {
                gap.begin(start + std::time::Duration::from_secs_f64(f64::from(n) / hz), true);
                debt += 1.0 / hz;
                queued = (queued - RATE / hz).max(0.0);
                let mut ran = 0.0;
                if debt >= period {
                    debt -= period;
                    ran = period;
                    assert!(!gap.stretch(&tone(440.0, 0), queued as usize, 1_536, &mut out),
                        "picture {n} at {hz} Hz");
                    queued = (queued + FRAME as f64).min(1_536.0);
                }
                gap.ran(ran);
            }
        }
    }

    #[test]
    fn a_pause_is_not_a_slow_game() {
        let (mut gap, mut out) = (GapFill::default(), Vec::new());
        for _ in 0..30 { gap.observe(0.02, 1.0 / 60.0); }
        assert!(gap.stretch(&tone(440.0, 0), 0, 1_536, &mut out) || gap.active);
        gap.observe(4.0, 1.0 / 60.0);
        assert!(!gap.stretch(&tone(440.0, 0), 0, 1_536, &mut out) && !gap.active);
    }
}
