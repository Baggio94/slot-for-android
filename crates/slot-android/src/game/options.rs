//! A game's options while it runs: cheats, controls and ports, palettes,
//! core options, PokeDaisy's view, blending, sun, motion and rumble.
use super::*;

impl GameSession {
    /// The cheats turned on for this game.
    pub fn cheats(&self) -> &[crate::cheats::Cheat] { &self.cheats }

    /// The cheats the core offers as its own options (FinalBurn Neo: the
    /// set's .ini), one per value that is not off.
    pub fn option_cheats(&self) -> Option<crate::cheats::Source> {
        let cheats: Vec<crate::cheats::Cheat> = self.core.option_cheats().into_iter()
            .flat_map(|(key, name, values)| {
                let several = values.len() > 2;
                values.into_iter().skip(1).map(move |value| crate::cheats::Cheat {
                    desc: if several { format!("{name}: {}", crate::cheats::option_value_label(&value)) }
                        else { name.clone() },
                    code: format!("{}{key}={value}", slot_retro::OPTION_CHEAT),
                })
            })
            .collect();
        (!cheats.is_empty()).then(|| crate::cheats::Source { label: "FinalBurn Neo".into(), cheats })
    }

    /// Cheats belong to a solo game (Multiplayer boots a private one).
    pub fn takes_cheats(&self) -> bool { self.cheat_file.is_some() }

    /// Turn on these cheats (and off every other), kept for the next start.
    pub fn set_cheats(&mut self, cheats: Vec<crate::cheats::Cheat>) -> Result<(), String> {
        let path = self.cheat_file.clone().ok_or("No cheats during Multiplayer")?;
        // New codes are tried: the set before them is kept aside until the
        // game has run with them (cheats::trial_path).
        let new_code = cheats.iter().any(|cheat| !self.cheats.iter().any(|on| on.code == cheat.code));
        crate::cheats::end_trial(true);
        if new_code { crate::cheats::begin_trial(&path, &self.cheats); }
        crate::cheats::write_saved(&path, &cheats).map_err(|e| e.to_string())?;
        self.cheats = cheats;
        self.apply_cheats();
        Ok(())
    }

    /// Whether the core has codes to be handed: cheats or built-in ones.
    pub(super) fn has_codes(&self) -> bool {
        !self.cheats.is_empty() || !self.built_in_codes.is_empty()
    }

    /// Hand the cheats to the core (and Run-Ahead's copy): none while
    /// another console plays along, or the two would drift apart.
    pub(super) fn apply_cheats(&mut self) {
        let codes: Vec<String> = if self.cheat_file.is_none() || self.in_multiplayer() {
            Vec::new()
        } else {
            self.cheats.iter().map(|cheat| cheat.code.clone())
                .chain(self.built_in_codes.iter().cloned()).collect()
        };
        self.core.set_cheats(&codes);
        if let Some(copy) = self.runahead_secondary.as_mut() { copy.set_cheats(&codes); }
        self.runahead_video.clear();
        self.preempt.clear();
    }

    /// The second local player's buttons for the next frames. Ignored by
    /// Game Boy games and during Multiplayer, where port 2 is the other
    /// console's.
    pub fn set_port2(&mut self, buttons: u16) {
        self.port2 = if self.second_player { buttons } else { 0 };
    }

    /// Both ports' Controls, resolved by the runtime for this game.
    pub fn set_layouts(&mut self, layouts: [crate::controls::Resolved; 2]) {
        self.layouts = layouts.map(Some);
    }

    pub fn has_layouts(&self) -> bool { self.layouts[0].is_some() }

    /// What L1/R1 do on Port 1 where the console has no such buttons.
    pub fn shoulder_role(&self) -> Option<crate::controls::ShoulderRole> {
        self.layouts[0].as_ref().and_then(|layout| layout.shoulders)
    }

