//! Settings > Controls on the engine: controller keys routed to Port 1, to
//! the second player or to the menus, and the Controls pages themselves.
use super::*;
use crate::controls::{self, Action, Device, HotkeyRow, LayoutRow, Listen, PortRow, Scope, Sink, XyRole, BUILTIN, MODE, PORTS};

/// A Held key for a stick direction, apart from the same device's D-pad.
const STICK_KEY: i32 = 1 << 20;

/// Texts kept drawn for the pages; past it they start over.
const CONTROLS_FACES: usize = 400;

/// One prepared row of a Controls page.
pub(super) struct ControlsLine {
    label: String,
    value: String,
    /// ◀▶ changes it: carets around the selected value.
    cycles: bool,
    /// Bright: chosen on this very page. Dim: what the level below gives.
    lit: bool,
    /// A opens a page: its › at right, as on the menus' rows.
    opens: bool,
}

/// What a Controls page shows this frame; its faces are in `controls_faces`.
#[derive(Default)]
pub(super) struct ControlsView {
    heading: String,
    lines: Vec<ControlsLine>,
    selected: usize,
    hints: Vec<(slot_gfx::TexId, u32)>,
}

/// What Android's own pages (Apps, slot.'s dialogs, the RetroAchievements
/// account) need to read a controller key as the shelf does: Settings >
/// Controls and the controllers connected. The engine keeps it current;
/// `menu_key` reads it from Android's UI thread (issue #123).
pub(crate) struct MenuKeys {
    rev: u64,
    devices: Vec<(i32, String)>,
    controls: crate::controls::Controls,
}

pub(crate) static MENU_KEYS: Mutex<Option<MenuKeys>> = Mutex::new(None);

/// The slot. button (its Android code) a controller key is in the menus, or
/// -1 when Settings > Controls gives that key no button. Unchanged before
/// the engine has published its controls.
pub(crate) fn menu_key(device: i32, code: i32) -> i32 {
    let keys = MENU_KEYS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(keys) = keys.as_ref() else { return code };
    let fp = keys.devices.iter().find(|(id, _)| *id == device)
        .map_or(BUILTIN, |(_, fp)| fp.as_str());
    controls::menu_action(keys.controls.slot_code(fp, code, false).unwrap_or(-1),
        keys.controls.menu_swap_ab)
}

impl Engine {
    fn controls_now(&self) -> u64 { self.born.elapsed().as_millis() as u64 }

    /// Hand `menu_key` the controls when they or the controllers changed.
    pub(super) fn publish_menu_keys(&self) {
        let mut keys = MENU_KEYS.lock().unwrap_or_else(|e| e.into_inner());
        let same = keys.as_ref().is_some_and(|k| k.rev == self.controls_rev
            && k.devices.len() == self.pad_devices.len()
            && k.devices.iter().zip(&self.pad_devices).all(|((id, fp), d)| *id == d.id && *fp == d.fp));
        if same { return; }
        *keys = Some(MenuKeys {
            rev: self.controls_rev,
            devices: self.pad_devices.iter().map(|d| (d.id, d.fp.clone())).collect(),
            controls: self.controls.clone(),
        });
    }

