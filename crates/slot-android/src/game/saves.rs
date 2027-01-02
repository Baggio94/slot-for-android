//! Saves and states: the battery save, checkpoints, eject and the manual
//! states.
use super::*;

impl GameSession {
    /// The shape of the core's last frame as it is, its black bars cut or not.
    fn thumbnail_aspect(&self) -> f32 {
        slot_retro::auto_crop::shown_aspect(self.core.display_aspect(),
            self.core.whole_video_size(), self.core.video_size())
    }

    /// Where a state's picture goes on screen for its game to be at `rect`.
    pub fn state_picture_area(&self, rect: [f32; 4]) -> [f32; 4] {
        let (w, h) = self.frame_size();
        let aspect = self.thumbnail_aspect();
        thumb::over_game(rect, if aspect > 0.0 { aspect } else { w.max(1) as f32 / h.max(1) as f32 })
    }

    /// What the last checkpoint took, part by part (the eject's line).
    pub fn take_save_parts(&mut self) -> String { std::mem::take(&mut self.save_parts) }

    /// Build immutable real-core data on GL, but never do the 30-second
    /// fsync/rename on a frame callback. No speculative data crosses to disk.
    pub(super) fn periodic_battery_snapshot(&self) -> Result<BatterySnapshot, String> {
        if self.runahead_rollback_failed {
            return Err("Unsafe Run-Ahead timeline; periodic save blocked".into());
        }
        let ram = self.core.save_ram_verified()
            .map_err(|error| format!("Active battery snapshot: {error}"))?;
        if ram.as_ref().is_some_and(|bytes| self.pokemon_flash_would_regress(bytes)) {
            return Err("Pokémon Flash save incomplete; prior checkpoint protected".into());
        }
        Ok(BatterySnapshot {
            save: self.save.clone(), rtc_path: self.rtc.clone(),
            ram, rtc: self.core.save_rtc(),
        })
    }

    /// Order all earlier optional writes before any newer mandatory write.
    /// Errors are logged; a fresh checked checkpoint below must still be
    /// attempted, because it can repair an earlier storage failure.
    pub(super) fn flush_periodic_battery(&mut self) {
        if let Some(writer) = self.battery_writer.as_mut() {
            if let Err(error) = writer.flush() {
                log_launch_timing(&format!(
                    "F7 periodic checkpoint failed before mandatory save: {error}"));
            }
        }
    }