    /// Port 1's C / Z role, where C and Z are spare (as L1 / R1's).
    pub fn cz_role(&self) -> Option<crate::controls::ShoulderRole> {
        self.layouts[0].as_ref().and_then(|layout| layout.cz)
    }

    /// slot.'s buttons on `port` as the core reads them on `frame`.
    pub(super) fn pad(&self, port: usize, buttons: ButtonMask, turbo: bool, frame: u32) -> ButtonMask {
        // PokeDaisy's own keys reach it as they are: X its companion, Y and
        // L3 its quick menu (no turbo or second A / B on X and Y), L1 / R1
        // its companion's tabs, on the Game Boy too (whose game ignores them).
        if self.core_kind == Core::PokeDaisy && port == 0 {
            let own = buttons.0 & (ButtonMask::X | ButtonMask::Y | ButtonMask::L3
                | ButtonMask::L | ButtonMask::R);
            let rest = self.pad_mapped(port, ButtonMask(buttons.0 & !own), turbo, frame);
            return ButtonMask(rest.0 | own);
        }
        self.pad_mapped(port, buttons, turbo, frame)
    }

    pub(super) fn pad_mapped(&self, port: usize, buttons: ButtonMask, turbo: bool, frame: u32) -> ButtonMask {
        match &self.layouts[port] {
            Some(layout) => ButtonMask(layout.apply(buttons.0, frame)),
            // Without Controls the core gets slot.'s buttons as they are,
            // but never C or Z: their bits are L2 and R2 to a core.
            None => pad_buttons(self.full_pad,
                ButtonMask(buttons.0 & !(crate::controls::bit::C | crate::controls::bit::Z)),
                turbo, frame),
        }
    }

    /// Port 2 as the core gets it on `frame`: turbo and X/Y like port 1.
    pub(super) fn port2_at(&self, turbo: bool, frame: u32) -> ButtonMask {
        if !self.second_player || self.in_multiplayer() || self.port2 == 0 {
            return ButtonMask::default();
        }
        self.pad(1, ButtonMask(self.port2), turbo, frame)
    }

    /// The N64's second player (3.6.0): their C buttons and stick as port
    /// 1's (game/n64.rs), from their own controller's buttons and sticks.
    pub(super) fn n64_port2(&mut self, turbo: bool) -> ButtonMask {
        if !self.second_player || self.in_multiplayer() {
            self.core.set_analog(1, [0; 4]);
            return ButtonMask::default();
        }
        let (buttons, c) = super::n64::c_buttons(self.port2);
        let mapped = self.pad(1, ButtonMask(buttons), turbo, self.frame_count);
        let (core, axes) = super::n64::sticks_with(mapped.0, c, super::n64::port_sticks(1), &mut self.n64_dpads[1]);
        self.core.set_analog(1, axes);
        ButtonMask(core)
    }

    /// The N64's third and fourth players (3.6.0), as its second: Port 2's
    /// Controls, their own sticks. None during Multiplayer.
    pub(super) fn n64_ports34(&mut self, turbo: bool) {
        let local = self.second_player && !self.in_multiplayer();
        let mut masks = [ButtonMask::default(); 2];
        for (player, mask) in masks.iter_mut().enumerate() {
            let held = if local { self.ports34[player] } else { 0 };
            let (buttons, c) = super::n64::c_buttons(held);
            let mapped = self.pad(1, ButtonMask(buttons), turbo, self.frame_count);
            let sticks = if local { super::n64::port_sticks(2 + player) } else { [0; 4] };
            let (core, axes) = super::n64::sticks_with(mapped.0, c, sticks, &mut self.n64_dpads[2 + player]);
            self.core.set_analog(2 + player, axes);
            *mask = ButtonMask(core);
        }
        self.core.set_ports34(masks);
    }

    /// The N64's third and fourth local players' buttons for the next
    /// frames (runtime/more_players.rs).
    pub fn set_ports34(&mut self, buttons: [u16; 2]) {
        self.ports34 = if self.second_player && self.core_kind.n64() { buttons } else { [0; 2] };
    }

