//! Fast Forward Sound's Steady on mGBA and gpSP: a GBA game's music goes on
//! at its own speed, without the sound effects.
//!
//! Most GBA games play their music with Nintendo's own sound engine (m4a),
//! which names the song it plays in the console's memory. PokeDaisy's core
//! has a recorder for it: a second copy of the game, never shown, plays that
//! song alone and keeps it as a file, cut where the engine itself loops it.
//! Under Fast Forward that recording is played from where the song is, in
//! place of the game's own sound. Until a song is recorded (a few seconds,
//! the first time it is heard), or when it can't be, the game's sound is
//! played sped up.
//!
//! The recorder and the song's key are PokeDaisy's (pd_ffmusic.h), by Lidor
//! Itzhari - https://pokedaisy.com
use slot_retro::RetroCore;
use std::collections::VecDeque;
use std::ffi::{c_char, c_int, c_void, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// The rate the songs are recorded at: the GBA's own output has nothing
/// above it, and a song takes 131 KB a second.
const CLIP_RATE: u32 = 32_768;
/// The songs kept in memory, so that a battle and the map's music take
/// turns without a gap.
const CLIPS_MAX_BYTES: usize = 32 << 20;
/// The game's frames before its sound engine is looked for: not while it
/// starts.
const LOOK_AFTER: u32 = 180;

/// The game's frames of Fast Forward the log sums up: about 5 s at 3x.
const TALLY_FRAMES: u32 = 900;
/// How many times it does for a game.
const TALLIES: u32 = 12;

// ---- the song the game plays ----

const SOUND_INFO_PTR: u32 = 0x0300_7FF0;
const PLAYER_HEAD: u32 = 0x24;
const PLAYER_STATUS: u32 = 0x04;
const PLAYER_TRACKS: u32 = 0x08;
const PLAYER_CLOCK: u32 = 0x0C;
const PLAYER_NEXT: u32 = 0x3C;
/// Twelve in the Pokemon games, up to 32 in others.
const MAX_PLAYERS: usize = 32;
/// Fewer tracks than this: maybe a sound effect.
const MUSIC_TRACKS: u32 = 3;
/// The status of a player that is stopped or paused.
const PAUSED: u32 = 0x8000_0000;

/// The music player as the game's memory has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Live {
    /// The song's header, as an offset in the ROM: its key.
    song: u32,
    paused: bool,
    /// The song's ticks since it started, its loops counted.
    clock: u32,
    tracks: u32,
}

/// The song played now: the sound engine's players are chained from its own
/// block, the newest first, and the first one opened (the last) has the
/// music. When that one has a sound effect or nothing, the music is in the
/// one with the most tracks. None when nothing plays, or with another sound
/// engine. The recorder does the same (pd_ffm_bgm_player).
fn live_song(read: impl Fn(u32) -> Option<u32>) -> Option<Live> {
    let in_ram = |a: u32| (0x0200_0000..0x0204_0000).contains(&a) || (0x0300_0000..0x0300_8000).contains(&a);
    let playing = |player: u32| {
        let status = read(player + PLAYER_STATUS)?;
        let song = read(player)?.checked_sub(0x0800_0000).filter(|at| *at < 0x0200_0000)?;
        (status & 0xFFFF != 0).then_some(Live {
            song, paused: status & PAUSED != 0, clock: read(player + PLAYER_CLOCK)?,
            tracks: read(player + PLAYER_TRACKS)? & 0xFF,
        })
    };
    let info = read(SOUND_INFO_PTR).filter(|a| in_ram(*a))?;
    let mut player = read(info + PLAYER_HEAD).filter(|a| in_ram(*a))?;
    let mut fullest: Option<Live> = None;
    let mut seen = 1;
    let first = loop {
        let live = playing(player);
        fullest = live.filter(|l| l.tracks >= fullest.map_or(MUSIC_TRACKS, |f| f.tracks)).or(fullest);
        match read(player + PLAYER_NEXT)? {
            0 => break live,
            next if in_ram(next) && seen < MAX_PLAYERS => player = next,
            _ => return None,
        }
        seen += 1;
    };
    first.filter(|l| l.tracks >= MUSIC_TRACKS).or(fullest).or(first)
}

/// Which of the console's memories an address is in, for the log.
fn memory_of(at: u32) -> &'static str {
    match at >> 24 { 2 => "EWRAM", 3 => "IWRAM", 8..=0x0D => "ROM", _ => "nowhere" }
}

