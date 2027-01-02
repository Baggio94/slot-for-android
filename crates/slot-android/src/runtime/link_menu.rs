//! Two players: the Multiplayer menu, starting and ending a link, and
//! falling back to one player.
use super::*;

/// What Join changes to meet the host that refused it.
fn refusal_words(difference: crate::link::multiplayer::Difference) -> String {
    use crate::link::multiplayer::Difference;
    match difference {
        Difference::Core(core) => format!(
            "Host plays on {}. Choose the same core with SELECT on the shelf.", core.text()),
        Difference::Version => "Host has another version of slot. Update both consoles.".into(),
        Difference::File => "Host has another file of this game. Use the very same file.".into(),
        Difference::Adapter(LinkKind::Wireless) => "Host uses the Wireless Adapter. Choose it here too.".into(),
        Difference::Adapter(LinkKind::Cable) => "Host uses the Link Cable. Choose it here too.".into(),
        Difference::Settings => "Host has another BIOS, settings or soundtrack. Use the same ones.".into(),
    }
}

impl Engine {
    pub(super) fn link_millis(&self) -> u64 {
        self.born.elapsed().as_millis() as u64
    }

    pub(super) fn cancel_link_discovery(&mut self) {
        if let Some(starter) = self.link_starter.take() { starter.cancel(); }
        LINK_NEEDS_MULTICAST.store(false, Ordering::Release);
        self.link_inet.end_attempt();
    }

    /// Keys of the Internet tab. True when the key was used here.
    pub(super) fn internet_link_key(&mut self, code: i32) -> bool {
        use crate::link::internet as inet;
        if let Some(entry) = self.link_inet.entry.as_mut() {
            if !matches!(self.link_phase, LinkMenu::Pick(_)) {
                self.link_inet.entry = None;
                return false;
            }
            match code {
                inet::KEY_UP => entry.up(),
                inet::KEY_DOWN => entry.down(),
                inet::KEY_LEFT => entry.left(),
                inet::KEY_RIGHT => entry.right(),
                inet::KEY_0..=inet::KEY_9 => entry.type_digit((code - inet::KEY_0) as u8),
                96 => {
                    let typed = entry.code();
                    self.link_inet.entry = None;
                    self.link_inet.last_code = Some(typed.clone());
                    self.start_internet_link(Some(typed));
                }
                97 | 108 => self.link_inet.entry = None,
                _ => {}
            }
            self.refresh_internet_heading();
            return true;
        }
        match self.link_phase {
            LinkMenu::Pick(role) => match code {
                inet::KEY_L1 => { self.link_inet.internet = false; true }
                inet::KEY_R1 => { self.link_inet.internet = true; true }
                96 if self.link_inet.internet => {
                    if role == LinkRow::Host {
                        self.start_internet_link(None);
                    } else {
                        self.link_inet.entry = Some(inet::CodeEntry::new(
                            self.link_inet.last_code.as_deref()));
                        self.refresh_internet_heading();
                    }
                    true
                }
                _ => false,
            },
            LinkMenu::Working { .. } if code == inet::KEY_Y
                && self.link_inet.can_share(self.link_phase) => {
                self.share_room_code();
                true
            }
            _ => false,
        }
    }

    /// Internet Multiplayer: both consoles dial the relay. Host gets a room
    /// code to share; Join brings the code it was sent.
    pub(super) fn start_internet_link(&mut self, code: Option<String>) {
        if !matches!(self.overlay, ShelfOverlay::Multiplayer) { return; }
        if matches!(self.link_phase, LinkMenu::Working {..} | LinkMenu::Linked {..}) { return; }
        if self.game.as_ref().is_some_and(|g| g.core_kind() == Core::Gambatte) {
            set_message("WAN link isn't ready yet. L1 for LAN.".into());
            return;
        }
        let storage = PATHS.lock().unwrap_or_else(|e| e.into_inner())
            .clone().map(|(storage, _)| storage);
        let Some(relay) = crate::link::internet::relay_address(storage.as_deref()) else {
            set_message("WAN Multiplayer not in this build.".into());
            return;
        };
        if let Err(error) = self.ensure_gpsp_link_serial().and_then(|()| self.reopen_n64(true)) {
            self.link_worked_at = self.link_millis();
            self.fail_multiplayer(&error, LinkFail::Radio);
            return;
        }
        let config = match self.link_config() {
            Ok(config) => config,
            Err(error) => {
                self.link_worked_at = self.link_millis();
                self.fail_multiplayer(&error, LinkFail::Radio);
                return;
            }
        };
        self.cancel_link_discovery();
        let now = self.link_millis();
        self.link_worked_at = now;
        self.link_phase = LinkMenu::Working {
            role: self.link_role, step: LinkStep::Waiting, since: now,
        };
        let role = if self.link_role == LinkRow::Host { LinkRole::Host } else { LinkRole::Join };
        let network = crate::link::multiplayer::Network::Internet { relay, code: code.clone() };
        match LinkStarter::spawn_on(role, network, config) {
            Ok(starter) => {
                self.link_starter = Some(starter);
                self.link_inet.session = true;
                self.link_inet.joining = code;
                // Ready before the next draw: never a frame of Local text.
                self.refresh_internet_heading();
            }
            Err(error) => self.fail_multiplayer(&error.to_string(), LinkFail::Radio),
        }
    }

    /// Y on a waiting Internet host: Android's share sheet (WhatsApp, SMS...).
    pub(super) fn share_room_code(&mut self) {
        let Some(code) = self.link_inet.room.clone() else { return };
        let game = self.game.as_ref().map(|g| {
            let stem = g.rom_stem();
            stem.split(" (").next().unwrap_or(stem).trim().to_owned()
        }).unwrap_or_default();
        *LINK_SHARE_TEXT.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(crate::link::internet::share_text(&code, &game));
        UI_ACTION.lock().unwrap_or_else(|e| e.into_inner()).push_back(23);
    }

