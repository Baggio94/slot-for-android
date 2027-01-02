//! A game started by another app: a frontend (ES-DE, Daijisho, Beacon,
//! Cocoon...) hands slot. a ROM file, as it would RetroArch or a standalone
//! emulator. slot. finds the game in its own library, puts its cart in (at
//! once, or with the animation: Settings > Systems > Android > Frontend
//! Animation), and goes back to the frontend once the game is ejected and
//! saved. A frontend may name the core ("core" extra: mgba, gpsp,
//! gambatte, pokedaisy...), for that launch only. A second game asked while
//! one plays: the first is saved and ejected, then the second goes in.
use super::*;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8};

/// What a frontend asked for (MainActivity.acceptFrontendLaunch).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FrontendAsk {
    /// The address the frontend handed over (content:// or file://).
    pub uri: String,
    /// The file's name, as Android gave it (may be empty).
    pub name: String,
    /// A library key (`gba/pokemon emerald.gba`), from apps that send one.
    pub key: String,
    /// The core asked for, empty or "auto" for slot.'s own choice.
    pub core: String,
}

/// The frontend's game from its ask to its eject.
#[derive(Default)]
pub(super) struct Frontend {
    ask: Option<(FrontendAsk, Instant)>,
    /// The cart the frontend started, by its library address.
    playing: Option<String>,
    /// The core the frontend chose for that cart, this launch only.
    core: Option<(String, Core)>,
    /// The core the last game was opened for. It may run on another: one
    /// slot. had to put in its place (WarioWare: Twisted! asked for on gpSP
    /// runs on mGBA).
    wanted: Option<Core>,
    /// The game playing was asked to eject for the next one.
    eject_asked: bool,
    /// When another game's cart was last in, not started yet (a window asks
    /// the player about it): the ask waits its turn behind it.
    behind: Option<Instant>,
    /// Its game ejected: back to the frontend once the save is written.
    leaving: bool,
    /// When slot. told Android to go back to the frontend.
    left_at: Option<Instant>,
    /// When the shelves were asked for a hidden game's cart (FRONTEND_CART).
    shown: Option<Instant>,
    /// When the player answered a window before a game started from the
    /// shelf, until its screen is on.
    answered: Option<Instant>,
}

impl Frontend {
    /// The game playing leaves for another one asked for: its picture is no
    /// longer seen.
    pub(super) fn swapping(&self) -> bool { self.ask.is_some() && self.eject_asked }

    pub(super) fn core_wanted(&mut self, core: Core) { self.wanted = Some(core); }

    /// The shelves were built again under the ask (the first cart of an empty
    /// shelf): seconds on a slow handheld, no time against the game.
    pub(super) fn carried(mut self) -> Self {
        self.behind = Some(Instant::now());
        self
    }

    /// Its game is over: its cart is still seen until the frontend is back.
    pub(super) fn cart_out(&self) -> bool { self.leaving || self.left_at.is_some() }
}

/// The eject's save, for the way back: 0 being written, 1 written, 2 failed.
static SAVED: AtomicU8 = AtomicU8::new(0);
/// The ROM folder read again for a game the library doesn't hold: 0 not
/// asked, then LOOK_ASKED to LOOK_FOUND.
static LOOK: AtomicU8 = AtomicU8::new(0);
const LOOK_ASKED: u8 = 1;
const LOOK_READING: u8 = 2;
/// Read: what it had is in the library.
const LOOK_DONE: u8 = 3;
/// Read, the game is there: the shelves take it once no game plays.
const LOOK_FOUND: u8 = 4;
/// Not in the ROM folder, or there is none: the frontend's file itself is
/// to be read.
const FILE_ASKED: u8 = 5;
const FILE_READING: u8 = 6;
/// Read: its cart is on the shelf (library::set_guest).
const FILE_READY: u8 = 7;
/// Android doesn't let slot. read it: a window asks for the ROM folder.
const FILE_WINDOW: u8 = 8;
/// Neither, and nothing to ask.
const FILE_REFUSED: u8 = 9;
/// The player went back to the frontend from that window.
const FILE_GIVEN_UP: u8 = 10;
/// No ROM folder can be read: the frontend's file straight away.
static NO_FOLDER: AtomicBool = AtomicBool::new(false);

pub(super) fn no_folder(none: bool) { NO_FOLDER.store(none, Ordering::Release); }

/// What the frontend's game needs from Android (once: taken): 1 the ROM
/// folder read again, 2 its own file read, 0 nothing.
pub(super) fn take_look() -> i32 {
    for (asked, reading, answer) in [(LOOK_ASKED, LOOK_READING, 1), (FILE_ASKED, FILE_READING, 2)] {
        if LOOK.compare_exchange(asked, reading, Ordering::AcqRel, Ordering::Acquire).is_ok() { return answer; }
    }
    0
}

/// The ROM folder was read again, or chosen in the window; `waiting`: it
/// holds the game, the shelves can't take it yet.
pub(super) fn looked(waiting: bool) {
    let _ = LOOK.fetch_update(Ordering::AcqRel, Ordering::Acquire, |look|
        matches!(look, LOOK_READING | FILE_WINDOW).then_some(if waiting { LOOK_FOUND } else { LOOK_DONE }));
}

/// The frontend's file was read: the cart it makes, or none, and whether a
/// window asks for the ROM folder.
pub(super) fn file_read(cart: Option<crate::library::RomEntry>, window: bool) {
    if LOOK.load(Ordering::Acquire) != FILE_READING { return; }
    let look = match cart {
        Some(cart) => { crate::library::set_guest(cart); FILE_READY }
        None if window => FILE_WINDOW,
        None => FILE_REFUSED,
    };
    let _ = LOOK.compare_exchange(FILE_READING, look, Ordering::AcqRel, Ordering::Acquire);
}

/// BACK in that window.
pub(super) fn window_back() {
    let _ = LOOK.compare_exchange(FILE_WINDOW, FILE_GIVEN_UP, Ordering::AcqRel, Ordering::Acquire);
}

/// The game Android prepares already, slot. just starting for it: once its
/// cart is in, it isn't asked for again.
static EARLY: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub(super) fn set_early(uri: String) { *EARLY.lock().unwrap_or_else(|e| e.into_inner()) = Some(uri); }

/// A cart goes in: whether Android has been preparing it. Said once.
pub(super) fn taken_early(uri: &str) -> bool {
    EARLY.lock().unwrap_or_else(|e| e.into_inner()).take().as_deref() == Some(uri)
}

/// What Android prepared came with no cart in for it: it is asked for as any
/// other once its cart goes in.
pub(super) fn early_missed() { *EARLY.lock().unwrap_or_else(|e| e.into_inner()) = None; }

/// slot. is being opened for a frontend's game: its ask waits for the first
/// frame.
pub(super) fn asked_at_start() -> bool {
    INPUT.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|input| matches!(input, Input::FrontendLaunch(_)))
}

/// What a frontend's game needs while it starts behind the dark screen, and
/// that reads nothing of the shelf or the menus. The rest (keys, the lid, a
/// scan's progress...) stays in `input`, in its order, for the shelf: 0.1 s.
pub(super) fn ahead_of_the_shelf(input: &mut std::collections::VecDeque<Input>) -> Vec<Input> {
    let (ahead, rest): (std::collections::VecDeque<_>, _) = input.drain(..).partition(for_the_game);
    *input = rest;
    ahead.into()
}

/// What a game just started needs while the menus are still being drawn
/// behind it: what came for it, and its buttons (the D-pad, A, B, X, Y, L1,
/// R1, START) until any other key, which may open a menu. The rest stays in
/// `input`, in its order.
pub(super) fn ahead_of_the_menus(input: &mut std::collections::VecDeque<Input>, hotkey: i32) -> Vec<Input> {
    let mut ahead = Vec::new();
    let mut rest = std::collections::VecDeque::new();
    for waiting in input.drain(..) {
        let plays = match waiting {
            Input::Key(code, _) | Input::PadKey { code, .. } => code != hotkey
                && matches!(code, 19..=22 | 96 | 97 | 99 | 100 | 102 | 103 | 108)
                && !rest.iter().any(|kept| matches!(kept, Input::Key(..) | Input::PadKey { .. })),
            _ => for_the_game(&waiting),
        };
        if plays { ahead.push(waiting) } else { rest.push_back(waiting) }
    }
    *input = rest;
    ahead
}

/// Whether something that waits for the menus is among `input`: a key of
/// theirs, the Hotkey Button (ahead_of_the_menus), Android's Back, or a
/// finger.
pub(super) fn asks_for_a_menu(input: &std::collections::VecDeque<Input>, hotkey: i32) -> bool {
    let mut all: std::collections::VecDeque<Input> = input.iter()
        .filter(|i| matches!(i, Input::Key(..) | Input::PadKey { .. } | Input::Touch(..) | Input::BackGesture)).cloned().collect();
    ahead_of_the_menus(&mut all, hotkey);
    !all.is_empty()
}

fn for_the_game(input: &Input) -> bool {
    matches!(input, Input::FrontendLaunch(_) | Input::GameReady { .. } | Input::GameAhead { .. }
        | Input::Controllers(_) | Input::Sticks { .. } | Input::RaNetworkAvailable | Input::RaAccountConfigured)
}

/// slot. may go back to the frontend (MainActivity, its 100 ms pulse).
pub(super) static LEAVE: AtomicBool = AtomicBool::new(false);
/// A frontend's game goes out: slot. will leave for the frontend, which
/// Android draws again behind it meanwhile. Until the next ask, or the save
/// failed.
pub(super) static GOING: AtomicBool = AtomicBool::new(false);

/// Android's start screen, still over a slot. opened for a frontend's game:
/// the game's screen coming on waits for it to go, or nobody saw it come on
/// (KONKR Pocket Advance, 2027-01-01).
#[derive(Default)]
pub(super) struct StartScreen {
    up: bool,
    /// Since when a game is ready under it.
    waited: Option<Instant>,
}

impl StartScreen {
    /// Android says when it is gone; it may have put none up.
    const AT_MOST: std::time::Duration = std::time::Duration::from_millis(300);

    pub(super) fn set(&mut self, up: bool) { *self = Self { up, waited: None }; }

    /// Asked once the game is ready.
    fn gone(&mut self, now: Instant) -> bool {
        let since = *self.waited.get_or_insert(now);
        if self.up && now.duration_since(since) >= Self::AT_MOST { self.up = false; }
        if !self.up { self.waited = None; }
        !self.up
    }
}

pub(super) static START_SCREEN: std::sync::Mutex<StartScreen> =
    std::sync::Mutex::new(StartScreen { up: false, waited: None });

/// Nothing of Android's is over the game about to come on.
pub(super) fn start_screen_gone() -> bool {
    START_SCREEN.lock().unwrap_or_else(|e| e.into_inner()).gone(Instant::now())
}

/// The time this launch spent on a window's question (a save deleted
/// elsewhere, two saves...), in ms: the game wasn't being read meanwhile.
static ASKED_MS: AtomicU64 = AtomicU64::new(0);