/// The sound engine's players as the memory has them, for the log.
fn players(read: impl Fn(u32) -> Option<u32>) -> String {
    let word = |at: u32| read(at).unwrap_or(0);
    let info = word(SOUND_INFO_PTR);
    let mut told = format!("engine in {}", memory_of(info));
    let mut player = if matches!(info >> 24, 2 | 3) { word(info + PLAYER_HEAD) } else { 0 };
    for _ in 0..MAX_PLAYERS {
        if !matches!(player >> 24, 2 | 3) { break; }
        let status = word(player + PLAYER_STATUS);
        told += &format!("; {} tracks, song in {}, clock {}{}{}", word(player + PLAYER_TRACKS) & 0xFF,
            memory_of(word(player)), word(player + PLAYER_CLOCK),
            if status & 0xFFFF != 0 { ", playing" } else { "" }, if status & PAUSED != 0 { ", paused" } else { "" });
        player = word(player + PLAYER_NEXT);
    }
    told
}

/// What was heard under Fast Forward, in the game's frames, for the log.
#[derive(Debug, Default, PartialEq)]
struct Tally { alone: u32, waiting: u32, refused: u32, paused: u32, none: u32, changes: u32, song: u32 }

impl Tally {
    /// `clip` is the song's recording: None before its answer, Some(false)
    /// when it has none. True once there is enough to tell.
    fn count(&mut self, live: Option<Live>, clip: Option<bool>) -> bool {
        let song = live.map_or(0, |live| live.song);
        self.changes += u32::from(song != 0 && self.song != 0 && song != self.song);
        if song != 0 { self.song = song; }
        *match (live, clip) {
            (None, _) => &mut self.none,
            (Some(live), _) if live.paused => &mut self.paused,
            (_, Some(true)) => &mut self.alone,
            (_, Some(false)) => &mut self.refused,
            (_, None) => &mut self.waiting,
        } += 1;
        self.alone + self.waiting + self.refused + self.paused + self.none >= TALLY_FRAMES
    }
}

// ---- where the song is ----

/// A game joined or left in the middle of a song (a state loaded, a rewind):
/// its place comes from the engine's ticks, once their length is known.
const TICKS_TO_MEASURE: u32 = 96;
/// The most ticks a frame can last.
const TICKS_A_FRAME: u32 = 16;

/// How far the song played has gone, in the clip's own frames, followed at
/// any speed of the game.
#[derive(Debug, Default)]
struct Place {
    song: u32,
    at: f64,
    clock: u32,
    /// The clip's frames in a tick, 0 until measured.
    tick: f64,
    from: (f64, u32),
    /// Joined in the middle: `at` is not known yet.
    joined: bool,
}

impl Place {
    /// The frame just run lasted `frames` of the clip's.
    fn follow(&mut self, live: Live, frames: f64) {
        let same = live.song == self.song;
        let started = live.clock < TICKS_A_FRAME * 2 && (!same || live.clock < self.clock);
        if !same || started {
            *self = Self { song: live.song, joined: !started, ..Self::default() };
            self.from = (0.0, live.clock);
        } else if live.clock < self.clock || live.clock - self.clock > TICKS_A_FRAME {
            // Rewound, or a state loaded.
            if self.tick > 0.0 { self.at = f64::from(live.clock) * self.tick; } else { self.joined = true; }
            self.from = (self.at, live.clock);
        } else if !live.paused {
            self.at += frames;
        }
        self.clock = live.clock;
        let ticks = live.clock - self.from.1.min(live.clock);
        if ticks >= TICKS_TO_MEASURE {
            self.tick = (self.at - self.from.0) / f64::from(ticks);
            if self.joined {
                self.joined = false;
                self.at = f64::from(live.clock) * self.tick;
            }
            self.from = (self.at, live.clock);
        }
    }
}

// ---- a recorded song ----

/// A song's recording: its start, then its loop, in stereo frames.
struct Clip { pcm: Vec<i16>, intro: usize, looped: usize, rate: u32 }