    /// The Internet heading face follows the text it should show; it is
    /// rendered here, on the GL thread, only when that text changes.
    pub(super) fn refresh_internet_heading(&mut self) {
        let Some(text) = self.link_inet.heading(self.link_phase, self.link_millis()) else { return };
        if text == self.link_inet_face_text && self.link_inet_face.is_some() { return; }
        let face = menu_face(&text);
        let tex = match self.link_inet_face {
            Some((tex, _, _)) => { self.gpu.update_face(tex, &face); tex }
            None => self.gpu.create_face(&face),
        };
        self.link_inet_face = Some((tex, face.w, face.h));
        self.link_inet_face_text = text;
    }

    pub(super) fn enter_multiplayer_menu(&mut self) {
        if self.game.is_none() { return; }
        if self.game.as_ref().is_some_and(GameSession::requires_relaunch) {
            set_message("Reinsert the cartridge to link again.".into());
            return;
        }
        if self.link_identity.is_none() {
            set_message("Multiplayer needs a valid cartridge.".into());
            return;
        }
        let game = self.game.as_ref().expect("checked above");
        let identity = self.link_identity.as_ref().expect("checked above");
        if game.core_kind() == Core::Bsnes {
            set_message("Multiplayer needs the Snes9x core.".into());
            return;
        }
        // As bsnes (Siham 2026-11-22): Gearsystem has no netplay.
        if game.core_kind() == Core::Gearsystem {
            set_message("Multiplayer needs Genesis Plus GX.".into());
            return;
        }
        // Said here, before any search: the other console would only see
        // this one leave.
        if game.needs_a_first_save_to_link() {
            set_message("Save once in your game first.".into());
            return;
        }
        if game.core_kind() != Core::Gpsp {
            // Slot original lockstep uses Cable only. mGBA is reopened in
            // dual-GBA (or dual-Game Boy) mode after the network connection
            // succeeds; Gambatte plugs its own Game Link cable in place.
            self.link_mode = LinkKind::Cable;
        } else {
            if !game.wireless_capable() {
                set_message("No Multiplayer with gpSP. Try mGBA.".into());
                return;
            }
            if !link_kind::link_carried(&identity.code, &identity.title) {
                crate::game::log_launch_timing(&format!(
                    "Multiplayer unsupported protocol: game_code={}, title={}, clean_header={}",
                    identity.code, identity.title, identity.clean_header
                ));
                set_message("gpSP can't link this game yet. Try mGBA.".into());
                return;
            }
            self.link_mode = self.link_mode_override.unwrap_or_else(||
                link_kind::preferred_mode(&identity.code, &identity.title,
                    identity.clean_header));
            if !link_kind::gpsp_runtime_mode_supported(&identity.code, self.link_mode) {
                set_message("gpSP can't link it. Use mGBA on both.".into());
                return;
            }
        }
        self.cancel_link_discovery();
        self.link_role = LinkRow::Host;
        self.link_phase = LinkMenu::Pick(self.link_role);
        self.arcade_link.reset_motion();
        self.game_accum = 0.0;
        self.buttons = 0;
        self.overlay = ShelfOverlay::Multiplayer;
    }

    /// Upstream SELECT Mode is only offered if its two values produce
    /// genuinely different gpSP serial hardware configurations. mGBA is
    /// intentionally Cable-only with this Android dual-GBA Lab backend.
    pub(super) fn link_mode_switchable(&self) -> bool {
        let Some(identity) = self.link_identity.as_ref() else { return false };
        let Some(game) = self.game.as_ref() else { return false };
        link_mode_can_switch(game.core_kind(), self.link_mode,
            &identity.code, &identity.title, identity.clean_header)
    }

    /// Original Slot/fork reload the gpSP core when SELECT changes the
    /// serial hardware. Never begin a connection with a cosmetic mode that
    /// differs from the live libretro serial implementation.
    pub(super) fn ensure_gpsp_link_serial(&mut self) -> Result<(), String> {
        let game = self.game.as_ref().ok_or("No running GBA game")?;
        if game.core_kind() != Core::Gpsp { return Ok(()); }
        let identity = self.link_identity.as_ref().ok_or("No valid GBA ROM identity")?;
        let automatic = link_kind::link_kind(&identity.code, &identity.title,
            identity.clean_header);
        let wanted = link_kind::serial_option(self.link_mode, automatic,
            &identity.code, &identity.title);
        let previous = game.loaded_serial();
        if wanted == previous { return Ok(()); }

        let (storage, library) = PATHS.lock().unwrap_or_else(|e| e.into_inner())
            .clone().ok_or("Slot storage not mounted")?;
        let (rom, stem) = (game.rom_path().to_path_buf(), game.rom_stem().to_owned());
        let core_file = library.join("libgpsp_libretro.so");
        // An atomic private state+SRAM+RTC snapshot is required BEFORE the
        // existing core is dropped. The one-shot marker makes the reloaded
        // core prefer this state over a stale RetroArch auto-save.
        self.game.as_mut().ok_or("Game disappeared before serial switch")?
            .preserve_solo_for_link()?;
        drop(self.game.take());
        let resume = |serial| GameSession::open_gpsp_serial(
            &rom, &core_file, &storage, &stem, self.settings.colour_correction,
            self.ra_service.as_ref(), serial);
        let replacement = match resume(wanted) {
            Ok(game) => game,
            Err(error) => {
                // Reopen the last known working mode if the requested one
                // fails, retaining the pre-switch state and battery data.
                match resume(previous) {
                    Ok(original) => {
                        SAMPLE_RATE.store(original.sample_rate, Ordering::Release);
                        self.game = Some(original);
                        crate::game::log_launch_timing(&format!(
                            "Cannot activate gpSP {wanted}: {error}; previous mode restored"));
                        return Err("Couldn't switch the link mode. Your game is unchanged.".into());
                    }
                    Err(recovery) => {
                        SAMPLE_RATE.store(0, Ordering::Release);
                        PLAYING.store(false, Ordering::Release);
                        self.handle(Input::Exit);
                        crate::game::log_launch_timing(&format!(
                            "gpSP Link mode failed: {error}; recovery requires cartridge relaunch ({recovery})"));
                        return Err("Couldn't switch the link mode. Reinsert the cartridge; your saves are safe.".into());
                    }
                }
            }
        };
        SAMPLE_RATE.store(replacement.sample_rate, Ordering::Release);
        AUDIO.lock().unwrap_or_else(|e| e.into_inner()).clear();
        clear_rumble();
        self.game_accum = 0.0;
        self.buttons = 0;
        self.game = Some(replacement);
        crate::game::log_launch_timing(&format!(
            "gpSP serial reload: {previous} -> {wanted} (upstream Link hardware selection)"));
        Ok(())
    }

