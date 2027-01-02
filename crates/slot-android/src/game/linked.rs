//! Two players from a game's side: starting and ending a link, netplay,
//! and the solo game kept safe meanwhile.
use super::*;

impl GameSession {
    /// The pinned mGBA libretro core is SINGLE-PLAYER (it ignores controller
    /// port 1 and never registers a netpacket interface). gpSP is the ONLY
    /// installed core with genuine GBA serial/RFU netpacket callbacks. Both
    /// Cable and Wireless therefore use gpSP's network interface, never the
    /// simulated two-input single-core path used by original Slot tests.
    pub fn begin_multiplayer(&mut self, role: Role, mode: LinkKind,
                             transport: Box<dyn LinkChannel>) -> Result<(), String> {
        if self.link.is_some() { return Err("Already linked".into()); }
        if self.link_touched {
            return Err("Relaunch cartridge before another link".into());
        }
        // Both cores are booted in immutable fresh private Link sessions.
        // For gpSP that includes libretro's GET_SAVE_DIRECTORY, not only
        // Slot's own SRAM/RTC writers. Refuse an in-place solo gpSP Link.
        let Some(boot_role) = self.linked_boot else {
            return Err("Reopen the core in a private Link session before connecting".into());
        };
        if boot_role != role {
            return Err("Private Link session role does not match network role".into());
        }
        match self.core_kind {
            Core::Mgba => {
                if mode != LinkKind::Cable || self.core.supports_netpacket() {
                    return Err("mGBA Link requires Cable lockstep".into());
                }
                let state = self.core.serialize().map_err(|e| e.to_string())?;
                if !crate::link::state::is_pair(&state) {
                    return Err("mGBA Link core did not initialize an SLK1 two-GBA state".into());
                }
            }
            Core::Gpsp => {
                if !self.core.supports_netpacket() {
                    return Err("gpSP did not register GBA serial/RFU netpacket callbacks".into());
                }
            }
            other => return Err(format!("{} has no Slot Link support", other.text())),
        }
        let mut link = LinkPlay::begin(self.core.as_mut(), role, mode, transport)?;
        if self.link_peer_bios { link = link.without_bios_check(); }
        // mGBA's Cable lockstep: the console ahead waits a frame once, rather
        // than the other one waiting at every frame (Mario Kart: 202 waits
        // in two minutes on one side).
        if self.core_kind == Core::Mgba { link = link.with_balance(); }
        self.link = Some(link);
        self.link_touched = true;
        self.runahead_video.clear();
        self.preempt.clear();
        self.rewind_frames = 0;
        self.pending_undo = None;
        Ok(())
    }

    /// Gambatte keeps playing its own solo game; Game Link only plugs the
    /// core's serial port into the other console. Run-Ahead, rewind and
    /// states stay off meanwhile: a replayed frame would resend its bytes.
    pub fn begin_game_link(&mut self, role: Role, host: std::net::Ipv4Addr,
                           transport: Box<dyn LinkChannel>) -> Result<(), String> {
        if self.core_kind != Core::Gambatte { return Err("Game Link needs Gambatte".into()); }
        if self.in_multiplayer() || self.link.is_some() { return Err("Already linked".into()); }
        if self.runahead_rollback_failed { return Err("Unsafe Run-Ahead state; Link blocked".into()); }
        self.game_link = Some(crate::link::gb_netlink::GameLink::begin(
            self.core.as_mut(), role, host, transport));
        if self.has_codes() { self.apply_cheats(); }
        self.runahead_video.clear();
        self.preempt.clear();
        self.rewind_frames = 0;
        self.pending_undo = None;
        Ok(())
    }