/// The player answered a window before the game (nativeLaunchAsked).
pub(super) fn launch_asked(ms: u64) {
    ASKED_MS.fetch_add(ms, Ordering::AcqRel);
}

/// The player's answer to a window before the game lets it start.
static ANSWERED: AtomicBool = AtomicBool::new(false);

/// The game starts after the window (nativeLaunchAnswered).
pub(super) fn launch_answered() {
    ANSWERED.store(true, Ordering::Release);
}

/// The screen is still dark for a game read since `reading`, `asked_ms` of
/// it spent on a window.
fn still_dark(reading: Duration, asked_ms: u64) -> bool {
    reading < DARK_AT_MOST + Duration::from_millis(asked_ms)
}

/// How long an ask waits for the library (a cold start) or the game before
/// it is given up.
const ASK_WAIT: Duration = Duration::from_secs(30);
/// How long the shelves have to show a hidden game's cart.
const SHOWN_WAIT: Duration = Duration::from_secs(5);
/// Frontend Animation off: the screen stays dark, the cart in, this long
/// after slot. asked to go back (Android takes a moment to switch), so the
/// cart is never seen coming out.
const DARK_UNTIL_GONE: Duration = Duration::from_millis(1500);
/// How long the cart waits for its face before it goes in: with SEATED_AT, no
/// more than INSERT_S.
const FACE_WAIT: Duration = Duration::from_millis(250);
/// How long the screen stays dark for a game being read: past it the shelf
/// and its cart show slot. is at work.
const DARK_AT_MOST: Duration = Duration::from_secs(4);

impl Engine {
    /// MainActivity's frontend launch (Input::FrontendLaunch).
    pub(super) fn frontend_asked(&mut self, ask: FrontendAsk) {
        crate::log_info(&format!("Frontend launch asked: {} ({}), core {:?}",
            ask.name, ask.uri, ask.core));
        self.frontend.ask = Some((ask, Instant::now()));
        self.frontend.behind = None;
        self.frontend.eject_asked = false;
        // Its question closed, or its cart came out, just before this one was
        // asked for: slot. no longer goes back, the new game would be left
        // behind (Nova and RPC 2026-12-30).
        self.frontend.leaving = false;
        self.frontend.left_at = None;
        LEAVE.store(false, Ordering::Release);
        GOING.store(false, Ordering::Release);
        LOOK.store(if NO_FOLDER.swap(false, Ordering::AcqRel) { FILE_ASKED } else { 0 }, Ordering::Release);
        self.step_frontend();
    }

    /// The core this launch runs on: the frontend's choice for its cart,
    /// else the player's (core_selection::selected_for).
    pub(super) fn core_for_launch(&self, storage: &Path, uri: &str, platform: Platform) -> Core {
        match &self.frontend.core {
            Some((asked, core)) if asked == uri => *core,
            _ => core_selection::selected_for(storage, uri, platform),
        }
    }

    /// The cart that went in is no longer the frontend's choice of core
    /// (cancelled, or ejected).
    pub(super) fn frontend_cart_out(&mut self) {
        self.frontend.core = None;
    }

    /// The game's eject (finish_game_eject): back to the frontend once it is
    /// saved, unless another game was asked meanwhile. Returns whether the
    /// eject's save must report to SAVED.
    pub(super) fn frontend_ejecting(&mut self, saved: bool) -> bool {
        self.frontend.core = None;
        let ours = self.frontend.playing.is_some()
            && self.frontend.playing == self.requested_uri;
        self.frontend.playing = None;
        if !ours || self.frontend.ask.is_some() { return false; }
        self.frontend.leaving = true;
        GOING.store(true, Ordering::Release);
        // Ejected without saving (chosen after SAVE FAILED, or nothing to
        // save): nothing to wait for.
        SAVED.store(if saved { 0 } else { 1 }, Ordering::Release);
        if !self.settings.frontend_animation { self.eject_sound_armed = false; }
        saved
    }

    /// The player chose not to play in a window before the game: back to
    /// the frontend, as after an eject with nothing to save.
    pub(super) fn frontend_cancelled(&mut self, uri: &str) {
        if self.frontend.playing.as_deref() != Some(uri) || self.frontend.ask.is_some() { return; }
        self.frontend_ejecting(false);
    }

    /// The eject's save written (or not), off the engine's thread.
    pub(super) fn frontend_saved(ok: bool) {
        SAVED.store(if ok { 1 } else { 2 }, Ordering::Release);
    }

    /// Frontend Animation off: only the game's screen is seen, lighting up
    /// and going out over black, not even its cart.
    pub(super) fn frontend_dark(&self) -> bool {
        !self.settings.frontend_animation && self.frontend_hides_shelf()
    }

    /// From the frontend to the game and back the shelf is never seen: with
    /// Frontend Animation, the game's cart alone, without its neighbours
    /// (Siham 2026-12-27).
    pub(super) fn frontend_hides_shelf(&self) -> bool {
        let ours = self.frontend.playing.is_some() && self.frontend.playing == self.requested_uri;
        self.frontend.leaving
            || self.frontend.left_at.is_some_and(|at| at.elapsed() < DARK_UNTIL_GONE)
            || self.frontend.ask.as_ref().is_some_and(|(_, at)| at.elapsed() < DARK_AT_MOST
                || LOOK.load(Ordering::Acquire) == FILE_WINDOW)
            || ours && self.game.is_some()
            || ours && self.inserted && self.refusal.is_none() && self.overlay == ShelfOverlay::None
                && self.insert_started.is_some_and(|at|
                    still_dark(at.elapsed(), ASKED_MS.load(Ordering::Acquire)))
    }

    /// A window asked about the game the player started from the shelf: the
    /// answer leads to its screen, not back to the shelf for a moment
    /// (Siham 2027-01-02).
    pub(super) fn answered_dark(&self) -> bool {
        self.inserted && self.game.is_none() && self.refusal.is_none() && self.overlay == ShelfOverlay::None
            && self.frontend.answered.is_some_and(|at| at.elapsed() < DARK_AT_MOST)
    }

    /// Its screen lights up over black too, not over its cart.
    pub(super) fn answered_lights_up(&self) -> bool {
        self.frontend.answered.is_some_and(|at| self.game.is_some() || at.elapsed() < DARK_AT_MOST)
    }

    /// Each frame: an answer come in, or its game on screen.
    fn step_answered(&mut self) {
        if ANSWERED.swap(false, Ordering::AcqRel) && self.game.is_none()
            && (self.frontend.playing.is_none() || self.frontend.playing != self.requested_uri) {
            self.frontend.answered = Some(Instant::now());
        }
        if !self.inserted || self.game.is_some() && self.screen_power >= 1.0 {
            self.frontend.answered = None;
        }
    }

    /// The cart a frontend asked for is about to go in and its face is still
    /// being drawn (no shelf showed it before): it waits a moment, or it came
    /// up halfway in. The game is read meanwhile, no launch is longer: the cart
    /// seats well before INSERT_S.
    pub(super) fn frontend_cart_undrawn(&self) -> bool {
        self.settings.frontend_animation && self.inserted && self.progress == 0.0
            && self.frontend.playing.is_some() && self.frontend.playing == self.requested_uri
            && self.insert_started.is_some_and(|at| at.elapsed() < FACE_WAIT)
            && self.shelves.get(self.active).is_some_and(|shelf| shelf.face(shelf.index).is_none())
    }

    /// Each frame: the ask waiting for its turn, the way back.
    pub(super) fn step_frontend(&mut self) {
        self.step_answered();
        let animated = self.settings.frontend_animation;
        // Its game didn't start: the cart is the player's again.
        if self.game.is_none() && !self.inserted { self.frontend.playing = None; }
        if self.frontend.leaving {
            match SAVED.load(Ordering::Acquire) {
                // The screen's power-off seen whole, then (with the
                // animation) the cart out too.
                1 if !self.exiting_screen && (!animated || self.progress <= 0.0) => {
                    self.frontend.leaving = false;
                    self.frontend.left_at = Some(Instant::now());
                    crate::log_info("Frontend game ejected: back to the frontend");
                    LEAVE.store(true, Ordering::Release);
                }
                // Not saved: slot. stays, its message on screen.
                2 => {
                    self.frontend.leaving = false;
                    GOING.store(false, Ordering::Release);
                }
                _ => {}
            }
        }
        // Without the animation, the dark screen over the seated cart holds
        // until slot. is gone: no cart coming out.
        let going = self.frontend.leaving
            || self.frontend.left_at.is_some_and(|at| at.elapsed() < DARK_UNTIL_GONE);
        if !going { self.frontend.left_at = None; }
        if going && !animated && self.game.is_none() && !self.inserted && self.progress > 0.0 {
            self.eject_hold_remaining = self.eject_hold_remaining.max(0.05);
        }
        let Some((ask, at)) = self.frontend.ask.clone() else {
            // The frontend's game from outside the ROM folder is over.
            let over = self.frontend.playing.is_none() && self.game.is_none() && !self.inserted
                && self.progress <= 0.0 && !self.exiting_screen && !going;
            if over && crate::library::has_guest() { crate::library::drop_guest(); }
            // Hidden again, as the player has it.
            if over && FRONTEND_CART.lock().unwrap_or_else(|e| e.into_inner()).take().is_some() {
                RESHELVE.store(true, Ordering::Release);
            }
            return;
        };
        let look = LOOK.load(Ordering::Acquire);
        // A big file or folder being read, a window the player reads: no
        // time against the game.
        if self.inserted && self.game.is_none()
            || matches!(look, LOOK_READING | FILE_READING | FILE_WINDOW) {
            self.frontend.behind = Some(Instant::now());
        }
        let waited = self.frontend.behind.map_or(at, |behind| at.max(behind)).elapsed();
        if waited > ASK_WAIT {
            self.frontend.ask = None;
            set_message("The game from the frontend couldn't start.".into());
            return;
        }
        let found = {
            let library = crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
            match look {
                FILE_READY => library.guest.as_ref().map(|guest| guest.uri.clone()),
                FILE_ASKED.. => None,
                _ => match library.entries.as_ref() {
                    // slot. is just starting.
                    None => return,
                    Some(entries) => find_game(entries, &library.keys, &ask),
                },
            }
        };
        let Some(uri) = found else {
            self.frontend_not_found();
            return;
        };
        self.frontend_play(&ask, uri);
    }

    /// The library doesn't hold the game asked for: maybe put in the ROM
    /// folder since slot. read it, which it does at its start only.
    fn frontend_not_found(&mut self) {
        match LOOK.load(Ordering::Acquire) {
            0 => LOOK.store(LOOK_ASKED, Ordering::Release),
            // Not in it: the file itself, where it is.
            LOOK_DONE => LOOK.store(FILE_ASKED, Ordering::Release),
            FILE_GIVEN_UP => {
                self.frontend.ask = None;
                self.frontend.left_at = Some(Instant::now());
                LEAVE.store(true, Ordering::Release);
            }
            // Android's side said why.
            FILE_READY | FILE_REFUSED => self.frontend.ask = None,
            LOOK_FOUND if self.game.is_some() => self.frontend_next_game(),
            _ => {}
        }
    }