    /// An N64 game opens again with Multiplayer's options (`netplay`) or
    /// its player's own, where it plays: its core reads them only as it
    /// opens (settings::N64_NETPLAY, as NX Redux's netplay relaunch).
    /// Nothing to do for another core, or one already so.
    pub(super) fn reopen_n64(&mut self, netplay: bool) -> Result<(), String> {
        let game = self.game.as_mut().ok_or("No game active")?;
        let core = game.core_kind();
        if !(core.n64() && core.netplay()) || game.opened_for_n64_netplay() == netplay {
            return Ok(());
        }
        let (storage, library) = PATHS.lock().unwrap_or_else(|e| e.into_inner())
            .clone().ok_or("Slot storage not mounted")?;
        let (rom, stem) = (game.rom_path().to_path_buf(), game.rom_stem().to_owned());
        let core_file = library.join(format!("lib{}_libretro.so", core.as_str()));
        // The game as it is now, kept on disk with its save: the core that
        // opens next resumes it (the one-shot solo guard), as gpSP does.
        game.preserve_solo_for_link()?;
        drop(self.game.take());
        let reopen = |netplay| GameSession::open_n64(&rom, &core_file, core, &storage, &stem,
            self.ra_service.as_ref(), netplay);
        let game = match reopen(netplay) {
            Ok(game) => game,
            Err(error) => match reopen(!netplay) {
                Ok(game) => {
                    SAMPLE_RATE.store(game.sample_rate, Ordering::Release);
                    self.game = Some(game);
                    crate::game::log_launch_timing(&format!("N64 reopen (netplay={netplay}) failed: {error}"));
                    return Err("Couldn't get the game ready for Multiplayer. Your game is unchanged.".into());
                }
                Err(recovery) => {
                    SAMPLE_RATE.store(0, Ordering::Release);
                    PLAYING.store(false, Ordering::Release);
                    self.handle(Input::Exit);
                    crate::game::log_launch_timing(&format!(
                        "N64 reopen failed: {error}; recovery requires cartridge relaunch ({recovery})"));
                    return Err("Couldn't reopen the game. Reinsert the cartridge; your saves are safe.".into());
                }
            },
        };
        SAMPLE_RATE.store(game.sample_rate, Ordering::Release);
        AUDIO.lock().unwrap_or_else(|e| e.into_inner()).clear();
        clear_rumble();
        self.game_accum = 0.0;
        self.buttons = 0;
        self.game = Some(game);
        crate::game::log_launch_timing(&format!("N64 core reopened, Multiplayer options {netplay}"));
        Ok(())
    }

    pub(super) fn request_multiplayer_network(&mut self) {
        if !matches!(self.overlay, ShelfOverlay::Multiplayer) { return; }
        if matches!(self.link_phase, LinkMenu::Working {..} | LinkMenu::Linked {..}) { return; }
        if let Err(error) = self.ensure_gpsp_link_serial().and_then(|()| self.reopen_n64(true)) {
            if self.game.is_some() {
                self.link_worked_at = self.link_millis();
                self.fail_multiplayer(&error, LinkFail::Radio);
            } else {
                set_message(error);
            }
            return;
        }
        self.cancel_link_discovery();
        let now = self.link_millis();
        self.link_worked_at = now;
        self.link_phase = LinkMenu::Working {
            role: self.link_role, step: LinkStep::Radio, since: now,
        };
        LINK_NEEDS_MULTICAST.store(true, Ordering::Release);
        UI_ACTION.lock().unwrap_or_else(|e| e.into_inner()).push_back(16);
    }

    /// A Lab session must negotiate exact backend, mode, ROM revision,
    /// compiled core and BIOS before touching the current solo timeline.
    /// The worker hashes all files; the GL/render thread only passes paths.
    pub(super) fn link_config(&self) -> Result<crate::link::multiplayer::LinkConfig, String> {
        let session = self.game.as_ref().ok_or("No running game")?;
        let identity = self.link_identity.as_ref().ok_or("No Link identity")?;
        let (storage, library) = PATHS.lock().unwrap_or_else(|e| e.into_inner())
            .clone().ok_or("Slot storage not mounted")?;
        let kind = session.core_kind();
        let backend = match kind {
            Core::Mgba => crate::link::multiplayer::Backend::MgbaSlotCable,
            Core::Gpsp => crate::link::multiplayer::Backend::GpspNetpacket,
            Core::Gambatte => crate::link::multiplayer::Backend::GambatteGameLink,
            other if other.netplay() => crate::link::multiplayer::Backend::HomeNetplay,
            other => return Err(format!("{} has no Multiplayer", other.text())),
        };
        Ok(crate::link::multiplayer::LinkConfig {
            game: identity.code.clone(),
            rom: session.rom_path().to_path_buf(),
            core_file: library.join(format!("lib{}_libretro.so", kind.as_str())),
            // A Game Boy link starts from the two consoles' exchanged states,
            // so the boot ROM never runs and cannot tell the two sides apart.
            bios_file: if self.current_cart_platform() == Platform::Gba {
                storage.join("BIOS/gba_bios.bin")
            } else { PathBuf::new() },
            backend,
            mode: self.link_mode,
            trusted_dir: storage.join("TrustedLinkDevices"),
            home_bios: match kind {
                // An arcade game's original and its board's BIOS, wherever
                // the core takes them from.
                Core::FbNeo if self.current_cart_platform() == Platform::Arcade =>
                    crate::game::arcade_files(&storage, session.rom_stem()),
                Core::FbNeo | Core::Geolith => vec![storage.join("BIOS/neogeo.zip"), storage.join("BIOS/aes.zip")],
                _ => Vec::new(),
            },
            home_options: {
                let extras = crate::settings::CoreExtras::current();
                match kind {
                    // The Neo Geo's BIOS and Region mean nothing to it.
                    Core::FbNeo if self.current_cart_platform() == Platform::Arcade => "arcade".into(),
                    Core::FbNeo => format!("neogeo bios={} region={}",
                        extras.neogeo_bios, extras.neogeo_region),
                    // Geolith: another core, never the same as FinalBurn Neo's.
                    Core::Geolith => format!("geolith bios={} region={}",
                        extras.neogeo_bios, extras.neogeo_region),
                    Core::BeetlePceFast | Core::BeetlePce => format!("pce six={}", extras.pce_six_buttons),
                    // An MSU-1 hack finds the chip only with its soundtrack.
                    Core::Snes9x if slot_retro::has_companions() => "snes msu-1".into(),
                    _ => String::new(),
                }
            },
        })
    }