    pub(super) fn persist_controls(&mut self) {
        self.controls_rev = self.controls_rev.wrapping_add(1);
        if let Some((root, _)) = PATHS.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let (root, controls) = (root.clone(), self.controls.clone());
            crate::later_write::write(root.join("Controls.json"), move || {
                if let Err(error) = controls.save(&root) {
                    set_error_message("Couldn't save controls.", &error);
                }
            });
        }
    }

    fn device_fp(&self, device: i32) -> String {
        self.pad_devices.iter().find(|d| d.id == device)
            .map_or_else(|| BUILTIN.to_owned(), |d| d.fp.clone())
    }

    fn connected_fps(&self) -> Vec<String> {
        let mut fps: Vec<String> = Vec::new();
        for device in &self.pad_devices {
            if !fps.contains(&device.fp) { fps.push(device.fp.clone()); }
        }
        fps
    }

    fn pad_connected(&self, fp: &str) -> bool {
        fp == BUILTIN || self.pad_devices.iter().any(|d| d.fp == fp)
    }

    /// Port 1's controller is connected.
    fn port1_here(&self) -> bool { port1_connected(&self.controls, &self.pad_devices) }

    /// Built-in on a square screen, where Controller and its value share
    /// too narrow a row (the RG Rotate, Siham 2026-11-19).
    fn builtin_name() -> &'static str {
        if is_konkr() { "KONKR Controls" }
        else if slot_gfx::out_w() < 520 { "Built-in" }
        else { "Built-in Controls" }
    }

    /// A controller's name as the Controls pages show it.
    fn pad_name(&self, fp: Option<&str>) -> String {
        let Some(fp) = fp else { return "None".into() };
        if fp == BUILTIN { return Self::builtin_name().into(); }
        let name = self.pad_devices.iter().find(|d| d.fp == fp).map(|d| d.name.clone())
            .or_else(|| Some(self.controls.pad(fp).name).filter(|n| !n.is_empty()))
            .unwrap_or_else(|| "Controller".into());
        let mut short: String = name.chars().take(22).collect();
        if !self.pad_connected(fp) { short.push_str(" (off)"); }
        short
    }

    fn controls_moment(&self) -> controls::Moment {
        let playing = self.game.is_some() && matches!(self.overlay, ShelfOverlay::None);
        controls::Moment {
            playing,
            second_player: playing && self.game.as_ref().is_some_and(GameSession::takes_port2),
        }
    }

    /// The name a system's controls are filed under.
    pub(super) fn system_key(platform: Platform) -> &'static str {
        match platform {
            Platform::Gba => "gba", Platform::Gbc => "gbc", Platform::Gb => "gb",
            Platform::Nes => "nes", Platform::Snes => "snes", Platform::Md => "md",
            Platform::Sms => "sms", Platform::Gg => "gg",
            Platform::Ngp => "ngp", Platform::Ws => "ws",
            Platform::Lynx => "lynx", Platform::Pokemini => "pokemini",
            Platform::Pico8 => "pico8",
            Platform::NeoGeo => "neogeo", Platform::Pce => "pce",
            Platform::Android => "android",
            Platform::Sega32x => "32x",
            Platform::N64 => "n64",
            Platform::Arcade => "arcade",
        }
    }

    /// The Controls a page of the game being played edits: an upright
    /// WonderSwan game's are filed apart, its buttons turned with it.
    fn game_system_key(&self, platform: Platform) -> &'static str {
        let upright = platform == Platform::Ws && self.game.as_ref().is_some_and(GameSession::upright);
        if upright { controls::WS_UPRIGHT_SYSTEM } else { self.pad_system_key(platform) }
    }

    /// The PC Engine's Controls with the 6-button pad are filed apart, its
    /// III to VI on Y, X, L1 and R1.
    fn pad_system_key(&self, platform: Platform) -> &'static str {
        if platform == Platform::Pce && self.settings.pce_six_buttons { controls::PCE6_SYSTEM }
        else { Self::system_key(platform) }
    }

    /// The game being played, as its Controls are filed: its portable name
    /// (`library::game_key`) since 2.5, its library URI before.
    fn game_key(&self) -> Option<String> {
        self.game.as_ref().and(self.requested_uri.as_deref()).map(crate::library::game_key)
    }

    fn layout_scope(&self, platform: Platform, game: bool) -> Scope {
        let system = if game { self.game_system_key(platform) } else { self.pad_system_key(platform) };
        match self.game_key().filter(|_| game) {
            Some(game) => Scope::Game { system, game },
            None => Scope::System(system),
        }
    }

    /// The old X/Y Buttons setting: X/Y's role until a page chooses one.
    /// A game's page starts from the game's own X/Y Buttons, if it had one.
    fn default_xy(&self, game: bool) -> XyRole {
        let turbo = if game { self.live_game_options().turbo } else { self.settings.turbo };
        if turbo { XyRole::TurboAB } else { XyRole::BA }
    }

    /// Give the game being played its ports' Controls when they changed.
    pub(super) fn apply_layouts(&mut self, turbo: bool) {
        let Some(game) = self.game.as_ref() else { return };
        let wanted = (self.controls_rev, turbo, game.panel());
        if game.has_layouts() && self.layouts_for == Some(wanted) { return; }
        self.controls.panel = game.panel();
        let system = self.game_system_key(self.current_cart_platform());
        let key = self.game_key();
        // A game's Controls filed by its URI in 2.4 move to its name.
        if let (Some(key), Some(uri)) = (key.as_deref(), self.requested_uri.clone()) {
            if self.controls.carry_game(&uri, key) { self.persist_controls(); }
        }
        let default_xy = if turbo { XyRole::TurboAB } else { XyRole::BA };
        let layouts = [0, 1].map(|port| self.controls.resolve(system, key.as_deref(), port, default_xy));
        if let Some(game) = self.game.as_mut() { game.set_layouts(layouts); }
        self.layouts_for = Some(wanted);
    }

    /// Controls of a system (or of the game played): straight to Port 1's
    /// buttons where there is only one port (Game Boys).
    pub(super) fn layout_entry(platform: Platform, game: bool) -> ShelfOverlay {
        if controls::takes_port2(Self::system_key(platform)) {
            ShelfOverlay::LayoutPorts { platform, game, row: 0 }
        } else {
            ShelfOverlay::LayoutPort { platform, game, port: 0, row: 0 }
        }
    }

    /// Where B leaves a system's (or the game's) Controls for.
    fn layout_exit(&self, platform: Platform, game: bool) -> ShelfOverlay {
        if game { ShelfOverlay::PauseSettings { row: self.pause_settings_row(125) } }
        else { ShelfOverlay::ScreenSystemSettings { platform, row: self.page_rows(platform).len() - 1 } }
    }

    fn slot_bit(&mut self, mask: u16, pressed: bool) {
        if pressed {
            self.buttons |= mask;
            self.unseen_presses |= mask;
            self.held_releases &= !mask;
        } else if self.unseen_presses & mask != 0 {
            self.held_releases |= mask;
        } else {
            self.buttons &= !mask;
        }
    }

    /// An N64 game on screen, no menu over it.
    pub(super) fn n64_playing(&self) -> bool {
        matches!(self.overlay, ShelfOverlay::None)
            && self.game.as_ref().is_some_and(|game| game.core_kind().n64())
    }

    /// An arcade game on screen that plays with this trigger (a pedal).
    fn arcade_trigger(&self, code: i32) -> bool {
        matches!(self.overlay, ShelfOverlay::None)
            && self.game.as_ref().is_some_and(|game| game.plays_trigger(trigger_bit(code)))
    }

    /// R2 is the game's: Fast Forward is the Hotkey Button + R2.
    pub(super) fn r2_is_the_games(&self) -> bool { self.n64_playing() || self.arcade_trigger(105) }

    /// Port 1's controller has a right stick: it was pushed once.
    pub(super) fn right_stick(&self) -> bool {
        self.controls.right_sticks.contains(self.controls.playing_on(0, self.port1_here()))
    }

    /// An N64 game on screen: L2 is its Z trigger, not Rewind, and R2 holds
    /// its C buttons (game/n64.rs) unless a right stick plays them. Fast
    /// Forward is then the Hotkey Button + R2, which a right stick doesn't
    /// take away. True when the key went to the game so.
    pub(super) fn n64_trigger(&mut self, code: i32, pressed: bool) -> bool {
        if !matches!(code, 104 | 105) { return false; }
        if self.arcade_trigger(code) {
            self.slot_bit(trigger_bit(code), pressed);
            return true;
        }
        if !self.n64_playing() { return false; }
        if code == 105 {
            let held = (self.buttons | self.unseen_presses) & controls::bit::Z != 0;
            let not_the_games = if pressed { self.right_stick() } else { !held };
            if not_the_games { return false; }
            self.c_mode_at = pressed.then(Instant::now);
        }
        self.slot_bit(if code == 104 { controls::bit::C } else { controls::bit::Z }, pressed);
        true
    }

    /// The Hotkey Button pressed with R2 on the N64, R2 a hair first: true,
    /// and R2 is let go for the game, when both were meant together.
    pub(super) fn r2_meant_hotkey(&mut self) -> bool {
        const TOGETHER_MS: u128 = 80;
        let c_mode = controls::bit::Z;
        let faces = ButtonMask::A | ButtonMask::B | ButtonMask::X | ButtonMask::Y;
        if !self.c_mode_at.take().is_some_and(|at| at.elapsed().as_millis() <= TOGETHER_MS)
            || !self.n64_playing() || self.buttons & c_mode == 0 || self.buttons & faces != 0 { return false; }
        self.buttons &= !c_mode;
        self.unseen_presses &= !c_mode;
        self.held_releases &= !c_mode;
        true
    }

    /// Changed hotkeys, in a game: true when the key was a hotkey's (or the
    /// Hotkey Button), so it doesn't reach the game.
    pub(super) fn custom_hotkey(&mut self, code: i32, pressed: bool) -> bool {
        // A hotkey's key let go is never the game's.
        let hotkey = if pressed { self.hk_mod_down && code == 105 } else { self.hk_releases.contains_key(&code) };
        if !hotkey && self.n64_trigger(code, pressed) { return true; }
        let button = self.controls.hotkeys.hotkey_button();
        // A Hotkey Button that is also a game button (#158): its own joypad
        // bit, 0 for L3 / R3, which no game reads.
        let mask = controls_mask(button);
        if !pressed {
            if let Some(action) = self.hk_releases.remove(&code) {
                self.run_hotkey(action, false);
                return true;
            }
            if button != 0 && code == button {
                let was_down = std::mem::replace(&mut self.hk_mod_down, false);
                if button != 109 && mask != 0 {
                    // Pressed in a menu (B, START...): the menu's release.
                    if !was_down && !matches!(self.overlay, ShelfOverlay::None) { return false; }
                    // As SELECT: one that made no hotkey is the game's (a
                    // tap); one held into the game is let go there.
                    if was_down && !self.hk_chorded && !self.hk_forwarded { self.slot_bit(mask, true); }
                    self.slot_bit(mask, false);
                } else if button == 109 {
                    // A SELECT that made no hotkey is the game's: a tap.
                    if !self.hk_chorded && !self.hk_forwarded {
                        self.buttons |= ButtonMask::SELECT;
                        self.select_tap_frames = SELECT_TAP_FRAMES;
                    } else {
                        self.buttons &= !ButtonMask::SELECT;
                    }
                }
                return true;
            }
            if code == 109 { self.slot_bit(ButtonMask::SELECT, false); return true; }
            return matches!(code, 104..=107);
        }
        if !matches!(self.overlay, ShelfOverlay::None) { return false; }
        if button != 0 && code == button {
            self.hk_mod_down = true;
            self.hk_chorded = false;
            self.hk_forwarded = false;
            if self.r2_meant_hotkey() { self.custom_hotkey(105, true); }
            return true;
        }
        let boktai = self.game.as_ref().is_some_and(GameSession::dial);
        let action = self.controls.hotkeys.action_for(self.hk_mod_down, code, boktai)
            // A+B+START+SELECT is the Game Boy soft reset: leave it to the game.
            .filter(|a| !(*a == Action::SaveEject && self.buttons & (ButtonMask::A | ButtonMask::B) != 0));
        // R2 alone is the N64's C buttons, or a pedal; those games have no
        // palette or sun.
        let action = if hotkey && self.r2_is_the_games() && matches!(action, None | Some(Action::PaletteNext | Action::SunUp)) {
            Some(Action::FastForward)
        } else { action };
        if let Some(action) = action {
            if self.hk_mod_down {
                self.hk_chorded = true;
                if mask != 0 { self.buttons &= !mask; }
            }
            self.hk_releases.insert(code, action);
            self.run_hotkey(action, true);
            return true;
        }
        if self.hk_mod_down && mask != 0 && !self.hk_chorded && !self.hk_forwarded {
            // SELECT (or another game button as the Hotkey Button) + a
            // button that is no hotkey: both reach the game.
            self.hk_forwarded = true;
            if button == 109 { self.buttons |= ButtonMask::SELECT; } else { self.slot_bit(mask, true); }
        }
        // Another Hotkey Button: SELECT that is no hotkey's (START + SELECT
        // can be one, #158) is only the game's button.
        if code == 109 { self.slot_bit(ButtonMask::SELECT, true); return true; }
        // L2, R2, L3 and R3 are slot.'s keys, never a game's.
        matches!(code, 104..=107)
    }

    fn run_hotkey(&mut self, action: Action, pressed: bool) {
        let linked = self.game.as_ref().is_some_and(GameSession::linked);
        match action {
            // A Link's frames belong to both players: no time travel.
            Action::FastForward => if !linked { self.fast_forward_key(pressed) },
            Action::Rewind => if !linked { self.rewind_key(pressed) },
            _ if !pressed => {}
            Action::GameMenu => self.slot_button_tap(),
            Action::Screen => self.open_screen_shortcut(),
            Action::SaveEject => {
                self.mode_last_tap = None;
                self.mode_down_at = None;
                crate::game::log_launch_timing("Exit requested by the Save and Eject hotkey");
                self.handle(Input::Exit);
            }
            Action::Multiplayer => self.open_multiplayer_shortcut(),
            Action::SaveState => self.shortcut(103),
            Action::LoadState => self.shortcut(102),
            Action::ShaderPrev => self.shortcut(97),
            Action::ShaderNext => self.shortcut(96),
            Action::Color => self.shortcut(100),
            Action::PalettePrev => self.shortcut(104),
            Action::PaletteNext => self.shortcut(105),
            Action::Bigger => self.shortcut(19),
            Action::Smaller => self.shortcut(20),
            Action::RunAheadDown => self.shortcut(21),
            Action::RunAheadUp => self.shortcut(22),
            Action::Screenshot => self.screenshot_requested = true,
            Action::VolumeDown | Action::VolumeUp => self.step_volume(action == Action::VolumeUp),
            Action::SunDown | Action::SunUp => {
                if !linked && self.game.as_ref().is_some_and(GameSession::solar) {
                    self.nudge_sun(action == Action::SunUp);
                } else if !linked && self.game.as_ref().is_some_and(GameSession::motion) {
                    self.nudge_motion(action == Action::SunUp);
                }
            }
        }
    }

    /// Whether the handheld has L3 and R3: Android says so (but some claim
    /// them without sticks, handheld_without_sticks), or slot. saw one pressed
    /// (a button of theirs may play one).
    pub(super) fn refresh_sticks(&mut self) {
        let reported = self.pad_devices.iter().any(|d| d.fp == BUILTIN && d.sticks);
        self.controls.hotkeys.sticks =
            sticks_here(super::handheld_without_sticks(), reported && !is_konkr(), self.controls.builtin_sticks);
        super::HANDHELD_STICKS.store(self.controls.hotkeys.sticks, Ordering::Release);
        super::ANY_STICK.store(self.controls.hotkeys.sticks
            || self.pad_devices.iter().any(|d| d.fp != BUILTIN && d.sticks), Ordering::Release);
    }

    /// A controller with C and Z is connected (Android says so): the
    /// Systems' Controls offer a C / Z row.
    pub(super) fn six_buttons(&self) -> bool { self.pad_devices.iter().any(|d| d.cz) }

    /// The controller on a port has no stick: the D-pad is the N64's stick
    /// until its Controls say otherwise, and R2 holds its C buttons.
    fn stickless(&self, port: usize) -> bool {
        !has_stick(&self.controls, &self.pad_devices,
            self.controls.playing_on(port, self.port1_here()))
    }

    /// The left stick's directions that play the D-pad's in a system's
    /// games, or in one (a bit each, as STICKS): not where one plays
    /// something else, where Controls turned that off, or beside the N64's
    /// own D-pad, whose stick it is.
    fn left_stick_ways(&self, scope: &controls::Scope, port: usize, own_dpad: bool) -> u8 {
        if scope.system() == "n64" && own_dpad { return 0; }
        let pad = self.controls.pad(self.controls.playing_on(port, self.port1_here()));
        if pad.stick_off { return 0; }
        let buttons = controls::console_buttons(scope.system()).len();
        (0..buttons).filter_map(|button| match self.controls.source(scope, port, button).0 {
            controls::Source::Stick(way) => Some(way),
            controls::Source::Button(_) => None,
        }).fold(0b1111 & !pad.stick_keys(), |ways, way| ways & !(1 << way))
    }

    /// The rows of a system's, or a game's, Port page.
    fn layout_rows_of(&self, system: &str, port: usize, game: bool) -> Vec<LayoutRow> {
        let mut rows = controls::layout_rows(system, self.six_buttons());
        if touch_row(system, port, game, touch_plays()) { rows.insert(rows.len() - 1, LayoutRow::Touch); }
        // C and Z already play the system's own buttons on a six-button handheld.
        if self.controls.six_button_port(port) && controls::six_buttons_play_cz(system) {
            rows.retain(|row| *row != LayoutRow::Cz);
        }
        // Pedals only in a game that has them.
        if system == "arcade" && game && !self.game.as_ref().is_some_and(GameSession::pedals) {
            rows.retain(|row| !matches!(row, LayoutRow::Button(button)
                if matches!(controls::console_buttons(system)[*button].name, "Gas" | "Brake")));
        }
        rows
    }

    /// A Port page's rows: C and Z only for a controller Android says has
    /// them, or one the player gave them a key (3.5.0-beta22).
    pub(super) fn port_rows_of(&self, port: usize) -> Vec<PortRow> {
        let fp = self.controls.on_port(port);
        let cz = fp.is_some_and(|fp| self.controls.cz_pads.contains(fp)
            || self.pad_devices.iter().any(|d| d.fp == fp && d.six_buttons())
            || self.controls.pad(fp).binds.keys().any(|name| name == "C" || name == "Z"));
        controls::port_rows(fp.is_some(), cz)
    }

    /// A key from one of Android's input devices.
    pub(super) fn pad_key(&mut self, device: i32, code: i32, pressed: bool, stick: bool) {
        let held = if stick { code | STICK_KEY } else { code };
        if !self.game.as_ref().is_some_and(GameSession::port2_is_remote) {
            self.port2_remote_noticed = false;
        }
        if !pressed {
            if matches!(self.controls_listen, Some(Listen::Hotkey { .. })) && !stick {
                let fp = self.device_fp(device);
                if self.controls.slot_code(&fp, code, false) == Some(self.controls.hotkeys.hotkey_button()) {
                    self.hk_listen_mod = false;
                }
            }
            match self.pad_held.release(device, held) {
                Some(Sink::Slot(slot)) => self.handle(Input::Key(slot, false)),
                Some(Sink::Port2(slot)) => self.release_port2(slot),
                Some(Sink::Player34(player, slot)) => self.more_players.let_go(player, controls_mask(slot)),
                Some(Sink::Nowhere) | None => {}
            }
            return;
        }
        if self.pad_held.holds(device, held) { return; }
        let fp = self.device_fp(device);
        if fp == BUILTIN && !stick && matches!(code, 106 | 107) && !self.controls.builtin_sticks {
            self.controls.builtin_sticks = true;
            self.refresh_sticks();
            self.persist_controls();
        }
        // C or Z pressed: this controller has them, its Controls show them.
        if !stick && matches!(code, 98 | 101) && !self.controls.cz_pads.contains(&fp) {
            self.controls.cz_pads.insert(fp.clone());
            self.persist_controls();
        }
        if self.controls_listen.is_some() {
            self.pad_held.press(device, held, Sink::Nowhere);
            if !stick { self.listened(&fp, code); }
            return;
        }
        // A handheld whose own controls Android doesn't report as built-in
        // (or none at all): the first controller pressed plays on Port 1.
        if fp == BUILTIN { self.builtin_seen = true; }
        let builtin_here = self.builtin_seen || self.pad_devices.iter().any(|d| d.fp == BUILTIN);
        if !builtin_here && fp != BUILTIN && self.controls.on_port(0) == Some(BUILTIN)
            && self.controls.port_of(&fp).is_none()
        {
            self.controls.assign(0, &fp);
            if let Some(found) = self.pad_devices.iter().find(|d| d.fp == fp).cloned() {
                self.controls.remember(&found);
            }
            self.persist_controls();
        } else if self.controls.claim_free_port(&fp) {
            if let Some(found) = self.pad_devices.iter().find(|d| d.fp == fp).cloned() {
                self.controls.remember(&found);
            }
            self.persist_controls();
            set_message(format!("Controller 2: {}", self.pad_name(Some(fp.as_str()))));
        }
        let port = self.controls.playing_port(&fp, self.port1_here());
        let Some(slot) = self.controls.slot_code(&fp, code, stick) else {
            self.pad_held.press(device, held, Sink::Nowhere);
            return;
        };
        // Swap Menu A/B (issue #127): everywhere but in the game itself, the
        // shelf and the shelves grid too, as Android's pages (menu_key).
        let moment = self.controls_moment();
        let slot = controls::menu_action(slot, !moment.playing && self.controls.menu_swap_ab);
        let mut sink = controls::sink(port, slot, moment);
        // A left stick's way that plays a button of this game's isn't the
        // D-pad's too.
        let player = port.or_else(|| self.more_players.port_of(&fp));
        if stick && moment.playing && self.game.as_ref().zip(player)
            .is_some_and(|(game, player)| game.stick_plays(player, (code - 19) as u8)) {
            self.pad_held.press(device, held, Sink::Nowhere);
            return;
        }
        // In an N64 game, a controller on neither port plays player 3 or 4.
        if port.is_some() { self.more_players.release(&fp); }
        else if moment.playing && slot != MODE
            && self.game.as_ref().is_some_and(GameSession::takes_ports34)
        {
            if let Some((player, newly)) = self.more_players.player_for(&fp) {
                if newly {
                    set_message(format!("Controller {}: {}", player + 3, self.pad_name(Some(fp.as_str()))));
                }
                sink = Sink::Player34(player, slot);
            }
        }
        self.pad_held.press(device, held, sink);
        match sink {
            Sink::Slot(slot) => self.handle(Input::Key(slot, true)),
            Sink::Port2(slot) => self.press_port2(slot),
            Sink::Player34(player, slot) => self.more_players.press(player, controls_mask(slot)),
            Sink::Nowhere => {
                if port == Some(1) && self.controls_moment().playing
                    && self.game.as_ref().is_some_and(GameSession::port2_is_remote)
                    && !self.port2_remote_noticed
                {
                    self.port2_remote_noticed = true;
                    set_message("Controller 2 is off during Multiplayer.".into());
                }
            }
        }
    }

    /// A controller's sticks: the player on its port has them in the game
    /// (players 3 and 4 too; a controller playing nobody, nothing), but for
    /// the directions Settings > Controls made keys.
    pub(super) fn pad_sticks(&mut self, device: i32, axes: [i32; 4]) {
        let fp = self.device_fp(device);
        self.see_right_stick(&fp, [axes[2], axes[3]]);
        let before = self.stick_ways.get(&device).copied().unwrap_or(0);
        let now = controls::stick_ways(axes, before);
        if now != before {
            self.stick_ways.insert(device, now);
            for way in (0..controls::STICKS.len() as u8).filter(|way| (now ^ before) & 1 << way != 0) {
                self.stick_way(device, &fp, way, now & 1 << way != 0);
            }
        }
        let keys = self.controls.pads.get(&fp).map_or(0, controls::Pad::stick_keys);
        let axes = controls::without_ways(axes, keys);
        if let Some(port) = self.controls.playing_port(&fp, self.port1_here())
            .or_else(|| self.more_players.port_of(&fp)) {
            crate::game::set_port_sticks(port, axes);
        }
    }

    /// A stick pushed in a direction, or back: the one a Map waits for, or
    /// a key where the controller's Port page made it one.
    fn stick_way(&mut self, device: i32, fp: &str, way: u8, pushed: bool) {
        let code = controls::STICK_CODE + i32::from(way);
        if pushed && self.controls_listen.is_some() {
            if way < controls::RIGHT_STICK || self.right_stick_real(device, fp) { self.listened(fp, code); }
            return;
        }
        let key = self.controls.pads.get(fp).is_some_and(|pad| pad.stick_keys() & 1 << way != 0);
        if key || !pushed { self.pad_key(device, code, pushed, false); }
    }

    /// The controller's right stick is one, not its triggers
    /// (see_right_stick): it was seen, or it is the handheld's own, or its
    /// triggers are at rest.
    fn right_stick_real(&self, device: i32, fp: &str) -> bool {
        self.controls.right_sticks.contains(fp)
            || (if fp == BUILTIN { self.controls.hotkeys.sticks } else { self.right_centred.contains(fp) }
                && !self.pad_held.holds(device, 104) && !self.pad_held.holds(device, 105))
    }

    /// A right stick is one that leaves its centre upwards or to the left:
    /// the triggers some controllers send in its place only go one way.
    fn see_right_stick(&mut self, fp: &str, [x, y]: [i32; 2]) {
        const NEAR: i32 = 6_500;
        const PUSHED: i32 = -16_000;
        if self.controls.right_sticks.contains(fp) { return; }
        if x.abs() < NEAR && y.abs() < NEAR { self.right_centred.insert(fp.to_owned()); }
        else if x.min(y) < PUSHED && self.right_centred.contains(fp) {
            self.controls.right_sticks.insert(fp.to_owned());
            self.persist_controls();
        }
    }

    /// The button pressed while a Map or Detect waited for one.
    fn listened(&mut self, fp: &str, code: i32) {
        // A stick is no hotkey, nor a sign of a controller: a loose one
        // moves by itself.
        let stick = controls::stick_way(code);
        if stick.is_some() && !matches!(self.controls_listen, Some(Listen::Key { .. } | Listen::Console { .. })) { return; }
        let Some(listen) = self.controls_listen.take() else { return };
        // The slot. button only cancels (but Hotkey Button + slot. is a hotkey).
        let hotkey_with_mod = matches!(listen, Listen::Hotkey { .. }) && self.hk_listen_mod;
        if code == MODE && !hotkey_with_mod { self.hk_listen_mod = false; return; }
        match listen {
            Listen::Controller { port, .. } => {
                self.controls.assign(port, fp);
                if let Some(found) = self.pad_devices.iter().find(|d| d.fp == fp).cloned() {
                    self.controls.remember(&found);
                }
                self.persist_controls();
            }
            Listen::Key { port, button, .. } => {
                if self.controls.on_port(port) != Some(fp) {
                    // Another controller: keep waiting for this port's.
                    self.controls_listen = Some(listen);
                    return;
                }
                let pad = self.controls.pad_mut(fp);
                let holder = pad.button_for(code);
                if pad.map(button, code) {
                    self.persist_controls();
                } else if let Some(holder) = holder {
                    let holder = controls::BUTTONS[holder].0;
                    set_message(format!("Menus need this key for {holder}."));
                } else if stick.is_some() {
                    set_message(format!("Menus need a button for {}, not a stick.", controls::BUTTONS[button].0));
                }
            }
            Listen::Console { port, button, .. } => {
                if self.controls.on_port(port) != Some(fp) {
                    self.controls_listen = Some(listen);
                    return;
                }
                let ShelfOverlay::LayoutPort { platform, game, .. } = self.overlay else { return };
                // The key as slot. reads it (Settings > Controls), then its
                // joypad bit: L2, R2, L3 and R3 are slot.'s, not the game's.
                // An arcade game can have L2 and R2 (its pedals), an N64
                // one L2 (its Z).
                let scope = self.layout_scope(platform, game);
                let slot = self.controls.slot_code(fp, code, false).map_or(0, |key| {
                    if scope.system() == "arcade" && port == 0 && matches!(key, 104 | 105) { trigger_bit(key) }
                    else if scope.system() == "n64" && key == 104 { controls::bit::C }
                    else { controls_mask(key) }
                });
                // A stick's direction with no button of slot.'s is its own.
                let source = match stick {
                    Some(way) if slot == 0 && self.controls.slot_code(fp, code, false).is_none() => controls::Source::Stick(way),
                    _ => controls::Source::Button(slot),
                };
                if source == controls::Source::Button(0) {
                    set_message("This button can't play in games.".into());
                    return;
                }
                self.controls.map_console(&scope, port, button, source);
                self.persist_controls();
            }
            Listen::HotkeyButton { .. } => {
                // The Hotkey Button is Port 1's, as the hotkeys.
                let Some(slot) = self.controls.slot_code(fp, code, false)
                    .filter(|_| self.controls.on_port(0) == Some(fp)) else {
                    self.controls_listen = Some(listen);
                    return;
                };
                if self.controls.hotkeys.set_button(slot) {
                    self.persist_controls();
                } else {
                    set_message(format!("{} can't be the Hotkey Button.", controls::hotkey_key_name(slot, self.controls.hotkeys.sticks)));
                }
            }
            Listen::Hotkey { action, .. } => {
                // Hotkeys are Port 1's.
                let Some(slot) = self.controls.slot_code(fp, code, false)
                    .filter(|_| self.controls.on_port(0) == Some(fp)) else {
                    self.controls_listen = Some(listen);
                    return;
                };
                let hotkeys = &self.controls.hotkeys;
                if slot == hotkeys.hotkey_button() {
                    // The Hotkey Button: now the key that goes with it.
                    self.hk_listen_mod = true;
                    self.controls_listen = Some(listen);
                    return;
                }
                // Game buttons always go with the Hotkey Button.
                let combo = hotkeys.combo_for_key(self.hk_listen_mod, slot);
                let button = hotkeys.button_name();
                self.hk_listen_mod = false;
                match self.controls.hotkeys.set(action, combo) {
                    Err(owner) => set_message(format!("{} is {}'s.",
                        controls::hotkey_key_name(slot, self.controls.hotkeys.sticks), owner.label())),
                    Ok(lost) => {
                        if let Some(lost) = lost {
                            set_message(format!("{}: none", lost.label()));
                        } else if combo.modifier && matches!(slot, 104 | 105) {
                            set_message(format!("In Boktai, {button} + {} sets the sun.",
                                controls::hotkey_key_name(slot, self.controls.hotkeys.sticks)));
                        }
                        self.persist_controls();
                    }
                }
            }
        }
    }

    fn press_port2(&mut self, slot: i32) {
        let mask = controls_mask(slot);
        self.buttons2 |= mask;
        self.unseen2 |= mask;
        self.held_releases2 &= !mask;
    }

    fn release_port2(&mut self, slot: i32) {
        let mask = controls_mask(slot);
        if self.unseen2 & mask != 0 { self.held_releases2 |= mask; }
        else { self.buttons2 &= !mask; }
    }

    /// Android's controller list changed: a controller came or went.
    pub(super) fn controllers_changed(&mut self, devices: Vec<Device>) {
        let gone: Vec<Device> = self.pad_devices.iter()
            .filter(|old| !devices.iter().any(|d| d.id == old.id)).cloned().collect();
        // A controller gone leaves no stick pushed (the others send theirs
        // again as soon as they move).
        if !gone.is_empty() { crate::game::clear_sticks(); }
        for device in &gone { self.stick_ways.remove(&device.id); }
        let mut remembered = false;
        for device in &devices {
            if device.fp == BUILTIN { remembered |= self.controls.adopt_own(&device.own); }
            remembered |= self.controls.remember(device);
        }
        if remembered { self.persist_controls(); }
        let moment = self.controls_moment();
        self.pad_devices = devices;
        // The handheld's own six buttons play the Mega Drive's by name.
        self.controls.builtin_six = self.pad_devices.iter()
            .any(|d| d.fp == controls::BUILTIN && d.six_buttons());
        self.refresh_sticks();
        for device in gone {
            for sink in self.pad_held.drop_device(device.id) {
                match sink {
                    Sink::Slot(slot) => self.handle(Input::Key(slot, false)),
                    Sink::Port2(slot) => self.release_port2(slot),
                    Sink::Player34(player, slot) => self.more_players.let_go(player, controls_mask(slot)),
                    Sink::Nowhere => {}
                }
            }
            if self.pad_connected(&device.fp) { continue; }
            let Some(port) = self.controls.port_of(&device.fp) else { continue };
            if !moment.playing || (port == 1 && !moment.second_player) { continue; }
            // Pause, as the slot. button does: nobody plays on without a controller.
            self.buttons = 0;
            self.buttons2 = 0;
            self.game_accum = 0.0;
            AUDIO.lock().unwrap_or_else(|e| e.into_inner()).clear();
            self.reset_time_controls();
            RUMBLE_STRENGTH.store(0, Ordering::Release);
            self.overlay = ShelfOverlay::GameMenu { row: 0 };
            set_message(format!("Controller {} disconnected.", port + 1));
        }
    }

    /// Keys of Settings > Controls and its Port pages.
    pub(super) fn controls_menu_key(&mut self, code: i32) {
        // A Map or Detect takes the next button itself (pad_key).
        if self.controls_listen.is_some() { return; }
        let now = self.controls_now();
        match self.overlay {
            ShelfOverlay::ControlsSettings { row } => match code {
                19 | 20 | 102 | 103 => self.overlay = ShelfOverlay::ControlsSettings {
                    row: move_menu_row(row, code, controls_rows(), self.menu_repeat_dispatch),
                },
                96 if row < PORTS => self.overlay = ShelfOverlay::ControlsPort { port: row, row: 0 },
                96 if row == PORTS => self.overlay = ShelfOverlay::Hotkeys { row: 0 },
                21 | 22 | 96 if row == PORTS + 1 => {
                    self.controls.menu_swap_ab = !self.controls.menu_swap_ab;
                    self.persist_controls();
                    self.publish_menu_keys();
                }
                // Touchscreen: swipe the shelf, tap or pull down the middle
                // cart (Siham 2026-11-16, off by default); only on a
                // handheld with a touchscreen (beta41).
                21 | 22 | 96 if row == PORTS + 2 && has_touchscreen() => {
                    self.settings.touchscreen = !self.settings.touchscreen;
                    self.persist_settings();
                }
                96 => {
                    self.controls.reset_all();
                    self.persist_controls();
                    set_message("Controls reset to default.".into());
                }
                97 => self.overlay = ShelfOverlay::Settings { row: 4 },
                108 => self.overlay = ShelfOverlay::None,
                _ => {}
            },
            ShelfOverlay::ControlsPort { port, row } => {
                let fp = self.controls.on_port(port).map(str::to_owned);
                let rows = self.port_rows_of(port);
                let line = rows.get(row).copied().unwrap_or(PortRow::Controller);
                match (code, line) {
                    (19 | 20 | 102 | 103, _) => self.overlay = ShelfOverlay::ControlsPort {
                        port, row: move_menu_row(row, code, rows.len(), self.menu_repeat_dispatch),
                    },
                    (21 | 22, PortRow::Controller) => {
                        let connected = self.connected_fps();
                        self.controls.cycle(port, code == 22, &connected);
                        self.persist_controls();
                        let rows = self.port_rows_of(port);
                        self.overlay = ShelfOverlay::ControlsPort { port, row: row.min(rows.len() - 1) };
                    }
                    (96, PortRow::Controller) => {
                        self.controls_listen = Some(Listen::Controller {
                            port, until: now + controls::LISTEN_MS,
                        });
                    }
                    (96, PortRow::Button(button)) => match fp.as_deref() {
                        Some(fp) if self.pad_connected(fp) => {
                            self.controls_listen = Some(Listen::Key {
                                port, button, until: now + controls::LISTEN_MS,
                            });
                        }
                        _ => set_message("Turn on the controller first.".into()),
                    },
                    (100, PortRow::Button(button)) => if let Some(fp) = fp.as_deref() {
                        if self.controls.pad_mut(fp).clear(button) {
                            self.persist_controls();
                        } else {
                            set_message(format!("Menus need {}. Map it to another key.",
                                controls::BUTTONS[button].0));
                        }
                    },
                    (21 | 22 | 96, PortRow::Stick) => if let Some(fp) = fp.as_deref() {
                        let pad = self.controls.pad_mut(fp);
                        pad.stick_off = !pad.stick_off;
                        self.persist_controls();
                    },
                    (96, PortRow::Reset) => if let Some(fp) = fp.as_deref() {
                        self.controls.pad_mut(fp).reset();
                        self.persist_controls();
                        set_message(format!("Port {} reset to default.", port + 1));
                    },
                    (97, _) => self.overlay = ShelfOverlay::ControlsSettings { row: port },
                    (108, _) => self.overlay = ShelfOverlay::None,
                    _ => {}
                }
            }
            ShelfOverlay::LayoutPorts { platform, game, row } => {
                let system = Self::system_key(platform);
                let ports = if controls::takes_port2(system) { 2 } else { 1 };
                match code {
                    19 | 20 | 102 | 103 => self.overlay = ShelfOverlay::LayoutPorts {
                        platform, game, row: move_menu_row(row, code, ports + 1, self.menu_repeat_dispatch),
                    },
                    96 if row < ports => self.overlay = ShelfOverlay::LayoutPort {
                        platform, game, port: row, row: 0,
                    },
                    96 => {
                        match (game, self.game_key()) {
                            (true, Some(key)) => {
                                self.controls.reset_game(&key);
                                self.reset_game_touch();
                            }
                            _ => for port in 0..PORTS {
                                self.controls.reset_layout(&Scope::System(system), port);
                            },
                        }
                        self.persist_controls();
                        set_message("Controls reset to default.".into());
                    }
                    97 => self.overlay = self.layout_exit(platform, game),
                    108 if !game => self.overlay = ShelfOverlay::None,
                    _ => {}
                }
            }
            ShelfOverlay::LayoutPort { platform, game, port, row } => {
                let scope = self.layout_scope(platform, game);
                let rows = self.layout_rows_of(scope.system(), port, game);
                let line = rows.get(row).copied().unwrap_or(LayoutRow::Reset);
                let default_xy = self.default_xy(game);
                match (code, line) {
                    (19 | 20 | 102 | 103, _) => self.overlay = ShelfOverlay::LayoutPort {
                        platform, game, port, row: move_menu_row(row, code, rows.len(), self.menu_repeat_dispatch),
                    },
                    (96, LayoutRow::Button(button)) => match self.controls.on_port(port) {
                        Some(fp) if self.pad_connected(fp) => {
                            self.controls_listen = Some(Listen::Console {
                                port, button, until: now + controls::LISTEN_MS,
                            });
                        }
                        _ => set_message(format!("Choose Port {}'s controller first.", port + 1)),
                    },
                    (100, LayoutRow::Button(button)) => {
                        self.controls.clear_console(&scope, port, button);
                        self.persist_controls();
                    }
                    (21 | 22 | 96, LayoutRow::Xy) => {
                        self.controls.cycle_xy(&scope, port, code != 21, default_xy);
                        self.persist_controls();
                    }
                    (21 | 22 | 96, LayoutRow::Cz) => {
                        self.controls.cycle_cz(&scope, port, code != 21);
                        self.persist_controls();
                    }
                    (21 | 22 | 96, LayoutRow::Shoulders) => {
                        self.controls.cycle_shoulders(&scope, port, code != 21);
                        self.persist_controls();
                    }
                    (21 | 22 | 96, LayoutRow::Ax) => {
                        self.controls.cycle_ax(&scope, port, code != 21);
                        self.persist_controls();
                    }
                    (21 | 22 | 96, LayoutRow::Dpad) => {
                        let stick = !self.stickless(port);
                        self.controls.toggle_dpad(&scope, port, stick);
                        self.persist_controls();
                    }
                    (21 | 22 | 96, LayoutRow::Touch) =>
                        self.change_game_screen_or_gameplay(crate::settings::N64_TOUCH_KEY, code != 21),
                    (96, LayoutRow::Reset) => {
                        self.controls.reset_layout(&scope, port);
                        if touch_row(scope.system(), port, game, touch_plays()) { self.reset_game_touch(); }
                        self.persist_controls();
                        set_message(format!("Port {} reset to default.", port + 1));
                    }
                    (97, _) if !controls::takes_port2(scope.system()) =>
                        self.overlay = self.layout_exit(platform, game),
                    (97, _) => self.overlay = ShelfOverlay::LayoutPorts { platform, game, row: port },
                    (108, _) if !game => self.overlay = ShelfOverlay::None,
                    _ => {}
                }
            }
            ShelfOverlay::Hotkeys { row } => {
                let rows = controls::hotkey_rows();
                match (code, rows.get(row).copied().unwrap_or(HotkeyRow::Reset)) {
                    (19 | 20 | 102 | 103, _) => self.overlay = ShelfOverlay::Hotkeys {
                        row: move_menu_row(row, code, rows.len(), self.menu_repeat_dispatch),
                    },
                    (21 | 22, HotkeyRow::Button) => {
                        self.controls.hotkeys.cycle_button(code != 21);
                        self.persist_controls();
                    }
                    // Map (#158): the next button pressed is the Hotkey Button.
                    (96, HotkeyRow::Button) => {
                        self.hk_listen_mod = false;
                        self.controls_listen = Some(Listen::HotkeyButton { until: now + controls::LISTEN_MS });
                    }
                    (96 | 100, HotkeyRow::Action(action)) if action.fixed() => {
                        set_message(format!("{} is always {}.", action.label(),
                            self.controls.hotkeys.label(action)));
                    }
                    (96, HotkeyRow::Action(action)) => {
                        self.hk_listen_mod = false;
                        self.controls_listen = Some(Listen::Hotkey { action, until: now + controls::LISTEN_MS });
                    }
                    (100, HotkeyRow::Action(action)) => {
                        self.controls.hotkeys.clear(action);
                        self.persist_controls();
                    }
                    (96, HotkeyRow::Reset) => {
                        self.controls.hotkeys = Default::default();
                        self.persist_controls();
                        set_message("Hotkeys reset to default.".into());
                    }
                    (97, _) => self.overlay = ShelfOverlay::ControlsSettings { row: PORTS },
                    (108, _) => self.overlay = ShelfOverlay::None,
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// Rows, selection and scroll of the Controls page on screen, if any.
    fn controls_lines(&self) -> Option<(String, Vec<ControlsLine>, usize, Vec<(&'static str, &'static str)>)> {
        let now = self.controls_now();
        let line = |label: &str, value: String, cycles: bool| ControlsLine {
            label: label.to_owned(), value, cycles, lit: true, opens: false,
        };
        let dim = |mut line: ControlsLine, lit: bool| { line.lit = lit; line };
        let opening = |mut line: ControlsLine, opens: bool| { line.opens = opens; line };
        match self.overlay {
            ShelfOverlay::ControlsSettings { row } => Some(("CONTROLS".into(), [
                line("Port 1", self.pad_name(self.controls.on_port(0)), false),
                line("Port 2", self.pad_name(self.controls.on_port(1)), false),
                opening(line("Hotkeys", String::new(), false), true),
                line("Swap Menu A/B", if self.controls.menu_swap_ab { "ON" } else { "OFF" }.into(), true),
            ].into_iter().chain(has_touchscreen().then(||
                line("Touchscreen", if self.settings.touchscreen { "On" } else { "Off" }.into(), true)))
            .chain([line("Reset to Default", String::new(), false)]).collect(),
            row, vec![("A", "Select"), ("B", "Back")])),
            ShelfOverlay::ControlsPort { port, row } => {
                let fp = self.controls.on_port(port);
                let pad = fp.map(|fp| self.controls.pad(fp)).unwrap_or_default();
                let listen = self.controls_listen;
                let stickless = !fp.is_some_and(|fp| has_stick(&self.controls, &self.pad_devices, fp));
                let lines: Vec<ControlsLine> = self.port_rows_of(port).into_iter().map(|item| match item {
                    PortRow::Controller => line("Controller", match listen {
                        Some(l @ Listen::Controller { .. }) =>
                            format!("Press any button... {}", l.seconds_left(now)),
                        _ => self.pad_name(fp),
                    }, true),
                    PortRow::Button(button) => line(controls::BUTTONS[button].0, match listen {
                        Some(l @ Listen::Key { button: b, .. }) if b == button =>
                            format!("Press a button... {}", l.seconds_left(now)),
                        _ => pad.bind(button).map_or_else(|| "None".into(), |code| controls::key_name_on(code, stickless)),
                    }, false),
                    PortRow::Stick => line("Left Stick",
                        if pad.stick_off { "Off".into() } else { "D-Pad".into() }, true),
                    PortRow::Reset => line("Reset to Default", String::new(), false),
                }).collect();
                let item = self.port_rows_of(port).get(row).copied();
                let hints = match (listen, item) {
                    (Some(_), _) => vec![("SLOT", "Cancel")],
                    (None, Some(PortRow::Controller)) => vec![("SWAP", "Change"), ("A", "Detect"), ("B", "Back")],
                    (None, Some(PortRow::Button(_))) => vec![("A", "Map"), ("Y", "Clear"), ("B", "Back")],
                    (None, Some(PortRow::Stick)) => vec![("SWAP", "Change"), ("B", "Back")],
                    _ => vec![("A", "Select"), ("B", "Back")],
                };
                Some((format!("PORT {}", port + 1), lines, row, hints))
            }
            ShelfOverlay::LayoutPorts { platform, game, row } => {
                let system = Self::system_key(platform);
                let mut lines = vec![line("Port 1", String::new(), false)];
                if controls::takes_port2(system) { lines.push(line("Port 2", String::new(), false)); }
                lines.push(line("Reset to Default", String::new(), false));
                let heading = if game { "GAME CONTROLS".to_owned() }
                    else { format!("{} CONTROLS", platform.name().to_uppercase()) };
                Some((heading, lines, row, vec![("A", "Select"), ("B", "Back")]))
            }
            ShelfOverlay::LayoutPort { platform, game, port, row } => {
                let scope = self.layout_scope(platform, game);
                let system = scope.system();
                let listen = self.controls_listen;
                let default_xy = self.default_xy(game);
                let rows = self.layout_rows_of(system, port, game);
                let own_dpad = self.controls.own_dpad(&scope, port).0.unwrap_or(!self.stickless(port));
                let lines: Vec<ControlsLine> = rows.iter().map(|item| match *item {
                    LayoutRow::Button(button) => {
                        let (source, own) = self.controls.source(&scope, port, button);
                        // Without a right stick, R2 holds the N64's C buttons.
                        let value = match (controls::n64_c(system, button), source) {
                            (Some(c), controls::Source::Stick(way)) if way == controls::RIGHT_STICK + c as u8
                                && self.stickless(port) => controls::n64_c_held(c),
                            (_, controls::Source::Button(slot)) if !self.stickless(port) =>
                                controls::dpad_name(slot, self.left_stick_ways(&scope, port, own_dpad))
                                    .unwrap_or_else(|| controls::source_name(system, source)),
                            _ => controls::source_name(system, source),
                        };
                        let name = controls::row_name(system, button, own_dpad);
                        match listen {
                            Some(l @ Listen::Console { button: b, .. }) if b == button =>
                                line(name, format!("Press a button... {}", l.seconds_left(now)), false),
                            _ => dim(line(name, value.into(), false), own),
                        }
                    }
                    LayoutRow::Xy => {
                        let (role, own) = self.controls.xy(&scope, port, default_xy);
                        dim(line("X / Y", controls::role_label(system, role.label()).into(), true), own)
                    }
                    LayoutRow::Cz => {
                        let (role, own) = self.controls.cz(&scope, port);
                        dim(line("C / Z", controls::role_label(system, role.cz_label()).into(), true), own)
                    }
                    LayoutRow::Shoulders => {
                        let (role, own) = self.controls.shoulders(&scope, port);
                        dim(line("L1 / R1", controls::role_label(system, role.label()).into(), true), own)
                    }
                    LayoutRow::Ax => {
                        let (role, own) = self.controls.ax(&scope, port);
                        dim(line("A / X", role.label().into(), true), own)
                    }
                    LayoutRow::Dpad => {
                        let (_, own) = self.controls.own_dpad(&scope, port);
                        dim(line("D-Pad", if own_dpad { "N64 D-Pad" } else { "Stick" }.into(), true), own)
                    }
                    LayoutRow::Touch => {
                        use crate::settings::TouchControl;
                        let value = match self.game_settings().n64_touch_control() {
                            TouchControl::Stick => "Stick",
                            TouchControl::Dpad => "D-Pad",
                            TouchControl::Off => "Off",
                        };
                        let own = self.game_emulation.is_some_and(|profile| profile.n64_touch_override.is_some());
                        dim(line("Touch Control", value.into(), true), own)
                    }
                    LayoutRow::Reset => line("Reset to Default", String::new(), false),
                }).collect();
                let hints = match (listen, rows.get(row)) {
                    (Some(_), _) => vec![("SLOT", "Cancel")],
                    (None, Some(LayoutRow::Button(_))) => vec![("A", "Map"), ("Y", "Clear"), ("B", "Back")],
                    (None, Some(LayoutRow::Xy | LayoutRow::Cz | LayoutRow::Shoulders
                        | LayoutRow::Ax | LayoutRow::Dpad | LayoutRow::Touch)) => vec![("SWAP", "Change"), ("B", "Back")],
                    _ => vec![("A", "Select"), ("B", "Back")],
                };
                let single = !controls::takes_port2(system);
                let heading = match (game, single) {
                    (true, true) => "GAME CONTROLS".to_owned(),
                    (true, false) => format!("GAME PORT {}", port + 1),
                    (false, true) => format!("{} CONTROLS", platform.name().to_uppercase()),
                    (false, false) => format!("{} PORT {}", platform.name().to_uppercase(), port + 1),
                };
                Some((heading, lines, row, hints))
            }
            ShelfOverlay::Hotkeys { row } => {
                let hk = &self.controls.hotkeys;
                let listen = self.controls_listen;
                let rows = controls::hotkey_rows();
                let lines: Vec<ControlsLine> = rows.iter().map(|item| match *item {
                    HotkeyRow::Button => line("Hotkey Button", match listen {
                        Some(l @ Listen::HotkeyButton { .. }) =>
                            format!("Press a button... {}", l.seconds_left(now)),
                        _ => hk.button_name().into(),
                    }, true),
                    HotkeyRow::Action(action) if action.fixed() =>
                        dim(line(action.label(), if action == Action::FastForward && !self.right_stick() {
                            hk.n64_fast_forward()
                        } else { hk.label(action) }, false), false),
                    HotkeyRow::Action(action) => line(action.label(), match listen {
                        Some(l @ Listen::Hotkey { action: a, .. }) if a == action =>
                            if self.hk_listen_mod {
                                format!("{} + ... {}", hk.button_name(), l.seconds_left(now))
                            } else {
                                format!("Press the keys... {}", l.seconds_left(now))
                            },
                        _ => hk.label(action),
                    }, false),
                    HotkeyRow::Reset => line("Reset to Default", String::new(), false),
                }).collect();
                let hints = match (listen, rows.get(row)) {
                    (Some(_), _) => vec![("SLOT", "Cancel")],
                    (None, Some(HotkeyRow::Button)) => vec![("SWAP", "Change"), ("A", "Map"), ("B", "Back")],
                    (None, Some(HotkeyRow::Action(a))) if a.fixed() => vec![("B", "Back")],
                    (None, Some(HotkeyRow::Action(_))) => vec![("A", "Map"), ("Y", "Clear"), ("B", "Back")],
                    _ => vec![("A", "Select"), ("B", "Back")],
                };
                Some(("HOTKEYS".to_owned(), lines, row, hints))
            }
            ShelfOverlay::Organizer { row } => {
                let (heading, rows, row, hints) = self.organizer_lines(row);
                let lines = rows.into_iter().map(|(label, value, lit, cycles, opens)|
                    opening(dim(line(&label, value, cycles), lit), opens)).collect();
                Some((heading, lines, row, hints))
            }
            ShelfOverlay::PauseMachineSettings { row } => {
                use super::machine_ui::MachineRow;
                let (Some(game), rows) = (self.game.as_ref(), self.machine_rows()) else { return None };
                let lines = rows.iter().map(|item| match item {
                    MachineRow::Switch(switch) => {
                        let value = game.machine_value(switch);
                        use crate::machine::said;
                        dim(line(&said(&switch.name), said(value), true), value != switch.factory)
                    }
                    MachineRow::Factory => line("Reset to Default", String::new(), false),
                    MachineRow::Restart => line("Restart Game", "To Apply".into(), false),
                }).collect();
                let hints = match rows.get(row) {
                    Some(MachineRow::Switch(_)) => vec![("SWAP", "Change"), ("B", "Back")],
                    _ => vec![("A", "Select"), ("B", "Back")],
                };
                Some(("MACHINE".to_owned(), lines, row, hints))
            }
            ShelfOverlay::Cheats { row } => {
                use super::cheats_ui::CheatRow;
                let rows = self.cheat_rows();
                let source = self.cheat_sources.get(self.cheat_source);
                let lines: Vec<ControlsLine> = rows.iter().map(|item| match *item {
                    CheatRow::Cheat(index) if !menu_look::row_near(index, self.menu_scroll_y, row) =>
                        line("", String::new(), false),
                    CheatRow::Cheat(index) => {
                        // The whole name: too long for its row, it scrolls.
                        let name = source.and_then(|s| s.cheats.get(index)).map_or("", |c| &c.desc);
                        let on = self.cheat_is_on(index);
                        dim(line(name, if on { "ON" } else { "OFF" }.into(), false), on)
                    }
                    CheatRow::Empty => dim(line("No cheats for this game", String::new(), false), false),
                }).collect();
                let any_on = self.game.as_ref().is_some_and(|game| !game.cheats().is_empty());
                let mut hints = match rows.get(row) {
                    Some(CheatRow::Cheat(_)) => vec![("A", "On / Off")],
                    _ => Vec::new(),
                };
                if self.cheat_sources.len() > 1 { hints.push(("L1 R1", "File")); }
                if any_on { hints.push(("Y", "All Off")); }
                hints.push(("B", "Back"));
                // The file shown, in the title: "CHEATS · GAME GENIE".
                let heading = match source {
                    Some(source) if self.cheat_sources.len() > 1 =>
                        format!("CHEATS  ·  {}", source.label.to_uppercase()),
                    _ => "CHEATS".to_owned(),
                };
                Some((heading, lines, row, hints))
            }
            _ => None,
        }
    }

    /// The cache key of a face: dim text is another face.
    pub(super) fn face_key(text: &str, lit: bool) -> String {
        if lit { text.to_owned() } else { format!("\u{1}{text}") }
    }

    /// Forgets every face; the next ones reuse their textures.
    fn spare_controls_faces(&mut self) {
        let reuse: Vec<slot_gfx::TexId> = self.controls_faces.drain().map(|(_, (tex, _, _))| tex).collect();
        self.controls_spare_faces.extend(reuse);
    }

    /// A face up to `max_w` pixels wide (RomM's INFO card, drawn small).
    pub(super) fn wide_face_key(text: &str, lit: bool) -> String {
        format!("\u{2}{}", Self::face_key(text, lit))
    }
    pub(super) fn controls_face_within(&mut self, text: &str, lit: bool, max_w: u32) {
        let key = Self::wide_face_key(text, lit);
        if text.is_empty() || self.controls_faces.contains_key(&key) { return; }
        if self.controls_faces.len() > CONTROLS_FACES { self.spare_controls_faces(); }
        let face = slot_ui::quick_value_face_within(text, lit, max_w);
        let tex = match self.controls_spare_faces.pop() {
            Some(tex) => { self.gpu.update_face(tex, &face); tex }
            None => self.gpu.create_face(&face),
        };
        self.controls_faces.insert(key, (tex, face.w, face.h));
    }

    pub(super) fn controls_face(&mut self, text: &str, lit: bool) {
        let key = Self::face_key(text, lit);
        if text.is_empty() || self.controls_faces.contains_key(&key) { return; }
        // Countdowns and names make a few dozen faces at most; start over
        // rather than grow if a session somehow makes many more.
        if self.controls_faces.len() > CONTROLS_FACES { self.spare_controls_faces(); }
        let face = quick_value_face(text, lit);
        let tex = match self.controls_spare_faces.pop() {
            Some(tex) => { self.gpu.update_face(tex, &face); tex }
            None => self.gpu.create_face(&face),
        };
        self.controls_faces.insert(key, (tex, face.w, face.h));
    }

    pub(super) fn controls_hint(&mut self, key: &'static str, label: &'static str) -> (slot_gfx::TexId, u32) {
        if let Some(&hint) = self.controls_hint_faces.get(&(key, label)) { return hint; }
        // A key with no word: the controller's button alone (L1 and R1 beside
        // the system tabs, Siham 2026-11-10).
        let face = if key == "SWAP" { arrows_hint_face(label) }
            else if label.is_empty() { slot_ui::key_art(key).unwrap_or_else(|| hint_face(key, label)) }
            else { hint_face(key, label) };
        let hint = (self.gpu.create_face(&face), face.w);
        self.controls_hint_faces.insert((key, label), hint);
        let spec = if key == "SWAP" { menu_look::HintSpec::Arrows(label.into()) }
            else if label.is_empty() && slot_ui::key_art(key).is_some() { menu_look::HintSpec::Art(key.into()) }
            else { menu_look::HintSpec::Key(key.into(), label.into()) };
        self.register_ink_hint(hint.0, spec);
        hint
    }

    /// Before drawing: end a Map or Detect that waited too long, and make
    /// the faces of the Controls page on screen.
    pub(super) fn prepare_controls(&mut self) {
        let now = self.controls_now();
        if self.controls_listen.is_some_and(|l| now >= l.until()) { self.controls_listen = None; }
        if !matches!(self.overlay, ShelfOverlay::ControlsSettings { .. } | ShelfOverlay::ControlsPort { .. }
            | ShelfOverlay::LayoutPort { .. } | ShelfOverlay::Hotkeys { .. }) {
            self.controls_listen = None;
        }
        let Some((heading, lines, selected, hint_keys)) = self.controls_lines() else {
            self.controls_view = ControlsView::default();
            return;
        };
        // Start over before this page's faces, never between two of them:
        // the ones already made would be missing on screen.
        if self.controls_faces.len() > CONTROLS_FACES - 100 { self.spare_controls_faces(); }
        self.controls_face(&heading, true);
        let scroll = self.menu_scroll_y;
        for (_, line) in lines.iter().enumerate()
            .filter(|(i, _)| menu_look::row_near(*i, scroll, selected)) {
            self.controls_face(&line.label, true);
            self.controls_face(&line.value, line.lit);
        }
        let mut hints: Vec<(slot_gfx::TexId, u32)> = hint_keys.iter().map(|&(k, l)| self.controls_hint(k, l)).collect();
        // A narrow screen drops B, then A: Cheats keeps A On / Off
        // (Siham 2026-11-09).
        let mut keys = hint_keys.clone();
        for dropped in ["B", "A"] {
            if !legend_too_wide(&hints) { break; }
            while let Some(i) = keys.iter().position(|&(k, _)| k == dropped) { keys.remove(i); hints.remove(i); }
        }
        self.controls_view = ControlsView { heading, lines, selected, hints };
    }

    /// What the page on screen says, "label=value" a row.
    #[cfg(test)]
    pub(super) fn page_words(&self) -> Vec<String> {
        self.controls_view.lines.iter().map(|line| format!("{}={}", line.label, line.value)).collect()
    }

    /// The menu cursor's page kind, selected row and rows.
    pub(super) fn controls_cursor(&self) -> Option<(u8, usize, usize)> {
        let rows = self.controls_view.lines.len();
        match self.overlay {
            // Its five rows (Touchscreen since 2.4.1): the cursor stood
            // between two of them with the old count (Siham 2026-11-17).
            ShelfOverlay::ControlsSettings { row } => Some((18, row, rows.max(1))),
            ShelfOverlay::Hotkeys { row } if rows > 0 => Some((24, row, rows)),
            ShelfOverlay::ControlsPort { port, row } if rows > 0 => Some((19 + port as u8, row, rows)),
            ShelfOverlay::LayoutPorts { row, .. } => Some((21, row, rows)),
            ShelfOverlay::LayoutPort { port, row, .. } if rows > 0 => Some((22 + port as u8, row, rows)),
            ShelfOverlay::Cheats { row } if rows > 0 => Some((26, row, rows)),
            ShelfOverlay::Organizer { row } if rows > 0 => Some((27, row, rows)),
            ShelfOverlay::PauseMachineSettings { row } if rows > 0 => Some((28, row, rows)),
            _ => None,
        }
    }

    pub(super) fn draw_controls(&self, out: &mut Vec<Draw>) {
        let view = &self.controls_view;
        let count = view.lines.len();
        let shown = count.min(controls::VISIBLE_ROWS);
        let top = settings_row_top(shown);
        // Opaque on the shelf; the paused game and the slot in a game.
        self.draw_menu_ground(top, out);
        let fade = slot_ui::ease((self.menu_opened.elapsed().as_secs_f32() / 0.16).clamp(0.0, 1.0));
        let face = |text: &str, lit: bool| self.controls_faces.get(&Self::face_key(text, lit)).copied();
        let width = out_w() as f32;
        self.draw_menu_cursor(top, view.selected, count, width - PILL_RIGHT, fade, out);
        // The marquee's page, apart from the settings pages' headings.
        let page = 1000 + self.controls_cursor().map_or(0, |c| c.0 as usize);
        for (i, line) in view.lines.iter().enumerate() {
            let Some((dy, shows)) = self.menu_row_place(i, count) else { continue };
            let y = top + dy + 8.0 + (1.0 - fade) * 8.0;
            let chosen = i == view.selected;
            let rest = if chosen { 1.0 } else { menu_look::ROW_REST };
            let mut label_room = width - 70.0;
            let right = width - 34.0;
            let value_face = face(&line.value, line.lit);
            let label_face = face(&line.label, true);
            // Every row at one size (Siham 2026-11-19: rows of different
            // sizes looked wrong): a few pixels too long gives way a touch
            // (6 % at most), longer scrolls while chosen, cut with a fade
            // otherwise. A label of a few words (Port 1, Save and Eject)
            // stays whole and its value scrolls, as on the settings pages;
            // a long one (a cheat's name) scrolls beside a value taking at
            // most 55 % of the width (Siham 2026-11-19).
            let fit_by = |w: f32, room: f32, most: f32| if w * 0.79 > room && w * 0.79 * most <= room { room / w } else { 0.79 };
            let fit = |w: f32, room: f32| fit_by(w, room, 0.94);
            let pad = slot_ui::MENU_PAD as f32 * 0.79;
            let label_w = label_face.map_or(0.0, |(_, w, _)| w as f32 * 0.79);
            let short_label = label_w <= width * 0.6;
            if let Some((tex, w, h)) = value_face {
                let carets = chosen && line.cycles;
                let caret = if carets { self.setting_carets[0].1 as f32 + 8.0 } else { 0.0 };
                let window = if short_label {
                    (right - if carets { 22.0 } else { 0.0 } - (37.0 + label_w - pad + 18.0 + caret)).max(60.0)
                } else { width * 0.55 };
                // A value up to 10 % smaller (Siham 2026-11-19).
                let scale = fit_by(w as f32, window, 0.9);
                let vw = w as f32 * scale;
                let shown = vw.min(window);
                let x = right - shown - if carets { 22.0 } else { 0.0 };
                // The faces' clear margins (MENU_PAD) need no room.
                label_room = (x - 37.0 - 18.0 + slot_ui::MENU_PAD as f32 * 0.79
                    - if carets { self.setting_carets[0].1 as f32 + 8.0 } else { 0.0 }).max(80.0);
                let vy = y + h as f32 * (0.79 - scale) / 2.0;
                let alpha = fade * shows * rest;
                if vw <= window {
                    out.push(Draw::Tex { x, y: vy, w: vw, h: h as f32 * scale, tex, alpha });
                } else {
                    let travel = vw - window;
                    let shift = if chosen { self.marquee_offset((page + 500, i), travel) } else { 0.0 };
                    out.push(Draw::Span(Some(slot_gfx::Span {
                        left: x, right: x + window,
                        feather_left: shift.min(18.0), feather_right: (travel - shift).min(18.0),
                    })));
                    out.push(Draw::Tex { x: x - shift, y: vy, w: vw, h: h as f32 * scale, tex, alpha });
                    out.push(Draw::Span(None));
                }
                if carets {
                    let (left, lw, lh) = self.setting_carets[0];
                    let (right_tex, rw, rh) = self.setting_carets[1];
                    let y = self.caret_y(y, 0.79);
                    out.push(Draw::Tex { x: x - lw as f32 - 8.0, y, w: lw as f32, h: lh as f32,
                        tex: left, alpha: fade * shows });
                    out.push(Draw::Tex { x: right - rw as f32, y, w: rw as f32, h: rh as f32,
                        tex: right_tex, alpha: fade * shows });
                }
            }
            if line.opens {
                let (tex, w, h) = self.menu_opens;
                let w = w as f32 * 0.79;
                out.push(Draw::Tex {
                    x: (width - PILL_RIGHT - 14.0 - w).round(), y, w, h: h as f32 * 0.79, tex,
                    alpha: fade * shows * if chosen { 1.0 } else { 0.4 },
                });
                label_room -= w;
            }
            if let Some((tex, w, h)) = label_face {
                let k = fit(w as f32, label_room);
                let (lw, lh) = (w as f32 * k, h as f32 * k);
                let y = y + h as f32 * (0.79 - k) / 2.0;
                let alpha = fade * shows * rest;
                if lw <= label_room {
                    out.push(Draw::Tex { x: 37.0, y, w: lw, h: lh, tex, alpha });
                } else {
                    let travel = lw - label_room;
                    let shift = if chosen { self.marquee_offset((page, i), travel) } else { 0.0 };
                    out.push(Draw::Span(Some(slot_gfx::Span {
                        left: 37.0, right: 37.0 + label_room,
                        feather_left: shift.min(18.0), feather_right: (travel - shift).min(18.0),
                    })));
                    out.push(Draw::Tex { x: 37.0 - shift, y, w: lw, h: lh, tex, alpha });
                    out.push(Draw::Span(None));
                }
            }
        }
        // The rows slide under the title and the legend.
        self.draw_menu_bands(top, count, out);
        self.draw_menu_scrollbar(top, count, fade, out);
        self.draw_menu_header(self.controls_path(), face(&view.heading, true), fade, out);
        // The legend, under its own band.
        out.push(Draw::Rect { x: 0.0, y: 420.0, w: width, h: 60.0, colour: menu_ground() });
        for (tex, w, x) in centred_hints(&view.hints, LEGEND_GAP) {
            out.push(Draw::Tex { x, y: self.legend_y(), w: w as f32, h: HINT_H as f32, tex, alpha: fade });
        }
    }
}

/// A slot. button's bit in a joypad mask (the same buttons as Port 1).
fn controls_mask(slot: i32) -> u16 { super::controls(slot) }

/// L2 or R2 as an arcade game reads it.
fn trigger_bit(code: i32) -> u16 { if code == 104 { controls::bit::L2 } else { controls::bit::R2 } }

/// Whether the handheld has a touchscreen (Android's input devices, read
/// at start; true until known, so the option never hides by mistake).
pub(super) fn has_touchscreen() -> bool {
    super::HAS_TOUCHSCREEN.load(Ordering::Acquire)
}

/// The same from what is known: a model without any (a button of its own
/// that plays L3 or R3 gives it none), what Android says, one pressed.
fn sticks_here(without: bool, reported: bool, pressed: bool) -> bool {
    !without && (reported || pressed)
}

/// Whether the handheld's own controls have a stick (refresh_sticks).
pub(super) fn handheld_sticks() -> bool {
    super::HANDHELD_STICKS.load(Ordering::Acquire)
}

/// Whether a finger on the screen can play for the stick or the D-pad: a
/// handheld with a stick needs none.
pub(super) fn touch_plays() -> bool { has_touchscreen() && !handheld_sticks() }

/// Touch Control's row: an N64 game's Port 1 page (a finger plays for the
/// first player), beside its D-Pad. The system's is on its own page.
fn touch_row(system: &str, port: usize, game: bool, plays: bool) -> bool {
    game && port == 0 && system == "n64" && plays
}

/// Whether the handheld or a connected controller has a stick.
pub(super) fn any_stick() -> bool {
    super::ANY_STICK.load(Ordering::Acquire)
}

/// Whether a controller has a stick: the handheld's own (refresh_sticks),
/// or one Android says has L3 and R3.
fn has_stick(controls: &controls::Controls, devices: &[Device], fp: &str) -> bool {
    if fp == BUILTIN { controls.hotkeys.sticks } else { devices.iter().any(|d| d.fp == fp && d.sticks) }
}

/// Whether Port 1's controller is connected (the handheld's own always is).
fn port1_connected(controls: &controls::Controls, devices: &[Device]) -> bool {
    controls.on_port(0).is_none_or(|fp| fp == BUILTIN || devices.iter().any(|d| d.fp == fp))
}

/// The N64 players (Port 1, Port 2, players 3 and 4) whose controller has
/// a stick.
pub(super) fn stick_pads(controls: &controls::Controls, devices: &[Device],
    more: &more_players::MorePlayers) -> [bool; 4]
{
    let port1 = port1_connected(controls, devices);
    [controls.playing_on(0, port1), controls.playing_on(1, port1),
        more.controller(0), more.controller(1)]
        .map(|fp| has_stick(controls, devices, fp))
}

/// Rows of Settings > Controls: two ports, Hotkeys, Touchscreen on a
/// touchscreen handheld, Reset to Default.
fn controls_rows() -> usize {
    if has_touchscreen() { 6 } else { 5 }
}

#[cfg(test)]
mod touch_row_tests {
    use super::touch_row;

    #[test]
    fn an_n64_games_port_1_controls_have_touch_control() {
        assert!(touch_row("n64", 0, true, true));
        assert!(!touch_row("n64", 1, true, true), "a finger plays for the first player");
        assert!(!touch_row("n64", 0, false, true), "the system's is on its own page");
        assert!(!touch_row("gba", 0, true, true));
        assert!(!touch_row("n64", 0, true, false), "a stick needs no finger");
        let (rows, _) = crate::runtime::pause_gameplay_page(None, slot_store::Platform::N64);
        assert!(!rows.contains(&215), "not in Gameplay too");
    }
}

#[cfg(test)]
mod stick_pad_tests {
    use super::{more_players::MorePlayers, stick_pads};
    use crate::controls::{Controls, Device};

    #[test]
    fn the_d_pad_moves_the_player_on_handhelds_without_sticks() {
        for model in ["Retroid Pocket Classic", "Retroid Pocket Classic 6 Button", "RG Rotate", "GT78-VN"] {
            assert!(crate::runtime::stickless_model(model), "{model}");
        }
        for model in ["Retroid Pocket Nova", "Retroid Pocket 5", "Retroid Pocket Mini", "Odin3", ""] {
            assert!(!crate::runtime::stickless_model(model), "{model}");
        }
        // Not with a button of theirs that plays L3, either.
        assert!(!super::sticks_here(true, true, true));
        assert!(super::sticks_here(false, true, false) && super::sticks_here(false, false, true));
    }

    #[test]
    fn a_controller_with_a_stick_is_known_on_every_n64_port() {
        let device = |fp: &str, sticks| Device { id: 1, name: fp.into(), fp: fp.into(), own: String::new(), sticks,
            cz: false, vp: String::new() };
        let devices = [device("pro", true), device("md", false)];
        let mut controls = Controls::default();
        controls.hotkeys.sticks = false;
        let mut more = MorePlayers::default();
        controls.assign(1, "pro");
        more.player_for("md");
        assert_eq!(stick_pads(&controls, &devices, &more), [false, true, false, false], "the KONKR has none");
        controls.hotkeys.sticks = true;
        assert!(stick_pads(&controls, &devices, &more)[0], "a handheld with sticks");
        // Port 1's controller is off: the handheld's stick plays there.
        controls.assign(0, "away");
        assert!(stick_pads(&controls, &devices, &more)[0]);
    }
}

#[cfg(test)]
mod menu_key_tests {
    use super::{menu_key, MenuKeys, MENU_KEYS};
    use crate::controls::{Controls, Pad, BUILTIN};

    /// Issue #123: with A and B swapped in Settings > Controls, Android's
    /// pages read the keys as the shelf does.
    #[test]
    fn menu_swap_is_independent_of_the_game_mapping() {
        let mut c = Controls::default();
        assert!(!c.menu_swap_ab);
        c.menu_swap_ab = true;
        assert_eq!(crate::controls::menu_action(96, true), 97);
        assert_eq!(crate::controls::menu_action(97, true), 96);
        assert_eq!(crate::controls::menu_action(96, false), 96);
        assert_eq!(crate::controls::menu_action(108, true), 108);
        assert_eq!(c.slot_code(BUILTIN, 96, false), Some(96));
        c.reset_all();
        assert!(!c.menu_swap_ab);
    }

    #[test]
    fn android_pages_read_swapped_a_and_b_as_the_shelf_does() {
        let mut controls = Controls::default();
        let mut pad = Pad::default();
        assert!(pad.map(4, 97)); // slot. A on the key Android calls B
        controls.pads.insert(BUILTIN.to_owned(), pad);
        *MENU_KEYS.lock().unwrap() = Some(MenuKeys {
            rev: 1, devices: vec![(7, BUILTIN.to_owned())], controls,
        });
        assert_eq!(menu_key(7, 97), 96, "B key is slot.'s A");
        assert_eq!(menu_key(7, 96), 97, "A key is slot.'s B");
        assert_eq!(menu_key(7, 108), 108, "START unchanged");
        // A controller slot. doesn't list yet plays as the handheld.
        assert_eq!(menu_key(99, 97), 96);
        *MENU_KEYS.lock().unwrap() = None;
        assert_eq!(menu_key(7, 97), 97, "before the engine publishes: as Android says");
    }
}

#[cfg(test)]
mod stick_way_tests {
    use super::*;
    use crate::controls::{RIGHT_STICK, STICK_CODE};

    fn press(engine: &mut Engine, code: i32) {
        engine.pad_key(1, code, true, false);
        engine.pad_key(1, code, false, false);
    }
    fn row(engine: &mut Engine, name: &str) -> String {
        engine.prepare_controls();
        engine.page_words().into_iter().find(|row| row.starts_with(name)).unwrap()
    }

    #[test]
    fn a_games_controls_take_a_sticks_direction_and_name_it() {
        let _surface = slot_gfx::TestEgl::new();
        let d = tempfile::tempdir().unwrap();
        let mut engine = Engine::new(0, None).unwrap();
        engine.controls.hotkeys.sticks = true;
        engine.game = Some(crate::game::runahead_tests::idle_game(d.path(), Core::Mgba));
        engine.overlay = ShelfOverlay::LayoutPort { platform: Platform::Gba, game: true, port: 0, row: 4 };
        press(&mut engine, 96);
        assert!(engine.controls_listen.is_some(), "Map waits");
        engine.stick_way(1, BUILTIN, RIGHT_STICK + 1, true);
        assert!(engine.controls_listen.is_none());
        assert_eq!(row(&mut engine, "A="), "A=RS Down");
        // The left stick too: that way is no longer the D-pad's there.
        engine.overlay = ShelfOverlay::LayoutPort { platform: Platform::Gba, game: true, port: 0, row: 5 };
        press(&mut engine, 96);
        engine.stick_way(1, BUILTIN, 0, true);
        assert_eq!(row(&mut engine, "B="), "B=LS Up");
        // The D-pad is named, with the left stick where it still plays it.
        assert_eq!(row(&mut engine, "Up="), "Up=D-Pad Up");
        assert_eq!(row(&mut engine, "Down="), "Down=D-Pad / LS Down");
        engine.controls.hotkeys.sticks = false;
        assert_eq!(row(&mut engine, "Down="), "Down=Down", "a handheld without a stick");
        engine.controls.hotkeys.sticks = true;
        engine.apply_layouts(false);
        engine.overlay = ShelfOverlay::None;
        engine.buttons = 0;
        engine.pad_key(1, 19, true, true);
        assert_eq!(engine.buttons & ButtonMask::UP, 0, "B, not Up");
        engine.pad_key(1, 20, true, true);
        assert_ne!(engine.buttons & ButtonMask::DOWN, 0, "its down still is Down");
    }

    #[test]
    fn a_controllers_own_page_takes_a_sticks_direction_as_a_key() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(0, None).unwrap();
        engine.controls.hotkeys.sticks = true;
        // L1: the row after Controller and eight others.
        engine.overlay = ShelfOverlay::ControlsPort { port: 0, row: 9 };
        press(&mut engine, 96);
        engine.stick_way(1, BUILTIN, 7, true);
        engine.stick_way(1, BUILTIN, 7, false);
        assert_eq!(row(&mut engine, "L1="), "L1=RS Right");
        assert_eq!(engine.controls.slot_code(BUILTIN, STICK_CODE + 7, false), Some(102));
        // Then it is L1, held and let go.
        engine.overlay = ShelfOverlay::None;
        engine.stick_way(1, BUILTIN, 7, true);
        assert!(engine.pad_held.holds(1, STICK_CODE + 7));
        engine.stick_way(1, BUILTIN, 7, false);
        assert!(!engine.pad_held.holds(1, STICK_CODE + 7));
        // Any other direction does nothing.
        engine.stick_way(1, BUILTIN, 4, true);
        assert!(!engine.pad_held.holds(1, STICK_CODE + 4));
    }

    #[test]
    fn an_n64_games_c_buttons_are_named_after_what_plays_them() {
        let _surface = slot_gfx::TestEgl::new();
        let d = tempfile::tempdir().unwrap();
        let mut engine = Engine::new(0, None).unwrap();
        engine.game = Some(crate::game::runahead_tests::idle_game(d.path(), Core::Mupen64PlusNext));
        engine.overlay = ShelfOverlay::LayoutPort { platform: Platform::N64, game: true, port: 0, row: 10 };
        engine.controls.hotkeys.sticks = true;
        assert_eq!([row(&mut engine, "Z="), row(&mut engine, "C Up="), row(&mut engine, "D-Pad=")],
            ["Z=L2", "C Up=RS Up", "D-Pad=N64 D-Pad"]);
        engine.controls.hotkeys.sticks = false;
        assert_eq!([row(&mut engine, "C Up="), row(&mut engine, "C Right="), row(&mut engine, "D-Pad=")],
            ["C Up=R2 + X", "C Right=R2 + A", "D-Pad=Stick"]);
        assert_eq!(row(&mut engine, "Stick Up="), "Stick Up=Up");
        engine.controls.hotkeys.sticks = true;
        assert_eq!(row(&mut engine, "D-Pad Up="), "D-Pad Up=D-Pad Up");
        engine.controls.hotkeys.sticks = false;
        press(&mut engine, 96);
        press(&mut engine, 99);
        assert_eq!(row(&mut engine, "C Up="), "C Up=X");
        // Z can have L2 back after another button.
        engine.overlay = ShelfOverlay::LayoutPort { platform: Platform::N64, game: true, port: 0, row: 6 };
        press(&mut engine, 96);
        press(&mut engine, 102);
        assert_eq!(row(&mut engine, "Z="), "Z=L1");
        press(&mut engine, 96);
        press(&mut engine, 104);
        assert_eq!(row(&mut engine, "Z="), "Z=L2");
    }
}
