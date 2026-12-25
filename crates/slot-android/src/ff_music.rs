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

/// The oldest recorded songs deleted until the rest fit, from the folder
/// PokeDaisy keeps them in (`<saves>/pokedaisy/ffmusic/<game>/song_*.pdfm`).
/// The core records a song again when it is heard again.
pub fn trim_songs(save_dir: &Path) { trim(&save_dir.join("pokedaisy").join("ffmusic"), SONGS_MAX_BYTES) }

fn trim(folder: &Path, most: u64) {
    let songs = |dir: PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut all: Vec<_> = songs(folder.to_path_buf()).flat_map(|game| songs(game.path()))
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

    #[test]
    fn the_oldest_songs_go_first_and_nothing_else_does() {
        let d = tempfile::tempdir().unwrap();
        let game = d.path().join("84ee4776");
        std::fs::create_dir_all(&game).unwrap();
        let old = std::time::SystemTime::now() - Duration::from_secs(9000);
        for (i, name) in ["song_1.pdfm", "song_2.pdfm", "song_3.pdfm", "notes.txt"].iter().enumerate() {
            let file = std::fs::File::create(game.join(name)).unwrap();
            file.set_len(100).unwrap();
            file.set_modified(old + Duration::from_secs(i as u64 * 60)).unwrap();
        }
        trim(d.path(), 300);
        assert!(game.join("song_1.pdfm").exists(), "they fit");
        trim(d.path(), 250);
        assert!(!game.join("song_1.pdfm").exists());
        assert!(game.join("song_2.pdfm").exists() && game.join("notes.txt").exists());
        trim(&d.path().join("missing"), 0);
    }
}