    pub(super) fn fail_multiplayer(&mut self, reason: &str, failure: LinkFail) {
        self.cancel_link_discovery();
        // No link has been established: never display a false connected icon.
        self.hud.set_link(LinkBadge::Off);
        self.link_phase = LinkMenu::Failed {
            role: self.link_role, fail: failure,
            worked: self.link_worked_at, since: self.link_millis(),
        };
        set_message(reason.into());
    }

    pub(super) fn begin_link_session(&mut self, role: LinkRole,
                          wire: crate::link::net::TcpLink,
                          peer_rom: Option<PathBuf>,
                          peer_bios: crate::link::net::PeerBios) -> Result<(), String> {
        let game = self.game.as_ref().ok_or("No game active")?;
        if game.core_kind().netplay() {
            let (platform, core) = (self.current_cart_platform(), game.core_kind());
            let mut own = crate::settings::CoreExtras::of(&self.game_settings());
            own.n64_netplay = game.opened_for_n64_netplay();
            own.speed = game.speed();
            let (shared, own) = (own.for_netplay().options(platform, core), own.options(platform, core));
            self.game.as_mut().ok_or("No game active")?
                .begin_home_netplay(role, Box::new(wire), shared, own)?;
            self.reset_time_controls();
            return Ok(());
        }
        if game.core_kind() == Core::Gambatte {
            // Join dials the Host's Game Link server; the Host listens.
            let host = match role {
                LinkRole::Host => Ipv4Addr::UNSPECIFIED,
                LinkRole::Join => wire.peer_ipv4()
                    .ok_or("Couldn't read the other console's address")?,
            };
            self.game.as_mut().ok_or("No game active")?
                .begin_game_link(role, host, Box::new(wire))?;
            self.reset_time_controls();
            return Ok(());
        }
        if game.core_kind() == Core::Gpsp {
            if game.linked() || game.is_link_sandbox() {
                return Err("gpSP Link requires a fresh private session".into());
            }
            let (storage, library) = PATHS.lock().unwrap_or_else(|e| e.into_inner())
                .clone().ok_or("Slot storage is not mounted")?;
            let (rom, stem, serial) = (game.rom_path().to_path_buf(),
                game.rom_stem().to_owned(), game.loaded_serial());
            let core_file = library.join("libgpsp_libretro.so");
            // Close solo only AFTER its exact state/SRAM/RTC are durable.
            // A live gpSP core keeps the solo libretro GET_SAVE_DIRECTORY;
            // redirecting Slot's own save paths is insufficient isolation.
            let solo_snapshot = self.game.as_mut().ok_or("No game active")?
                .preserve_solo_for_link()?;
            drop(self.game.take());
            let mut private = match GameSession::open_gpsp_linked(
                &rom, &core_file, &storage, &stem,
                self.settings.colour_correction, role, &solo_snapshot, serial) {
                Ok(game) => game,
                Err(error) => {
                    let recovery = self.restore_gpsp_solo_after_link_failure(
                        &rom, &core_file, &storage, &stem, serial, &solo_snapshot);
                    return Err(link_boot_failure("Cannot initialize private gpSP Link",
                        &error, recovery));
                }
            };
            if let Err(error) = private.begin_multiplayer(role, self.link_mode, Box::new(wire)) {
                drop(private);
                let recovery = self.restore_gpsp_solo_after_link_failure(
                    &rom, &core_file, &storage, &stem, serial, &solo_snapshot);
                return Err(link_boot_failure("Cannot begin private gpSP Link",
                    &error, recovery));
            }
            SAMPLE_RATE.store(private.sample_rate, Ordering::Release);
            AUDIO.lock().unwrap_or_else(|e| e.into_inner()).clear();
            clear_rumble();
            self.game_accum = 0.0;
            self.buttons = 0;
            self.game = Some(private);
            return Ok(());
        }
        if self.link_mode != LinkKind::Cable || game.linked() || game.is_link_sandbox() {
            return Err("mGBA Link requires a fresh Cable session".into());
        }
        let (storage, library) = PATHS.lock().unwrap_or_else(|e| e.into_inner())
            .clone().ok_or("Slot storage is not mounted".to_owned())?;
        let rom = game.rom_path().to_path_buf();
        let stem = game.rom_stem().to_owned();
        let core_file = library.join("libmgba_libretro.so");
        let platform = self.current_cart_platform();
        let (palette, colour) = self.solo_core_look(platform);
        // Save the current solo state/ram/RTC atomically BEFORE replacing
        // the core. Failure stops link without losing the solo instance.
        let solo_snapshot = self.game.as_mut()
            .ok_or("No game active".to_owned())?
            .preserve_solo_for_link()?;
        // The exact private solo snapshot is passed in-memory; the linked
        // engine loads it as both GBA halves before Host/Join state exchange.
        // The existing solo core remains alive until its checkpoint is durable.
        drop(self.game.take());
        let mut linked = match GameSession::open_mgba_linked(&rom, &core_file,
            &storage, platform, &stem, palette.as_deref(), colour, role,
            &solo_snapshot, peer_rom.as_deref(), &peer_bios) {
            Ok(session) => session,
            Err(error) => {
                let recovery = self.restore_solo_after_link_failure(
                    &rom, &core_file, &storage, &stem, &solo_snapshot);
                return Err(link_boot_failure("Cannot initialize mGBA Link",
                    &error, recovery));
            }
        };
        if let Err(error) = linked.begin_multiplayer(role, LinkKind::Cable, Box::new(wire)) {
            drop(linked);
            let recovery = self.restore_solo_after_link_failure(
                &rom, &core_file, &storage, &stem, &solo_snapshot);
            return Err(link_boot_failure("Cannot begin mGBA Link",
                &error, recovery));
        }
        SAMPLE_RATE.store(linked.sample_rate, Ordering::Release);
        AUDIO.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.game_accum = 0.0;
        self.buttons = 0;
        self.game = Some(linked);
        Ok(())
    }