    /// The game playing is saved and ejected for the one asked for.
    fn frontend_next_game(&mut self) {
        if self.game.as_ref().is_some_and(|game| game.linked()) {
            self.frontend.ask = None;
            set_message("Leave Multiplayer before starting another game.".into());
            return;
        }
        if matches!(self.overlay, ShelfOverlay::EjectFailed { .. }) { return; }
        if self.frontend.eject_asked {
            // Its eject was cancelled (SAVE FAILED, Cancel): it stays.
            self.frontend.ask = None;
            self.frontend.eject_asked = false;
            return;
        }
        self.frontend.eject_asked = true;
        self.on_exit_game();
    }

    /// The cart in, playing or still being read, is asked for again on a core
    /// it isn't on.
    fn frontend_asks_another_core(&self, ask: &FrontendAsk, uri: &str) -> bool {
        let asked = frontend_core(asked_core(ask), uri, self.current_cart_platform());
        match &self.game {
            Some(game) => another_core(asked, Some(game.core_kind()), self.frontend.wanted),
            // Not opened yet: what this launch is to open.
            None => another_core(asked, asked.and_then(|_| {
                let paths = PATHS.lock().unwrap_or_else(|e| e.into_inner());
                paths.as_ref().map(|(root, _)| self.core_for_launch(root, uri, self.current_cart_platform()))
            }).or(asked), None),
        }
    }

    /// The frontend's game, found in the library at `uri`: swapped in for
    /// the one playing, or put in once the shelf is free.
    fn frontend_play(&mut self, ask: &FrontendAsk, uri: String) {
        // A game playing: the same one goes on, another one is saved and
        // ejected first (hot swap). So is the same one asked for on another
        // core: it went on with the one it had (2027-01-01).
        if self.game.is_some() {
            if self.requested_uri.as_deref() == Some(uri.as_str()) && !self.frontend_asks_another_core(ask, &uri) {
                self.frontend.ask = None;
                self.frontend.playing = Some(uri);
                return;
            }
            self.frontend_next_game();
            return;
        }
        // Frontend Animation off: the last game's screen and its cart, never
        // seen going off and coming out, are gone at once (the next game
        // waited 0.7 s for them, KPA 2026-12-27).
        if !self.settings.frontend_animation && !self.inserted && (self.exiting_screen || self.progress > 0.0) {
            self.exiting_screen = false;
            self.screen_power = 0.0;
            self.gpu.set_screen_power(0.0);
            self.progress = 0.0;
            self.eject_hold_remaining = 0.0;
            self.eject_sound_armed = false;
            crate::frame_watch::cart_out();
        }
        // Asked again while it is read, or a window asks about it: it goes on.
        // On another core, it is swapped once it plays, if it still differs.
        if self.inserted && self.requested_uri.as_deref() == Some(uri.as_str()) {
            if self.frontend_asks_another_core(ask, &uri) { return; }
            self.frontend.ask = None;
            self.frontend.playing = Some(uri);
            return;
        }
        // A cart going in or coming out: its turn comes after.
        if self.inserted || self.progress > 0.0 || self.exiting_screen { return; }
        let place = self.shelves.iter().enumerate()
            .filter(|(rack, _)| *rack != RECENTS_RACK)
            .find_map(|(rack, shelf)| shelf.carts.iter()
                .position(|cart| cart.rom.to_string_lossy() == uri)
                .map(|index| (rack, index)));
        let Some((rack, index)) = place else {
            // Just put in the ROM folder: the shelves take it in a moment.
            let library = crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner()).version;
            if self.library_version != library { return; }
            // Its console or itself is hidden in slot., as by a player who
            // starts it from the frontend only: its cart comes for the game.
            let shown = FRONTEND_CART.lock().unwrap_or_else(|e| e.into_inner()).replace(uri.clone());
            if shown.as_deref() != Some(uri.as_str()) {
                self.frontend.shown = Some(Instant::now());
                RESHELVE.store(true, Ordering::Release);
            } else if self.frontend.shown.is_none_or(|at| at.elapsed() > SHOWN_WAIT) {
                self.frontend.ask = None;
                set_message(format!("{} is hidden on its shelf.", display_name(ask)));
            }
            return;
        };
        self.frontend.ask = None;
        self.frontend.eject_asked = false;
        // The shelf as A finds it: no menu, the cart chosen.
        if matches!(self.overlay, ShelfOverlay::Multiplayer) { self.cancel_link_discovery(); }
        self.overlay = ShelfOverlay::None;
        self.picker = None;
        if self.active != rack { self.shelves[self.active].release_hold(); }
        self.active = rack;
        self.shelves[rack].index = index;
        self.remember_shelf_group();
        self.letter_shown_at = None;
        self.platform_shown_at = Some(Instant::now());
        self.last_cart_navigation = Instant::now();
        let platform = self.shelves[rack].carts[index].platform;
        self.frontend.core = frontend_core(asked_core(ask), &uri, platform).map(|core| (uri.clone(), core));
        ASKED_MS.store(0, Ordering::Release);
        self.handle(Input::Key(96, true));
        self.handle(Input::Key(96, false));
        if !self.inserted {
            self.frontend.core = None;
            return;
        }
        self.frontend.playing = Some(uri);
        if !self.settings.frontend_animation {
            // Seated at once: no slide, no insert sound; the core opens as
            // soon as the ROM is ready (open_core_during_insert).
            self.progress = 1.0;
            self.insert_started = Some(Instant::now() - Duration::from_secs_f32(INSERT_S));
            self.a_down_at = None;
        }
    }
}

/// A core asked for that is neither the one the game runs on, nor the one it
/// was opened for. slot.'s own choice ("auto", or none) is any.
fn another_core(asked: Option<Core>, runs: Option<Core>, opened_for: Option<Core>) -> bool {
    asked.is_some() && asked != runs && asked != opened_for
}

/// The name the player knows the game by, for a message.
fn display_name(ask: &FrontendAsk) -> String {
    let name = if ask.name.is_empty() { file_name(&document_path(&ask.uri)) } else { ask.name.clone() };
    if name.is_empty() { "This game".into() } else { name }
}

/// The core the ask names; a .neo file handed over alone asks for Geolith,
/// the only core that reads it (its cart may start on FinalBurn Neo).
fn asked_core(ask: &FrontendAsk) -> &str {
    let named = squash(&ask.core);
    let name = if ask.name.is_empty() { document_path(&ask.uri) } else { ask.name.clone() };
    if (named.is_empty() || named == "auto") && name.to_ascii_lowercase().ends_with(".neo") {
        return "geolith";
    }
    &ask.core
}

/// The core a frontend asked for, if this cart can run on it: by its
/// libretro name (mgba, gpsp, gambatte, pokedaisy, mupen64plus_next...) or
/// its own (mGBA, Genesis Plus GX...), any case, spaces and signs left out.
/// "auto" or nothing: slot.'s own choice. PokeDaisy only on the Pokemon
/// games it plays; a file that decides its core (a Neo Geo .neo) keeps it.
fn frontend_core(asked: &str, uri: &str, platform: Platform) -> Option<Core> {
    let wanted = squash(asked);
    if wanted.is_empty() || wanted == "auto" || wanted == "slot" { return None; }
    let core = core_named(&wanted)?;
    if core == Core::Android || !core.runs(platform) {
        set_message(format!("{} doesn't play this system: slot.'s choice instead.", core.text()));
        return None;
    }
    if core == Core::PokeDaisy && !core_selection::pokedaisy_plays(uri, platform) {
        set_message("PokeDaisy plays the Pokemon games only: slot.'s choice instead.".into());
        return None;
    }
    if core_selection::imposed(uri, platform).is_some_and(|imposed| imposed != core) { return None; }
    Some(core)
}

fn core_named(wanted: &str) -> Option<Core> {
    let alias = match wanted {
        "mupen" | "mupen64plus" | "mupen64" => Some(Core::Mupen64PlusNext),
        "parallel" | "parallel64" => Some(Core::ParallelN64),
        "gpgx" | "genesisplus" => Some(Core::GenesisPlusGx),
        "beetlengp" | "neopop" => Some(Core::Neopop),
        "beetlewswan" | "wswan" => Some(Core::BeetleCygne),
        "pcefast" => Some(Core::BeetlePceFast),
        "finalburn" | "finalburnneo" => Some(Core::FbNeo),
        _ => None,
    };
    alias.or_else(|| Core::ALL.into_iter()
        .find(|core| squash(core.as_str()) == wanted || squash(core.text()) == wanted))
}