    pub(super) fn save_sram(&mut self) -> bool {
        // A 64DD disk's save is the whole 70 MB disk (ParaLLEl N64, as in
        // RetroArch): it is written when the game is put away or the
        // handheld sleeps, never copied every 30 seconds while it plays.
        if self.rom_path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ndd")) {
            self.last_sram = Instant::now();
            return false;
        }
        if let Some(writer) = self.battery_writer.as_mut() {
            // Poll only every ~30 seconds; one pending snapshot maximum.
            // When disk is slow, skip this OPTIONAL generation, never wait
            // for an fsync on the GL callback or enqueue stale copies.
            if let Err(error) = writer.poll() {
                log_launch_timing(&format!("F7 periodic battery write failed: {error}"));
            }
            if writer.busy() {
                // Storage is still busy: throttle the next non-blocking poll
                // rather than querying the channel on every emulated frame.
                self.last_sram = Instant::now();
                return false;
            }
            let snapshot = match self.periodic_battery_snapshot() {
                Ok(snapshot) => snapshot,
                Err(error) => {
                    self.last_sram = Instant::now();
                    log_launch_timing(&format!("F7 battery snapshot rejected: {error}"));
                    return false;
                }
            };
            let has_data = snapshot.ram.is_some() || snapshot.rtc.is_some();
            if !has_data {
                self.last_sram = Instant::now();
                return false;
            }
            let outcome = self.battery_writer.as_mut()
                .expect("writer previously verified").enqueue(snapshot);
            match outcome {
                Ok(()) => {
                    self.last_sram = Instant::now();
                    true
                }
                Err(error) => {
                    // A failed worker must not silently disable 30-second
                    // checkpoints for the rest of the session. Join it first
                    // (no stale concurrent write), then use the proven sync
                    // implementation until this game is closed.
                    log_launch_timing(&format!(
                        "F7 battery writer unavailable, falling back to sync: {error}"));
                    self.battery_writer.take();
                    match self.save_sram_checked() {
                        Ok(written) => written,
                        Err(error) => {
                            log_launch_timing(&format!(
                                "Battery/RTC fallback write failed: {error}"));
                            false
                        }
                    }
                }
            }
        } else {
            // No worker can be started, or the core is a private Link sandbox.
            match self.save_sram_checked() {
                Ok(written) => written,
                Err(error) => {
                    log_launch_timing(&format!("Battery/RTC periodic write failed: {error}"));
                    false
                }
            }
        }
    }

    /// A Pokémon Gen III image with no complete bank only threatens a save
    /// when the file on disk holds a complete one. A new game that was never
    /// saved in-game (erased 0xFF Flash) has nothing to protect: refusing it
    /// made every Save & Eject fail with "Couldn't save".
    pub(super) fn pokemon_flash_would_regress(&self, bytes: &[u8]) -> bool {
        self.mgba_flash_runahead_guard && pokemon_flash_complete_bank_count(bytes) == 0
            && std::fs::read(&self.save)
                .is_ok_and(|disk| pokemon_flash_complete_bank_count(&disk) > 0)
    }

    /// The battery and RTC are independent persistent files. The legacy
    /// boolean used OR, so a successful RTC could hide a failed battery write.
    /// Return every attempted file write's error to callers that must retain
    /// the session (Save & Eject); none means the cartridge has no such file.
    /// The state in the layout of the RetroArch core that will load it.
    pub(super) fn for_retroarch(&self, state: Vec<u8>) -> Vec<u8> {
        if self.core_kind != Core::Gambatte { return state; }
        let state = crate::gambatte_state::before_december(&state).unwrap_or(state);
        if !self.gambatte_legacy_export { return state; }
        crate::gambatte_state::strip_sachen(&state).unwrap_or(state)
    }

    pub(super) fn save_sram_checked(&mut self) -> Result<bool, String> {
        // Mandatory suspend/eject: wait for all older periodic generations
        // before writing fresh SRAM/RTC and optionally a matching state.
        self.flush_periodic_battery();
        if self.runahead_rollback_failed {
            return Err("Run-Ahead rollback failed; unsafe timeline cannot be saved".into());
        }
        let mut wrote = false;
        let mut error: Option<String> = None;
        match self.core.save_ram_verified()
            .map_err(|e| format!("Active battery snapshot: {e}"))? {
            // A state from before the first in-game save holds an empty
            // Flash: keep the save on disk as it is and let the cart eject.
            // Refusing here left no way out of the game (issue #103).
            Some(bytes) if self.pokemon_flash_would_regress(&bytes) => {
                log_launch_timing("Pokémon Flash has no complete save; the save on disk is kept");
                self.kept_flash_save = true;
            }
            // The same bytes as on disk already (3.2 perf): nothing to
            // write, the save is there and whole.
            Some(bytes) if std::fs::read(&self.save).is_ok_and(|disk| disk == bytes) => wrote = true,
            Some(bytes) => match atomic_write(&self.save, &bytes) {
                Ok(()) => wrote = true,
                Err(err) => error = Some(format!("Battery save: {err}")),
            },
            None => {}
        }
        if let Some(bytes) = self.core.save_rtc() {
            if std::fs::read(&self.rtc).is_ok_and(|disk| disk == bytes) {
                wrote = true;
            } else { match atomic_write(&self.rtc, &bytes) {
                Ok(()) => wrote = true,
                Err(err) => {
                    let reason = format!("RTC save: {err}");
                    if let Some(previous) = error.as_mut() {
                        previous.push_str("; ");
                        previous.push_str(&reason);
                    } else { error = Some(reason); }
                }
            } }
        }
        self.last_sram = Instant::now();
        error.map_or(Ok(wrote), Err)
    }

    /// Mandatory ejection checkpoint: do not drop the only live core if its
    /// primary battery/RTC/state/export cannot be persisted. This never
    /// rewrites a corrupt battery over a known-good file. An absent battery
    /// on a ROM that does not implement SRAM is not an I/O failure.
    pub fn save_for_eject(&mut self, with_state: bool) -> Result<bool, String> {
        self.save_checkpoint(with_state, false)
    }

    /// Save & Eject: as save_for_eject, but a big state (BIG_STATE), or one
    /// not written within EJECT_STATE_WAIT, is written off this thread; the
    /// caller hands what follows it to after_state_writes.
    pub fn save_for_eject_in_background(&mut self, with_state: bool) -> Result<bool, String> {
        self.save_checkpoint(with_state, true)
    }

    pub(super) fn save_checkpoint(&mut self, with_state: bool, background: bool) -> Result<bool, String> {
        // A failed Link's private pair is not a valid solo timeline.
        // Preserve the immutable pre-Link solo checkpoint rather than
        // replacing good SRAM/RTC/auto-state with a damaged sandbox.
        if self.requires_relaunch() {
            log_launch_timing("Eject after failed Link: discarding private sandbox without native save");
            return Ok(false);
        }
        if self.netplay_guest() {
            // Join's own game was saved when the session began.
            return Ok(false);
        }
        if self.runahead_rollback_failed {
            return Err("Run-Ahead rollback failed; exit without saving instead".into());
        }
        // Android may stop the app after this one.
        if !background { self.settle_manual_state(); }
        let battery_at = Instant::now();
        let battery = self.save_sram_checked()?;
        self.save_parts = format!("battery {}ms", battery_at.elapsed().as_millis());
        if self.core.shut_down() {
            // A game that shut itself down has nothing to resume: the next
            // launch starts it afresh (older auto-states are kept).
            self.retire_auto_state();
            return Ok(battery);
        }
        if !with_state && !self.in_multiplayer() {
            self.mark_state_stale_if_saved();
        }
        if !with_state || self.in_multiplayer() {
            return Ok(battery);
        }
        let capture_at = Instant::now();
        // Its picture, before the core runs on to save.
        self.core.settle_video();
        let data = match self.core.serialize() {
            // A core with nothing to keep (a game that failed to load sits
            // on its error page) leaves the older state as it was, and the
            // cart comes out (beta18.1: Save and Eject could never end).
            Err(error) if error.to_string().contains("core reports no state") => {
                log_launch_timing(&format!("Eject without a state: {error}; the older state kept"));
                return Ok(battery);
            }
            other => other.map_err(|e| format!("Auto state capture: {e}"))?,
        };
        let capture_ms = capture_at.elapsed().as_millis();
        // Its picture beside it, for Sync States with RomM (3.0): what the
        // state shows in RomM. Only with the sync on; never fails the save.
        let syncing = crate::runtime::ROMM_STATES.load(std::sync::atomic::Ordering::Acquire) == 2;
        let shown = syncing.then(|| (self.core.video_xrgb8888().to_vec(), self.core.video_size(), self.thumbnail_aspect()));
        let mut picture = self.retroarch_export.clone().into_os_string();
        picture.push(".png");
        let picture = PathBuf::from(picture);
        let data_len = data.len();
        let big = background && data.len() >= BIG_STATE;
        let container = retroarch_state::encode(&self.for_retroarch(data.clone()))
            .map_err(|e| format!("RetroArch state encoding: {e}"))?;
        let (state, export) = (self.state.clone(), self.retroarch_export.clone());
        let state_path = self.state.clone();
        let write = move || -> Result<(), String> {
            // Compressed on the storage (3.5.0): a PICO-8 state was 33 MB, in
            // slot.'s files and again in the slot. folder.
            atomic_write(&state, &pack_state(&data)).map_err(|e| format!("Auto state write: {e}"))?;
            atomic_write(&export, &pack_state(&container)).map_err(|e| format!("RetroArch state export: {e}"))?;
            if let Some(png) = shown.and_then(|(pixels, size, aspect)| thumb::png_fit(&pixels, size, aspect)) {
                if let Err(error) = atomic_write(&picture, &png) {
                    crate::log_warn(&format!("state picture not kept: {error}"));
                }
            }
            Ok(())
        };
        let prepared_ms = capture_at.elapsed().as_millis() - capture_ms;
        let write_at = Instant::now();
        let in_background = if big {
            note_background_state(&state_path);
            STATE_WRITES.store(true, std::sync::atomic::Ordering::Release);
            // Below the game's threads: the next game's first seconds keep
            // the CPU (3.4.0-beta7: after PICO-8's 33 MB state, a Neo Geo
            // game stuttered and its sound broke up at first).
            let writer = std::thread::spawn(move || { lower_this_thread(); write() });
            *STATE_WRITER.lock().unwrap_or_else(|e| e.into_inner()) = Some(writer);
            true
        } else if background {
            // Save & Eject waits a moment for the state, as before: a write
            // that fails keeps the game on. One the storage holds up goes on
            // in the background like a big one (3.4.0-beta4: a 78 KB state
            // took up to 1.1 s on the KPA, the eject frozen meanwhile).
            let (done, result) = std::sync::mpsc::channel();
            let writer = std::thread::spawn(move || {
                let written = write();
                let _ = done.send(written.clone());
                written
            });
            match result.recv_timeout(EJECT_STATE_WAIT) {
                Ok(written) => {
                    let _ = writer.join();
                    written?;
                    false
                }
                Err(_) => {
                    note_background_state(&state_path);
                    STATE_WRITES.store(true, std::sync::atomic::Ordering::Release);
                    *STATE_WRITER.lock().unwrap_or_else(|e| e.into_inner()) = Some(writer);
                    true
                }
            }
        } else {
            write()?;
            false
        };
        self.save_parts.push_str(&format!(", state {} KB: capture {capture_ms}ms, picture and container {prepared_ms}ms, \
            write {}", data_len / 1024,
            if in_background { format!("in the background (after {}ms)", write_at.elapsed().as_millis()) }
            else { format!("{}ms", write_at.elapsed().as_millis()) }));
        // The auto-state now matches this battery.
        if self.stale_state.is_some() {
            self.opening_battery = self.core.save_ram_verified().ok().flatten().map(|ram| battery_hash(&ram));
        }
        Ok(true)
    }

    /// Ejected without a state after saving in-game: the auto-state on disk
    /// is older than the battery, so the next resume must not bring it back.
    pub(super) fn mark_state_stale_if_saved(&mut self) {
        if self.stale_state.is_none() { return; }
        let now = self.core.save_ram_verified().ok().flatten().map(|ram| battery_hash(&ram));
        if now.is_none() || now == self.opening_battery { return; }
        self.retire_auto_state();
    }

    /// The auto-state on disk won't resume: the next launch starts a new one.
    pub(super) fn retire_auto_state(&mut self) {
        let Some(marker) = self.stale_state.as_ref() else { return };
        match atomic_write(marker, b"battery newer than the auto-state") {
            Ok(()) => log_launch_timing("The older auto-state won't resume"),
            Err(error) => log_launch_timing(&format!("Stale auto-state guard not written: {error}")),
        }
    }

    pub fn save(&mut self, with_state: bool) -> bool {
        // Suspend/Android lifecycle also requires a fully durable generation
        // before requesting RetroArch SAF export. It must not treat an RTC
        // success as proof that SRAM/state writes succeeded.
        match self.save_for_eject(with_state) {
            Ok(saved) => saved,
            Err(error) => {
                log_launch_timing(&format!(
                    "Save failed; keeping existing on-disk checkpoint: {error}"));
                false
            }
        }
    }

    /// Original Slot ring: 10 timestamped states per ROM/core, each with
    /// a 240×160 PNG thumbnail. Independent from RetroArch's manual slots.
    ///
    /// The game only waits for its memory and picture to be copied: the rest
    /// goes on beside it (3.5.0: a Nintendo 64 state, 16 MB written twice,
    /// froze the game for up to 0.7 s). `then` runs once both files are
    /// whole, or with what went wrong.
    pub fn save_manual(&mut self, then: impl FnOnce(Result<&str, &str>) + Send + 'static) -> Result<String, String> {
        if self.runahead_rollback_failed { return Err("Unsafe Run-Ahead state; manual save blocked".into()); }
        if self.in_multiplayer() { return Err("Save States unavailable for Multiplayer sessions".into()); }
        self.settle_manual_state();
        self.core.settle_video();
        let state = self.core.serialize().map_err(|e|e.to_string())?;
        let picture = self.core.video_xrgb8888().to_vec();
        let (size, aspect) = (self.core.video_size(), self.thumbnail_aspect());
        let entries = self.ring.list().map_err(|e|e.to_string())?;
        let mut seconds = slot_store::parse_stamp(&stamp_now()).ok_or("Invalid system clock")?;
        let mut stamp = format_stamp(seconds);
        while entries.iter().any(|e|e.stamp==stamp) {
            seconds+=1;
            stamp=format_stamp(seconds);
        }
        let oldest = (entries.len() >= RING_MAX).then(|| entries.last().map(|e| e.stamp.clone())).flatten();
        // Only Gambatte's is another state for RetroArch.
        let for_retroarch = (self.core_kind == Core::Gambatte).then(|| self.for_retroarch(state.clone()));
        let (ring, prefix, name) = (self.ring.clone(), self.manual_export_prefix.clone(), stamp.clone());
        let write = move || -> Result<Option<Evicted>, String> {
            let preview = thumb::png_fit(&picture, size, aspect).unwrap_or_default();
            let evicted = oldest.and_then(|old| ring.read(&old).ok().map(|(state, thumb)| (old, state, thumb)));
            ring.push(&state, &preview, &name).map_err(|e|e.to_string())?;
            // Keep Slot's Polaroid history private. The Android storage worker
            // publishes a distinct, verified RetroArch .stateN after this.
            let encoded = retroarch_state::encode(&for_retroarch.unwrap_or(state))?;
            atomic_write(&PathBuf::from(format!("{}.{name}.rastate", prefix.display())), &encoded).map_err(|error|
                format!("Polaroid saved, manual RetroArch export failed: {error}"))?;
            if !preview.is_empty() {
                let thumb = PathBuf::from(format!("{}.{name}.png", prefix.display()));
                if let Err(error) = atomic_write(&thumb, &preview) {
                    log_launch_timing(&format!("Polaroid picture not staged for RetroArch: {error}"));
                }
            }
            Ok(evicted)
        };
        let written = stamp.clone();
        let writer = std::thread::spawn(move || {
            lower_this_thread();
            let result = write();
            then(result.as_ref().map(|_| written.as_str()).map_err(String::as_str));
            result
        });
        self.manual_write = Some(ManualWrite { stamp: stamp.clone(), writer });
        self.pending_undo = Some((Instant::now(), PendingUndo::Saved { stamp: stamp.clone(), evicted: None }));
        Ok(stamp)
    }

    /// Whatever reads or changes the Polaroids waits for the one being
    /// written, and its undo learns which old one left the ring.
    fn settle_manual_state(&mut self) {
        let Some(write) = self.manual_write.take() else { return };
        let left = write.writer.join().ok().and_then(Result::ok).flatten();
        if let Some((_, PendingUndo::Saved { stamp, evicted })) = self.pending_undo.as_mut() {
            if *stamp == write.stamp { *evicted = left; }
        }
    }

    pub fn history(&mut self) -> Vec<StateEntry> {
        self.settle_manual_state();
        self.ring.list().unwrap_or_default()
    }

    pub fn load_manual(&mut self, stamp:&str) -> Result<(), String> {
        if self.runahead_rollback_failed { return Err("Run-Ahead state unsafe; restart from disk".into()); }
        if self.in_multiplayer() { return Err("Load State unavailable during Multiplayer".into()); }
        self.settle_manual_state();
        let (bytes, _) = self.ring.read(stamp).map_err(|e|e.to_string())?;
        let prior = self.core.serialize().map_err(|e|e.to_string())?;
        // Ensure a queued newer-generation battery write cannot race with
        // this explicit time-travel restore (the game state may move back).
        self.flush_periodic_battery();
        self.preempt.clear();
        self.core.unserialize(&bytes).map_err(|e|e.to_string())?;
        self.jumped = true;
        self.pending_undo=Some((Instant::now(), PendingUndo::Loaded {prior}));
        Ok(())
    }

    pub fn load_latest(&mut self)->Result<(),String> {
        let newest=self.history().into_iter().next()
            .ok_or_else(||"No saved states yet".to_owned())?;
        self.load_manual(&newest.stamp)
    }

    pub fn delete_manual(&mut self, stamp:&str)->Result<(),String> {
        if self.in_multiplayer() { return Err("Save States unavailable during Multiplayer".into()); }
        self.settle_manual_state();
        self.ring.remove(stamp).map_err(|e|e.to_string())
    }

    /// Ok(Some(stamp)) when the undo removed the Polaroid just saved.
    pub fn undo_manual(&mut self)->Result<Option<String>,String> {
        if self.runahead_rollback_failed { return Err("Run-Ahead state unsafe; restart from disk".into()); }
        if self.in_multiplayer() { return Err("Undo unavailable during Multiplayer".into()); }
        let Some((since,_))=&self.pending_undo else { return Err("Nothing to undo".into())};
        if since.elapsed()>UNDO_WINDOW {
            self.pending_undo=None;
            return Err("Undo expired (30 seconds)".into());
        }
        self.settle_manual_state();
        // An undo may restore an earlier memory timeline.
        self.flush_periodic_battery();
        let (_, pending)=self.pending_undo.take().unwrap();
        self.preempt.clear();
        match pending {
            PendingUndo::Loaded {prior} => {
                self.core.unserialize(&prior).map_err(|e|e.to_string())?;
                self.jumped = true;
                Ok(None)
            }
            PendingUndo::Saved {stamp,evicted} => {
                self.ring.remove(&stamp).map_err(|e|e.to_string())?;
                if let Some((name,state,thumb))=evicted {
                    self.ring.push(&state,&thumb,&name).map_err(|e|e.to_string())?;
                }
                Ok(Some(stamp))
            }
        }
    }

    pub fn undo_available(&self)->bool {
        !self.in_multiplayer() && self.pending_undo.as_ref().is_some_and(|(at,_)|at.elapsed()<=UNDO_WINDOW)
    }
}

/// This thread below the others (nice 10, Android's background priority).
fn lower_this_thread() {
    // SAFETY: setpriority on the calling thread (who 0) has no memory effects.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 10); }
}