    /// An explicit unplug is a core transition, not a cartridge ejection.
    /// Capture the live LOCAL player's GBA, destroy its private Link core,
    /// verify a fresh non-Link emulator before modifying any solo save,
    /// and promote an immutable, conflict-checked battery/state generation.
    pub(super) fn return_link_to_solo(&mut self) -> Result<(), String> {
        let linked = self.game.as_mut().ok_or("No Link game to unplug")?;
        let which = linked.core_kind();
        if which == Core::Gambatte || linked.home_netplay() {
            // Game Link never left the solo game: just pull the cable.
            // Home netplay: Host keeps playing, Join gets its own game back.
            linked.end_multiplayer();
            if linked.requires_relaunch() {
                // Join's own game could not be put back: the session stays
                // stopped and unsaved until the cartridge is reinserted.
                return Err("Join’s solo state could not be restored. Eject and reinsert the cartridge.".into());
            }
            self.game_accum = 0.0;
            self.buttons = 0;
            // The N64 goes on with its player's own options.
            return self.reopen_n64(false);
        }
        let serial = linked.loaded_serial();
        let rom = linked.rom_path().to_path_buf();
        let stem = linked.rom_stem().to_owned();
        let rejoin = linked.prepare_solo_rejoin()?;
        let (storage, library) = PATHS.lock().unwrap_or_else(|e| e.into_inner())
            .clone().ok_or("Slot storage not configured")?;
        // libretro cores cannot safely have two independent active instances
        // in this single process. Store the complete private snapshot before
        // dropping the Link instance, never write to solo until verified.
        linked.end_multiplayer();
        drop(self.game.take());
        let dylib = library.join(format!("lib{}_libretro.so", which.as_str()));
        let platform = self.current_cart_platform();
        let (palette, colour) = self.solo_core_look(platform);
        let mut solo = match which {
            Core::Mgba => GameSession::open(&rom, &dylib, &storage,
                which, platform, false, &stem, palette.as_deref(),
                colour, self.ra_service.as_ref()),
            Core::Gpsp => GameSession::open_gpsp_solo_unresumed(
                &rom, &dylib, &storage, &stem,
                self.settings.colour_correction, self.ra_service.as_ref(), serial),
            other => Err(format!("{} never links", other.text())),
        }?;
        solo.restore_local_after_link(&rejoin)?;
        let backup = solo.commit_rejoined_solo(&rejoin)?;
        crate::game::log_launch_timing(&format!(
            "Link -> SOLO validated for {} in {}, immutable backup={}",
            which.text(), stem, backup.display()));
        SAMPLE_RATE.store(solo.sample_rate, Ordering::Release);
        AUDIO.lock().unwrap_or_else(|e| e.into_inner()).clear();
        clear_rumble();
        self.game_accum = 0.0;
        self.buttons = 0;
        self.reset_time_controls();
        self.game = Some(solo);
        // Kotlin may now export current SOLO SRAM and the newly regenerated
        // compatible RetroArch auto-state. It must not export private Link
        // session files, nor mix FireRed with LeafGreen.
        if let Some(uri) = self.requested_uri.as_deref() {
            let event = serde_json::json!({
                "uri": uri, "core": which.as_str(),
            }).to_string();
            SAVE_SYNC.lock().unwrap_or_else(|e| e.into_inner()).push_back(event);
        }
        Ok(())
    }

    /// Game Boy palette and core colour correction for an mGBA core opened
    /// around Link, as the cartridge was launched. GBA keeps its own rule.
    pub(super) fn solo_core_look(&self, platform: Platform) -> (Option<String>, bool) {
        if platform == Platform::Gba {
            return (None, self.settings.colour_correction);
        }
        let settings = self.game_settings();
        (settings.gb_palettes.then(|| settings.palette_name().to_owned()),
         settings.look_shader(platform).core_colour(settings.colour_for(platform)))
    }

    pub(super) fn restore_gpsp_solo_after_link_failure(&mut self, rom: &Path,
                                             core_file: &Path, storage: &Path,
                                             stem: &str, serial: &'static str,
                                             snapshot: &[u8]) -> Result<(), String> {
        // A successful core open is NOT evidence of a successful state
        // resume: libretro can reject the saved state and start at the title.
        // Re-apply the in-memory checkpoint and fail closed if it is rejected.
        let result = (|| {
            let mut game = GameSession::open_gpsp_serial(rom, core_file, storage, stem,
                self.settings.colour_correction, self.ra_service.as_ref(), serial)?;
            game.restore_checkpoint_after_link_failure(snapshot)?;
            SAMPLE_RATE.store(game.sample_rate, Ordering::Release);
            self.game = Some(game);
            Ok(())
        })();
        if result.is_err() {
            SAMPLE_RATE.store(0, Ordering::Release);
            PLAYING.store(false, Ordering::Release);
        }
        result
    }

    pub(super) fn restore_solo_after_link_failure(&mut self, rom: &Path,
                                       core_file: &Path, storage: &Path,
                                       stem: &str, snapshot: &[u8]) -> Result<(), String> {
        let platform = self.current_cart_platform();
        let (palette, colour) = self.solo_core_look(platform);
        let result = (|| {
            let mut game = GameSession::open(rom, core_file, storage,
                Core::Mgba, platform, true, stem, palette.as_deref(),
                colour, self.ra_service.as_ref())?;
            game.restore_checkpoint_after_link_failure(snapshot)?;
            SAMPLE_RATE.store(game.sample_rate, Ordering::Release);
            self.game = Some(game);
            Ok(())
        })();
        if result.is_err() {
            SAMPLE_RATE.store(0, Ordering::Release);
            PLAYING.store(false, Ordering::Release);
        }
        result
    }