impl Clip {
    /// The recorder's file ("PDFM", rate, start, loop, then the sound).
    /// None for one that isn't whole, or that holds no music.
    fn read(bytes: &[u8]) -> Option<Self> {
        let word = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
        if bytes.get(..4)? != b"PDFM" { return None; }
        let (rate, intro, looped) = (word(4)?, word(8)? as usize, word(12)? as usize);
        if !(8_000..=192_000).contains(&rate) || looped == 0
            || bytes.len() != 16 + intro.checked_add(looped)?.checked_mul(4)? { return None; }
        let pcm = bytes[16..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        let clip = Self { pcm, intro, looped, rate };
        clip.is_music().then_some(clip)
    }

    /// A game whose sound isn't made in the screen's interrupt goes quiet or
    /// buzzes in the recorder, which keeps that as a song: every half second
    /// of it is then as loud as the next. Music never is.
    fn is_music(&self) -> bool {
        let block = self.rate as usize; // half a second, both channels
        let loud = |part: &[i16]| {
            let mean = part.iter().map(|s| f64::from(*s)).sum::<f64>() / part.len() as f64;
            (part.iter().map(|s| (f64::from(*s) - mean).powi(2)).sum::<f64>() / part.len() as f64).sqrt()
        };
        let (mut least, mut most, mut blocks) = (f64::MAX, 0.0f64, 0);
        for part in self.pcm.chunks_exact(block) {
            let level = loud(part);
            least = least.min(level);
            most = most.max(level);
            blocks += 1;
        }
        // Too short to tell: a loop was seen, so its notes went by.
        if blocks < 4 { return self.pcm.iter().any(|s| s.unsigned_abs() > 64); }
        most > 16.0 && most - least > most * 0.02
    }

    /// The sound `at` stereo frames since the song started, its loop going
    /// round, between the two frames it falls between.
    fn sample(&self, at: f64) -> [i16; 2] {
        let whole = at.max(0.0) as usize;
        let part = (at - whole as f64) as f32;
        let frame = |i: usize| {
            let i = if i < self.intro { i } else { self.intro + (i - self.intro) % self.looped };
            [f32::from(self.pcm[i * 2]), f32::from(self.pcm[i * 2 + 1])]
        };
        let (a, b) = (frame(whole), frame(whole + 1));
        [0, 1].map(|c| (a[c] + (b[c] - a[c]) * part) as i16)
    }
}

// ---- the recorder, on its own thread ----

type Handle = *mut c_void;

/// PokeDaisy's recorder, exported by its core library.
struct Recorder {
    known: unsafe extern "C" fn(*const c_void, usize, *const c_char) -> c_int,
    open: unsafe extern "C" fn(*const c_void, usize, c_int, *const c_char) -> Handle,
    close: unsafe extern "C" fn(Handle),
    request: unsafe extern "C" fn(Handle, u32),
    state: unsafe extern "C" fn(Handle, u32) -> c_int,
}

impl Recorder {
    /// Loaded once and kept for as long as the app runs.
    fn get(library: &Path) -> Option<&'static Self> {
        static LOADED: OnceLock<Option<Recorder>> = OnceLock::new();
        LOADED.get_or_init(|| {
            // SAFETY: slot.'s own library, whose functions have the types
            // pd_ffmusic.h gives them. It is never unloaded.
            let loaded = unsafe {
                libloading::Library::new(library).and_then(|lib| {
                    let lib: &'static libloading::Library = Box::leak(Box::new(lib));
                    Ok(Self {
                        known: *lib.get(b"pd_ffm_known\0")?,
                        open: *lib.get(b"pd_ffm_open\0")?,
                        close: *lib.get(b"pd_ffm_close\0")?,
                        request: *lib.get(b"pd_ffm_request\0")?,
                        state: *lib.get(b"pd_ffm_state\0")?,
                    })
                })
            };
            loaded.map_err(|error| crate::log_warn(&format!("Steady music unavailable: {error}"))).ok()
        }).as_ref()
    }
}

/// What a game's recorder is opened with.
#[derive(Clone)]
pub struct Game { pub rom: PathBuf, pub library: PathBuf, pub storage: PathBuf }

enum Ask { Look, Song(u32) }
/// A song's recording, or None: it can't be recorded.
type Answer = (u32, Option<Arc<Clip>>);

const LOOKING: u8 = 0;
const KNOWN: u8 = 1;
const UNKNOWN: u8 = 2;

/// Where the recordings of the ROM whose bytes these are go. Those made
/// before 3.5.0-ffsound4 could hold two songs at once: they are deleted.
fn songs_folder(storage: &Path, rom: &[u8]) -> PathBuf {
    let mut crc = flate2::Crc::new();
    crc.update(rom);
    let (root, name) = (crate::ff_music::songs_root(storage), format!("{:08x}", crc.sum()));
    let _ = std::fs::remove_dir_all(root.join(&name));
    root.join(name + "-2")
}

/// PokeDaisy tells its Game Boy games by their SHA-1.
fn sha1(rom: &[u8]) -> CString {
    let digest = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, rom);
    let hex: String = digest.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    CString::new(hex).unwrap_or_default()
}

