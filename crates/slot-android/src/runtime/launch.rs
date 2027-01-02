//! Starting a game: its core prepared, RetroAchievements' service, the
//! Retroid home key.
use super::*;

/// What an N64 game's first launches tell, when nothing else is said.
pub(super) struct LaunchTip {
    pub own_wide: Option<&'static str>,
    pub overclock: bool,
    pub storage: std::path::PathBuf,
    pub game: String,
}

impl LaunchTip {
    /// Its words, counted as told; None after the game's first launches.
    pub fn tell(self) -> Option<String> {
        if let Some(place) = self.own_wide
            .filter(|_| crate::game::tell_own_widescreen(&self.storage, &self.game)) {
            return Some(own_wide_words(place));
        }
        (self.overclock && crate::game_fixes::tell_overclock(&self.storage, &self.game))
            .then(|| "Overclock may run it smoother (Emulation)".into())
    }
}

/// Where a game's own 16:9 mode is turned on.
pub(super) fn own_wide_words(place: &str) -> String { format!("16:9: turn it on in the game ({place})") }

/// The one message of a game that starts (Siham 2026-12-26): a problem
/// first, alone; else what is on, together; else a tip, which waits for
/// another launch when something else is said.
pub(super) fn launch_words(problem: Option<String>, cheats: usize, textures: bool, tip: Option<LaunchTip>)
    -> Option<String>
{
    let cheats = match cheats {
        0 => None,
        1 => Some("1 cheat on".to_string()),
        n => Some(format!("{n} cheats on")),
    };
    let on: Vec<String> = cheats.into_iter().chain(textures.then(|| "HD textures on".into())).collect();
    problem
        .or_else(|| (!on.is_empty()).then(|| on.join(", ")))
        .or_else(|| tip.and_then(LaunchTip::tell))
}

impl Engine {
    pub(super) fn ensure_ra_service(&mut self) {
        if self.ra_signing_out || self.ra_service.is_some() { return; }
        let root = PATHS.lock().unwrap_or_else(|e| e.into_inner())
            .as_ref().map(|(root, _)| root.clone());
        if let Some(root) = root {
            // Explicit opt-in from the Android account login. Never start RA
            // until an actual private config exists.
            if root.join("Config/retroachievements.toml").is_file() {
                // Unlocks and their sending, in the player's exported logs.
                slot_achievements::journal_to(|line| crate::journal('I', line));
                let service = slot_achievements::Service::start(root);
                *bridge::RA_WORK.lock().unwrap_or_else(|e| e.into_inner()) = Some(service.work());
                self.ra_service = Some(service);
            }
        }
    }

