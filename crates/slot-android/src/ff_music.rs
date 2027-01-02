//! PokeDaisy's FF MUSIC STEADY: under Fast Forward its music goes on at its
//! own speed. The core makes as much sound for each frame as the frame rate
//! it is told leaves time for, so telling it the rate really reached, and a
//! little less or more as the speaker's buffer empties or fills, keeps the
//! sound whole. Its pitch never changes: only how far the song goes does.
//! The core keeps each song it recorded as a file; the oldest go when they
//! take too much room.
//!
//! Based on PokeDaisy by Lidor Itzhari - https://pokedaisy.com
use std::path::{Path, PathBuf};
use std::time::Instant;

/// How long the rate is averaged over.
const WINDOW_S: f64 = 0.4;
/// The most the rate told leaves the one measured, with the speaker's buffer
/// empty or full.
const CORRECTION: f64 = 0.15;
/// A longer wait is a pause, not a slow frame.
const PAUSE_S: f64 = 0.3;
/// The room the recorded songs may take, all games together.
const SONGS_MAX_BYTES: u64 = 300 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct Pace {
    began: Option<Instant>,
    ran: usize,
    seconds: f64,
    frames: f64,
}

impl Pace {
    /// Out of Fast Forward: the next one is measured anew.
    pub fn reset(&mut self) { *self = Self::default(); }

    /// The game's frames a second to tell the core for the picture that
    /// begins `now`: `expected` until measured. `queued` output frames wait
    /// in front of a speaker buffer of `capacity`, to be kept half full.
    pub fn rate(&mut self, now: Instant, expected: f64, queued: usize, capacity: usize) -> f32 {
        if let Some(at) = self.began.replace(now) {
            let elapsed = (now - at).as_secs_f64();
            if elapsed > PAUSE_S {
                self.seconds = 0.0;
                self.frames = 0.0;
            } else {
                let keep = (1.0 - elapsed / WINDOW_S).max(0.0);
                self.seconds = self.seconds * keep + elapsed;
                self.frames = self.frames * keep + self.ran as f64;
            }
        }
        self.ran = 0;
        // Too little time or no frame yet: the speed asked for.
        let measured = if self.seconds >= 0.015 && self.frames >= 1.0 { self.frames / self.seconds }
            else { expected };
        let fill = if capacity == 0 { 0.0 }
            else { (queued as f64 / (capacity as f64 / 2.0) - 1.0).clamp(-1.0, 1.0) };
        (measured * (1.0 + CORRECTION * fill)) as f32
    }

    /// The frames that picture ran.
    pub fn ran(&mut self, frames: usize) { self.ran = frames; }
}

/// The game's sped-up sound plays as fast as the game really runs: asked
/// for 3x, one that only reaches 2.6x would leave holes in it.
#[derive(Debug, Default)]
pub struct SoundSpeed {
    permille: i32,
    since: Option<Instant>,
    began: Option<Instant>,
    ran: usize,
    /// The speed reached, in thousandths, over the last second or so.
    reached: f64,
    /// The game didn't keep up in this Fast Forward: some sound is kept in
    /// front of the speaker, for the next slow scene.
    behind: bool,
    asked: i32,
    /// The speed asked for and the one kept as Fast Forward was let go, when
    /// this game was too slow for it: the next one starts there.
    last: Option<(i32, i32)>,
}

impl SoundSpeed {
    const RESERVE_S: f64 = 0.2;

    /// Out of Fast Forward: the next one is measured anew, from the speed
    /// this game reached. From the one asked for, its sound had holes for
    /// two seconds each time (a Nintendo 64 game at 1.6x for 3x, KONKR).
    pub fn reset(&mut self) {
        let last = if self.permille == 0 { self.last }
            else { (self.behind && self.permille < self.asked).then_some((self.asked, self.permille)) };
        *self = Self { last, ..Self::default() };
    }

    /// Another game: nothing is known of its speed.
    pub fn forget(&mut self) { *self = Self::default(); }

    /// The frames that picture ran.
    pub fn ran(&mut self, frames: usize) { self.ran = frames; }