/// Everything slow, off the game's thread: the ROM read and searched, the
/// recorder opened and asked, the recordings read. It ends, and closes the
/// recorder, once the game is.
fn work(game: Game, known: Arc<AtomicU8>, asks: Receiver<Ask>, answers: Sender<Answer>) {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    // SAFETY: the calling thread's own priority; the recorder's thread,
    // started from this one, has it too.
    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 5); }
    let mut open: Option<(&'static Recorder, Handle, PathBuf)> = None;
    let mut waiting: VecDeque<(u32, Instant)> = VecDeque::new();
    loop {
        let ask = if waiting.is_empty() { asks.recv().ok() } else {
            match asks.recv_timeout(Duration::from_millis(60)) {
                Ok(ask) => Some(ask),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Some(Ask::Song(0)),
                Err(_) => None,
            }
        };
        let Some(ask) = ask else { break };
        match ask {
            Ask::Look => {
                let found = Recorder::get(&game.library).is_some_and(|recorder| {
                    std::fs::read(&game.rom).is_ok_and(|rom| {
                        // SAFETY: the ROM and the name outlive the call.
                        unsafe { (recorder.known)(rom.as_ptr().cast(), rom.len(), sha1(&rom).as_ptr()) != 0 }
                    })
                });
                known.store(if found { KNOWN } else { UNKNOWN }, Ordering::Release);
                crate::log_info(if found { "Steady music: this game's songs can be recorded" }
                    else { "Steady music: not this game's sound engine" });
            }
            Ask::Song(0) => {}
            Ask::Song(song) => {
                if open.is_none() { open = open_recorder(&game); }
                let Some((recorder, handle, _)) = open.as_ref() else {
                    known.store(UNKNOWN, Ordering::Release);
                    continue;
                };
                // SAFETY: the handle is open until this thread ends.
                unsafe { (recorder.request)(*handle, song); }
                if !waiting.iter().any(|(asked, _)| *asked == song) { waiting.push_back((song, Instant::now())); }
            }
        }
        let Some((recorder, handle, folder)) = open.as_ref() else { continue };
        waiting.retain(|(song, asked)| {
            // SAFETY: as above.
            let state = unsafe { (recorder.state)(*handle, *song) };
            if state == 0 { return true; }
            let clip = (state == 1).then(|| std::fs::read(folder.join(format!("song_{song:07x}.pdfm"))).ok())
                .flatten().and_then(|bytes| Clip::read(&bytes));
            crate::log_info(&format!("Steady music: song {song:07x} {} after {:.1} s",
                if clip.is_some() { "ready" } else { "can't be recorded" }, asked.elapsed().as_secs_f32()));
            let _ = answers.send((*song, clip.map(Arc::new)));
            false
        });
    }
    if let Some((recorder, handle, _)) = open {
        // SAFETY: closed once, here.
        unsafe { (recorder.close)(handle); }
    }
}

fn open_recorder(game: &Game) -> Option<(&'static Recorder, Handle, PathBuf)> {
    let recorder = Recorder::get(&game.library)?;
    let rom = std::fs::read(&game.rom).ok()?;
    crate::ff_music::trim_songs(&game.storage);
    let folder = songs_folder(&game.storage, &rom);
    let dir = CString::new(folder.to_str()?).ok()?;
    // SAFETY: the recorder copies the ROM and the folder's name.
    let handle = unsafe { (recorder.open)(rom.as_ptr().cast(), rom.len(), CLIP_RATE as c_int, dir.as_ptr()) };
    (!handle.is_null()).then_some((recorder, handle, folder))
}

// ---- the sound under Fast Forward ----

/// Where the sound heard comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Source { #[default] Game, Clip, Silence }

/// Each change of source starts from the last sound heard and eases off
/// over about 10 ms, so that it doesn't click (gpSP's sound sits on a
/// constant level of its own).
#[derive(Default)]
struct Ease { source: Source, last: [f32; 2], left: [f32; 2] }

impl Ease {
    fn pass(&mut self, source: Source, rate: u32, pcm: &mut [i16]) {
        if pcm.len() < 2 { return; }
        if source != self.source {
            self.source = source;
            for c in 0..2 { self.left[c] = self.last[c] - f32::from(pcm[c]); }
        }
        if self.left.iter().any(|left| left.abs() >= 1.0) {
            let keep = 1.0 - 330.0 / rate as f32;
            for frame in pcm.chunks_exact_mut(2) {
                for c in 0..2 {
                    frame[c] = (f32::from(frame[c]) + self.left[c]).clamp(-32_768.0, 32_767.0) as i16;
                    self.left[c] *= keep;
                }
            }
        } else { self.left = [0.0; 2]; }
        let end = pcm.len() - pcm.len() % 2;
        self.last = [f32::from(pcm[end - 2]), f32::from(pcm[end - 1])];
    }
}

/// A game's songs under Fast Forward.
pub struct Player {
    rate: u32,
    known: Arc<AtomicU8>,
    ask: Sender<Ask>,
    answers: Receiver<Answer>,
    /// The songs read, the last one heard last.
    clips: Vec<(u32, Option<Arc<Clip>>)>,
    asked: Vec<u32>,
    frames: u32,
    tally: Tally,
    told: u32,
    /// Steady is what the player chose.
    wanted: bool,
    /// The frames a second the game runs at under Fast Forward.
    fast: Option<f64>,
    /// Songs are recorded only once Fast Forward has been used.
    used: bool,
    place: Place,
    /// Where the recording is, from the song's place as it began.
    playing: Option<(u32, f64)>,
    /// A recording was heard in this Fast Forward: a break between two
    /// songs is then silent.
    heard: bool,
    carry: f64,
    ease: Ease,
}