    /// Both ports, as Preemptive Frames compares them.
    pub(super) fn both_ports(&self, buttons: u16) -> u32 {
        let port2 = if self.second_player && !self.in_multiplayer() { self.port2 } else { 0 };
        u32::from(buttons) | u32::from(port2) << 16
    }

    pub fn can_change_gb_palette(&self) -> bool {
        self.palette_live
    }

    pub fn set_gb_palette(&mut self, name: &str) {
        if self.palette_live && self.core_kind == Core::Gambatte {
            self.set_gb_palette_mode(true, name);
        } else if self.palette_live {
            self.set_core_option("mgba_gb_colors_preset", "0");
            self.set_core_option("mgba_gb_colors", name);
        }
    }

    /// The 3.0 systems' own options changed in game: the core takes them
    /// at its next frame, without restarting.
    pub fn apply_core_extras(&mut self, mut extras: crate::settings::CoreExtras, platform: Platform) {
        // An N64 opened for Multiplayer keeps the options both consoles share.
        extras.n64_netplay = self.n64_netplay;
        extras.speed = self.speed;
        // Two consoles playing: what both must share stays shared, the
        // player's choice comes when the session ends.
        let core = self.core_kind;
        let shared = self.home_netplay.as_mut().map(|net| {
            net.own_options = extras.options(platform, core);
            net.shared_options = extras.for_netplay().options(platform, core);
            extras.for_netplay()
        });
        for (key, value) in shared.unwrap_or(extras).options(platform, self.core_kind) {
            self.set_core_option(key, value);
        }
    }

    /// Live option change on the real core, mirrored to the second-instance
    /// prediction copy so predicted pictures keep the same colours.
    pub(super) fn set_core_option(&mut self, key: &str, value: &str) {
        self.core.set_option(key, value);
        if let Some(spec) = self.runahead_secondary_spec.as_mut() { spec.set_option(key, value); }
        if let Some(copy) = self.runahead_secondary.as_mut() { copy.set_option(key, value); }
    }

    /// The finger on the picture, for PokeDaisy's touch (libretro's
    /// pointer), on the real core and its Run-Ahead copy alike.
    pub fn set_pointer(&mut self, x: i16, y: i16, pressed: bool) {
        self.core.set_pointer(x, y, pressed);
        if let Some(copy) = self.runahead_secondary.as_mut() { copy.set_pointer(x, y, pressed); }
    }

    /// PokeDaisy's view (ZOOM's steps, EXPAND, ORIGINAL): the core lays
    /// out its canvas again at its next frame, without restarting.
    pub fn set_pokedaisy_view(&mut self, view: crate::pokedaisy_view::View) {
        if self.core_kind == Core::PokeDaisy {
            self.set_core_option("pokedaisy_aspect", &view.option());
        }
    }

    /// PokeDaisy's INTRO: the start-up screens in EXPAND or ORIGINAL.
    pub fn set_pokedaisy_intro(&mut self, expand: bool) {
        if self.core_kind == Core::PokeDaisy {
            self.set_core_option("pokedaisy_intro", crate::pokedaisy_view::intro_option(expand));
        }
    }

    /// The view PokeDaisy's companion picked since the last call.
    pub fn take_pokedaisy_view(&mut self) -> Option<crate::pokedaisy_view::View> {
        if self.core_kind != Core::PokeDaisy { return None; }
        self.core.take_pd_view().as_deref().and_then(crate::pokedaisy_view::View::parse)
    }

    /// PokeDaisy's companion is over the game (its quick menu, a core
    /// that draws it into the picture).
    pub fn pokedaisy_menu(&self) -> bool {
        self.core_kind == Core::PokeDaisy && self.core.pd_menu()
    }