/// Lower case letters and digits only.
fn squash(name: &str) -> String {
    name.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

/// The library's cart for a frontend's file: by its library key, then the
/// same file (the frontend and slot. reading the same folder, by different
/// addresses), then its name (the system's folder deciding between
/// namesakes).
fn find_game(entries: &[crate::library::RomEntry], keys: &BTreeMap<String, String>,
             ask: &FrontendAsk) -> Option<String> {
    if !ask.key.is_empty() {
        if let Some((uri, _)) = keys.iter().find(|(_, key)| key.eq_ignore_ascii_case(ask.key.trim())) {
            return Some(uri.clone());
        }
    }
    let path = document_path(&ask.uri);
    if !path.is_empty() {
        if let Some(entry) = entries.iter().find(|entry| document_path(&entry.uri) == path) {
            return Some(entry.uri.clone());
        }
    }
    let name = if ask.name.is_empty() { file_name(&path) } else { ask.name.clone() };
    if name.is_empty() { return None; }
    // A Neo Geo .neo whose game is on the shelf as its .zip set: that cart.
    if let Some(entry) = entries.iter().find(|entry| {
        let twin = document_path(&entry.twin_uri);
        !twin.is_empty() && (twin == path || file_name(&twin).eq_ignore_ascii_case(&name))
    }) {
        return Some(entry.uri.clone());
    }
    let namesakes: Vec<&crate::library::RomEntry> = entries.iter()
        .filter(|entry| entry_name(entry).eq_ignore_ascii_case(&name))
        .collect();
    if namesakes.len() <= 1 { return namesakes.first().map(|entry| entry.uri.clone()); }
    // Several: the one in the system the frontend's folders name, the
    // closest path after that.
    let systems: Vec<Platform> = path.split(['/', ':']).filter_map(folder_system).collect();
    namesakes.iter()
        .max_by_key(|entry| {
            let system = Platform::parse(&entry.platform).is_some_and(|p| systems.contains(&p));
            (system, common_tail(&document_path(&entry.uri), &path))
        })
        .map(|entry| entry.uri.clone())
}

/// The ROM of the game asked for, to be copied before the screen is up. A Neo
/// Geo set with its .neo beside it may play either: left to its launch.
pub(crate) fn rom_to_copy(entries: &[crate::library::RomEntry], keys: &BTreeMap<String, String>,
                          ask: &FrontendAsk) -> Option<String> {
    let uri = find_game(entries, keys, ask)?;
    entries.iter().any(|entry| entry.uri == uri && entry.twin_uri.is_empty()).then_some(uri)
}

fn entry_name(entry: &crate::library::RomEntry) -> String {
    if entry.filename.is_empty() { file_name(&document_path(&entry.uri)) } else { entry.filename.clone() }
}

/// How many folders and file name two paths share from their end.
fn common_tail(a: &str, b: &str) -> usize {
    a.rsplit(['/', ':']).zip(b.rsplit(['/', ':']))
        .take_while(|(x, y)| x.eq_ignore_ascii_case(y)).count()
}

fn file_name(path: &str) -> String {
    path.rsplit(['/', ':']).next().unwrap_or_default().to_owned()
}

/// A file's place on the device, the same for every app's address of it:
/// `primary:ROMs/gba/game.gba` for the documents of Android's storage
/// (content://.../document/primary%3AROMs%2Fgba%2Fgame.gba), and for a
/// file path (/storage/emulated/0/ROMs/gba/game.gba) or an app's own
/// provider that keeps one. Else the address's last part.
fn document_path(uri: &str) -> String {
    let decoded = percent_decode(uri);
    if let Some(at) = uri.rfind("/document/") {
        return percent_decode(&uri[at + "/document/".len()..]);
    }
    for (start, volume) in [("/storage/emulated/0/", "primary"), ("/sdcard/", "primary")] {
        if let Some(at) = decoded.find(start) {
            return format!("{volume}:{}", &decoded[at + start.len()..]);
        }
    }
    if let Some(at) = decoded.find("/storage/") {
        let rest = &decoded[at + "/storage/".len()..];
        if let Some((volume, path)) = rest.split_once('/') {
            return format!("{volume}:{path}");
        }
    }
    decoded.rsplit('/').next().unwrap_or_default().to_owned()
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(byte) = hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The system a folder of a frontend's ROM tree names: slot.'s own folder
/// names and ES-DE's, RetroArch's and other frontends' usual ones.
fn folder_system(folder: &str) -> Option<Platform> {
    let name = squash(folder);
    Some(match name.as_str() {
        "gba" | "gameboyadvance" => Platform::Gba,
        "gb" | "gameboy" => Platform::Gb,
        "gbc" | "gameboycolor" => Platform::Gbc,
        "nes" | "famicom" | "fc" => Platform::Nes,
        "snes" | "sfc" | "superfamicom" | "supernintendo" => Platform::Snes,
        "md" | "megadrive" | "genesis" => Platform::Md,
        "sms" | "mastersystem" | "mark3" => Platform::Sms,
        "gg" | "gamegear" => Platform::Gg,
        "ngp" | "ngpc" | "neogeopocket" | "neogeopocketcolor" => Platform::Ngp,
        "ws" | "wsc" | "wonderswan" | "wonderswancolor" => Platform::Ws,
        "lynx" | "atarilynx" => Platform::Lynx,
        "pokemini" | "pokemonmini" => Platform::Pokemini,
        "pico8" => Platform::Pico8,
        "neogeo" => Platform::NeoGeo,
        "pce" | "pcengine" | "tg16" | "turbografx16" | "supergrafx" => Platform::Pce,
        "32x" | "sega32x" => Platform::Sega32x,
        "n64" | "nintendo64" => Platform::N64,
        // As the scan names them (ArcadeSets.isFolder).
        arcade if ["arcade", "mame", "hbmame", "fbneo", "fbn", "fba", "finalburn", "cps", "pgm",
            "varcade", "cave3rd", "consolearcade"]
            .iter().any(|start| arcade.starts_with(start)) => Platform::Arcade,
        // And those the ROM folder is read by.
        name => return slot_store::SYSTEMS.iter()
            .find(|system| system.folders.contains(&name)).map(|system| system.platform),
    })
}

#[cfg(test)]
mod start_screen_tests {
    use super::*;

    #[test]
    fn a_game_comes_on_once_androids_start_screen_is_gone() {
        let at = Instant::now();
        let after = |ms| at + std::time::Duration::from_millis(ms);
        let mut screen = StartScreen::default();
        assert!(screen.gone(at), "slot. was open: nothing to wait for");
        screen.set(true);
        assert!(!screen.gone(at), "its coming on would not be seen");
        assert!(!screen.gone(after(120)));
        screen.set(false);
        assert!(screen.gone(after(130)), "at once when it goes");
        screen.set(true);
        assert!(!screen.gone(after(1_000)), "the wait starts with the game");
        assert!(screen.gone(after(1_300)), "Android never said: the game comes on all the same");
        assert!(screen.gone(after(1_310)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::RomEntry;

    /// The game asked for and the library are one for the whole app, and the
    /// tests run side by side: held from the first ask to the end. (Not while
    /// an engine is built, 20 s where no picture is in the cache.)
    fn alone() -> std::sync::MutexGuard<'static, ()> {
        static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        ALONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn entry(uri: &str, filename: &str, platform: &str) -> RomEntry {
        serde_json::from_value(serde_json::json!({
            "title": filename, "filename": filename, "platform": platform, "uri": uri,
        })).expect("entry")
    }

    fn ask(uri: &str, name: &str) -> FrontendAsk {
        FrontendAsk { uri: uri.into(), name: name.into(), key: String::new(), core: String::new() }
    }

    const SLOT_TREE: &str = "content://com.android.externalstorage.documents/tree/primary%3AROMs/document/";

    #[test]
    fn a_document_has_one_path_for_every_app() {
        assert_eq!(document_path(&format!("{SLOT_TREE}primary%3AROMs%2Fgba%2FGame%20One.gba")),
            "primary:ROMs/gba/Game One.gba");
        assert_eq!(document_path(
            "content://com.android.externalstorage.documents/document/primary%3AROMs%2Fgba%2FGame%20One.gba"),
            "primary:ROMs/gba/Game One.gba");
        assert_eq!(document_path("file:///storage/emulated/0/ROMs/gba/Game%20One.gba"),
            "primary:ROMs/gba/Game One.gba");
        assert_eq!(document_path("file:///storage/1A2B-3C4D/ROMs/gb/x.gb"), "1A2B-3C4D:ROMs/gb/x.gb");
        assert_eq!(document_path("content://org.es_de.frontend.provider/root/storage/emulated/0/ROMs/gb/x.gb"),
            "primary:ROMs/gb/x.gb");
        assert_eq!(percent_decode("a%2"), "a%2");
    }

    #[test]
    fn the_frontend_s_file_is_found_in_the_library() {
        let entries = vec![
            entry(&format!("{SLOT_TREE}primary%3AROMs%2Fgba%2FGame.gba"), "Game.gba", "GBA"),
            entry(&format!("{SLOT_TREE}primary%3AROMs%2Fgb%2FTwin.zip"), "Twin.zip", "GB"),
            entry(&format!("{SLOT_TREE}primary%3AROMs%2Fgbc%2FTwin.zip"), "Twin.zip", "GBC"),
        ];
        let keys = BTreeMap::from([(entries[0].uri.clone(), "gba/game.gba".to_owned())]);
        // The same document by another app's tree.
        let other = "content://com.android.externalstorage.documents/tree/primary%3A/document/primary%3AROMs%2Fgba%2FGame.gba";
        assert_eq!(find_game(&entries, &keys, &ask(other, "")), Some(entries[0].uri.clone()));
        // A copy elsewhere: by its name.
        assert_eq!(find_game(&entries, &keys, &ask("content://x.provider/files/game.GBA", "game.GBA")),
            Some(entries[0].uri.clone()));
        // Namesakes: the frontend's folder names the system.
        assert_eq!(find_game(&entries, &keys, &ask("file:///storage/emulated/0/Games/gameboycolor/Twin.zip", "")),
            Some(entries[2].uri.clone()));
        assert_eq!(find_game(&entries, &keys, &ask("file:///storage/emulated/0/Games/gb/Twin.zip", "")),
            Some(entries[1].uri.clone()));
        // By the library's key.
        let mut by_key = ask("", "");
        by_key.key = "GBA/Game.gba".into();
        assert_eq!(find_game(&entries, &keys, &by_key), Some(entries[0].uri.clone()));
        assert_eq!(find_game(&entries, &keys, &ask("file:///sdcard/ROMs/gba/Missing.gba", "")), None);
    }

    /// A game never played waited for the screen, then for its ROM's copy.
    #[test]
    fn a_frontends_game_never_played_is_copied_while_the_screen_starts() {
        let mut both = entry(&format!("{SLOT_TREE}primary%3AROMs%2Fneogeo%2Fmslug2.zip"), "mslug2.zip", "NEOGEO");
        both.twin_uri = format!("{SLOT_TREE}primary%3AROMs%2Fneogeo%2Fmslug2.neo");
        let entries = vec![entry(&format!("{SLOT_TREE}primary%3AROMs%2Fgba%2FGame.gba"), "Game.gba", "GBA"), both];
        let keys = BTreeMap::new();
        assert_eq!(rom_to_copy(&entries, &keys, &ask("file:///sdcard/ROMs/gba/Game.gba", "")),
            Some(entries[0].uri.clone()), "by its address in the library, the one its launch asks for");
        assert_eq!(rom_to_copy(&entries, &keys, &ask("file:///sdcard/ROMs/neogeo/mslug2.zip", "")), None);
        assert_eq!(rom_to_copy(&entries, &keys, &ask("file:///sdcard/ROMs/gba/Missing.gba", "")), None);
    }

    #[test]
    fn a_neo_file_starts_the_cart_it_shares_with_its_zip_on_geolith() {
        let mut cart = entry(&format!("{SLOT_TREE}primary%3AROMs%2Fneogeo%2Fmslug2.zip"), "mslug2.zip", "NEOGEO");
        cart.twin_uri = format!("{SLOT_TREE}primary%3AROMs%2Fneogeo%2FMetal%20Slug%202%20(mslug2).neo");
        let entries = vec![cart];
        let keys = BTreeMap::new();
        let neo = ask("file:///sdcard/ROMs/neogeo/Metal%20Slug%202%20(mslug2).neo", "");
        assert_eq!(find_game(&entries, &keys, &neo), Some(entries[0].uri.clone()));
        let copy = ask("content://x.provider/1", "metal slug 2 (mslug2).neo");
        assert_eq!(find_game(&entries, &keys, &copy), Some(entries[0].uri.clone()));
        assert_eq!(asked_core(&neo), "geolith");
        let zip = ask("file:///sdcard/ROMs/neogeo/mslug2.zip", "");
        assert_eq!(find_game(&entries, &keys, &zip), Some(entries[0].uri.clone()));
        assert_eq!(asked_core(&zip), "");
        assert_eq!(find_game(&entries, &keys, &ask("file:///sdcard/ROMs/neogeo/garou.neo", "")), None);
    }

    #[test]
    fn a_frontend_names_its_core_its_own_way() {
        assert_eq!(core_named(&squash("mgba")), Some(Core::Mgba));
        assert_eq!(core_named(&squash("Genesis Plus GX")), Some(Core::GenesisPlusGx));
        assert_eq!(core_named(&squash("genesis_plus_gx")), Some(Core::GenesisPlusGx));
        assert_eq!(core_named(&squash("PokeDaisy")), Some(Core::PokeDaisy));
        assert_eq!(core_named(&squash("Mupen64Plus-Next")), Some(Core::Mupen64PlusNext));
        assert_eq!(core_named(&squash("parallel_n64")), Some(Core::ParallelN64));
        assert_eq!(core_named("nothing"), None);
        assert_eq!(frontend_core("auto", "content://x", Platform::Gba), None);
        assert_eq!(frontend_core("", "content://x", Platform::Gba), None);
        assert_eq!(frontend_core("gpsp", "content://x", Platform::Gba), Some(Core::Gpsp));
        // gpSP doesn't play the Game Boy.
        assert_eq!(frontend_core("gpsp", "content://x", Platform::Gb), None);
    }

    #[test]
    fn a_game_still_open_changes_core_only_when_the_frontend_names_another() {
        let (mgba, gpsp) = (Some(Core::Mgba), Some(Core::Gpsp));
        assert!(another_core(gpsp, mgba, mgba));
        assert!(!another_core(mgba, mgba, mgba));
        assert!(!another_core(None, mgba, mgba), "Auto keeps the one it has");
        // WarioWare: Twisted! asked for on gpSP, run on mGBA: not read again
        // each time the frontend starts it.
        assert!(!another_core(gpsp, mgba, gpsp));
    }

    #[test]
    fn a_game_still_open_is_saved_and_starts_again_on_the_core_the_frontend_asks_for() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(
            r#"[{"title":"Front","platform":"GBA","uri":"content://frontend-test/Front.gba","code":"AFRE"}]"#).unwrap();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        let _one = alone();
        let d = tempfile::tempdir().unwrap();
        let uri = "content://frontend-test/Front.gba".to_owned();
        let on = |core: &str| FrontendAsk { core: core.into(), ..ask(&uri, "Front.gba") };
        let plays_on_mgba = |engine: &mut Engine| {
            engine.game = Some(crate::game::runahead_tests::idle_game(d.path(), Core::Mgba));
            engine.frontend.core_wanted(Core::Mgba);
        };
        engine.frontend_play(&on("mgba"), uri.clone());
        plays_on_mgba(&mut engine);
        // The same core, or slot.'s own choice: the game goes on.
        for same in ["mgba", "", "auto"] {
            engine.frontend.ask = Some((on(same), Instant::now()));
            engine.frontend_play(&on(same), uri.clone());
            assert!(engine.game.is_some() && engine.frontend.ask.is_none(), "{same:?}: it goes on");
        }
        // Another one: saved, ejected, then in again on that core.
        engine.frontend.ask = Some((on("gpsp"), Instant::now()));
        engine.frontend_play(&on("gpsp"), uri.clone());
        assert!(engine.game.is_none() && !engine.inserted, "its eject first");
        assert!(engine.frontend.ask.is_some() && !engine.frontend.leaving, "slot. doesn't go back to the frontend");
        engine.frontend_play(&on("gpsp"), uri.clone());
        assert!(engine.inserted && engine.frontend.ask.is_none());
        assert_eq!(engine.frontend.core, Some((uri.clone(), Core::Gpsp)));
        assert_eq!(engine.frontend.playing.as_ref(), Some(&uri), "slot. goes back to it after");
    }

    #[test]
    fn a_frontend_game_goes_straight_in_and_slot_goes_back_once_it_is_out() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(
            r#"[{"title":"Front","platform":"GBA","uri":"content://frontend-test/Front.gba","code":"AFRE"}]"#).unwrap();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        let _one = alone();
        let uri = "content://frontend-test/Front.gba".to_owned();
        let asked = FrontendAsk { uri: uri.clone(), name: "Front.gba".into(), key: String::new(),
            core: "gpsp".into() };
        engine.frontend.ask = Some((asked.clone(), Instant::now()));
        engine.overlay = ShelfOverlay::Menu { row: 0 };
        engine.frontend_play(&asked, uri.clone());
        assert!(engine.frontend.ask.is_none());
        assert_eq!(engine.overlay, ShelfOverlay::None, "no menu over the game");
        assert!(engine.inserted, "the cart went in");
        assert_eq!(engine.progress, 1.0, "Frontend Animation off: seated at once");
        assert_eq!(engine.requested_uri.as_deref(), Some(uri.as_str()));
        assert_eq!(engine.frontend.core, Some((uri.clone(), Core::Gpsp)), "the frontend's core, this launch");
        // Ejected (nothing to save here): back to the frontend.
        LEAVE.store(false, Ordering::Release);
        engine.last = Instant::now() - Duration::from_millis(90);
        engine.finish_game_eject(false, None);
        assert!(GOING.load(Ordering::Acquire), "the frontend is drawn again behind slot. while its screen goes dark");
        assert!(engine.last.elapsed() < Duration::from_millis(50), "the time spent saving isn't the screen's");
        assert!(engine.frontend.core.is_none());
        engine.step_frontend();
        assert!(LEAVE.swap(false, Ordering::AcqRel), "slot. goes back to the frontend");
        assert!(engine.eject_hold_remaining > 0.0, "the screen stays dark, the cart in, until slot. is gone");
        assert_eq!(lit(&mut engine), 0, "the frontend comes back over black");
        // The next one goes in at once: no wait for the last cart.
        engine.exiting_screen = true;
        engine.screen_power = 0.6;
        engine.frontend_play(&asked, uri.clone());
        assert!(engine.inserted && engine.eject_hold_remaining == 0.0, "straight in again");
        assert!(!engine.exiting_screen && engine.screen_power == 0.0, "the last game's screen is off");
        engine.inserted = false;
        // With the animation, the cart slides in.
        engine.settings.frontend_animation = true;
        engine.frontend.ask = Some((asked.clone(), Instant::now()));
        engine.progress = 0.0;
        engine.exiting_screen = false;
        engine.frontend_play(&asked, uri.clone());
        assert!(engine.inserted && engine.progress < 1.0);
    }

    /// Odin 3, 2026-12-30: "hidden on its shelf", slot. just started.
    #[test]
    fn a_game_just_added_starts_once_the_shelves_have_it() {
        let _surface = slot_gfx::TestEgl::new();
        let known = r#"{"title":"Known","platform":"GBA","uri":"content://frontend-test/Known.gba","code":"AKNE"}"#;
        let new = r#"{"title":"New","platform":"GBA","uri":"content://frontend-test/New.gba","code":"ANWE"}"#;
        let list = |games: &[&str]| -> Vec<RomEntry> { serde_json::from_str(&format!("[{}]", games.join(","))).unwrap() };
        let library = crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner()).version;
        let mut engine = Engine::new(library.wrapping_sub(1), Some(&list(&[known]))).unwrap();
        let _one = alone();
        let uri = "content://frontend-test/New.gba".to_owned();
        let asked = FrontendAsk { uri: uri.clone(), name: "New.gba".into(), key: String::new(), core: String::new() };
        engine.frontend.ask = Some((asked.clone(), Instant::now()));
        engine.frontend_play(&asked, uri.clone());
        assert!(engine.frontend.ask.is_some() && !engine.inserted, "the shelves aren't read again yet: it waits");
        assert!(engine.update_library(library, Some(&list(&[known, new]))));
        engine.frontend_play(&asked, uri.clone());
        assert!(engine.inserted && engine.frontend.ask.is_none());
        assert_eq!(engine.requested_uri.as_deref(), Some(uri.as_str()));
    }

    /// RG Rotate 2027-01-01: a player who hides a console in slot. and starts
    /// its games from ES-DE was only told "hidden on its shelf".
    #[test]
    fn a_hidden_consoles_game_starts_from_a_frontend_and_is_hidden_again_after() {
        let _surface = slot_gfx::TestEgl::new();
        let games: Vec<RomEntry> = serde_json::from_str(r#"[
            {"title":"Shown","platform":"GBA","uri":"content://frontend-test/Shown.gba","code":"ASHE"},
            {"title":"Hidden","platform":"SMS","uri":"content://frontend-test/Hidden.sms","code":""},
            {"title":"Other","platform":"SMS","uri":"content://frontend-test/Other.sms","code":""}]"#).unwrap();
        let prepared = || {
            let mut organization = crate::organizer::Data::default();
            organization.hidden_systems.insert(Platform::Sms.dir_name().to_ascii_lowercase());
            let (systems, video) = library_carts(Some(&games), None, &organization);
            PreparedLibrary { organization, systems, video, keys: Default::default(), given: true, has_games: true }
        };
        let version = crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner()).version;
        let mut engine = Engine::new(version, Some(&games)).unwrap();
        let _one = alone();
        // Another test's guest may have come or gone while the engine was built.
        let version = crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner()).version;
        *FRONTEND_CART.lock().unwrap() = None;
        assert!(engine.update_library_prepared(version, prepared()));
        let masters = |engine: &Engine| engine.shelves[Platform::Sms as usize].carts.iter()
            .map(|cart| cart.title.clone()).collect::<Vec<_>>();
        assert!(masters(&engine).is_empty(), "hidden");
        let asked = ask("content://frontend-test/Hidden.sms", "Hidden.sms");
        engine.frontend.ask = Some((asked.clone(), Instant::now()));
        engine.frontend_play(&asked, asked.uri.clone());
        assert!(engine.frontend.ask.is_some() && !engine.inserted, "its cart is asked for");
        assert!(RESHELVE.swap(false, Ordering::AcqRel));
        engine.frontend_play(&asked, asked.uri.clone());
        assert!(engine.frontend.ask.is_some(), "the shelves are still being built");
        assert!(engine.update_library_prepared(version, prepared()));
        assert_eq!(masters(&engine), ["Hidden"], "its cart, and no other of that console");
        engine.frontend_play(&asked, asked.uri.clone());
        assert!(engine.inserted && engine.frontend.ask.is_none());
        // Its game over, the console is hidden again.
        engine.frontend.playing = None;
        engine.frontend.leaving = false;
        engine.inserted = false;
        engine.progress = 0.0;
        engine.step_frontend();
        assert!(RESHELVE.swap(false, Ordering::AcqRel) && FRONTEND_CART.lock().unwrap().is_none());
        assert!(engine.update_library_prepared(version, prepared()));
        assert!(masters(&engine).is_empty());
    }

    #[test]
    fn a_game_added_while_slot_runs_is_looked_for_in_the_rom_folder() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, None).unwrap();
        let _one = alone();
        let asked = FrontendAsk { uri: "file:///storage/emulated/0/ROMs/gb/New.gb".into(), name: "New.gb".into(),
            key: String::new(), core: String::new() };
        engine.frontend.ask = Some((asked.clone(), Instant::now()));
        LOOK.store(0, Ordering::Release);
        engine.frontend_not_found();
        assert_eq!((take_look(), take_look()), (1, 0), "the ROM folder is read again, once");
        engine.frontend_not_found();
        assert!(engine.frontend.ask.is_some(), "no message while it is read");
        looked(true);
        engine.frontend_not_found();
        assert!(engine.frontend.ask.is_some(), "it is there: the shelf takes it in a moment");
        LOOK.store(LOOK_READING, Ordering::Release);
        looked(false);
        engine.frontend_not_found();
        assert_eq!((take_look(), take_look()), (2, 0), "not there: the frontend's file itself, once");
        file_read(None, false);
        engine.frontend_not_found();
        assert!(engine.frontend.ask.is_none(), "not a game slot. plays: Android's side says so");
        assert_eq!(take_look(), 0);
        LOOK.store(0, Ordering::Release);
    }

    /// Siham 2026-12-30: a game outside the ROM folder starts all the same.
    #[test]
    fn a_game_outside_the_rom_folder_starts_and_its_cart_goes_with_it() {
        let _surface = slot_gfx::TestEgl::new();
        let library = || crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
        // Read first: the engine reads the library too as it starts.
        let version = library().version;
        let mut engine = Engine::new(version, None).unwrap();
        let _one = alone();
        let kept = library().entries.take();
        let handed = ask("content://files/document/primary%3ADownload%2FAway.gba", "Away.gba");
        // No ROM folder was ever chosen: the file itself, straight away.
        no_folder(true);
        engine.frontend_asked(handed.clone());
        assert_eq!(take_look(), 2);
        file_read(Some(entry(&handed.uri, "Away.gba", "GBA")), false);
        engine.step_frontend();
        assert!(engine.frontend.ask.is_some(), "the shelf takes it first");
        let (version, entries) = { let l = library(); (l.version, l.entries.clone()) };
        assert!(engine.update_library(version, entries.as_deref().map(|e| e.as_slice())));
        engine.step_frontend();
        assert!(engine.inserted && engine.frontend.ask.is_none());
        assert_eq!(engine.requested_uri.as_deref(), Some(handed.uri.as_str()));
        engine.step_frontend();
        assert!(crate::library::has_guest(), "its cart stays while it is played");
        // Ejected, slot. gone back: no cart that Android may no longer let slot. read.
        engine.finish_game_eject(false, None);
        engine.step_frontend();
        assert!(LEAVE.swap(false, Ordering::AcqRel) && crate::library::has_guest());
        engine.frontend.left_at = Some(Instant::now() - DARK_UNTIL_GONE);
        engine.progress = 0.0;
        engine.step_frontend();
        assert!(!crate::library::has_guest());
        assert!(library().entries.is_none(), "still no ROM folder: slot. asks for it, as before");
        // Its save is still being copied: under the name it has in a ROM folder.
        assert_eq!(crate::library::game_key(&handed.uri), "gba/away.gba");
        library().entries = kept;
        LOOK.store(0, Ordering::Release);
    }

    /// The very first cart rebuilds the engine (bridge/frame.rs): the game
    /// was found, then forgotten, on a handheld with no ROM folder chosen.
    #[test]
    fn a_frontends_game_starts_on_an_empty_shelf() {
        let _surface = slot_gfx::TestEgl::new();
        let library = || crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
        let version = library().version;
        let mut empty = Engine::new(version, None).unwrap();
        let _one = alone();
        let kept = library().entries.take();
        let handed = ask("content://files/document/primary%3ADownload%2FAway.gb", "Away.gb");
        no_folder(true);
        empty.frontend_asked(handed.clone());
        assert_eq!(take_look(), 2);
        file_read(Some(entry(&handed.uri, "Away.gb", "GB")), false);
        let frontend = std::mem::take(&mut empty.frontend);
        drop(empty);
        let (version, entries) = { let l = library(); (l.version, l.entries.clone()) };
        let mut engine = Engine::new(version, entries.as_deref().map(|e| e.as_slice())).unwrap();
        engine.frontend = frontend.carried();
        engine.step_frontend();
        assert!(engine.inserted);
        assert_eq!(engine.requested_uri.as_deref(), Some(handed.uri.as_str()));
        *REQUEST.lock().unwrap_or_else(|e| e.into_inner()) = None;
        crate::library::drop_guest();
        library().entries = kept;
        LOOK.store(0, Ordering::Release);
    }

    #[test]
    fn a_game_slot_had_to_copy_starts_too() {
        let _surface = slot_gfx::TestEgl::new();
        let library = || crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
        let version = library().version;
        let mut engine = Engine::new(version, None).unwrap();
        let _one = alone();
        let kept = library().entries.take();
        // A file manager's address doesn't name the file: slot. copies it.
        let copy = "file:///data/user/0/fyi.slot.konkr/cache/frontend/Away.gb";
        no_folder(true);
        engine.frontend_asked(ask("content://files/file/123", "Away.gb"));
        assert_eq!(take_look(), 2);
        file_read(Some(entry(copy, "Away.gb", "GB")), false);
        engine.step_frontend();
        let (version, entries) = { let l = library(); (l.version, l.entries.clone()) };
        assert!(engine.update_library(version, entries.as_deref().map(|e| e.as_slice())));
        engine.step_frontend();
        assert!(engine.inserted);
        assert_eq!(engine.requested_uri.as_deref(), Some(copy), "Android is asked for it");
        *REQUEST.lock().unwrap_or_else(|e| e.into_inner()) = None;
        crate::library::drop_guest();
        library().entries = kept;
        LOOK.store(0, Ordering::Release);
    }

    #[test]
    fn a_file_slot_may_not_read_waits_for_the_rom_folder_or_goes_back() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, None).unwrap();
        let _one = alone();
        let handed = ask("file:///storage/emulated/0/Download/Away.gba", "Away.gba");
        let window = |engine: &mut Engine| {
            no_folder(true);
            engine.frontend_asked(handed.clone());
            assert_eq!(take_look(), 2);
            file_read(None, true);
        };
        window(&mut engine);
        // Five minutes to choose the folder.
        engine.frontend.ask.as_mut().unwrap().1 = Instant::now() - ASK_WAIT * 10;
        engine.step_frontend();
        assert!(engine.frontend.ask.is_some() && engine.frontend_hides_shelf(), "black behind the window");
        // Chosen: the game is looked for in it, then the file again.
        looked(false);
        engine.frontend_not_found();
        assert_eq!(take_look(), 2);
        window(&mut engine);
        LEAVE.store(false, Ordering::Release);
        window_back();
        engine.step_frontend();
        assert!(engine.frontend.ask.is_none() && LEAVE.swap(false, Ordering::AcqRel), "back to the frontend");
        assert!(engine.frontend_hides_shelf(), "no shelf on the way");
        LOOK.store(0, Ordering::Release);
    }

    #[test]
    fn only_a_game_that_leaves_for_another_one_is_hidden() {
        let mut frontend = Frontend::default();
        frontend.ask = Some((ask("file:///sdcard/ROMs/gba/Other.gba", ""), Instant::now()));
        assert!(!frontend.swapping(), "still looked for: the game playing stays on screen");
        frontend.eject_asked = true;
        assert!(frontend.swapping());
        frontend.ask = None;
        assert!(!frontend.swapping(), "the next game went in");
    }

    /// The pixels that are not black in the next picture.
    fn lit(engine: &mut Engine) -> usize {
        engine.draw(0, || {});
        engine.gpu.read_frame().chunks_exact(4).filter(|p| p[..3] != [0, 0, 0]).count()
    }

    #[test]
    fn a_frontend_s_game_starts_from_black_without_its_cart() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(
            r#"[{"title":"Front","platform":"GBA","uri":"content://frontend-test/Front.gba","code":"AFRE"}]"#).unwrap();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        let _one = alone();
        engine.size = (960, 640);
        let uri = "content://frontend-test/Front.gba".to_owned();
        let asked = FrontendAsk { uri: uri.clone(), name: "Front.gba".into(), key: String::new(), core: String::new() };
        assert!(lit(&mut engine) > 1000, "the shelf");
        engine.frontend_play(&asked, uri.clone());
        assert!(engine.inserted);
        assert_eq!(lit(&mut engine), 0, "no shelf, no cart while the game is read");
        // A game slow to read: the shelf shows slot. is at work.
        engine.insert_started = Some(Instant::now() - DARK_AT_MOST);
        assert!(!engine.frontend_hides_shelf());
        // It didn't start: the shelf is back, the cart the player's again.
        engine.insert_started = Some(Instant::now());
        engine.inserted = false;
        engine.step_frontend();
        assert!(engine.frontend.playing.is_none() && !engine.frontend_hides_shelf());
    }

    #[test]
    fn an_answer_before_a_game_leads_to_its_screen_without_the_shelf() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(
            r#"[{"title":"Kart","platform":"N64","uri":"content://frontend-test/Kart.z64"}]"#).unwrap();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        let _one = alone();
        engine.size = (960, 640);
        let insert = |engine: &mut Engine| {
            engine.handle(Input::Key(96, true));
            engine.handle(Input::Key(96, false));
            assert!(engine.inserted && engine.awaiting_game);
        };
        insert(&mut engine);
        assert!(lit(&mut engine) > 1000, "the cart goes in, the shelf behind a window");
        launch_answered();
        assert_eq!(lit(&mut engine), 0, "answered: black until the game");
        // Slow to start: the shelf shows slot. is at work.
        engine.frontend.answered = Some(Instant::now() - DARK_AT_MOST);
        assert!(!engine.answered_dark() && !engine.answered_lights_up());
        // It didn't start after all: the shelf is back at once.
        launch_answered();
        assert_eq!(lit(&mut engine), 0);
        let uri = engine.requested_uri.clone().unwrap();
        engine.on_game_error(uri, "say:Try again in a moment.".into());
        assert!(lit(&mut engine) > 1000 && engine.frontend.answered.is_none());
        // An answer come too late says nothing about the next game.
        launch_answered();
        engine.step_frontend();
        engine.progress = 0.0;
        insert(&mut engine);
        assert!(lit(&mut engine) > 1000);
    }

    #[test]
    fn a_window_before_a_frontend_s_game_never_shows_the_shelf() {
        assert!(still_dark(Duration::from_secs(3), 0));
        assert!(!still_dark(Duration::from_secs(5), 0), "slow to read: the shelf shows slot. is at work");
        assert!(still_dark(Duration::from_secs(9), 6_000), "six seconds were the player's");
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(
            r#"[{"title":"Front","platform":"GBA","uri":"content://frontend-test/Front.gba","code":"AFRE"}]"#).unwrap();
        let uri = "content://frontend-test/Front.gba".to_owned();
        let asked = FrontendAsk { uri: uri.clone(), name: "Front.gba".into(), key: String::new(), core: String::new() };
        for (message, back) in [("quiet:Deleted save choice cancelled", true), ("say:Try again in a moment.", false)] {
            let mut engine = Engine::new(1, Some(&entries)).unwrap();
            let _one = alone();
            engine.frontend_play(&asked, uri.clone());
            assert!(engine.inserted);
            engine.awaiting_game = true;
            engine.on_game_error(uri.clone(), message.into());
            assert!(!engine.inserted);
            assert_eq!(engine.frontend_hides_shelf(), back, "{message}");
            engine.step_frontend();
            assert_eq!(engine.frontend.left_at.is_some(), back, "B goes back to the frontend; a message stays");
        }
    }

    #[test]
    fn the_next_frontend_game_starts_however_long_a_window_asked_about_the_first() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(r#"[
            {"title":"Front","platform":"GBA","uri":"content://frontend-test/Front.gba","code":"AFRE"},
            {"title":"Next","platform":"GBA","uri":"content://frontend-test/Next.gba","code":"AFRN"}]"#).unwrap();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        let _one = alone();
        let asked = |name: &str| ask(&format!("content://frontend-test/{name}"), name);
        let uri = asked("Front.gba").uri;
        engine.frontend_play(&asked("Front.gba"), uri.clone());
        engine.awaiting_game = true;
        // The same game again: it goes on.
        engine.frontend.ask = Some((asked("Front.gba"), Instant::now()));
        engine.frontend_play(&asked("Front.gba"), uri.clone());
        assert!(engine.frontend.ask.is_none() && engine.inserted);
        assert_eq!(engine.frontend.playing.as_ref(), Some(&uri));
        // Another one, a minute before the player answers.
        let long_ago = Instant::now() - ASK_WAIT * 2;
        engine.frontend.ask = Some((asked("Next.gba"), long_ago));
        engine.step_frontend();
        assert!(engine.frontend.ask.is_some(), "its turn comes after");
        engine.on_game_error(uri, "quiet:HD textures choice cancelled".into());
        assert!(!engine.inserted && !engine.frontend.leaving, "slot. stays for the next one");
        engine.step_frontend();
        assert!(engine.frontend.ask.is_some(), "not given up as the cart comes out");
        engine.frontend_play(&asked("Next.gba"), "content://frontend-test/Next.gba".into());
        assert!(engine.inserted && engine.frontend.ask.is_none(), "it goes in");
        // With no other game before it, it isn't looked for all day.
        engine.inserted = false;
        engine.frontend.behind = None;
        engine.frontend.ask = Some((asked("Next.gba"), long_ago));
        engine.step_frontend();
        assert!(engine.frontend.ask.is_none());
    }

    #[test]
    fn a_game_asked_for_as_the_first_one_s_question_closes_is_not_left_for_the_frontend() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(r#"[
            {"title":"Front","platform":"GBA","uri":"content://frontend-test/Front.gba","code":"AFRE"},
            {"title":"Next","platform":"GBA","uri":"content://frontend-test/Next.gba","code":"AFRN"}]"#).unwrap();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        let _one = alone();
        let asked = |name: &str| ask(&format!("content://frontend-test/{name}"), name);
        let uri = asked("Front.gba").uri;
        engine.frontend_play(&asked("Front.gba"), uri.clone());
        engine.awaiting_game = true;
        // The question closes for the next game, which is told just after.
        engine.on_game_error(uri, "quiet:HD textures choice cancelled".into());
        assert!(engine.frontend.leaving);
        engine.frontend_asked(asked("Next.gba"));
        engine.step_frontend();
        assert!(!engine.frontend.leaving && engine.frontend.left_at.is_none());
        assert!(!LEAVE.load(Ordering::Acquire), "slot. stays in front for it");
    }

    #[test]
    fn a_frontend_s_animation_shows_its_cart_without_its_neighbours() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(r#"[
            {"title":"Before","platform":"GBA","uri":"content://frontend-test/Before.gba","code":"AFRB"},
            {"title":"Front","platform":"GBA","uri":"content://frontend-test/Front.gba","code":"AFRE"},
            {"title":"Next","platform":"GBA","uri":"content://frontend-test/Next.gba","code":"AFRN"}]"#).unwrap();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        let _one = alone();
        engine.size = (960, 640);
        engine.settings.frontend_animation = true;
        engine.settings.wallpaper = crate::settings::WallpaperPick::None;
        engine.reload_wallpaper(None);
        let uri = "content://frontend-test/Front.gba".to_owned();
        let asked = FrontendAsk { uri: uri.clone(), name: "Front.gba".into(), key: String::new(), core: String::new() };
        engine.frontend_play(&asked, uri);
        assert!(engine.inserted && engine.frontend_hides_shelf() && !engine.frontend_dark());
        // The resting shelf before it drew at 4 Hz: its way in is never at rest.
        CAROUSEL_QUIET.store(true, Ordering::Release);
        engine.draw(0, || {});
        assert!(!CAROUSEL_QUIET.load(Ordering::Acquire), "every frame drawn");
        for progress in [0.0, 0.3, 1.0] {
            engine.progress = progress;
            let mut scene = Vec::new();
            engine.push_hold_scene(&mut scene);
            let shelf = &engine.shelves[engine.active];
            let mut row = Vec::new();
            shelf.draw_row(Some(shelf.carts[shelf.index].stem.as_str()), 0.0, progress, 1.0, &mut row);
            if progress == 0.0 { assert!(!row.is_empty(), "the shelf has neighbours"); }
            let seen: Vec<String> = scene.iter().map(|draw| format!("{draw:?}")).collect();
            assert!(seen.len() > 1, "its own cart");
            assert!(!row.iter().any(|draw| seen.contains(&format!("{draw:?}"))), "{progress}");
        }
    }

    /// The game waited 0.1 s for the shelf's pictures and the menus' words
    /// (Retroid Pocket Nova 2026-12-31): asked for without them, all in place
    /// before anything of the shelf shows.
    #[test]
    fn a_frontends_game_is_asked_for_before_the_shelf_and_the_menus_are_ready() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(
            r#"[{"title":"Front","platform":"GBA","uri":"content://frontend-test/Front.gba","code":"AFRE"}]"#).unwrap();
        let uri = "content://frontend-test/Front.gba".to_owned();
        let whole = |engine: &Engine| {
            assert!(engine.start_left.is_none());
            assert_eq!(engine.menu_textures.len(), MENU_TEXT.len());
            assert!(engine.menu_textures.iter().all(|face| face.1 > 0));
            assert!(engine.platform_faces.iter().all(|name| name.face.is_some()));
            assert!(engine.pending_bars.len() <= 2 * 2 * slot_ui::bitmaps::CONSOLE_SLOTS, "the other themes' bars only");
        };
        let mut engine = Engine::start(1, Some(&entries), true).unwrap();
        engine.size = (960, 640);
        assert!(engine.start_left.is_some() && engine.menu_textures.is_empty(), "nothing waited for");
        let one = alone();
        let library = || crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
        let kept = library().entries.replace(std::sync::Arc::new(entries.clone()));
        engine.frontend.ask = Some((ask(&uri, "Front.gba"), Instant::now()));
        engine.draw(0, || {});
        library().entries = kept;
        assert_eq!(engine.requested_uri.as_deref(), Some(uri.as_str()), "asked for on the first frame");
        assert!(engine.inserted && engine.frontend_dark());
        // Drawn meanwhile: put in place as the game is still being read.
        let since = Instant::now();
        while engine.start_left.is_some() && since.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(5));
            engine.frontend.ask = None;
            engine.insert_started = Some(Instant::now());
            engine.draw(0, || {});
        }
        whole(&engine);
        drop(one);
        // The shelf shown after all, at once: it waits for its pictures.
        let mut engine = Engine::start(1, Some(&entries), true).unwrap();
        engine.size = (960, 640);
        // An idle shelf lets go of the file handed over in another test.
        let _one = alone();
        engine.draw(0, || {});
        whole(&engine);
    }

    /// The shelf's pictures and the menus' words, drawn beside the core as it
    /// opened, slowed it by half (Mario 64, Retroid Pocket Nova 2026-12-31):
    /// begun once its picture is seen, its buttons play meanwhile, and the
    /// menu opened at once is whole.
    #[test]
    fn a_frontends_game_is_seen_before_the_menus_are_drawn() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(
            r#"[{"title":"Front","platform":"GBA","uri":"content://frontend-test/Front.gba","code":"AFRE"}]"#).unwrap();
        let uri = "content://frontend-test/Front.gba".to_owned();
        let _one = alone();
        let input = || INPUT.lock().unwrap_or_else(|e| e.into_inner());
        for menu_at_once in [false, true] {
            let d = tempfile::tempdir().unwrap();
            let mut engine = Engine::start(1, Some(&entries), true).unwrap();
            engine.size = (960, 640);
            let waiting = |engine: &Engine| matches!(engine.start_left, Some(startup::StartLeft::Waiting { .. }));
            assert!(waiting(&engine), "nothing begun before the game");
            engine.game = Some(crate::game::runahead_tests::idle_game(d.path(), Core::Mgba));
            engine.inserted = true;
            engine.requested_uri = Some(uri.clone());
            engine.frontend.playing = Some(uri.clone());
            assert!(engine.frontend_dark());
            input().clear();
            engine.draw(0, || {});
            assert!(waiting(&engine) && engine.screen_power > 0.0, "the game's picture first");
            // And its next ones, unless a menu may be wanted.
            let Some(left) = &mut engine.start_left else { unreachable!() };
            let now = Instant::now();
            left.begins_behind(now);
            assert!(!left.begins_behind(now + Duration::from_millis(100)));
            assert!(left.begins_behind(now + Duration::from_millis(600)));
            let asks = |keys: &[i32]| asks_for_a_menu(&keys.iter().map(|&code| Input::Key(code, true)).collect(), 109);
            assert!(!asks(&[96, 19]) && asks(&[96, 109]) && asks(&[110]));
            if menu_at_once {
                engine.overlay = ShelfOverlay::GameMenu { row: 0 };
                engine.draw(0, || {});
            } else {
                input().push_back(Input::Key(96, true));
                engine.draw(0, || {});
                assert!(engine.menu_textures.is_empty() || engine.start_left.is_none());
                assert_ne!(engine.buttons, 0, "A plays at once");
                let since = Instant::now();
                // A busy test server took over a minute to draw them.
                while engine.start_left.is_some() && since.elapsed() < Duration::from_secs(300) {
                    std::thread::sleep(Duration::from_millis(5));
                    engine.draw(0, || {});
                }
                assert!(engine.game.is_some(), "it played all along");
            }
            assert!(engine.start_left.is_none());
            assert_eq!(engine.menu_textures.len(), MENU_TEXT.len());
            assert!(engine.menu_textures.iter().all(|face| face.1 > 0));
        }
    }

    /// Mario 64 stood still for a quarter of a second just after it came on:
    /// the bars whose worker had not begun were drawn on the game's thread,
    /// four a frame (Retroid Pocket Nova 2027-01-01).
    #[test]
    fn a_frontends_game_does_not_stand_still_while_the_shelfs_bars_are_drawn() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(
            r#"[{"title":"Front","platform":"GBA","uri":"content://frontend-test/Front.gba","code":"AFRE"}]"#).unwrap();
        let _one = alone();
        let d = tempfile::tempdir().unwrap();
        let mut engine = Engine::start(1, Some(&entries), true).unwrap();
        engine.size = (960, 640);
        engine.game = Some(crate::game::runahead_tests::idle_game(d.path(), Core::Mgba));
        engine.inserted = true;
        // Long enough after the start for the bars to follow.
        engine.born = Instant::now() - Duration::from_secs(1);
        let all = engine.pending_bars.len();
        assert!(all > 0 && engine.start_left.is_some());
        for _ in 0..3 { engine.prepare_visible(); }
        assert_eq!(engine.pending_bars.len(), all, "none made on the game's thread");
        // Once their worker is there, one a frame beside the game.
        engine.wear_start();
        let left = engine.pending_bars.len();
        assert!(left > 0 && left < all);
        let since = Instant::now();
        while !engine.pending_bars.is_empty() && since.elapsed() < Duration::from_secs(60) {
            let before = engine.pending_bars.len();
            engine.prepare_visible();
            assert!(before - engine.pending_bars.len() <= 1);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(engine.pending_bars.is_empty(), "each bar is there in the end");
    }

    /// A key that may open a menu waits for it, and those after it too; what
    /// the game needs doesn't.
    #[test]
    fn only_the_games_own_buttons_play_before_the_menus_are_drawn() {
        let keys = |hotkey| {
            let mut input: std::collections::VecDeque<Input> = [Input::LidCover(false, true), Input::Key(96, true),
                Input::Key(96, false), Input::Key(110, true), Input::RaNetworkAvailable, Input::Key(97, true)].into();
            let ahead = ahead_of_the_menus(&mut input, hotkey).len();
            (ahead, input.len())
        };
        assert_eq!(keys(109), (3, 3), "A pressed and let go, the network");
        assert_eq!(keys(96), (1, 5), "A is the Hotkey Button");
    }

    /// The lid's state, sent at each start, made the game wait for the shelf
    /// and the menus all the same (Retroid Pocket Nova, 3.5.0-arcade28).
    #[test]
    fn what_android_says_at_the_start_waits_behind_a_frontends_game() {
        let mut input: std::collections::VecDeque<Input> = [Input::LidCover(false, true), Input::Key(96, true),
            Input::FrontendLaunch(ask("content://a", "a.gba")), Input::ShelfStatus(1), Input::Key(96, false),
            Input::GameReady { uri: "content://a".into(), path: "/a".into() }].into();
        let ahead = ahead_of_the_shelf(&mut input);
        assert!(matches!(ahead[..], [Input::FrontendLaunch(_), Input::GameReady { .. }]));
        assert!(matches!(input.make_contiguous(), [Input::LidCover(..), Input::Key(96, true),
            Input::ShelfStatus(1), Input::Key(96, false)]), "all kept, in their order");
    }

    /// Its files were prepared only once the engine had asked for them, 0.1 s
    /// after slot. knew the game (Retroid Pocket Nova 2026-12-31).
    #[test]
    fn a_frontends_game_prepared_while_slot_starts_is_not_asked_for_twice() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(
            r#"[{"title":"Front","platform":"GBA","uri":"content://frontend-test/Front.gba","code":"AFRE"}]"#).unwrap();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        let _one = alone();
        engine.settings.frontend_animation = false;
        let uri = "content://frontend-test/Front.gba".to_owned();
        let asked = || REQUEST.lock().unwrap_or_else(|e| e.into_inner()).take();
        let ready = || Input::GameReady { uri: uri.clone(), path: "/rom".into() };
        asked();
        set_early(uri.clone());
        engine.frontend_play(&ask(&uri, "Front.gba"), uri.clone());
        assert!(engine.inserted && engine.awaiting_game && asked().is_none());
        engine.handle(ready());
        assert_eq!(engine.prepared_rom.as_deref(), Some("/rom"));
        // The shelf wasn't free when it came: asked for as any other.
        for came in [ready(), Input::GameAhead { uri: uri.clone(), path: "/rom".into() },
            Input::GameError { uri: uri.clone(), message: "say:Copying".into() }] {
            engine.inserted = false;
            engine.awaiting_game = false;
            engine.prepared_rom = None;
            engine.frontend.playing = None;
            set_early(uri.clone());
            engine.handle(came);
            engine.frontend_play(&ask(&uri, "Front.gba"), uri.clone());
            assert!(engine.inserted && engine.awaiting_game);
            assert_eq!(asked().as_ref(), Some(&uri));
        }
        // Another cart goes in first: only its own is waited for.
        set_early("content://frontend-test/Other.gba".into());
        assert!(!taken_early(&uri) && !taken_early("content://frontend-test/Other.gba"));
    }

    /// A frontend's game waited for the slot. folder, then for its core
    /// (0.1 to 0.4 s, Retroid Pocket Nova 2026-12-31): the core opens while
    /// the folder is read, and the folder still has the last word.
    #[test]
    fn a_frontends_game_opened_ahead_shows_only_once_its_folder_has_answered() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(
            r#"[{"title":"Front","platform":"GBA","uri":"content://frontend-test/Front.gba","code":"AFRE"}]"#).unwrap();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        let _one = alone();
        engine.size = (960, 640);
        engine.settings.frontend_animation = false;
        let root = tempfile::tempdir().unwrap();
        let uri = "content://frontend-test/Front.gba".to_owned();
        let ready = || Input::GameReady { uri: uri.clone(), path: "/rom".into() };
        let ahead = &crate::ahead::GAME;
        ahead.done();
        let mut open_ahead = |engine: &mut Engine| {
            engine.frontend_play(&ask(&uri, "Front.gba"), uri.clone());
            assert!(engine.inserted && engine.awaiting_game && engine.frontend_dark());
            assert!(ahead.ask() && ahead.open());
            engine.ahead_open = true;
            engine.pending_game = Some(crate::game::runahead_tests::idle_game(root.path(), Core::Mgba));
            engine.open_core_during_insert();
            assert!(engine.game.is_none() && engine.pending_game.is_some(), "not before the folder has answered");
        };
        // The folder brings a newer save: closed first, opened again from it.
        open_ahead(&mut engine);
        let folder = std::thread::spawn(|| crate::ahead::GAME.let_go(Duration::from_secs(20)));
        while !ahead.let_go_asked() { std::thread::yield_now(); }
        engine.open_core_during_insert();
        assert!(folder.join().unwrap() && engine.pending_game.is_none());
        engine.handle(ready());
        assert_eq!(engine.prepared_rom.as_deref(), Some("/rom"), "opened from what came in");
        // slot. leaves the screen: nothing stays open behind.
        engine.prepared_rom = None;
        engine.inserted = false;
        engine.frontend.playing = None;
        open_ahead(&mut engine);
        engine.on_suspend();
        assert!(engine.pending_game.is_none() && ahead.let_go(Duration::ZERO));
        engine.handle(ready());
        assert!(engine.prepared_rom.is_some());
        // It brings nothing: on screen at once.
        engine.prepared_rom = None;
        engine.inserted = false;
        engine.frontend.playing = None;
        open_ahead(&mut engine);
        engine.handle(ready());
        engine.open_core_during_insert();
        assert!(engine.game.is_some() && engine.prepared_rom.is_none(), "not opened twice");
        assert!(ahead.let_go(Duration::ZERO), "the folder no longer closes it");
    }

    /// The shelf, unseen, was drawn behind the first frame: 50 ms more before
    /// the game (Retroid Pocket Nova 2026-12-31).
    #[test]
    fn a_frontends_game_does_not_wait_for_a_shelf_nobody_sees() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(r#"[
            {"title":"Front","platform":"GBA","uri":"content://frontend-test/Front.gba","code":"AFRE"},
            {"title":"Next","platform":"GBA","uri":"content://frontend-test/Next.gba","code":"AFRN"}]"#).unwrap();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        let _one = alone();
        engine.size = (960, 640);
        engine.settings.frontend_animation = false;
        let uri = "content://frontend-test/Front.gba".to_owned();
        engine.frontend_play(&ask(&uri, "Front.gba"), uri);
        assert!(engine.inserted && engine.progress > 0.0 && engine.frontend_dark());
        SHELF_DRAWN.with(|drawn| drawn.set(0));
        engine.draw(0, || {});
        assert_eq!(SHELF_DRAWN.with(|drawn| drawn.get()), 0, "nothing of the shelf");
        // The player's own launch, from the shelf, is drawn as before.
        engine.frontend.playing = None;
        engine.draw(16, || {});
        assert_eq!(SHELF_DRAWN.with(|drawn| drawn.get()), 1);
    }

    #[test]
    fn one_cart_takes_the_other_s_place_without_an_empty_screen_or_a_cart_missing() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(r#"[
            {"title":"Front","platform":"GBA","uri":"content://frontend-test/Front.gba","code":"AFRE"},
            {"title":"Next","platform":"GBA","uri":"content://frontend-test/Next.gba","code":"AFRN"}]"#).unwrap();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        let _one = alone();
        engine.size = (960, 640);
        engine.settings.frontend_animation = true;
        engine.settings.wallpaper = crate::settings::WallpaperPick::None;
        engine.reload_wallpaper(None);
        let asked = |name: &str| ask(&format!("content://frontend-test/{name}"), name);
        let drawn = |engine: &Engine| {
            let mut scene = Vec::new();
            engine.push_hold_scene(&mut scene);
            scene.len()
        };
        // The first game's cart just came out for the next one.
        engine.frontend.ask = Some((asked("Next.gba"), Instant::now()));
        engine.progress = 0.0;
        assert!(engine.frontend_hides_shelf());
        assert_eq!(drawn(&engine), 1, "no cart before the game is found");
        engine.frontend.eject_asked = true;
        assert!(drawn(&engine) > 1, "the cart that came out stays until the next");
        // The next one waits for its face, not for long.
        engine.frontend_play(&asked("Next.gba"), "content://frontend-test/Next.gba".into());
        let index = engine.shelves[engine.active].index;
        engine.shelves[engine.active].take_face(index);
        assert!(engine.inserted && engine.frontend_cart_undrawn());
        engine.insert_started = Some(Instant::now() - FACE_WAIT);
        assert!(!engine.frontend_cart_undrawn(), "it goes in all the same");
        engine.insert_started = Some(Instant::now());
        let face = engine.gpu.create_face(&slot_ui::board_face(&engine.shelves[engine.active].carts[index]));
        engine.shelves[engine.active].set_face(index, face);
        assert!(!engine.frontend_cart_undrawn(), "drawn: it goes in at once");
        assert!(FACE_WAIT.as_secs_f32() + SEATED_AT <= INSERT_S, "seated when its game starts");
    }

    #[test]
    fn frontends_folders_name_their_systems() {
        assert_eq!(folder_system("megadrive"), Some(Platform::Md));
        assert_eq!(folder_system("Sega 32X"), Some(Platform::Sega32x));
        assert_eq!(folder_system("mame2003-plus"), Some(Platform::Arcade));
        assert_eq!(folder_system("Arcade (FBN)"), Some(Platform::Arcade));
        for (folder, platform) in [("snesna", Platform::Snes), ("megadrivejp", Platform::Md),
            ("sega32xjp", Platform::Sega32x), ("sega32xna", Platform::Sega32x), ("n64dd", Platform::N64),
            ("varcade", Platform::Arcade), ("cave3rd", Platform::Arcade), ("consolearcade", Platform::Arcade)] {
            assert_eq!(folder_system(folder), Some(platform), "{folder}");
        }
        for system in &slot_store::SYSTEMS {
            for folder in system.folders {
                assert_eq!(folder_system(folder), Some(system.platform), "{folder}");
            }
        }
        assert_eq!(folder_system("arcadia"), None);
        assert_eq!(folder_system("ROMs"), None);
    }
}