impl Player {
    /// `rate` is the core's; with PokeDaisy, which plays its songs itself,
    /// only `offered` is used.
    pub fn new(game: Game, rate: i32) -> Option<Self> {
        let known = Arc::new(AtomicU8::new(LOOKING));
        let (ask, asks) = channel();
        let (answer, answers) = channel();
        let state = known.clone();
        std::thread::Builder::new().name("steady-music".into())
            .spawn(move || work(game, state, asks, answer)).ok()?;
        Some(Self {
            rate: rate.max(8_000) as u32, known, ask, answers, clips: Vec::new(), asked: Vec::new(),
            frames: 0, tally: Tally::default(), told: 0, wanted: false, fast: None, used: false, place: Place::default(), playing: None,
            heard: false, carry: 0.0, ease: Ease::default(),
        })
    }

    /// Whether this game's music can be steady, true until it is known.
    pub fn offered(&self) -> bool { self.known.load(Ordering::Acquire) != UNKNOWN }

    /// Steady is chosen, for a game it works with: the sound's speed is
    /// this player's to say.
    pub fn paces(&self) -> bool { self.wanted && self.offered() }

    /// The sound given last lasts the time it plays for.
    pub fn realtime(&self) -> bool { self.ease.source != Source::Game }

    pub fn want(&mut self, steady: bool) { self.wanted = steady; }

    /// Fast Forward at `rate` frames of the game a second, or not.
    pub fn throttle(&mut self, rate: Option<f32>) {
        self.fast = rate.map(f64::from).filter(|rate| *rate > 1.0);
        if self.fast.is_none() {
            self.playing = None;
            self.heard = false;
        }
    }

    /// Counts a frame of the game, and looks for its sound engine once it
    /// has started.
    pub fn count(&mut self) {
        self.frames = self.frames.saturating_add(1);
        if self.frames == LOOK_AFTER { let _ = self.ask.send(Ask::Look); }
    }

    /// The sound of the frame just run: the game's, or its music alone.
    pub fn sound(&mut self, core: &dyn RetroCore, pcm: &mut Vec<i16>) {
        self.count();
        let read = |at| {
            let mut word = [0; 4];
            core.read_memory(at, &mut word).then(|| u32::from_le_bytes(word))
        };
        let live = live_song(read);
        self.play(live, pcm);
        if self.fast.is_some() && self.paces() && self.told < TALLIES {
            let clip = live.and_then(|live| self.clips.iter().find(|clip| clip.0 == live.song)).map(|clip| clip.1.is_some());
            if self.tally.count(live, clip) {
                let tally = std::mem::take(&mut self.tally);
                // Nothing to tell of music heard as it should be.
                if tally.alone < TALLY_FRAMES {
                    self.told += 1;
                    crate::log_info(&format!("Steady music: song {:07x} now, {tally:?}, {}", tally.song, players(read)));
                }
            }
        }
    }

    fn play(&mut self, live: Option<Live>, pcm: &mut Vec<i16>) {
        let frames = (pcm.len() / 2) as f64 * f64::from(CLIP_RATE) / f64::from(self.rate);
        if let Some(live) = live { self.place.follow(live, frames); }
        self.take_answers();
        self.used |= self.fast.is_some() && self.wanted;
        let song = live.filter(|live| !live.paused).map(|live| live.song);
        if let Some(song) = song.filter(|_| self.used && self.wanted && self.offered()) {
            if !self.asked.contains(&song) {
                self.asked.push(song);
                crate::log_info(&format!("Steady music: song {song:07x} asked for"));
                let _ = self.ask.send(Ask::Song(song));
            }
        }
        let fast = self.fast.filter(|_| self.paces());
        let clip = song.filter(|_| fast.is_some()).and_then(|song| self.clip(song));
        let source = match (&clip, fast) {
            (Some(_), _) => Source::Clip,
            (None, Some(_)) if song.is_none() && self.heard => Source::Silence,
            _ => Source::Game,
        };
        if source != Source::Clip { self.playing = None; }
        if let Some(fast) = fast.filter(|_| source != Source::Game) {
            self.carry += f64::from(self.rate) / fast;
            let count = self.carry as usize;
            self.carry -= count as f64;
            pcm.clear();
            if let (Some(clip), Some(song)) = (&clip, song) {
                self.heard = true;
                let mut at = self.playing.filter(|playing| playing.0 == song)
                    .map_or(self.place.at, |playing| playing.1);
                let step = f64::from(clip.rate) / f64::from(self.rate);
                for _ in 0..count {
                    pcm.extend_from_slice(&clip.sample(at));
                    at += step;
                }
                self.playing = Some((song, at));
            } else { pcm.resize(count * 2, 0); }
        } else { self.carry = 0.0; }
        self.ease.pass(source, self.rate, pcm);
    }

    fn clip(&mut self, song: u32) -> Option<Arc<Clip>> {
        let at = self.clips.iter().position(|clip| clip.0 == song)?;
        let clip = self.clips.remove(at);
        let found = clip.1.clone();
        self.clips.push(clip);
        found
    }