    /// PokeDaisy's HUD, when it changed: slot. draws it over the picture.
    pub fn take_pokedaisy_hud(&mut self) -> Option<slot_retro::PdHud> {
        if self.core_kind != Core::PokeDaisy { return None; }
        self.core.take_pd_hud()
    }

    /// Per-game GB palette enable/disable is applied through the core's live
    /// options, without restarting libretro or touching ROM SRAM/RTC.
    pub fn set_gb_palette_mode(&mut self, enabled: bool, name: &str) {
        if !self.palette_live { return; }
        if self.core_kind == Core::Gambatte {
            match crate::gb_core_switch::gambatte_palette(name).filter(|_| enabled) {
                Some(palette) => {
                    self.set_core_option("gambatte_gb_colorization", "internal");
                    if let Some(twb64) = crate::gb_core_switch::gambatte_twb64(name) {
                        self.set_core_option("gambatte_gb_palette_twb64_1", twb64);
                    }
                    self.set_core_option("gambatte_gb_internal_palette", palette);
                }
                None => self.set_core_option("gambatte_gb_colorization", "GBC"),
            }
            return;
        }
        self.set_core_option("mgba_gb_colors_preset", if enabled { "0" } else { "1" });
        // Off: the game's own GBC colours, or the palette a game mGBA has
        // none for starts with (as at boot).
        self.set_core_option("mgba_gb_colors", if enabled { name } else { "GBC Dark Green →A" });
    }

    /// Frame Blending, as slot. original: the Game Boy cores mix frames
    /// themselves (gpSP has no Ghosting: Mix instead); the others leave
    /// it to slot. (slot_blending). Calls with an unchanged value cost nothing.
    pub fn set_frame_blending(&mut self, blending: crate::settings::Blending) {
        use crate::settings::Blending::{Ghosting, Mix, Off};
        if self.blending == Some(blending) { return; }
        self.blending = Some(blending);
        let option = match (self.core_kind, blending) {
            (Core::Mgba, Off) => Some(("mgba_interframe_blending", "OFF")),
            (Core::Mgba, Mix) => Some(("mgba_interframe_blending", "mix")),
            (Core::Mgba, Ghosting) => Some(("mgba_interframe_blending", "lcd_ghosting")),
            (Core::Gambatte, Off) => Some(("gambatte_mix_frames", "disabled")),
            (Core::Gambatte, Mix) => Some(("gambatte_mix_frames", "mix")),
            (Core::Gambatte, Ghosting) => Some(("gambatte_mix_frames", "lcd_ghosting")),
            (Core::Gpsp, Off) => Some(("gpsp_frame_mixing", "disabled")),
            (Core::Gpsp, _) => Some(("gpsp_frame_mixing", "enabled")),
            _ => None,
        };
        match option {
            Some((key, value)) => {
                self.slot_blending = crate::frame_blend::Mode::Off;
                self.set_core_option(key, value);
            }
            None => self.slot_blending = match blending {
                Off => crate::frame_blend::Mode::Off,
                Mix => crate::frame_blend::Mode::Mix,
                Ghosting => crate::frame_blend::Mode::Ghosting,
            },
        }
    }

    /// The mixing slot. does before the picture is drawn (NES, SNES, Mega Drive).
    pub fn slot_blending(&self) -> crate::frame_blend::Mode {
        // PokeDaisy's companion is no LCD: never blended.
        if self.core_kind == Core::PokeDaisy && self.core.pd_menu() {
            return crate::frame_blend::Mode::Off;
        }
        self.slot_blending
    }

    /// Whether a state was loaded (or undone) since the last picture: Frame
    /// Blending then starts afresh. True once.
    pub fn take_jump(&mut self) -> bool { std::mem::take(&mut self.jumped) }

