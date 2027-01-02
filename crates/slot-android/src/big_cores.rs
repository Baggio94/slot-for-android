//! A game too heavy for the processor's small cores, kept off them.
//!
//! Android's scheduler decides which core the screen's thread runs on, and
//! slot. tells it how long a frame took (LaunchBoost, Android's performance
//! hints). The Retroid Pocket Classic takes no hints, and moves a thread to
//! its two fast cores only past 71% of a small one: Super Mario 64 used 62%,
//! stayed on the small ones, and one picture in ten came late whatever its
//! resolution (3.5.0-carts4). The thread then asks for the others itself,
//! until the game is over. A game that holds its frames changes nothing: the
//! small cores spare the battery.

/// A console's frame at 60 Hz.
const FRAME_NS: u64 = 16_666_667;
/// The frames looked at together: a second of them.
const WINDOW: u32 = 60;
/// The heavy ones among them that show the core is too slow.
const HEAVY: u32 = 3;

#[derive(Default)]
pub struct BigCores {
    /// The thread's own time at the last frame.
    last: Option<u64>,
    frames: u32,
    heavy: u32,
    held: bool,
}

/// What a frame asks of the thread's cores.
#[derive(Debug, PartialEq)]
pub enum Ask { Nothing, Fast, All }

impl BigCores {
    /// One frame shown: is a game in, and the time the thread has worked so
    /// far (its own, not what it waited for the screen or the graphics chip).
    pub fn frame(&mut self, game: bool, worked_ns: u64) -> Ask {
        let took = self.last.replace(worked_ns).map_or(0, |last| worked_ns.saturating_sub(last));
        if !game {
            (self.frames, self.heavy) = (0, 0);
            return if std::mem::take(&mut self.held) { Ask::All } else { Ask::Nothing };
        }
        self.frames += 1;
        self.heavy += u32::from(took > FRAME_NS * 3 / 4);
        if self.frames < WINDOW { return Ask::Nothing; }
        let heavy = std::mem::take(&mut self.heavy) >= HEAVY;
        self.frames = 0;
        self.held |= heavy;
        // Asked again each second: Android gives every core back when slot.
        // returns from the background.
        if self.held { Ask::Fast } else { Ask::Nothing }
    }
}

/// The cores past the smallest kind, from the capacity of each. None when
/// they are all alike, or when it isn't known.
fn fast_cores(capacities: &[u32]) -> Option<Vec<usize>> {
    let (least, most) = (*capacities.iter().min()?, *capacities.iter().max()?);
    // Alike, but for a few percent of clock.
    if least == 0 || least * 5 > most * 4 { return None; }
    Some(capacities.iter().enumerate().filter(|(_, &one)| one * 5 > least * 6).map(|(core, _)| core).collect())
}

/// The time this thread has worked.
pub fn worked_ns() -> u64 {
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: a valid out pointer for clock_gettime.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut now) };
    now.tv_sec as u64 * 1_000_000_000 + now.tv_nsec as u64
}

/// Gives this thread the cores asked for.
#[cfg(any(target_os = "android", target_os = "linux"))]
pub fn give(ask: Ask) {
    use std::sync::OnceLock;
    static CORES: OnceLock<(usize, Option<Vec<usize>>)> = OnceLock::new();
    if ask == Ask::Nothing { return; }
    let (count, fast) = CORES.get_or_init(|| {
        let capacities: Vec<u32> = (0..).map_while(|core| {
            std::fs::read_to_string(format!("/sys/devices/system/cpu/cpu{core}/cpu_capacity")).ok()?
                .trim().parse().ok()
        }).collect();
        (capacities.len(), fast_cores(&capacities))
    });
    let Some(fast) = fast else { return };
    // SAFETY: a plain set of cores, for the calling thread (0) alone.
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        if ask == Ask::Fast { for &core in fast { libc::CPU_SET(core, &mut set); } }
        else { for core in 0..*count { libc::CPU_SET(core, &mut set); } }
        libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &set);
    }
}

#[cfg(not(any(target_os = "android", target_os = "linux")))]
pub fn give(_ask: Ask) {}

#[cfg(test)]
mod tests {
    use super::*;

    /// The asks of `count` frames of these times, in turn, in milliseconds.
    fn play(cores: &mut BigCores, at: &mut u64, times: &[u64], count: usize) -> Vec<Ask> {
        (0..count).map(|n| { *at += times[n % times.len()] * 1_000_000; cores.frame(true, *at) })
            .filter(|ask| *ask != Ask::Nothing).collect()
    }

    #[test]
    fn mario_64_is_not_left_on_the_classic_s_small_cores() {
        let (mut cores, mut at) = (BigCores::default(), 0);
        // Its two-frame turn: a heavy one, a light one.
        assert_eq!(play(&mut cores, &mut at, &[15, 6], 61), [Ask::Fast]);
        // On the fast cores it is light: it stays there, not back and forth.
        assert_eq!(play(&mut cores, &mut at, &[7, 3], 120), [Ask::Fast, Ask::Fast]);
        // The game out: every core again, once.
        assert_eq!(cores.frame(false, at), Ask::All);
        assert_eq!(cores.frame(false, at), Ask::Nothing);
    }

    #[test]
    fn a_light_game_keeps_the_small_cores_and_the_battery() {
        let (mut cores, mut at) = (BigCores::default(), 0);
        assert!(play(&mut cores, &mut at, &[5], 600).is_empty());
        // A save or a menu now and then is no heavy game.
        let mut now_and_then = vec![5; 60];
        now_and_then[10] = 40;
        assert!(play(&mut cores, &mut at, &now_and_then, 600).is_empty());
    }

    #[test]
    fn the_fast_cores_are_those_past_the_smallest_kind() {
        // Retroid Pocket Classic, Retroid Pocket Nova.
        assert_eq!(fast_cores(&[439, 439, 439, 439, 439, 439, 1024, 1024]), Some(vec![6, 7]));
        assert_eq!(fast_cores(&[280, 280, 280, 855, 855, 855, 855, 1024]), Some(vec![3, 4, 5, 6, 7]));
        assert_eq!(fast_cores(&[1024; 4]), None);
        assert_eq!(fast_cores(&[980, 980, 1024, 1024]), None, "one kind, two clocks");
        assert_eq!(fast_cores(&[]), None);
        assert_eq!(fast_cores(&[0, 1024]), None);
    }
}