    /// NES, SNES and Mega Drive play like RetroArch netplay: both devices
    /// run the same console from Host's state, Host's buttons on port 1 and
    /// Join's on port 2. Host keeps playing its own game; Join's game is
    /// saved first and comes back when the session ends.
    /// `shared`: the core options both consoles play with, and the player's
    /// own (both CoreExtras::options), put back when the session ends.
    pub fn begin_home_netplay(&mut self, role: Role, transport: Box<dyn LinkChannel>,
                              shared: Vec<(&'static str, &'static str)>,
                              own_options: Vec<(&'static str, &'static str)>) -> Result<(), String> {
        if !self.core_kind.netplay() {
            return Err(format!("{} has no Multiplayer", self.core_kind.text()));
        }
        if self.in_multiplayer() || self.link.is_some() { return Err("Already linked".into()); }
        if self.runahead_rollback_failed { return Err("Unsafe Run-Ahead state; Link blocked".into()); }
        // Both sides keep a durable copy of their own progress first.
        self.save_for_eject(true)?;
        let battery = self.core_kind.battery_outside_state();
        let own = match role {
            Role::Host => None,
            Role::Join => Some(crate::link::battery::capture(self.core.as_mut(), battery)
                .map_err(|e| e.to_string())?),
        };
        // Both consoles run with the same options from Host's state on. A
        // core takes them at its next frame: one runs now (Host's own game,
        // or Join's, already kept above), so the state Host sends is made
        // with them, and Join loads it with them (Genesis Plus GX keeps its
        // FM chip in the state as the chip it is).
        self.core.set_netplay_states(true);
        if shared != own_options || self.machine_chosen() {
            for (key, value) in &shared { self.set_core_option(key, value); }
            // Two arcade machines alike, as they came.
            self.set_machine_switches(false);
            self.core.run_frame(ButtonMask(0));
        }
        let link = LinkPlay::begin_with(self.core.as_mut(), role, LinkKind::Cable, transport, battery)
            .inspect_err(|_| self.core.set_netplay_states(false))?
            .without_bios_check()
            .with_home_lan_policy();
        let link = if self.core_kind.n64() {
            // The N64 waits for the other's input at each frame (its 16.8
            // MB state can't roll back), its sticks beside its buttons on
            // the TCP link (link/sticks.rs), never on the UDP fast lane.
            link.with_sticks().with_balance()
        } else {
            // Always on since 3.3.0 (Siham 2026-12-06): run ahead of the
            // other player's input and correct, as RetroArch's netplay.
            link.with_rollback(true).with_fast_lane().with_balance()
        };
        self.link = Some(link);
        self.home_netplay = Some(HomeNetplay { own, own_options, shared_options: shared });
        if self.has_codes() { self.apply_cheats(); }
        self.runahead_video.clear();
        self.preempt.clear();
        self.rewind_frames = 0;
        self.pending_undo = None;
        Ok(())
    }

    /// Join is playing Host's game: nothing of it may reach Join's saves.
    pub(super) fn netplay_guest(&self) -> bool {
        self.home_netplay.as_ref().is_some_and(|net| net.own.is_some())
    }

    pub fn home_netplay(&self) -> bool { self.home_netplay.is_some() }

    /// Join on a home console: this is Host's game, and their own comes back
    /// when the session ends.
    pub fn plays_hosts_game(&self) -> bool {
        self.home_netplay.as_ref().is_some_and(|net| net.own.is_some())
    }

    /// A home console game whose port 2 is the other console's right now.
    pub fn port2_is_remote(&self) -> bool { self.second_player && self.in_multiplayer() }

    pub(super) fn in_multiplayer(&self) -> bool {
        self.link_touched || self.linked_boot.is_some() || self.game_link.is_some()
            || self.home_netplay.is_some()
    }

    pub fn link_fault(&self) -> Option<LinkError> {
        self.link.as_ref().and_then(|link| link.fault())
            .or_else(|| self.game_link.as_ref().and_then(|link| link.fault()))
    }

    pub fn linked(&self) -> bool { self.link.is_some() || self.game_link.is_some() }

    /// Multiplayer: true once after a frame waited to fall back in step
    /// with the other console (its time is given up, not caught up).
    pub fn take_link_balance_wait(&mut self) -> bool {
        self.link.as_mut().is_some_and(|link| link.take_balance_wait())
    }

    /// Multiplayer: the input delay (frames) and last round trip (ms).
    pub fn link_net_status(&self) -> Option<(u64, Option<f64>)> {
        self.link.as_ref().and_then(|link| link.net_status())
    }

    /// Keep the connected gameplay session alive while a native overlay
    /// is open. The peer stops at its next emulation callback without
    /// sending any artificial GBA serial packets.
    pub fn set_link_paused(&mut self, paused: bool) {
        if let Some(link) = self.link.as_mut() { link.set_local_paused(paused); }
        if let Some(link) = self.game_link.as_mut() { link.set_local_paused(paused); }
    }

    /// An ended link must never become a local solo timeline. Eject and
    /// reopen the ROM to reinitialize both save and emulation state safely.
    pub fn requires_relaunch(&self) -> bool {
        self.link_touched && self.link.is_none()
    }

    pub fn is_link_sandbox(&self) -> bool { self.linked_boot.is_some() || self.link_touched }