    /// The sound's speed for the picture that begins `now`, in thousandths:
    /// `asked` as long as the game (`fps` at 1x) keeps up with it, else the
    /// one it reaches, less or more as its reserve (`queued` output frames)
    /// empties or fills. It changes by steps, not at each picture.
    pub fn permille(&mut self, now: Instant, asked: i32, fps: f64, queued: usize) -> i32 {
        let since = *self.since.get_or_insert(now);
        if self.permille == 0 {
            let known = self.last.filter(|(speed, _)| *speed == asked).map(|(_, reached)| reached);
            self.permille = known.unwrap_or(asked);
            self.reached = f64::from(self.permille);
            self.behind = known.is_some();
            self.asked = asked;
        }
        if let Some(began) = self.began.replace(now) {
            let elapsed = (now - began).as_secs_f64();
            if elapsed > 0.0 && elapsed <= PAUSE_S {
                let speed = self.ran as f64 / elapsed / fps * 1000.0;
                self.reached += (speed - self.reached) * (1.0 - (-elapsed).exp());
            }
        }
        self.ran = 0;
        let reserve = f64::from(self.permille) / 1000.0 * Self::RESERVE_S * f64::from(crate::ra_sync::OUTPUT_RATE);
        let fill = (queued as f64 / reserve - 1.0).clamp(-1.0, 1.0);
        let wanted = if self.reached >= f64::from(asked) * 0.97 && (!self.behind || fill > -0.5) { asked } else {
            let settle = if fill.abs() < 0.5 { 1.0 } else { 1.0 + 0.2 * fill };
            ((self.reached * settle) as i32).clamp(1000, asked)
        };
        let off = (wanted - self.permille).abs();
        if (now - since).as_secs_f64() >= if self.behind { 0.7 } else { 0.4 }
            && (off * 100 >= self.permille * 8 || (wanted == asked && off > 0)) {
            self.permille = wanted;
            self.since = Some(now);
            self.behind = true;
        }
        self.permille
    }
}

/// How often the speed reached is logged.
const LOG_EVERY_S: f64 = 5.0;

/// The speed Fast Forward really reaches, for the log.
#[derive(Debug, Default)]
pub struct SpeedLog { began: Option<Instant>, frames: usize }

impl SpeedLog {
    pub fn reset(&mut self) { *self = Self::default(); }

    /// The picture at `now` ran `frames` of the game: the game's frames a
    /// second, once every few seconds of Fast Forward.
    pub fn ran(&mut self, now: Instant, frames: usize) -> Option<f64> {
        let began = *self.began.get_or_insert(now);
        self.frames += frames;
        let elapsed = (now - began).as_secs_f64();
        if elapsed < LOG_EVERY_S { return None; }
        let rate = self.frames as f64 / elapsed;
        *self = Self { began: Some(now), frames: 0 };
        Some(rate)
    }
}

/// Where mGBA's and gpSP's songs are kept (steady_music), a folder a game.
pub fn songs_root(storage: &Path) -> PathBuf { storage.join("ffmusic") }

/// The oldest recorded songs deleted until the rest fit: mGBA's and gpSP's,
/// and those PokeDaisy keeps with its saves
/// (`pokedaisy/ffmusic/<game>/song_*.pdfm`). A song is recorded again when
/// it is heard again.
pub fn trim_songs(storage: &Path) {
    let pokedaisy = storage.join("Saves").join("PokeDaisy").join("pokedaisy").join("ffmusic");
    trim(&[songs_root(storage), pokedaisy], SONGS_MAX_BYTES);
}