    pub(super) fn prepare_game_core(&mut self, local: &str) {
        let paths = PATHS.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some((storage, library)) = paths {
            let uri = self.requested_uri.as_deref().unwrap_or_default();
            let platform = self.shelves[self.active].carts
                .get(self.shelves[self.active].index)
                .map_or(Platform::Gba, |cart|cart.platform);
            let mut core = self.core_for_launch(&storage, uri, platform);
            self.frontend.core_wanted(core);
            if core == Core::Gambatte && crate::game::gambatte_cannot_run(Path::new(local)) {
                crate::game::log_launch_timing("MBC7 tilt cartridge: mGBA instead of Gambatte");
                core = Core::Mgba;
            }
            if core == Core::Gpsp && crate::game::gpsp_cannot_run(Path::new(local)) {
                crate::game::log_launch_timing("Sensor or Classic NES cartridge: mGBA instead of gpSP");
                core = Core::Mgba;
            }
            if core == Core::Snes9x && crate::game_fixes::snes9x_cannot_run(Path::new(local)) {
                crate::game::log_launch_timing("Game Snes9x plays wrong: bsnes instead");
                core = Core::Bsnes;
            }
            let core_file = library.join(format!("lib{}_libretro.so", core.as_str()));
            // The core sees a cached copy, never the cart's name.
            crate::pico8::set_splore(core == Core::Pico8 && core_selection::is_splore(uri));
            // First game still wakes RA if the asynchronous SAF scan has not run.
            // Perform this mutable operation BEFORE borrowing rom_stem.
            // GBA, GB and GBC use the verified per-console memory maps.
            self.ensure_ra_service();
            let rom_stem = self.shelves[self.active].carts
                .get(self.shelves[self.active].index)
                .map_or("", |cart| cart.stem.as_str());
            // The game isn't running yet: PokeDaisy's own defaults (cart_globals
            // gives them once it is) for the palette and colours it starts with.
            let mut effective_settings = self.cart_globals();
            if core == Core::PokeDaisy { effective_settings.apply_pokedaisy_defaults(platform); }
            if let Some(profile) = self.game_emulation {
                profile.apply_visual_and_gameplay(&mut effective_settings, platform);
            }
            // The 3.0 options this game starts with: its own, else its system's.
            crate::settings::CoreExtras::store(&effective_settings);
            let started = Instant::now();
            let resume_preference = NEXT_RESUME_MODE.swap(-1, Ordering::AcqRel);
            let wants_state = match resume_preference {
                0 => false, 1 => true,
                _ => effective_settings.eject_save && !self.fresh_launch,
            };
            match GameSession::open(Path::new(local), &core_file, &storage,
                core, platform, wants_state,
                rom_stem, effective_settings.gb_palettes.then(|| effective_settings.palette_name()),
                effective_settings.look_shader(platform)
                    .core_colour(effective_settings.colour_for(platform)),
                self.ra_service.as_ref()) {
                Ok(session) => {
                    // An N64 game drawn at 16:9 by its own mode: say where
                    // the game turns it on. Else the Overclock one, gone
                    // once Overclock is set. Told once it is on screen.
                    let overclock = crate::game_fixes::suggests(session.speed(), core)
                        && effective_settings.overclock.is_none();
                    self.launch_tip = (session.n64_wide_hint.is_some() || overclock).then(|| LaunchTip {
                        own_wide: session.n64_wide_hint, overclock,
                        storage: storage.clone(), game: rom_stem.to_owned(),
                    });
                    self.link_identity = if platform == Platform::Gba {
                        crate::link::rom::identify(Path::new(local)).ok()
                    } else if platform.handheld() {
                        crate::link::rom::identify_gb(Path::new(local)).ok()
                    } else {
                        crate::link::rom::identify_home(Path::new(local)).ok()
                    };
                    self.link_mode_override = None;
                    // Create libretro on the same GL thread, but defer audio
                    // and CRT presentation until Slot's seated hold completes.
                    crate::game::log_launch_timing(&format!(
                        "Core prepared: {}ms loading, {}ms since A",
                        started.elapsed().as_millis(),
                        self.insert_started.map_or(0, |at| at.elapsed().as_millis())
                    ));
                    // Keep launch bookkeeping INSIDE the cartridge seated
                    // hold, not the first visible gameplay frame. Recording
                    // the selected game performs synchronous focus/Recents
                    // writes and can rebuild the carousel rack on the GL
                    // thread. That caused avoidable work right when the CRT
                    // first switched on. A failed core launch never reaches
                    // this point, so failed games are not recorded.
                    self.pending_game = Some(session);
                    self.screen_ready = None;
                    let recents_started = Instant::now();
                    self.record_recent();
                    crate::game::log_launch_timing(&format!(
                        "Recents staged during cartridge hold: {}ms",
                        recents_started.elapsed().as_millis()));
                }
                // Tried again, and told, once the folder has been read.
                Err(error) if self.ahead_open => crate::log_info(&format!("Game not opened ahead: {error}")),
                Err(error) => {
                    set_error_message(&format!("Couldn't start {}.", core.text()), &error);
                    self.inserted = false;
                    self.requested_uri = None;
                }
            }
        } else {
            set_message("Choose your ROM folder first.".into());
            self.inserted = false;
            self.requested_uri = None;
        }
    }