    /// After an attempted Link boot fails, the newly loaded solo core may
    /// have silently ignored an old/unreadable state during open_internal().
    /// Require an explicit successful deserialize of the live pre-Link bytes
    /// before calling the solo timeline recovered. No ROM title reset, no
    /// fallback to an arbitrary external RetroArch auto-state.
    pub fn restore_checkpoint_after_link_failure(&mut self,
                                                  saved: &[u8]) -> Result<(), String> {
        if self.linked_boot.is_some() || self.link_touched {
            return Err("Cannot restore a solo checkpoint inside a Link session".into());
        }
        // A previous real-frame battery copy cannot land after recovery.
        self.flush_periodic_battery();
        restore_solo_checkpoint_to_core(self.core.as_mut(), saved)?;
        // Clear presentation/input time travel from any pre-recovery state.
        self.runahead_video.clear();
        self.preempt.clear();
        self.rewind_frames = 0;
        self.pending_undo = None;
        Ok(())
    }

    /// Save the solo state before replacing the entire libretro core with
    /// the linked dual-GBA engine. Abort rather than discard solo progress.
    pub fn preserve_solo_for_link(&mut self) -> Result<Vec<u8>, String> {
        if self.runahead_rollback_failed { return Err("Unsafe Run-Ahead state; Link checkpoint blocked".into()); }
        if self.linked_boot.is_some() || self.link_touched {
            return Err("Only a clean solo game can start mGBA Link".into());
        }
        // A periodic save must not complete after this Link checkpoint and
        // replace the fresh solo state with an earlier battery generation.
        self.flush_periodic_battery();
        // A13: never seed a Pokémon Cable session from a malformed FLASH1M
        // image. The in-memory core can differ from the verified disk save,
        // so check it BEFORE writing the checkpoint or dropping the solo core.
        let battery = self.core.save_ram_verified()
            .map_err(|e| format!("Cannot read active battery before Link: {e}"))?;
        self.ensure_pokemon_flash(battery.as_deref(), "before Link")?;
        let bytes = self.core.serialize().map_err(|e| e.to_string())?;
        crate::link::storage::validate_solo_snapshot(&bytes)?;
        // As the core gave it: promote_solo compares the file with it.
        atomic_write(&self.state, &bytes).map_err(|e| format!("Cannot preserve solo state: {e}"))?;
        if let Some(data) = battery {
            atomic_write(&self.save, &data).map_err(|e| format!("Cannot preserve solo SRAM: {e}"))?;
        }
        if let Some(data) = self.core.save_rtc() {
            atomic_write(&self.rtc, &data).map_err(|e| format!("Cannot preserve solo RTC: {e}"))?;
        }
        // One-time recovery preference. It leaves the RetroArch import file
        // intact and is cleared only after successful private state restore.
        atomic_write(&self.state.with_extension("prefer-solo-after-link.once"), b"1")
            .map_err(|e| format!("Cannot record solo recovery guard: {e}"))?;
        Ok(bytes)
    }

    /// Capture the player's own live GBA BEFORE the transport or core is
    /// destroyed. mGBA's SLK1 container has both consoles; only the local
    /// role may be extracted. gpSP already has one local GBA.
    pub(super) fn ensure_pokemon_flash(&self, ram: Option<&[u8]>, stage: &str) -> Result<(), String> {
        if !self.mgba_flash_runahead_guard { return Ok(()); }
        let Some(bytes) = ram else {
            return Err(format!("Pokémon FLASH1M unavailable {stage}; solo save protected"));
        };
        if pokemon_flash_complete_bank_count(bytes) == 0 {
            log_launch_timing(&format!("Pokémon FLASH1M rejected {stage}: no complete checksum-valid save bank"));
            return Err(format!("Pokémon FLASH1M invalid {stage}; solo save protected"));
        }
        Ok(())
    }

    /// A Pokémon game its player has never saved in: it can't be linked
    /// (ensure_pokemon_flash), and saving once in the game is all it needs.
    pub fn needs_a_first_save_to_link(&self) -> bool {
        self.core_kind == Core::Mgba && self.mgba_flash_runahead_guard
            && self.core.save_ram_verified().is_ok_and(|ram|
                pokemon_flash_never_saved(ram.as_deref().unwrap_or_default()))
    }

