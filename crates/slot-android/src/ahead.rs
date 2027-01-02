//! A frontend's game opened while the slot. folder is still being read.
//!
//! Its core, its save and its state are ready by the time the folder has
//! answered, and it goes on screen only then. When the folder brings
//! anything in, the game is closed first (a core that keeps its save itself
//! writes it as it closes), then opened again from what came in.
//!
//! Android's side asks for the game and lets it go, from its own threads;
//! the engine opens and closes it on its own.
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    /// No game is ahead.
    Free,
    /// Asked for, not opened yet.
    Asked,
    /// Opened, or being opened.
    Open,
    /// To be closed: someone waits for it.
    LetGo,
}

pub(crate) struct Ahead { stage: Mutex<Stage>, moved: Condvar }

/// The one game slot. may have ahead.
pub(crate) static GAME: Ahead = Ahead::new();

impl Ahead {
    const fn new() -> Self { Self { stage: Mutex::new(Stage::Free), moved: Condvar::new() } }

    fn stage(&self) -> MutexGuard<'_, Stage> { self.stage.lock().unwrap_or_else(|e| e.into_inner()) }

    fn to(&self, next: Stage) {
        *self.stage() = next;
        self.moved.notify_all();
    }

    /// Android asks for the game: false while the last one is still open.
    pub fn ask(&self) -> bool {
        let mut stage = self.stage();
        if matches!(*stage, Stage::Open | Stage::LetGo) { return false; }
        *stage = Stage::Asked;
        true
    }

    /// The engine opens it now: false when it was let go meanwhile.
    pub fn open(&self) -> bool {
        let mut stage = self.stage();
        if *stage != Stage::Asked { return false; }
        *stage = Stage::Open;
        true
    }

    /// Something waits for the open game to be closed.
    pub fn let_go_asked(&self) -> bool { *self.stage() == Stage::LetGo }

    /// The engine closed it, or it is the game on screen from now on.
    pub fn done(&self) { self.to(Stage::Free); }

    /// The engine is a new one: whatever was open went with the last, and a
    /// game asked for since is still to be opened.
    pub fn engine_made(&self) {
        let mut stage = self.stage();
        if *stage != Stage::Asked { *stage = Stage::Free; }
        self.moved.notify_all();
    }

    /// Android: nothing of the game is open once this returns true. False
    /// when the engine didn't close it within `at_most`.
    pub fn let_go(&self, at_most: Duration) -> bool {
        let mut stage = self.stage();
        match *stage {
            Stage::Free => return true,
            Stage::Asked => { *stage = Stage::Free; return true; }
            Stage::Open | Stage::LetGo => *stage = Stage::LetGo,
        }
        let (stage, _) = self.moved.wait_timeout_while(stage, at_most, |stage| *stage == Stage::LetGo)
            .unwrap_or_else(|e| e.into_inner());
        *stage != Stage::LetGo
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn a_save_from_the_folder_waits_until_the_game_opened_ahead_is_closed() {
        let ahead = Arc::new(Ahead::new());
        let closed = Arc::new(AtomicBool::new(false));
        assert!(ahead.ask());
        assert!(ahead.open());
        let engine = {
            let (ahead, closed) = (ahead.clone(), closed.clone());
            std::thread::spawn(move || {
                while !ahead.let_go_asked() { std::thread::yield_now(); }
                // The core writes its save as it closes.
                std::thread::sleep(Duration::from_millis(30));
                closed.store(true, Ordering::SeqCst);
                ahead.done();
            })
        };
        assert!(ahead.let_go(Duration::from_secs(10)));
        assert!(closed.load(Ordering::SeqCst));
        engine.join().unwrap();
    }

    #[test]
    fn a_game_let_go_before_it_opened_is_never_opened() {
        let ahead = Ahead::new();
        assert!(ahead.ask());
        assert!(ahead.let_go(Duration::ZERO));
        assert!(!ahead.open());
        assert!(!ahead.let_go_asked());
    }

    #[test]
    fn a_game_asked_for_as_slot_starts_is_still_opened_ahead() {
        let ahead = Ahead::new();
        assert!(ahead.ask());
        ahead.engine_made();
        assert!(ahead.open());
        ahead.engine_made();
        assert!(ahead.let_go(Duration::ZERO), "gone with the engine that had it");
        assert!(!ahead.open());
    }

    #[test]
    fn nothing_is_written_under_a_game_that_did_not_close() {
        let ahead = Ahead::new();
        assert!(ahead.ask());
        assert!(ahead.open());
        assert!(!ahead.let_go(Duration::from_millis(5)));
        assert!(ahead.let_go_asked());
    }

    #[test]
    fn the_game_on_screen_is_no_longer_waited_for() {
        let ahead = Ahead::new();
        assert!(ahead.ask());
        assert!(ahead.open());
        ahead.done();
        assert!(ahead.let_go(Duration::ZERO));
    }
}