fn trim(folders: &[PathBuf], most: u64) {
    let songs = |dir: PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut all: Vec<_> = folders.iter().flat_map(|folder| songs(folder.clone())).flat_map(|game| songs(game.path()))
        .filter(|file| file.path().extension().is_some_and(|ext| ext == "pdfm"))
        .filter_map(|file| {
            let meta = file.metadata().ok().filter(|meta| meta.is_file())?;
            Some((meta.modified().ok()?, meta.len(), file.path()))
        }).collect();
    let mut total: u64 = all.iter().map(|song| song.1).sum();
    if total <= most { return; }
    all.sort();
    for (_, size, path) in all {
        if total <= most { break; }
        if std::fs::remove_file(path).is_ok() { total -= size; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Plays `seconds` at 60 pictures a second of `per_picture` frames, the
    /// core making its sound as PokeDaisy does, and returns the buffer's
    /// fill along the way (in output frames, 48 kHz, 2048 of them held).
    fn play(per_picture: impl Fn(usize) -> usize, expected: f64, seconds: usize) -> Vec<f64> {
        let (mut pace, start) = (Pace::default(), Instant::now());
        let (mut queued, mut fills) = (1024.0f64, Vec::new());
        for i in 0..seconds * 60 {
            let now = start + Duration::from_secs_f64(i as f64 / 60.0);
            let rate = f64::from(pace.rate(now, expected, queued as usize, 2048));
            let frames = per_picture(i);
            pace.ran(frames);
            queued += frames as f64 * 48_000.0 / rate - 800.0;
            fills.push(queued);
        }
        fills
    }

    #[test]
    fn the_sound_is_as_long_as_the_time_it_plays_for() {
        for frames in [2, 4, 6, 15] {
            let fills = play(|_| frames, frames as f64 * 60.0, 20);
            assert!(fills.iter().all(|f| (500.0..1600.0).contains(f)), "{frames}x: {fills:?}");
        }
    }

    #[test]
    fn a_device_that_misses_the_speed_asked_still_gets_whole_sound() {
        // Asked for 6x, reaching 3x to 4x: the buffer dips while that is
        // measured, never dry.
        let fills = play(|i| 3 + i % 2, 360.0, 20);
        assert!(fills.iter().all(|f| *f > 0.0), "{fills:?}");
        assert!(fills[60..].iter().all(|f| (500.0..1600.0).contains(f)));
    }

    /// Plays `seconds` of a game asked for `asked`, its pictures lasting
    /// `picture` refreshes for `frames` frames each, and returns how often
    /// the speaker ran dry past the first two seconds, and the speeds given.
    fn sped_up(picture: impl Fn(usize) -> usize, frames: usize, asked: i32, seconds: f64) -> (usize, Vec<i32>) {
        let (mut speed, start) = (SoundSpeed::default(), Instant::now());
        let (mut queued, mut dry, mut speeds, mut time) = (2048.0f64, 0, Vec::new(), 0.0);
        for i in 0.. {
            if time >= seconds { break; }
            let permille = speed.permille(start + Duration::from_secs_f64(time), asked, 60.0, queued as usize);
            speed.ran(frames);
            let lasts = picture(i) as f64 / 60.0;
            queued += frames as f64 * 800.0 - 48.0 * f64::from(permille) * lasts;
            if queued < 0.0 {
                queued = 0.0;
                dry += usize::from(time > 2.0);
            }
            // As much as the runtime lets wait: MAX can go past Android's 6x.
            assert!(queued < 48_000.0 || frames > 6, "the sound is late");
            queued = queued.min(48_000.0);
            time += lasts;
            speeds.push(permille);
        }
        (dry, speeds)
    }

    #[test]
    fn a_game_too_slow_for_the_speed_asked_keeps_its_sound_whole() {
        // One picture in five late (2.5x for 3x), one in two (2x), and MAX
        // at 3x.
        for (late, frames, asked) in [(5, 3, 3000), (2, 3, 3000), (usize::MAX, 3, 6000)] {
            let (dry, speeds) = sped_up(|i| 1 + usize::from(i % late == late - 1), frames, asked, 20.0);
            assert!(dry <= 2, "{late}: dry {dry} times");
            let changes = speeds.windows(2).filter(|s| s[0] != s[1]).count();
            assert!(changes <= 12, "{late}: {changes} changes in 20 s");
        }
    }

    #[test]
    fn a_slow_games_sound_is_whole_from_the_start_of_the_next_fast_forward() {
        // 1.5x for 3x. The first press measures it, the next one knows.
        let start = Instant::now();
        let mut speed = SoundSpeed::default();
        let mut press = |speed: &mut SoundSpeed, from: f64| {
            let (mut queued, mut dry) = (1024.0f64, 0);
            for i in 0..90 {
                let at = start + Duration::from_secs_f64(from + i as f64 / 30.0);
                let permille = speed.permille(at, 3000, 60.0, queued as usize);
                speed.ran(3);
                queued += 3.0 * 800.0 - 48.0 * f64::from(permille) / 30.0;
                if queued < 0.0 { queued = 0.0; dry += 1; }
            }
            for _ in 0..10 { speed.reset(); }
            dry
        };
        assert!(press(&mut speed, 0.0) > 0, "measured during the first press");
        assert_eq!(press(&mut speed, 10.0), 0, "the second press has no hole");
        assert_eq!(press(&mut speed, 20.0), 0, "nor the third");
        speed.forget();
        assert_eq!(speed.permille(start + Duration::from_secs(30), 3000, 60.0, 1024), 3000, "another game");
    }

    #[test]
    fn a_game_at_the_speed_asked_plays_its_sound_at_that_speed() {
        for (frames, asked) in [(2, 2000), (3, 3000), (6, 6000), (10, 6000)] {
            let (_, speeds) = sped_up(|i| 1 + usize::from(i % 60 == 59), frames, asked, 5.0);
            assert!(speeds.iter().all(|speed| *speed == asked), "{frames}: a late picture now and then");
        }
    }

    #[test]
    fn the_log_tells_the_speed_reached_every_few_seconds() {
        let (mut log, start) = (SpeedLog::default(), Instant::now());
        let told: Vec<f64> = (0..=60 * 11)
            .filter_map(|i| log.ran(start + Duration::from_secs_f64(i as f64 / 60.0), 3)).collect();
        assert_eq!(told.len(), 2);
        assert!(told.iter().all(|rate| (178.0..=182.0).contains(rate)), "{told:?}");
    }

    #[test]
    fn the_oldest_songs_go_first_and_nothing_else_does() {
        let d = tempfile::tempdir().unwrap();
        let game = d.path().join("84ee4776");
        std::fs::create_dir_all(&game).unwrap();
        let all = [d.path().to_path_buf(), d.path().join("missing")];
        let old = std::time::SystemTime::now() - Duration::from_secs(9000);
        for (i, name) in ["song_1.pdfm", "song_2.pdfm", "song_3.pdfm", "notes.txt"].iter().enumerate() {
            let file = std::fs::File::create(game.join(name)).unwrap();
            file.set_len(100).unwrap();
            file.set_modified(old + Duration::from_secs(i as u64 * 60)).unwrap();
        }
        trim(&all, 300);
        assert!(game.join("song_1.pdfm").exists(), "they fit");
        trim(&all, 250);
        assert!(!game.join("song_1.pdfm").exists());
        assert!(game.join("song_2.pdfm").exists() && game.join("notes.txt").exists());
        trim(&all[1..], 0);
    }
}