    pub fn prepare_solo_rejoin(&mut self) -> Result<SoloRejoin, String> {
        let role = self.linked_boot.ok_or("Not a private multiplayer game")?;
        if !self.link_touched { return Err("Link was never started".into()); }
        let full = self.core.serialize().map_err(|e| format!("Cannot capture Link progress: {e}"))?;
        let snapshot = if self.core_kind == Core::Mgba {
            let player = if role == Role::Host { 0 } else { 1 };
            crate::link::state::local(&full, player)
                .ok_or("Cannot extract local mGBA from SLK1 pair")?
        } else { full };
        crate::link::storage::validate_solo_snapshot(&snapshot)?;
        let ram = self.core.save_ram_verified()
            .map_err(|e| format!("Cannot read active Link battery: {e}"))?;
        // A13: a corrupt local Link player must never become the solo save,
        // even when its SLK1 snapshot itself deserializes correctly.
        self.ensure_pokemon_flash(ram.as_deref(), "after Link")?;
        let rtc = self.core.save_rtc();
        let root = self.save.parent().ok_or("No private Link save root")?;
        let baseline = |name: &str| -> Result<Option<Vec<u8>>, String> {
            match std::fs::read(root.join(name)) {
                Ok(data) => Ok(Some(data)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(format!("Cannot read Link baseline {name}: {e}")),
            }
        };
        let expected_ram = baseline(&format!("{}.prelink.srm", self.rom_stem))?;
        let expected_rtc = baseline(&format!("{}.prelink.rtc", self.rom_stem))?;
        let expected_state = std::fs::read(root.join("prelink.state"))
            .map_err(|e| format!("Missing pre-Link solo checkpoint: {e}"))?;
        crate::link::storage::validate_solo_snapshot(&expected_state)?;
        let expected_ra_export = baseline("prelink.retroarch-export.state.auto")?;
        let expected_ra_export_name = std::fs::read_to_string(
            root.join("prelink.retroarch-export-target.name"))
            .map_err(|e| format!("Missing pre-Link RetroArch export identity: {e}"))?;
        if expected_ra_export_name.len() > 220 ||
            !expected_ra_export_name.ends_with(".retroarch-export.state.auto") ||
            !expected_ra_export_name.bytes().all(|b|
                b.is_ascii_alphanumeric() || b == b'.' || b == b'-') {
            return Err("Invalid pre-Link RetroArch generation identity".into());
        }
        // Always preserve the final native local snapshot in the isolated
        // private history even if a later solo recovery fails.
        atomic_write(&root.join("last-local-gba.state"), &snapshot)
            .map_err(|e| format!("Cannot preserve recovered Link state: {e}"))?;
        if let Some(ref bytes) = ram {
            atomic_write(&self.save, bytes)
                .map_err(|e| format!("Cannot preserve recovered Link SRAM: {e}"))?;
        }
        if let Some(ref bytes) = rtc {
            atomic_write(&self.rtc, bytes)
                .map_err(|e| format!("Cannot preserve recovered Link RTC: {e}"))?;
        }
        Ok(SoloRejoin { snapshot, ram, rtc, expected_ram, expected_rtc,
            expected_state, expected_ra_export, expected_ra_export_name })
    }

    /// The rebuilt core must be an ordinary single-GBA SOLO context.
    /// No link-specific state, netpacket callback, RA evaluator or network
    /// transport is carried into it. Verify the exact live checkpoint.
    pub fn restore_local_after_link(&mut self, rejoin: &SoloRejoin) -> Result<(), String> {
        if self.linked_boot.is_some() || self.link_touched || self.link.is_some() {
            return Err("Refusing to resume Link data in non-solo core".into());
        }
        self.ensure_pokemon_flash(rejoin.ram.as_deref(), "while restoring solo")?;
        restore_solo_checkpoint_to_core(self.core.as_mut(), &rejoin.snapshot)?;
        if let Some(ram) = rejoin.ram.as_deref() {
            self.core.load_save_ram(ram)
                .map_err(|e| format!("Core rejected local Link SRAM: {e}"))?;
        }
        if let Some(rtc) = rejoin.rtc.as_deref() {
            self.core.load_rtc(rtc)
                .map_err(|e| format!("Core rejected local Link RTC: {e}"))?;
        }
        self.runahead_video.clear();
        self.preempt.clear();
        self.rewind_frames = 0;
        self.pending_undo = None;
        Ok(())
    }

    /// Atomically switch the saved SOLO progress to its just-detached local
    /// GBA only when its pre-Link baseline is still untouched. Immutable
    /// before/after backup generations survive a crash or future conflict.
    pub fn commit_rejoined_solo(&mut self, rejoin: &SoloRejoin)
        -> Result<std::path::PathBuf, String> {
        if self.linked_boot.is_some() || self.link_touched || self.link.is_some() {
            return Err("A Link sandbox cannot promote itself to SOLO".into());
        }
        // If another worker really changed the active generation, still
        // refuse all publication. Only the false legacy-vs-generation
        // mismatch is fixed. This runs before ANY promotion writes.
        if !export_path_matches_snapshot(&self.retroarch_export,
            &rejoin.expected_ra_export_name) {
            return Err("Active RetroArch save generation changed during Link; original solo save protected".into());
        }
        // No publication to SOLO unless the new core has the exact local
        // FLASH and at least one complete generation after the transition.
        let battery = self.core.save_ram_verified()
            .map_err(|e| format!("Cannot verify active battery before promotion: {e}"))?;
        self.ensure_pokemon_flash(battery.as_deref(), "before promotion")?;
        let resumed = self.core.serialize()
            .map_err(|e| format!("Cannot verify resumed solo state: {e}"))?;
        crate::link::storage::validate_solo_snapshot(&resumed)?;
        if let Some(expected) = rejoin.ram.as_deref() {
            if battery.as_deref() != Some(expected) {
                return Err("Recovered solo SRAM differs from Link original; refusing promotion".into());
            }
        }
        let compressed = retroarch_state::encode(&resumed)
            .map_err(|e| format!("Cannot encode resumed RetroArch state: {e}"))?;
        let backup_root = self.save.parent()
            .and_then(|d| d.parent())
            .ok_or("Missing Slot Saves root")?
            .join("LinkPromotions");
        let promotions = [
            crate::link::storage::PromotionFile {
                path: self.save.as_path(), expected: rejoin.expected_ram.as_deref(),
                after: rejoin.ram.as_deref(),
            },
            crate::link::storage::PromotionFile {
                path: self.rtc.as_path(), expected: rejoin.expected_rtc.as_deref(),
                after: rejoin.rtc.as_deref(),
            },
            crate::link::storage::PromotionFile {
                path: self.state.as_path(), expected: Some(&rejoin.expected_state),
                after: Some(&resumed),
            },
            crate::link::storage::PromotionFile {
                path: self.retroarch_export.as_path(),
                expected: rejoin.expected_ra_export.as_deref(),
                after: Some(&compressed),
            },
        ];
        let backup = crate::link::storage::promote_player_files(&backup_root, &promotions)?;
        // A stale RetroArch external auto-state might still exist. Always
        // prefer newly promoted private progress at least on the next launch.
        atomic_write(&self.state.with_extension("prefer-solo-after-link.once"), b"1")
            .map_err(|e| format!("Link progress committed but resume guard failed: {e}"))?;
        self.last_sram = Instant::now();
        Ok(backup)
    }

    pub fn wireless_capable(&self) -> bool {
        self.core_kind == Core::Gpsp && self.core.supports_netpacket()
    }

    pub fn end_multiplayer(&mut self) {
        if let Some(mut link) = self.link.take() {
            link.end(self.core.as_mut());
        }
        if let Some(mut link) = self.game_link.take() {
            link.end(self.core.as_mut());
        }
        if let Some(net) = self.home_netplay.take() {
            self.core.set_netplay_states(false);
            // The player's own options back. Join's game comes back after a
            // frame with them, so its state loads as it was made (Host's
            // game takes them at its next frame, as any change in game).
            if net.own_options != net.shared_options || self.machine_chosen() {
                for (key, value) in &net.own_options { self.set_core_option(key, value); }
                self.set_machine_switches(true);
                if net.own.is_some() { self.core.run_frame(ButtonMask(0)); }
            }
            if let Some(own) = net.own {
                // Its own battery too, where the core's state leaves it out.
                let battery = self.core_kind.battery_outside_state();
                if let Err(error) = crate::link::battery::restore(self.core.as_mut(), &own, battery) {
                    // The core still holds Host's game: it must never reach
                    // Join's battery, state or RetroArch files. Stop it as an
                    // ended Link: no frame runs and nothing is saved until the
                    // cartridge is relaunched, which resumes Join's own game
                    // as saved when the session began.
                    log_launch_timing(&format!(
                        "Netplay: own game not restored ({error}); eject to resume it"));
                    self.link_touched = true;
                }
            }
        }
        if self.has_codes() { self.apply_cheats(); }
        self.runahead_video.clear();
        self.preempt.clear();
        self.rewind_frames = 0;
    }
}