    pub(super) fn poll_multiplayer(&mut self) {
        if !matches!(self.overlay, ShelfOverlay::Multiplayer) { return; }
        self.prepare_link_art();
        self.refresh_internet_heading();
        let internet = self.link_inet.session;
        let event = self.link_starter.as_mut().and_then(LinkStarter::poll);
        if let Some(event) = event {
            match event {
                LinkProgress::RoomCode(code) => {
                    // The heading shows the code; Y Share is in the legend.
                    self.link_inet.room = Some(code);
                    self.refresh_internet_heading();
                }
                LinkProgress::Looking => {
                    self.link_phase = LinkMenu::Working {
                        role: self.link_role, step: LinkStep::Waiting,
                        since: self.link_worked_at,
                    };
                }
                LinkProgress::PeerRomConsent(label) => {
                    *LINK_PEER_LABEL.lock().unwrap_or_else(|e| e.into_inner()) = Some(label);
                    // Kotlin displays a Slot-styled choice and returns the
                    // decision asynchronously; GL stays nonblocking.
                    UI_ACTION.lock().unwrap_or_else(|e| e.into_inner()).push_back(18);
                }
                LinkProgress::Ready(wire, peer_rom, peer_bios) => {
                    self.cancel_link_discovery();
                    crate::link::play::set_internet_profile(internet);
                    let role = if self.link_role == LinkRow::Host {
                        LinkRole::Host
                    } else { LinkRole::Join };
                    let joined = self.begin_link_session(role, wire, peer_rom, peer_bios);
                    match joined {
                        Ok(()) => {
                            // Host purple / Join grey, permanently shown in
                            // the exact upstream top-right in-game HUD.
                            self.hud.set_link(link_badge_for(self.link_role, false));
                            self.link_phase = LinkMenu::Linked {
                                role: self.link_role,
                                worked: self.link_worked_at,
                                since: self.link_millis(), opened: false,
                            };
                        }
                        Err(reason) => self.fail_multiplayer(&reason, LinkFail::PeerVanished),
                    }
                }
                LinkProgress::Failed(reason) => {
                    let fail = match reason {
                        crate::link::multiplayer::Failure::NoNetwork => LinkFail::Radio,
                        crate::link::multiplayer::Failure::NobodyCame => LinkFail::NobodyCame,
                        crate::link::multiplayer::Failure::IncompatiblePeer => LinkFail::PeerVanished,
                        crate::link::multiplayer::Failure::Cancelled => LinkFail::Cancelled,
                        crate::link::multiplayer::Failure::PeerVanished => LinkFail::PeerVanished,
                        crate::link::multiplayer::Failure::WrongCode => LinkFail::WrongCode,
                        crate::link::multiplayer::Failure::NoRelay => LinkFail::Radio,
                        crate::link::multiplayer::Failure::OtherFile => LinkFail::NobodyCame,
                        crate::link::multiplayer::Failure::Refused(_) => LinkFail::NobodyCame,
                    };
                    if let crate::link::multiplayer::Failure::Refused(difference) = reason {
                        self.fail_multiplayer(&refusal_words(difference), fail);
                        return;
                    }
                    let details = if reason == crate::link::multiplayer::Failure::OtherFile {
                        "A host is waiting with another file of a game. Use the very same file on both consoles."
                    } else if reason == crate::link::multiplayer::Failure::IncompatiblePeer {
                        "The other console refused. Use the same game, core and slot. version."
                    } else if internet {
                        match reason {
                            crate::link::multiplayer::Failure::WrongCode => "No room has this code. Check it with your friend.",
                            crate::link::multiplayer::Failure::NoRelay => "Couldn't reach the slot. WAN server. Check your connection.",
                            crate::link::multiplayer::Failure::NobodyCame => "Nobody joined in time. Open a new room and share the code again.",
                            crate::link::multiplayer::Failure::Cancelled => "Connection cancelled.",
                            _ => "Connection lost with the other console.",
                        }
                    } else {
                        match reason {
                            crate::link::multiplayer::Failure::NobodyCame => "No host found. Make sure it's waiting on the same Wi-Fi.",
                            crate::link::multiplayer::Failure::NoNetwork => "Connect to Wi-Fi to play Multiplayer.",
                            crate::link::multiplayer::Failure::Cancelled => "Connection cancelled.",
                            _ => "Connection lost with the other console.",
                        }
                    };
                    self.fail_multiplayer(details, fail);
                }
            }
        }
        if link_arcade::uses(self.current_cart_platform()) {
            let now = self.link_millis();
            self.arcade_link.advance(self.link_phase, now);
        }
        if link_menu_auto_closes(self.link_phase, self.link_millis()) {
            self.overlay = ShelfOverlay::None;
            self.game_accum = 0.0;
            self.buttons = 0;
        }
        if link_unplug_complete(self.link_phase, self.link_millis()) {
            // A successfully rebuilt solo cartridge resumes *in place*.
            // A failed conversion remains in the fail-closed Eject menu.
            // A cancelled search or a failure returns to the Host/Join
            // picker (same role, same Local/Internet tab) to try again;
            // only B on the picker leaves Multiplayer.
            let relaunch = self.game.as_ref().is_some_and(GameSession::requires_relaunch);
            let seated = matches!(self.link_phase, LinkMenu::Unplug { from: ReleaseFrom::Seated, .. });
            if let Some(toast) = self.link_end_toast.take().filter(|_| seated && !relaunch) {
                self.hud.toast(toast, self.link_millis());
            }
            self.overlay = if relaunch { ShelfOverlay::GameMenu { row: 0 } }
                else if seated { ShelfOverlay::None }
                else {
                    self.link_phase = LinkMenu::Pick(self.link_role);
                    self.game_accum = 0.0;
                    self.buttons = 0;
                    ShelfOverlay::Multiplayer
                };
        }
    }