    pub fn set_colour_correction(&mut self, enabled: bool) {
        let (key, value) = match self.core_kind {
            Core::Mgba | Core::PokeDaisy => ("mgba_color_correction",
                if enabled { "Auto" } else { "OFF" }),
            Core::Gpsp => ("gpsp_color_correction",
                if enabled { "enabled" } else { "disabled" }),
            Core::Gambatte => ("gambatte_gbc_color_correction",
                if enabled { "GBC only" } else { "disabled" }),
            // A TV console's colours need no LCD correction.
            _ => return,
        };
        self.set_core_option(key, value);
    }

    /// Crop Black Bars, on the last frame too: Run-Ahead's picture is its
    /// second instance's, or the core's own last frame.
    pub fn set_auto_crop(&mut self, on: bool) {
        self.core.set_auto_crop(on);
        if let Some(spec) = self.runahead_secondary_spec.as_mut() { spec.auto_crop = Some(on); }
        if let Some(copy) = self.runahead_secondary.as_mut() { copy.set_auto_crop(on); }
        if !self.runahead_video.is_empty() { self.keep_runahead_picture(); }
    }

    /// The black bands around the picture shown, cut or not.
    pub fn black_bars(&self) -> [u32; 4] {
        self.runahead_secondary.as_ref().filter(|_| !self.runahead_video.is_empty())
            .map_or_else(|| self.core.black_bars(), |copy| copy.black_bars())
    }

    /// The game leaves bands Crop Black Bars would cut.
    pub fn leaves_black_bars(&self) -> bool {
        slot_retro::auto_crop::worth_cutting(self.black_bars(), self.picture().whole)
    }

    pub fn solar(&self) -> bool { self.solar.is_some() }

    /// A tilt or gyro cartridge: its Sensitivity row and shortcuts.
    pub fn motion(&self) -> bool { self.motion }

    /// A game whose own row the sun shortcuts (L3 / R3, SELECT + L2 / R2)
    /// set: Boktai's sun, or a motion game's sensitivity.
    pub fn dial(&self) -> bool { self.solar() || self.motion }

    /// The highest manual sun of this solar game, one per gauge bar.
    pub fn sun_top(&self) -> u8 {
        crate::emulation::sun_top(self.solar == Some(Solar::Boktai1))
    }

    /// Boktai's sun, live: mGBA reads it the next time the game samples
    /// its solar sensor. SENSOR follows the light sensor every frame,
    /// AUTO the clock.
    pub fn set_sun(&mut self, sun: u8) {
        let Some(solar) = self.solar else { return };
        let luminance = crate::emulation::sun_luminance(sun, solar == Solar::Boktai1);
        self.sun_auto_minutes = (sun == crate::emulation::SUN_AUTO).then(||
            crate::emulation::LOCAL_MINUTES.load(std::sync::atomic::Ordering::Relaxed));
        slot_retro::sensors::set_light_wanted(luminance.is_none());
        self.sun_luminance = luminance;
        self.give_sun(luminance.unwrap_or_else(||
            crate::emulation::lux_luminance(slot_retro::sensors::illuminance())));
    }

    pub(super) fn give_sun(&mut self, luminance: u8) {
        self.core.set_sun(luminance);
        if let Some(copy) = self.runahead_secondary.as_mut() { copy.set_sun(luminance); }
    }

    pub(super) fn follow_light_sensor(&mut self) {
        if self.solar.is_some() && self.sun_luminance.is_none() {
            self.give_sun(crate::emulation::lux_luminance(slot_retro::sensors::illuminance()));
        }
        if let Some(minutes) = self.sun_auto_minutes {
            let now = crate::emulation::LOCAL_MINUTES.load(std::sync::atomic::Ordering::Relaxed);
            if now != minutes { self.set_sun(crate::emulation::SUN_AUTO); }
        }
    }

    pub fn rumble_strength(&self) -> u16 {
        self.core.rumble().strength()
    }

    pub fn take_rumble_peak(&self) -> u16 {
        self.core.rumble().take_peak()
    }
}