    fn take_answers(&mut self) {
        loop {
            match self.answers.try_recv() {
                Ok(answer) => self.clips.push(answer),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        let size = |clip: &(u32, Option<Arc<Clip>>)| clip.1.as_ref().map_or(0, |clip| clip.pcm.len() * 2);
        while self.clips.iter().map(size).sum::<usize>() > CLIPS_MAX_BYTES {
            // The one heard longest ago; its file is read again next time.
            let Some(at) = self.clips.iter().position(|clip| clip.1.is_some()) else { break };
            if at + 1 == self.clips.len() { break; }
            let (song, _) = self.clips.remove(at);
            self.asked.retain(|asked| *asked != song);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// The sound engine's memory: its block, the effects' player, then the
    /// music's.
    fn memory(song: u32, status: u32, clock: u32) -> HashMap<u32, u32> {
        let (info, effects, music) = (0x0300_5000, 0x0300_6000, 0x0200_1000);
        HashMap::from([(SOUND_INFO_PTR, info), (info + PLAYER_HEAD, effects),
            (effects, 0x0812_3456), (effects + PLAYER_STATUS, 1), (effects + PLAYER_NEXT, music),
            (effects + PLAYER_CLOCK, 9), (effects + PLAYER_TRACKS, 2), (music + PLAYER_TRACKS, 7),
            (music, song), (music + PLAYER_STATUS, status), (music + PLAYER_CLOCK, clock),
            (music + PLAYER_NEXT, 0)])
    }

    #[test]
    fn the_music_is_the_first_player_the_game_opened() {
        let live = |m: &HashMap<u32, u32>| live_song(|at| m.get(&at).copied());
        let m = memory(0x086C_5BBC, 0x3FF, 55);
        assert_eq!(live(&m), Some(Live { song: 0x6C_5BBC, paused: false, clock: 55, tracks: 7 }));
        assert!(live(&memory(0x086C_5BBC, PAUSED | 3, 55)).unwrap().paused);
        assert_eq!(live(&memory(0x086C_5BBC, PAUSED, 55)), None, "the song ended");
        assert_eq!(live(&memory(0, 3, 0)), None);
        assert_eq!(live_song(|_| None), None, "the core shows no memory");
        assert_eq!(live_song(|_| Some(0x1234_5678)), None, "another sound engine");
        let mut round = memory(0x086C_5BBC, 3, 1);
        round.insert(0x0200_1000 + PLAYER_NEXT, 0x0300_6000);
        assert_eq!(live(&round), None, "players chained in a ring");
    }

    #[test]
    fn the_log_tells_what_the_players_do() {
        let told = |m: &HashMap<u32, u32>| players(|at| m.get(&at).copied());
        assert_eq!(told(&memory(0x0200_5BBC, PAUSED, 55)),
            "engine in IWRAM; 2 tracks, song in ROM, clock 9, playing; 7 tracks, song in EWRAM, clock 55, paused");
        assert_eq!(told(&HashMap::new()), "engine in nowhere");
    }

    #[test]
    fn the_first_betas_recordings_are_made_again() {
        let dir = tempfile::tempdir().unwrap();
        let folder = songs_folder(dir.path(), b"a game");
        let old = PathBuf::from(folder.to_str().unwrap().strip_suffix("-2").unwrap());
        for made in [&folder, &old] {
            std::fs::create_dir_all(made).unwrap();
            std::fs::write(made.join("song_0000001.pdfm"), b"x").unwrap();
        }
        assert_eq!(songs_folder(dir.path(), b"a game"), folder);
        assert!(folder.join("song_0000001.pdfm").is_file() && !old.exists());
    }

    #[test]
    fn the_log_tells_what_was_heard() {
        let live = |song, paused| Some(Live { paused, ..at(song, 1) });
        let mut tally = Tally::default();
        for i in 0..TALLY_FRAMES - 1 {
            assert!(!match i % 5 {
                0 => tally.count(None, None),
                1 => tally.count(live(7, false), Some(true)),
                2 => tally.count(live(7, false), None),
                3 => tally.count(live(7, true), Some(true)),
                _ => tally.count(live(8, false), Some(false)),
            });
        }
        assert!(tally.count(live(8, false), Some(false)));
        let part = TALLY_FRAMES / 5;
        assert_eq!(tally, Tally { alone: part, waiting: part, refused: part, paused: part, none: part,
            changes: 2 * part - 1, song: 8 });
    }

    /// Other games open the player of the effects first.
    #[test]
    fn the_music_is_the_fullest_song_when_the_first_player_has_an_effect() {
        let live = |m: &HashMap<u32, u32>| live_song(|at| m.get(&at).copied()).map(|l| l.song);
        let (other, first) = (0x0300_6000, 0x0200_1000);
        for (tracks, status) in [(1, 1), (0, 0)] {
            let mut m = memory(0x0865_4320, status, 5);
            m.insert(first + PLAYER_TRACKS, tracks);
            m.insert(other + PLAYER_TRACKS, 8);
            assert_eq!(live(&m), Some(0x12_3456));
        }
        // A short song keeps its place when only an effect is beside it.
        let mut m = memory(0x0865_4320, 3, 5);
        m.insert(first + PLAYER_TRACKS, 2);
        assert_eq!(live(&m), Some(0x65_4320));
    }

    fn at(song: u32, clock: u32) -> Live { Live { song, paused: false, clock, tracks: 7 } }

    #[test]
    fn the_songs_place_follows_the_game() {
        let mut place = Place::default();
        for clock in 0..200 { place.follow(at(7, clock), 500.0); }
        assert_eq!(place.at, 199.0 * 500.0, "its first frame began it");
        place.follow(Live { paused: true, ..at(7, 199) }, 500.0);
        assert_eq!(place.at, 199.0 * 500.0, "held while the game holds the song");
        // Rewound, then a state loaded further on: the ticks tell.
        place.follow(at(7, 100), 500.0);
        assert!((place.at - 100.0 * 500.0).abs() < 1500.0, "{}", place.at);
        place.follow(at(7, 900), 500.0);
        assert!((place.at - 900.0 * 500.0).abs() < 9000.0, "{}", place.at);
        // Played again from its start, then another one.
        place.follow(at(7, 1), 500.0);
        assert_eq!(place.at, 0.0);
        place.follow(at(8, 1), 500.0);
        place.follow(at(8, 2), 500.0);
        assert_eq!(place.at, 500.0);
    }

    #[test]
    fn a_song_joined_in_the_middle_is_found_by_its_ticks() {
        let mut place = Place::default();
        for clock in 5000..5200 { place.follow(at(7, clock), 500.0); }
        assert!((place.at - 5200.0 * 500.0).abs() < 2000.0, "{}", place.at);
    }

    fn file(intro: usize, looped: usize, sound: impl Fn(usize) -> i16) -> Vec<u8> {
        let mut bytes = b"PDFM".to_vec();
        for word in [CLIP_RATE, intro as u32, looped as u32] { bytes.extend(word.to_le_bytes()); }
        for i in 0..intro + looped { for _ in 0..2 { bytes.extend(sound(i).to_le_bytes()); } }
        bytes
    }

    #[test]
    fn a_recording_goes_round_its_loop() {
        let clip = Clip::read(&file(10, 100, |i| i as i16 * 100)).unwrap();
        assert_eq!(clip.sample(5.0), [500, 500]);
        assert_eq!(clip.sample(5.5), [550, 550]);
        assert_eq!(clip.sample(110.0), clip.sample(10.0), "after the end, the loop's start");
        assert_eq!(clip.sample(10.0 + 100.0 * 7.0 + 3.0), clip.sample(13.0));
    }

    #[test]
    fn a_broken_or_empty_recording_is_not_played() {
        let whole = file(10, 100, |i| i as i16 * 100);
        assert!(Clip::read(&whole[..whole.len() - 4]).is_none(), "cut short");
        assert!(Clip::read(b"PDFM").is_none() && Clip::read(&[]).is_none());
        assert!(Clip::read(&file(10, 0, |_| 9)).is_none(), "no loop");
        assert!(Clip::read(&file(0, 200_000, |_| 0)).is_none(), "silence");
        assert!(Clip::read(&file(0, 200_000, |i| if i % 1568 < 700 { 4000 } else { -4000 })).is_none(),
            "a buzz, the sound engine stopped");
        let song = |i: usize| ((i as f32 / 12.0).sin() * (2000 + (i / 9000 % 5) * 900) as f32) as i16;
        assert!(Clip::read(&file(0, 200_000, song)).is_some());
    }

    /// A player whose recorder is this test, with a song of 60 s recorded.
    fn player() -> (Player, Receiver<Ask>, Sender<Answer>) {
        let (ask, asks) = channel();
        let (answer, answers) = channel();
        (Player {
            rate: 65_536, known: Arc::new(AtomicU8::new(KNOWN)), ask, answers, clips: Vec::new(),
            asked: Vec::new(), frames: 0, tally: Tally::default(), told: 0, wanted: true, fast: None, used: false, place: Place::default(),
            playing: None, heard: false, carry: 0.0, ease: Ease::default(),
        }, asks, answer)
    }

    fn song_clip() -> Arc<Clip> {
        // Each frame says its own number, so the place played can be read.
        let looped = 30_000;
        Arc::new(Clip { pcm: (0..looped).flat_map(|i| [i as i16; 2]).collect(), intro: 0, looped, rate: CLIP_RATE })
    }

    #[test]
    fn the_music_keeps_its_speed_and_its_place() {
        let (mut player, asks, answer) = player();
        let frame = 1097; // 65536 / 59.73
        let heard = |player: &mut Player, live| {
            let mut pcm = vec![-5i16; frame * 2];
            player.play(live, &mut pcm);
            pcm
        };
        for clock in 1..=10 { assert_eq!(heard(&mut player, Some(at(7, clock))).len(), frame * 2); }
        assert!(asks.try_recv().is_err(), "nothing is recorded before Fast Forward");
        player.throttle(Some(179.2));
        assert_eq!(heard(&mut player, Some(at(7, 11))).len(), frame * 2, "sped up until recorded");
        assert!(!player.realtime() && player.paces());
        assert!(matches!(asks.try_recv(), Ok(Ask::Song(7))));
        answer.send((7, Some(song_clip()))).unwrap();
        let pcm = heard(&mut player, Some(at(7, 12)));
        assert!(player.realtime());
        assert!((365..=366).contains(&(pcm.len() / 2)), "a third of a frame: {}", pcm.len() / 2);
        // From where the game's song is (11 frames in), a click eased.
        let (first, last) = (pcm[0], *pcm.last().unwrap());
        assert_eq!(first, -5, "from the last sound heard");
        let place = 11.0 * frame as f64 / 2.0 + 365.0 / 2.0;
        assert!((f64::from(last) - place).abs() < 1500.0, "{last} {place}");
        // Three times the frames, one time the sound.
        let mut total = 0;
        for clock in 13..193 { total += heard(&mut player, Some(at(7, clock))).len() / 2; }
        assert!((total as f64 - 65_536.0 * 180.0 / 179.2).abs() < 3.0, "{total}");
        // The break between two songs is quiet, the next song sped up until
        // it is recorded, and at once the game's own after Fast Forward.
        assert!(heard(&mut player, None).len() < frame);
        assert!(player.realtime());
        assert_eq!(heard(&mut player, Some(at(8, 1))).len(), frame * 2);
        assert!(matches!(asks.try_recv(), Ok(Ask::Song(8))));
        answer.send((8, None)).unwrap();
        assert_eq!(heard(&mut player, Some(at(8, 2))).len(), frame * 2, "it can't be recorded");
        player.throttle(None);
        assert_eq!(heard(&mut player, None).len(), frame * 2);
    }

    #[test]
    fn sped_up_leaves_the_games_sound_alone() {
        let (mut player, asks, _answer) = player();
        player.want(false);
        player.throttle(Some(179.2));
        let mut pcm: Vec<i16> = (0..2194).map(|i| i as i16).collect();
        let own = pcm.clone();
        player.play(Some(at(7, 1)), &mut pcm);
        assert_eq!(pcm, own);
        assert!(!player.paces() && !player.realtime() && asks.try_recv().is_err());
    }

    /// With real cores and a game, by hand:
    /// STEADY_LIB=folder STEADY_CORE=mgba STEADY_ROM=game.gba STEADY_OUT=out.pcm
    #[test]
    #[ignore = "needs the cores and a game"]
    fn steady_with_a_real_game() {
        let var = |name: &str| std::env::var(name).unwrap();
        let (lib, core) = (PathBuf::from(var("STEADY_LIB")), var("STEADY_CORE"));
        let dir = tempfile::tempdir().unwrap();
        let mut game = slot_retro::LibretroCore::open_with(&lib.join(format!("lib{core}_libretro.so")),
            dir.path(), dir.path()).unwrap();
        let rom = PathBuf::from(var("STEADY_ROM"));
        game.load(&rom).unwrap();
        let info = game.av_info();
        let mut player = Player::new(Game { rom, library: lib.join("libpokedaisy_libretro.so"),
            storage: dir.path().into() }, info.sample_rate as i32).unwrap();
        player.want(true);
        let (mut out, mut was) = (Vec::<u8>::new(), String::new());
        for i in 0..9000usize {
            let fast = i >= 1700 && !(3200..3400).contains(&i);
            player.throttle(fast.then_some(info.fps as f32 * 3.0));
            let press = i > 1900 && i % 60 < 4;
            game.run_frame(slot_retro::ButtonMask(if press { slot_retro::ButtonMask::A } else { 0 }));
            let mut pcm = game.take_audio();
            let (whole, before) = (pcm.len(), player.place.song);
            player.sound(&game, &mut pcm);
            let now = format!("{:?} song {:07x} offered {}", player.ease.source, player.place.song, player.offered());
            if now != was || before != player.place.song {
                println!("{i}: {now} at {:.0} clock {} ({whole} -> {})", player.place.at, player.place.clock, pcm.len());
                was = now;
            }
            // Sped up, as the speaker does it: here, one frame in three.
            if fast && !player.realtime() && i % 3 != 0 { pcm.clear(); }
            out.extend(pcm.iter().flat_map(|s| s.to_le_bytes()));
            if fast { std::thread::sleep(Duration::from_millis(5)); }
        }
        std::fs::write(var("STEADY_OUT"), out).unwrap();
    }
}