    pub(super) fn show_unplug(&mut self, from: ReleaseFrom) {
        self.link_phase = LinkMenu::Unplug { role: self.link_role, since: self.link_millis(), from };
        self.link_end_toast = None;
        self.overlay = ShelfOverlay::Multiplayer;
        self.game_accum = 0.0;
        self.buttons = 0;
    }

    /// The link is over and the game goes on solo: the cable comes out, then
    /// the game says why, if the player needs it.
    pub(super) fn unplug_ended_link(&mut self, end: LinkEnd, played_hosts_game: bool) {
        self.hud.set_link(LinkBadge::Off);
        self.show_unplug(ReleaseFrom::Seated);
        self.link_end_toast = link_end_toast(end, played_hosts_game);
    }

    pub(super) fn dismiss_link(&mut self) {
        self.cancel_link_discovery();
        // Nobody played: an N64 opened for Multiplayer goes back to its
        // player's own options.
        if !self.game.as_ref().is_some_and(|game| game.linked() || game.home_netplay()) {
            if let Err(error) = self.reopen_n64(false) { set_message(error); }
        }
        match self.link_phase {
            LinkMenu::Working { since, .. } => self.show_unplug(ReleaseFrom::Search { worked: since }),
            LinkMenu::Failed { worked, since, .. } => self.show_unplug(ReleaseFrom::Failure { worked, failed: since }),
            LinkMenu::Unplug { .. } => {}
            _ => self.overlay = self.link_entry.back(
                self.game.as_ref().is_some_and(GameSession::linked),
                self.game.as_ref().is_some_and(GameSession::requires_relaunch)),
        }
    }

    pub(super) fn link_recovery_failed(&mut self, message: &str, reason: &str) {
        if let Some(game) = self.game.as_mut() {
            game.end_multiplayer();
            self.hud.set_link(link_badge_for(self.link_role, true));
            self.link_entry = LinkEntry::Stopped;
            self.link_phase = LinkMenu::Failed { role: self.link_role, fail: LinkFail::PeerVanished,
                worked: self.link_worked_at, since: self.link_millis() };
            self.overlay = ShelfOverlay::Multiplayer;
        } else { self.handle(Input::Exit); }
        set_error_message(message, &reason);
    }

    pub(super) fn peer_link_stopped(&mut self, fault: crate::link::play::LinkError) {
        use crate::link::play::LinkError::{BiosMismatch, Disconnected, PeerEnded};
        self.ff_held = false;
        self.ff_latched = false;
        self.rewind_held = false;
        self.hud.set_ff(FfState::Off);
        AUDIO_SPEED_PERMILLE.store(1000, Ordering::Release);
        let (home, hosts_game) = self.game.as_ref()
            .map_or((false, false), |game| (game.home_netplay(), game.plays_hosts_game()));
        // A home console never needs its cartridge back in to go on solo, so
        // a link that timed out or fell out of step ends as a cut one does.
        if matches!(fault, PeerEnded | Disconnected) || (home && fault != BiosMismatch) {
            crate::game::log_launch_timing(&format!("Multiplayer ended: {fault:?}"));
            let end = if fault == PeerEnded { LinkEnd::PeerLeft } else { LinkEnd::Lost };
            match self.return_link_to_solo() {
                Ok(()) => self.unplug_ended_link(end, hosts_game),
                Err(reason) => self.link_recovery_failed("Connection lost with the other console.", &reason),
            }
        } else {
            let now = self.link_millis();
            self.hud.toast(link_fault_toast(fault), now);
            self.link_recovery_failed("Multiplayer paused. Check the connection and try again.", &format!("{fault:?}"));
        }
    }

    /// Whether the running game's system has Multiplayer at all.
    pub(super) fn multiplayer_offered(&self) -> bool {
        multiplayer_offered(self.current_cart_platform()) && !self.pokedaisy_running()
            && self.game.as_ref().map_or(true, |game| core_has_multiplayer(game.core_kind()))
    }

    /// Resolve the inserted cart, including mixed shelves and regional NES moulds.
    /// Reuse texture IDs so switching themes or cartridges cannot grow the GL cache.
    pub(super) fn prepare_link_art(&mut self) {
        let shelf = &self.shelves[self.active];
        let Some(cart) = shelf.carts.get(shelf.index) else { return };
        if link_arcade::uses(cart.platform) {
            self.arcade_link.prepare(&mut self.gpu, self.settings.appearance.bar_theme());
            return;
        }
        let key = Hardware::new(slot_ui::bitmaps::console_slot_family(cart),
            self.settings.appearance.bar_theme(), self.link_mode == LinkKind::Wireless);
        let previous = self.link_art.as_ref();
        if previous.is_some_and(|art| art.key == key) { return; }
        let faces = link_hardware::hardware_art(key);
        let mut upload = |face: slot_ui::CartFace, old: Option<Sprite>| {
            let tex = if let Some(sprite) = old {
                self.gpu.update_face(sprite.tex, &face);
                sprite.tex
            } else { self.gpu.create_face(&face) };
            Sprite { tex, w: face.w, h: face.h }
        };
        // Retain the four small release-button slots when switching away from RFU.
        let old_buttons = previous.and_then(|s| s.buttons);
        let buttons = faces.buttons.map(|pair| {
            let [host, join] = pair;
            [(0, host), (1, join)].map(|(i, [left, right])| {
                [upload(left, old_buttons.map(|b| b[i][0])),
                 upload(right, old_buttons.map(|b| b[i][1]))]
            })
        }).or(old_buttons);
        let [host,join] = faces.grips;
        self.link_art = Some(LinkSprites {
            key, buttons,
            grips: [upload(host, previous.map(|s|s.grips[0])),
                    upload(join, previous.map(|s|s.grips[1]))],
            wall: upload(faces.wall, previous.map(|s|s.wall)),
            front: upload(faces.front, previous.map(|s|s.front)),
            socket: upload(faces.socket, previous.map(|s|s.socket)),
            rim: upload(faces.rim, previous.map(|s|s.rim)),
            contact: upload(faces.contact, previous.map(|s|s.contact)),
            nose: upload(faces.nose, previous.map(|s|s.nose)),
        });
    }