    /// The game to open while the slot. folder is still being read, or to
    /// close because the folder brings something in, or because the player
    /// or the frontend went on to something else (ahead.rs).
    pub(super) fn step_ahead_game(&mut self) {
        if let Some(local) = self.ahead_rom.take() {
            let wanted = self.inserted && self.awaiting_game && self.pending_game.is_none();
            if !wanted { crate::ahead::GAME.done(); }
            else if crate::ahead::GAME.open() {
                self.ahead_open = true;
                crate::frame_watch::core_started();
                let started = Instant::now();
                self.prepare_game_core(&local);
                crate::frame_watch::core_prepared(started.elapsed());
                if self.pending_game.is_some() {
                    crate::game::log_launch_timing("Game opened ahead, while its folder is read");
                    self.ready_coming_screen();
                }
            }
        }
        if !self.ahead_open { return; }
        let gone = self.pending_game.is_none();
        if gone || !self.inserted || crate::ahead::GAME.let_go_asked() {
            if !gone { crate::game::log_launch_timing("Game opened ahead closed: opened again from what the folder brings"); }
            self.close_ahead_game();
        }
    }

    /// The game opened ahead is closed: nothing of it holds the saves.
    pub(super) fn close_ahead_game(&mut self) {
        if self.ahead_rom.take().is_none() && !self.ahead_open { return; }
        if self.ahead_open { self.pending_game = None; self.screen_ready = None; }
        self.ahead_open = false;
        crate::ahead::GAME.done();
    }

    /// Android says the game's files are the ones it was opened with: it goes
    /// on screen. False when it has to be opened now.
    pub(super) fn take_ahead_game(&mut self) -> bool {
        if crate::ahead::GAME.let_go_asked() || !self.ahead_open || self.pending_game.is_none() {
            self.close_ahead_game();
            return false;
        }
        self.ahead_open = false;
        crate::ahead::GAME.done();
        true
    }

    /// A Retroid's centre key pressed twice in a game: Save States, as the
    /// slot. button's double press. Home has paused slot. on its way in
    /// (Reset closed any menu), so this never waits on the game being
    /// unpaused, and with no states yet the game goes on with the message:
    /// no menu is left open for the next double press (RPC, 3.3.0-rc1).
    pub(super) fn retroid_home(&mut self) {
        let Some(game) = self.game.as_ref() else { return };
        if game.requires_relaunch() || self.exiting_screen || self.lid_covered { return; }
        self.mode_down_at = None;
        self.mode_last_tap = None;
        self.mode_double_press = false;
        self.menu_reveal_at = None;
        self.states_from_menu = false;
        self.buttons = 0;
        self.game_accum = 0.0;
        AUDIO.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.reset_time_controls();
        clear_rumble();
        self.overlay = ShelfOverlay::None;
        self.open_polaroids();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tip(dir: &Path) -> Option<LaunchTip> {
        Some(LaunchTip { own_wide: Some("Options"), overclock: true, storage: dir.into(), game: "Perfect Dark".into() })
    }

    #[test]
    fn a_game_that_starts_says_one_thing_the_most_useful_first() {
        let dir = tempfile::tempdir().unwrap();
        let say = |problem: Option<&str>, cheats, textures| launch_words(problem.map(String::from), cheats, textures, tip(dir.path()));
        assert_eq!(say(Some("Save folder unreadable."), 2, true).as_deref(), Some("Save folder unreadable."));
        assert_eq!(say(None, 1, false).as_deref(), Some("1 cheat on"));
        assert_eq!(say(None, 2, true).as_deref(), Some("2 cheats on, HD textures on"));
        assert_eq!(say(None, 0, true).as_deref(), Some("HD textures on"));
        // A tip kept back is not counted: it still comes at three launches.
        for _ in 0..3 { assert_eq!(say(None, 0, false).as_deref(), Some("16:9: turn it on in the game (Options)")); }
        assert_eq!(say(None, 0, false).as_deref(), Some("Overclock may run it smoother (Emulation)"));
        assert_eq!(launch_words(None, 0, false, None), None);
    }
}