    pub(super) fn draw_multiplayer(&self, out: &mut Vec<Draw>) {
        self.draw_link_panel(out, link_arcade::uses(self.current_cart_platform()));
    }

    pub(super) fn draw_link_panel(&self, out: &mut Vec<Draw>, arcade: bool) {
        out.push(Draw::Rect {
            x: 0.0, y: 0.0, w: out_w() as f32, h: OUT_H as f32,
            // Its cables and plugs are drawn for a dark ground, in every theme.
            colour: menu_style::dark_ground(),
        });
        let ink = if arcade {
            let arrows = self.link_inet.entry.is_none() && matches!(self.link_phase, LinkMenu::Pick(_));
            self.arcade_link.draw(out, &self.link_marks, arrows);
            usize::from(self.settings.appearance.bar_theme() == 2)
        } else {
            let Some(art) = &self.link_art else { return };
            link_screen::draw_link_art_with(self.link_phase, self.link_millis(), art, &self.link_marks,
                self.link_inet.entry.is_none(), out);
            usize::from(art.key.dark_ink())
        };
        // While the Internet tab has its own heading, never fall back to the
        // Local text: if its face is not rendered yet, draw no heading.
        let wanted = self.link_inet.heading(self.link_phase, self.link_millis());
        let internet_heading = wanted.as_ref()
            .filter(|text| **text == self.link_inet_face_text)
            .and(self.link_inet_face);
        let text = if wanted.is_some() { internet_heading } else { match self.link_phase {
            LinkMenu::Pick(role) => Some(self.link_role_faces[role.index()]),
            LinkMenu::Working { step, .. } => Some(self.link_step_faces[step.index()]),
            LinkMenu::Linked { opened: false, .. } if arcade && self.arcade_link.confirming() =>
                Some(self.link_step_faces[LinkStep::Waiting.index()]),
            LinkMenu::Linked { .. } => Some(self.link_connected_face),
            LinkMenu::Failed { fail, .. } => fail.shown()
                .and_then(|i| self.link_fail_faces.get(i).copied()),
            LinkMenu::Unplug { .. } => None,
        } };
        if let Some((tex, w, h)) = text {
            out.push(Draw::Tex {
                x: link_heading_x(w),
                y: LINK_TEXT_Y, w: w as f32, h: h as f32,
                tex, alpha: 1.0,
            });
        }
        // LAN / WAN: the slide switch top right, level with the heading,
        // unless a long heading reaches it on a narrow screen.
        let switch_x = out_w() as f32 - 16.0 - slot_ui::NET_SWITCH_W as f32;
        if text.is_none_or(|(_, w, _)| link_heading_x(w) + w as f32 + 8.0 <= switch_x) {
            let [track, knob, house, globe] = self.net_switch_faces;
            let heading_h = self.link_role_faces[0].2 as f32;
            let y = (LINK_TEXT_Y + (heading_h - slot_ui::NET_SWITCH_H as f32) / 2.0).round();
            let t = slot_ui::ease(self.net_switch_t.clamp(0.0, 1.0));
            let [lan, wan] = slot_ui::NET_KNOB_X;
            let kx = (switch_x + lan + (wan - lan) * t).round();
            let ky = y + slot_ui::NET_KNOB_Y;
            let face = |(tex, w, h): (slot_gfx::TexId, u32, u32), x: f32, y: f32, alpha: f32|
                Draw::Tex { x, y, w: w as f32, h: h as f32, tex, alpha };
            out.push(face(track, switch_x, y, 1.0));
            out.push(face(knob, kx, ky, 1.0));
            let (ix, iy) = (kx + slot_ui::NET_ICON_X, ky + slot_ui::NET_ICON_Y);
            if t < 1.0 { out.push(face(house, ix, iy, 1.0 - t)); }
            if t > 0.0 { out.push(face(globe, ix, iy, t)); }
        }
        let stock: &[(slot_gfx::TexId, u32)] =
            match link_legend_profile(self.link_phase, self.link_mode_switchable()) {
                LinkLegendProfile::PickerWithMode => &self.link_switch_hints[ink],
                LinkLegendProfile::Picker => &self.link_hints[ink],
                LinkLegendProfile::Searching => &self.link_hints[ink][..1],
                LinkLegendProfile::ConnectedMenu => &self.link_connected_hints[ink],
                LinkLegendProfile::Failed => &self.link_failed_hints[ink],
                LinkLegendProfile::None => &[],
            };
        let inet = &self.link_inet_hints[ink];
        let mut hints: Vec<(slot_gfx::TexId, u32)> = stock.to_vec();
        if self.link_inet.entry.is_some() {
            // B Back | UP Digit | arrows Move | A Join
            hints = vec![self.link_connected_hints[ink][0], inet[3], inet[4], inet[5]];
        } else if matches!(self.link_phase, LinkMenu::Pick(_)) {
            // Right after B Cancel: the tab the shoulder button switches to.
            let tab = if self.link_inet.internet { inet[1] } else { inet[0] };
            hints.insert(1.min(hints.len()), tab);
        } else if self.link_inet.can_share(self.link_phase) {
            hints.push(inet[2]);
        }
        // Too wide for the screen (GBA's five keycaps on a 4:3 or narrower
        // screen): closer together, then the arrows without "Swap".
        let margin = if arcade { 48.0 } else { 12.0 };
        let mut gap = link_legend_gap(&hints, margin);
        if gap.is_none() {
            let swap = self.link_switch_hints[ink][2].0;
            for hint in hints.iter_mut().filter(|hint| hint.0 == swap) {
                *hint = self.link_swap_icon[ink];
            }
            gap = link_legend_gap(&hints, margin);
        }
        let gap = gap.unwrap_or(LINK_LEGEND_MIN_GAP);
        let hints = hints.as_slice();
        let seen = |w: u32| w.saturating_sub(HINT_EDGE) as f32;
        let mut x = link_legend_start(hints, gap);
        for &(tex, w) in hints {
            out.push(Draw::Tex {
                x, y: LINK_LEGEND_Y,
                w: w as f32, h: HINT_H as f32,
                tex, alpha: self.menu_feedback_alpha(),
            });
            x += (seen(w) + gap).round();
        }
    }
}
