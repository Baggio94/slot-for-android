//! The settings pages' rows: which rows each page has, their values and
//! what changing one does.
use super::*;

impl Engine {
    /// The Game Menu's rows for the game played.
    pub(super) fn game_menu_rows(&self) -> &'static [PauseRow] {
        let linked = self.game.as_ref().is_some_and(GameSession::linked);
        let relaunch = self.game.as_ref().is_some_and(GameSession::requires_relaunch);
        pause_rows_with(linked, relaunch, self.multiplayer_offered(),
            self.game.as_ref().map_or(false, |g| core_cheats_offered(self.current_cart_platform(), g.core_kind())))
    }

    // The Bezel row shows only where an overlay can appear on this panel
    // (video_mode::bezel_offered): not GBA on the KONKR, not the Game Boys
    // on near-square screens, not NES/SNES on 4:3 or narrower.
    pub(super) fn screen_rows(platform: Platform)-> &'static [usize] {
        Self::screen_rows_on(platform,panel_size())
    }

    pub(super) fn screen_rows_on(platform: Platform, panel: (u32,u32))-> &'static [usize] {
        let bezel=video_mode::bezel_offered(platform,panel);
        // A system whose shape the panel already has offers no Screen Size,
        // in game as on its Settings page (Siham 2026-11-21), when Integer
        // is that whole screen too (issue #140, 2026-11-29).
        let fits=!video_mode::sizes_offered(platform,panel);
        match (platform,bezel) {
            (Platform::Snes|Platform::Md|Platform::Ws|Platform::Lynx,false) if fits=>&[124],
            (Platform::Snes|Platform::Md|Platform::Ws|Platform::Lynx,true) if fits=>&[124,90],
            // The Pokemon mini has no Shader: its LCD Filter is the core's
            // own (Siham 2026-11-22), in the rows after these.
            (Platform::Pokemini,false) if fits=>&[],
            (Platform::Pokemini,true) if fits=>&[90],
            (Platform::Pokemini,false)=>&[120],
            (Platform::Pokemini,true)=>&[120,90],
            (Platform::Gba,false)=>&[34,29],
            (Platform::Gba,true)=>&[34,29,90],
            (Platform::Gbc,false)=>&[88,29],
            (Platform::Gbc,true)=>&[88,29,90],
            // No Color Correction row: a Game Boy picture is its palette,
            // the cores correct only GBC/GBA colours (Siham, 2026-11-04).
            (Platform::Gb,false)=>&[89,36],
            (Platform::Gb,true)=>&[89,36,90],
            // NES sizes with L1/R1 in game: no Screen Size row (Siham
            // 2026-11-06); SNES and Mega Drive games use L/R themselves.
            (Platform::Nes,false)=>&[124],
            (Platform::Nes,true)=>&[124,90],
            (Platform::Snes|Platform::Md,false)=>&[120,124],
            (Platform::Snes|Platform::Md,true)=>&[120,124,90],
            // Master System, Game Gear and Neo Geo Pocket size with L1/R1,
            // as the NES; the WonderSwan's L1/R1 are its Y buttons, the
            // Lynx's its Options, the Pokemon mini's Shake and C.
            (Platform::Sms|Platform::Gg|Platform::Ngp,false)=>&[124],
            (Platform::Sms|Platform::Gg|Platform::Ngp,true)=>&[124,90],
            (Platform::Ws|Platform::Lynx,false)=>&[120,124],
            (Platform::Ws|Platform::Lynx,true)=>&[120,124,90],
            // PICO-8: Shader, and Bezel where its overlays have room.
            (Platform::Pico8,false) if fits=>&[124],
            (Platform::Pico8,true) if fits=>&[124,90],
            (Platform::Pico8,false)=>&[120,124],
            (Platform::Pico8,true)=>&[120,124,90],
            // Neo Geo as the Mega Drive, PC Engine as the SNES (Siham
            // 2026-11-27): Screen Size unless the panel fits, then Shader.
            (Platform::NeoGeo|Platform::Arcade|Platform::Pce,false) if fits=>&[124],
            (Platform::NeoGeo|Platform::Arcade|Platform::Pce,true) if fits=>&[124,90],
            (Platform::NeoGeo|Platform::Arcade|Platform::Pce,false)=>&[120,124],
            (Platform::NeoGeo|Platform::Arcade|Platform::Pce,true)=>&[120,124,90],
            // The 32X as the Mega Drive (3.5.0).
            (Platform::Sega32x,false) if fits=>&[124],
            (Platform::Sega32x,true) if fits=>&[124,90],
            (Platform::Sega32x,false)=>&[120,124],
            (Platform::Sega32x,true)=>&[120,124,90],
            // The N64 likewise (3.5.0).
            (Platform::N64,false) if fits=>&[124],
            (Platform::N64,true) if fits=>&[124,90],
            (Platform::N64,false)=>&[120,124],
            (Platform::N64,true)=>&[120,124,90],
            // An Android game draws its own screen.
            (Platform::Android,_)=>&[],
        }
    }

    pub(super) fn screen_keys(platform: Platform)-> &'static [usize] {
        Self::screen_keys_on(platform,panel_size())
    }

    pub(super) fn screen_keys_on(platform: Platform, panel: (u32,u32))-> &'static [usize] {
        let bezel=video_mode::bezel_offered(platform,panel);
        let fits=!video_mode::sizes_offered(platform,panel);
        match (platform,bezel) {
            (Platform::Snes,false) if fits=>&[48],
            (Platform::Md,false) if fits=>&[49],
            (Platform::Snes,true) if fits=>&[48,45],
            (Platform::Md,true) if fits=>&[49,46],
            (Platform::Ws,false) if fits=>&[SHADER_WS_KEY],
            (Platform::Ws,true) if fits=>&[SHADER_WS_KEY,BEZEL_WS_KEY],
            (Platform::Lynx,false) if fits=>&[SHADER_LYNX_KEY],
            (Platform::Lynx,true) if fits=>&[SHADER_LYNX_KEY,BEZEL_LYNX_KEY],
            (Platform::Pokemini,false) if fits=>&[],
            (Platform::Pokemini,true) if fits=>&[BEZEL_POKEMINI_KEY],
            (Platform::Gba,false)=>&[0,22],
            (Platform::Gba,true)=>&[0,22,25],
            (Platform::Gbc,false)=>&[21,23],
            (Platform::Gbc,true)=>&[21,23,26],
            (Platform::Gb,false)=>&[1,3],
            (Platform::Gb,true)=>&[1,3,27],
            (Platform::Nes,false)=>&[47],
            (Platform::Snes,false)=>&[SCREEN_SIZE_KEY,48],
            (Platform::Md,false)=>&[SCREEN_SIZE_KEY,49],
            (Platform::Nes,true)=>&[47,44],
            (Platform::Snes,true)=>&[SCREEN_SIZE_KEY,48,45],
            (Platform::Md,true)=>&[SCREEN_SIZE_KEY,49,46],
            (Platform::Sms,false)=>&[SHADER_SMS_KEY],
            (Platform::Sms,true)=>&[SHADER_SMS_KEY,BEZEL_SMS_KEY],
            (Platform::Gg,false)=>&[SHADER_GG_KEY],
            (Platform::Gg,true)=>&[SHADER_GG_KEY,BEZEL_GG_KEY],
            (Platform::Ngp,false)=>&[SHADER_NGP_KEY],
            (Platform::Ngp,true)=>&[SHADER_NGP_KEY,BEZEL_NGP_KEY],
            (Platform::Ws,false)=>&[SCREEN_SIZE_KEY,SHADER_WS_KEY],
            (Platform::Ws,true)=>&[SCREEN_SIZE_KEY,SHADER_WS_KEY,BEZEL_WS_KEY],
            (Platform::Lynx,false)=>&[SCREEN_SIZE_KEY,SHADER_LYNX_KEY],
            (Platform::Lynx,true)=>&[SCREEN_SIZE_KEY,SHADER_LYNX_KEY,BEZEL_LYNX_KEY],
            (Platform::Pokemini,false)=>&[SCREEN_SIZE_KEY],
            (Platform::Pokemini,true)=>&[SCREEN_SIZE_KEY,BEZEL_POKEMINI_KEY],
            (Platform::Pico8,false) if fits=>&[SHADER_PICO8_KEY],
            (Platform::Pico8,true) if fits=>&[SHADER_PICO8_KEY,BEZEL_PICO8_KEY],
            (Platform::Pico8,false)=>&[SCREEN_SIZE_KEY,SHADER_PICO8_KEY],
            (Platform::Pico8,true)=>&[SCREEN_SIZE_KEY,SHADER_PICO8_KEY,BEZEL_PICO8_KEY],
            (Platform::NeoGeo,false) if fits=>&[SHADER_NEOGEO_KEY],
            (Platform::Arcade,false) if fits=>&[SHADER_ARCADE_KEY],
            (Platform::NeoGeo,true) if fits=>&[SHADER_NEOGEO_KEY,BEZEL_NEOGEO_KEY],
            (Platform::Arcade,true) if fits=>&[SHADER_ARCADE_KEY,BEZEL_ARCADE_KEY],
            (Platform::Pce,false) if fits=>&[SHADER_PCE_KEY],
            (Platform::Pce,true) if fits=>&[SHADER_PCE_KEY,BEZEL_PCE_KEY],
            (Platform::NeoGeo,false)=>&[SCREEN_SIZE_KEY,SHADER_NEOGEO_KEY],
            (Platform::Arcade,false)=>&[SCREEN_SIZE_KEY,SHADER_ARCADE_KEY],
            (Platform::NeoGeo,true)=>&[SCREEN_SIZE_KEY,SHADER_NEOGEO_KEY,BEZEL_NEOGEO_KEY],
            (Platform::Arcade,true)=>&[SCREEN_SIZE_KEY,SHADER_ARCADE_KEY,BEZEL_ARCADE_KEY],
            (Platform::Pce,false)=>&[SCREEN_SIZE_KEY,SHADER_PCE_KEY],
            (Platform::Pce,true)=>&[SCREEN_SIZE_KEY,SHADER_PCE_KEY,BEZEL_PCE_KEY],
            (Platform::Sega32x,false) if fits=>&[SHADER_32X_KEY],
            (Platform::Sega32x,true) if fits=>&[SHADER_32X_KEY,BEZEL_32X_KEY],
            (Platform::Sega32x,false)=>&[SCREEN_SIZE_KEY,SHADER_32X_KEY],
            (Platform::Sega32x,true)=>&[SCREEN_SIZE_KEY,SHADER_32X_KEY,BEZEL_32X_KEY],
            (Platform::N64,false) if fits=>&[SHADER_N64_KEY],
            (Platform::N64,true) if fits=>&[SHADER_N64_KEY,BEZEL_N64_KEY],
            (Platform::N64,false)=>&[SCREEN_SIZE_KEY,SHADER_N64_KEY],
            (Platform::N64,true)=>&[SCREEN_SIZE_KEY,SHADER_N64_KEY,BEZEL_N64_KEY],
            (Platform::Android,_)=>&[],
        }
    }

    // Settings > Systems opens with the system's default core, then its
    // Screen Size, then the screen rows a paused game of that system also
    // shows. A system whose shape the panel already has (GBA on the KONKR)
    // offers neither Screen Size nor a bezel (Siham 2026-11-02).
    /// The rows after a system's own ones: LCD Effect (Game Boys) or
    /// Dither Blending (Mega Drive), then Frame Blending, as row labels
    /// and Settings keys.
    pub(super) fn look_rows(platform: Platform) -> (Vec<usize>, Vec<usize>) {
        let mut rows = Vec::new();
        let mut keys = Vec::new();
        // Vignette and Curvature, moved under Shader (crt_after_shader).
        if let (Some(vignette), Some(curve)) = (Settings::crt_key(platform, false), Settings::crt_key(platform, true)) {
            rows.extend([187, 188]);
            keys.extend([vignette, curve]);
        }
        if let Some(key) = Settings::look_key(platform) {
            rows.push(if matches!(platform, Platform::Md | Platform::Sega32x) { 132 } else { 131 });
            keys.push(key);
        }
        if !platform.external() {
            rows.push(126);
            keys.push(Settings::blending_key(platform));
        }
        (rows, keys)
    }

    /// The 3.0 systems' own core options (3.0.0-materials3), as row
    /// labels and Settings keys. `in_game` leaves out what needs the game
    /// restarted (the Neo Geo Pocket's language).
    pub(super) fn extra_rows(platform: Platform, in_game: bool) -> (Vec<usize>, Vec<usize>) {
        use crate::settings::{SPRITE_LIMIT_SMS_KEY, SPRITE_LIMIT_GG_KEY, NGP_LANGUAGE_KEY,
            WS_PALETTE_KEY, POKEMINI_PALETTE_KEY, POKEMINI_LCD_MODE_KEY, LEFT_BAR_SMS_KEY,
            FM_SMS_KEY, WS_LANGUAGE_KEY, POKEMINI_SHAKE_KEY, LEFT_BAR_NES_KEY,
            NES_AUDIO_FILTER_KEY, MD_FM_SOUND_KEY, WS_AUDIO_FILTER_KEY};
        // What changes the picture shows in game too (Siham 2026-11-22);
        // sound and language, read when the game starts, only here.
        let (mut rows, mut keys): (Vec<usize>, Vec<usize>) = match platform {
            Platform::Sms => (vec![164, 168], vec![SPRITE_LIMIT_SMS_KEY, LEFT_BAR_SMS_KEY]),
            Platform::Gg => (vec![164], vec![SPRITE_LIMIT_GG_KEY]),
            Platform::Nes => (vec![164, 175], vec![crate::settings::SPRITE_LIMIT_NES_KEY, LEFT_BAR_NES_KEY]),
            Platform::Snes => (vec![164], vec![crate::settings::SPRITE_LIMIT_SNES_KEY]),
            Platform::Md => (vec![164], vec![crate::settings::SPRITE_LIMIT_MD_KEY]),
            Platform::Pce => (vec![164], vec![crate::settings::SPRITE_LIMIT_PCE_KEY]),
            Platform::Ws => (vec![171], vec![WS_PALETTE_KEY]),
            Platform::Pokemini => (vec![163, 172, 166, 170],
                vec![POKEMINI_FILTER_KEY, POKEMINI_PALETTE_KEY, POKEMINI_LCD_MODE_KEY, POKEMINI_SHAKE_KEY]),
            Platform::N64 => (vec![205, 208],
                vec![crate::settings::N64_RESOLUTION_KEY, crate::settings::N64_CROP_KEY]),
            _ => (Vec::new(), Vec::new()),
        };
        if !in_game {
            match platform {
                Platform::Sms => { rows.push(169); keys.push(FM_SMS_KEY); }
                Platform::Nes => { rows.push(176); keys.push(NES_AUDIO_FILTER_KEY); }
                Platform::Md => { rows.push(169); keys.push(MD_FM_SOUND_KEY); }
                Platform::Ngp => { rows.push(165); keys.push(NGP_LANGUAGE_KEY); }
                // Read when the game starts (Siham 2026-11-27).
                Platform::NeoGeo => {
                    rows.push(184); keys.push(crate::settings::NEOGEO_BIOS_KEY);
                    rows.push(185); keys.push(crate::settings::NEOGEO_REGION_KEY);
                }
                Platform::Pce => { rows.push(186); keys.push(crate::settings::PCE_PAD_KEY); }
                // Read when the game starts (3.5.0).
                Platform::N64 => {
                    if video_mode::widescreen_offered(panel_size()) {
                        rows.push(207); keys.push(crate::settings::N64_WIDESCREEN_KEY);
                    }
                    rows.push(209); keys.push(crate::settings::N64_SIXTY_FPS_KEY);
                    rows.push(206); keys.push(crate::settings::N64_PAK_KEY);
                    if controls_ui::touch_plays() {
                        rows.push(215); keys.push(crate::settings::N64_TOUCH_KEY);
                    }
                    if controls_ui::any_stick() {
                        rows.push(216); keys.push(crate::settings::N64_STICK_ZONE_KEY);
                        rows.push(217); keys.push(crate::settings::N64_STICK_RANGE_KEY);
                    }
                }
                Platform::Ws => {
                    rows.push(165); keys.push(WS_LANGUAGE_KEY);
                    rows.push(176); keys.push(WS_AUDIO_FILTER_KEY);
                }
                _ => {}
            }
        }
        (rows, keys)
    }

    /// A system's page: its own rows, LCD Effect or Dither Blending, Frame
    /// Blending, its own options, then Controls (a page).
    #[cfg(test)]
    pub(super) fn system_page_rows(platform: Platform) -> Vec<usize> {
        Self::system_page(platform).0
    }

    #[cfg(test)]
    pub(super) fn system_page_keys(platform: Platform) -> Vec<usize> {
        Self::system_page(platform).1
    }

    /// A system's page as this player has it: under one of their own
    /// shaders, without the looks it replaces (hidden_look_keys).
    pub(super) fn page_rows(&self, platform: Platform) -> Vec<usize> {
        self.page(platform).0
    }

    pub(super) fn page_keys(&self, platform: Platform) -> Vec<usize> {
        self.page(platform).1
    }

    pub(super) fn page(&self, platform: Platform) -> (Vec<usize>, Vec<usize>) {
        let (mut rows, mut keys) = Self::system_page(platform);
        let hidden = Self::hidden_look_keys(&self.settings, platform);
        while let Some(at) = keys.iter().position(|k| hidden.contains(k)) {
            rows.remove(at); keys.remove(at);
        }
        (rows, keys)
    }

    /// Settings > Systems > Android's rows and keys. On a handheld with a
    /// slot cap, Slot Cap Press and Slot Cap Hold (SELECT+START follows the
    /// hold); elsewhere On Eject, for SELECT+START (3.5.0-rc1). Whatever
    /// stops a game only where slot. can (Android 13 and older): from
    /// Android 14 games stay open, A held at the insert starts one afresh,
    /// and the recent apps are the player's only way to close one
    /// (3.5.0-beta22): Slot Cap Press is KEEP OPEN or NONE there.
    pub(super) fn android_page(slot_cap: bool, closable: bool) -> (Vec<usize>, Vec<usize>) {
        use crate::settings::*;
        let (mut rows, mut keys) = (vec![195, 196], vec![ANDROID_AUTO_KEY, ANDROID_ALL_APPS_KEY]);
        if slot_cap {
            rows.push(201);
            keys.push(ANDROID_PRESS_KEY);
            if closable {
                rows.push(202);
                keys.push(ANDROID_EJECT_KEY);
            }
        } else if closable {
            rows.push(197);
            keys.push(ANDROID_EJECT_KEY);
        }
        if closable {
            rows.push(200);
            keys.push(ANDROID_RECENTS_KEY);
        }
        rows.extend([198, 199]);
        keys.extend([ANDROID_MODE_KEY, ANDROID_HOME_KEY]);
        (rows, keys)
    }

    pub(super) fn system_page(platform: Platform) -> (Vec<usize>, Vec<usize>) {
        // Android runs its games itself: its own options, and two rows
        // that open Android's settings (keys.rs, ScreenSystemSettings).
        if platform.external() {
            return Self::android_page(super::slot_cap_device(), android_games_closable());
        }
        let mut rows = Self::system_rows(platform).to_vec();
        let mut keys = Self::system_keys(platform).to_vec();
        rows.extend(Self::look_rows(platform).0);
        keys.extend(Self::look_rows(platform).1);
        rows.extend(Self::extra_rows(platform, false).0);
        keys.extend(Self::extra_rows(platform, false).1);
        // Bezel, even where the WonderSwan's overlay fits only its upright
        // games (Siham 2026-11-22).
        Self::palette_after_shader(&mut rows, &mut keys);
        Self::lcd_after_shader(platform, &mut rows, &mut keys);
        Self::crt_after_shader(platform, &mut rows, &mut keys);
        Self::blending_before_shake(&mut rows, &mut keys);
        // The Nintendo 64's in the order its games show (Siham 2026-12-26).
        if platform == Platform::N64 {
            let mut pairs: Vec<_> = rows.into_iter().zip(keys).collect();
            pairs.sort_by_key(|&(row, _)| (row != 118, Self::screen_rank(row)));
            (rows, keys) = pairs.into_iter().unzip();
        }
        // Its games' HD textures, a page of their own (textures_page.rs).
        if platform == Platform::N64 {
            rows.push(super::textures_page::HD_TEXTURES);
            keys.push(usize::MAX);
        }
        // An Android game reads the pad itself: no Controls page.
        if !platform.external() {
            rows.push(125);
            keys.push(usize::MAX);
        }
        (rows, keys)
    }

    /// The in-game Screen page: its rows, then LCD Effect or Dither
    /// Blending, then Frame Blending.
    pub(super) fn pause_screen_page_rows(&self) -> Vec<usize> {
        self.pause_screen_page().0
    }

    /// The in-game Screen page, its rows settled until it is closed.
    pub(super) fn open_screen_page(&mut self) {
        self.screen_ratio_row = None;
        self.screen_ratio_row = Some(self.screen_page_sizes());
        self.overlay = ShelfOverlay::PauseScreenSettings { row: 0 };
    }

    /// The cursor stays on the option just changed, even when the change
    /// adds or takes a row above it.
    pub(super) fn stay_on_screen_row(&mut self, key: usize) {
        let ShelfOverlay::PauseScreenSettings { row } = self.overlay else { return };
        let keys = self.pause_screen_page().1;
        let at = keys.iter().position(|&k| k == key).unwrap_or(row.min(keys.len().saturating_sub(1)));
        self.overlay = ShelfOverlay::PauseScreenSettings { row: at };
    }

    pub(super) fn pause_screen_page_key(&self, row: usize) -> Option<usize> {
        self.pause_screen_page().1.get(row).copied()
    }

    /// The in-game Screen page's rows and their Settings keys, side by side.
    pub(super) fn pause_screen_page(&self) -> (Vec<usize>, Vec<usize>) {
        let own = self.pause_screen_rows();
        let mut rows = Vec::new();
        let mut keys = Vec::new();
        for (row, &label) in own.iter().enumerate() {
            if let Some(key) = self.pause_screen_key(row) { rows.push(label); keys.push(key); }
        }
        // All systems expose the ratio in the same place, even where the
        // shoulders are a shortcut. PokeDaisy keeps its own views and Intro.
        if self.pokedaisy_running() && self.pokedaisy_view.within(self.pokedaisy_zoom_steps())
            != crate::pokedaisy_view::View::Original {
            rows.push(181); keys.push(POKEDAISY_INTRO_KEY);
        }
        // A GBA Video cart has no LCD Effect and no Frame Blending.
        if !self.playing_video() {
            let platform = self.current_cart_platform();
            let (look_rows, look_keys) = Self::look_rows(platform);
            rows.extend(look_rows); keys.extend(look_keys);
            let (extra_rows, extra_keys) = Self::extra_rows(platform, true);
            rows.extend(extra_rows); keys.extend(extra_keys);
            // The N64's Widescreen and 60 FPS where this game has one,
            // taken at its next frame (Siham 2026-12-29).
            if let Some(game) = self.game.as_ref().filter(|_| platform == Platform::N64) {
                if game.n64_known != slot_store::n64::Widescreen::None && video_mode::widescreen_offered(panel_size()) {
                    rows.push(207); keys.push(crate::settings::N64_WIDESCREEN_KEY);
                }
                // HD Textures where the player put a pack for it (Siham 2026-12-26).
                if game.n64_texture_pack.is_some() {
                    rows.push(219); keys.push(crate::settings::N64_TEXTURES_KEY);
                }
                if game.n64_sixty_fps.is_some() {
                    rows.push(209); keys.push(crate::settings::N64_SIXTY_FPS_KEY);
                }
            }
            // The other home consoles' Crop Black Bars, only in a game that
            // leaves some now, or cuts them (Siham 2026-12-25).
            if platform != Platform::N64 && video_mode::home_console(platform)
                && (self.game_settings().crop_bars
                    || self.game.as_ref().is_some_and(GameSession::leaves_black_bars)) {
                rows.push(208); keys.push(crate::settings::CROP_BARS_KEY);
            }
            // A 3.0 game's Bezel row only when this game has room for its
            // overlay: on the KPA a WonderSwan game held upright has, one
            // played across has none (Siham 2026-11-22).
            if matches!(platform, Platform::Sms | Platform::Gg | Platform::Ngp | Platform::Ws
                | Platform::Lynx | Platform::Pokemini) && !self.game_has_bezel_room() {
                while let Some(at) = keys.iter().position(|&k| Settings::bezel_platform(k).is_some()) {
                    rows.remove(at); keys.remove(at);
                }
            }
        }
        // Under the player's own shader, no looks it replaces.
        let hidden = Self::hidden_look_keys(&self.game_settings(), self.current_cart_platform());
        if self.game_custom_shader_name().is_some() {
            while let Some(at) = keys.iter().position(|k| hidden.contains(k)) {
                rows.remove(at); keys.remove(at);
            }
        }
        Self::order_game_screen(&mut rows, &mut keys, self.screen_page_sizes());
        (rows, keys)
    }

    /// The same relative order on every game's Screen page. Keep labels and
    /// their values together so a new core option can never shift a key.
    /// The old system-page ordering remains independent, but for the N64's.
    /// The other consoles' Crop Black Bars comes last (order_game_screen).
    pub(super) fn screen_rank(row: usize) -> usize {
        match row {
            120 => 0,                         // Screen Ratio
            181 => 1,                         // PokeDaisy Intro
            207 => 2,                         // Nintendo 64 Widescreen
            208 => 3,                         // Nintendo 64 Crop Black Bars
            205 => 4,                         // Nintendo 64 Resolution
            34 | 88 | 89 | 124 | 163 => 5,    // Shader / Pokemon mini LCD Filter
            136 => 6,                         // Upscaler
            29 => 7,                          // Color Correction
            36 | 167 | 171 | 172 => 8,         // Palette
            131 => 9,                         // LCD Effect
            166 => 10,                        // LCD Mode
            187 => 11,                        // Vignette
            188 => 12,                        // Curvature
            90 | 173 => 13,                   // Bezel
            209 => 14,                        // Nintendo 64 60 FPS
            219 => 15,                        // Nintendo 64 HD Textures
            132 => 16,                        // Dither Blending
            126 => 17,                        // Frame Blending
            _ => 18,                          // Other system-specific options
        }
    }

    pub(super) fn order_game_screen(rows: &mut Vec<usize>, keys: &mut Vec<usize>, ratio: bool) {
        debug_assert_eq!(rows.len(), keys.len());
        let mut pairs: Vec<_> = rows.iter().copied().zip(keys.iter().copied())
            .filter(|&(_, key)| key != SCREEN_SIZE_KEY).collect();
        if ratio { pairs.push((120, SCREEN_SIZE_KEY)); }
        // It comes and goes with what a game draws, and few need it: under
        // every other row, it moves none of them (Siham 2026-12-30).
        pairs.sort_by_key(|&(row, key)| (key == crate::settings::CROP_BARS_KEY, Self::screen_rank(row)));
        (*rows, *keys) = pairs.into_iter().unzip();
    }

    pub(super) fn system_rows(platform: Platform)-> &'static [usize] {
        Self::system_rows_on(platform,panel_size())
    }

    pub(super) fn system_rows_on(platform: Platform, panel: (u32,u32))-> &'static [usize] {
        let fits=!video_mode::sizes_offered(platform,panel);
        let bezel=video_mode::bezel_offered(platform,panel);
        match (platform,fits,bezel) {
            (Platform::Gba,true,_)=>&[118,34,29],
            (Platform::Gba,false,false)=>&[118,120,34,29],
            (Platform::Gba,false,true)=>&[118,120,34,29,90],
            (Platform::Gbc,true,_)=>&[118,88,29],
            (Platform::Gbc,false,false)=>&[118,120,88,29],
            (Platform::Gbc,false,true)=>&[118,120,88,29,90],
            (Platform::Gb,true,_)=>&[118,89,36],
            (Platform::Gb,false,false)=>&[118,120,89,36],
            (Platform::Gb,false,true)=>&[118,120,89,36,90],
            (Platform::Nes|Platform::Snes|Platform::Md,true,_)=>&[118,124],
            (Platform::Nes|Platform::Snes|Platform::Md,false,false)=>&[118,120,124],
            (Platform::Nes|Platform::Snes|Platform::Md,false,true)=>&[118,120,124,90],
            (Platform::Sms|Platform::Gg|Platform::Ngp|Platform::Lynx,true,_)=>&[118,124],
            (Platform::Sms|Platform::Gg|Platform::Ngp|Platform::Lynx,false,false)=>&[118,120,124],
            (Platform::Sms|Platform::Gg|Platform::Ngp|Platform::Lynx,false,true)=>&[118,120,124,90],
            // One core only: no Default Core row.
            (Platform::Ws,true,_)=>&[124],
            (Platform::Ws,false,false)=>&[120,124],
            (Platform::Ws,false,true)=>&[120,124,90],
            // No Shader: its LCD Filter follows, with its own options.
            (Platform::Pokemini,true,_)=>&[],
            (Platform::Pokemini,false,false)=>&[120],
            (Platform::Pokemini,false,true)=>&[120,90],
            // Its two cores, its shader and its overlays.
            (Platform::Pico8,true,false)=>&[118,124],
            (Platform::Pico8,true,true)=>&[118,124,90],
            (Platform::Pico8,false,false)=>&[118,120,124],
            (Platform::Pico8,false,true)=>&[118,120,124,90],
            // The Neo Geo's core is the file's (FinalBurn Neo a .zip,
            // Geolith a .neo): no Default Core row (Siham 2026-11-27).
            (Platform::NeoGeo,true,false)=>&[124],
            (Platform::Arcade,true,false)=>&[124],
            (Platform::NeoGeo,true,true)=>&[124,90],
            (Platform::Arcade,true,true)=>&[124,90],
            (Platform::NeoGeo,false,false)=>&[120,124],
            (Platform::Arcade,false,false)=>&[120,124],
            (Platform::NeoGeo,false,true)=>&[120,124,90],
            (Platform::Arcade,false,true)=>&[120,124,90],
            (Platform::Pce,true,false)=>&[118,124],
            (Platform::Pce,true,true)=>&[118,124,90],
            (Platform::Pce,false,false)=>&[118,120,124],
            (Platform::Pce,false,true)=>&[118,120,124,90],
            // PicoDrive alone plays the 32X: no Default Core row.
            (Platform::Sega32x,true,false)=>&[124],
            (Platform::Sega32x,true,true)=>&[124,90],
            (Platform::Sega32x,false,false)=>&[120,124],
            (Platform::Sega32x,false,true)=>&[120,124,90],
            (Platform::N64,true,false)=>&[118,124],
            (Platform::N64,true,true)=>&[118,124,90],
            (Platform::N64,false,false)=>&[118,120,124],
            (Platform::N64,false,true)=>&[118,120,124,90],
            // No emulator rows: Android runs the game.
            (Platform::Android,_,_)=>&[],
        }
    }

    pub(super) fn system_keys(platform: Platform)-> &'static [usize] {
        Self::system_keys_on(platform,panel_size())
    }

    pub(super) fn system_keys_on(platform: Platform, panel: (u32,u32))-> &'static [usize] {
        let fits=!video_mode::sizes_offered(platform,panel);
        let bezel=video_mode::bezel_offered(platform,panel);
        match (platform,fits,bezel) {
            (Platform::Gba,true,_)=>&[29,0,22],
            (Platform::Gba,false,false)=>&[29,SCREEN_SIZE_KEY,0,22],
            (Platform::Gba,false,true)=>&[29,SCREEN_SIZE_KEY,0,22,25],
            (Platform::Gbc,true,_)=>&[30,21,23],
            (Platform::Gbc,false,false)=>&[30,SCREEN_SIZE_KEY,21,23],
            (Platform::Gbc,false,true)=>&[30,SCREEN_SIZE_KEY,21,23,26],
            (Platform::Gb,true,_)=>&[31,1,3],
            (Platform::Gb,false,false)=>&[31,SCREEN_SIZE_KEY,1,3],
            (Platform::Gb,false,true)=>&[31,SCREEN_SIZE_KEY,1,3,27],
            (Platform::Nes,true,_)=>&[41,47],
            (Platform::Nes,false,false)=>&[41,SCREEN_SIZE_KEY,47],
            (Platform::Nes,false,true)=>&[41,SCREEN_SIZE_KEY,47,44],
            (Platform::Snes,true,_)=>&[42,48],
            (Platform::Snes,false,false)=>&[42,SCREEN_SIZE_KEY,48],
            (Platform::Snes,false,true)=>&[42,SCREEN_SIZE_KEY,48,45],
            (Platform::Md,true,_)=>&[43,49],
            (Platform::Md,false,false)=>&[43,SCREEN_SIZE_KEY,49],
            (Platform::Md,false,true)=>&[43,SCREEN_SIZE_KEY,49,46],
            (Platform::Sms,true,_)=>&[CORE_SMS_KEY,SHADER_SMS_KEY],
            (Platform::Sms,false,false)=>&[CORE_SMS_KEY,SCREEN_SIZE_KEY,SHADER_SMS_KEY],
            (Platform::Sms,false,true)=>&[CORE_SMS_KEY,SCREEN_SIZE_KEY,SHADER_SMS_KEY,BEZEL_SMS_KEY],
            (Platform::Gg,true,_)=>&[CORE_GG_KEY,SHADER_GG_KEY],
            (Platform::Gg,false,false)=>&[CORE_GG_KEY,SCREEN_SIZE_KEY,SHADER_GG_KEY],
            (Platform::Gg,false,true)=>&[CORE_GG_KEY,SCREEN_SIZE_KEY,SHADER_GG_KEY,BEZEL_GG_KEY],
            (Platform::Ngp,true,_)=>&[CORE_NGP_KEY,SHADER_NGP_KEY],
            (Platform::Ngp,false,false)=>&[CORE_NGP_KEY,SCREEN_SIZE_KEY,SHADER_NGP_KEY],
            (Platform::Ngp,false,true)=>&[CORE_NGP_KEY,SCREEN_SIZE_KEY,SHADER_NGP_KEY,BEZEL_NGP_KEY],
            (Platform::Ws,true,_)=>&[SHADER_WS_KEY],
            (Platform::Ws,false,false)=>&[SCREEN_SIZE_KEY,SHADER_WS_KEY],
            (Platform::Ws,false,true)=>&[SCREEN_SIZE_KEY,SHADER_WS_KEY,BEZEL_WS_KEY],
            (Platform::Lynx,true,_)=>&[CORE_LYNX_KEY,SHADER_LYNX_KEY],
            (Platform::Lynx,false,false)=>&[CORE_LYNX_KEY,SCREEN_SIZE_KEY,SHADER_LYNX_KEY],
            (Platform::Lynx,false,true)=>&[CORE_LYNX_KEY,SCREEN_SIZE_KEY,SHADER_LYNX_KEY,BEZEL_LYNX_KEY],
            (Platform::Pokemini,true,_)=>&[],
            (Platform::Pokemini,false,false)=>&[SCREEN_SIZE_KEY],
            (Platform::Pokemini,false,true)=>&[SCREEN_SIZE_KEY,BEZEL_POKEMINI_KEY],
            (Platform::Pico8,true,false)=>&[CORE_PICO8_KEY,SHADER_PICO8_KEY],
            (Platform::Pico8,true,true)=>&[CORE_PICO8_KEY,SHADER_PICO8_KEY,BEZEL_PICO8_KEY],
            (Platform::Pico8,false,false)=>&[CORE_PICO8_KEY,SCREEN_SIZE_KEY,SHADER_PICO8_KEY],
            (Platform::Pico8,false,true)=>&[CORE_PICO8_KEY,SCREEN_SIZE_KEY,SHADER_PICO8_KEY,BEZEL_PICO8_KEY],
            (Platform::NeoGeo,true,false)=>&[SHADER_NEOGEO_KEY],
            (Platform::Arcade,true,false)=>&[SHADER_ARCADE_KEY],
            (Platform::NeoGeo,true,true)=>&[SHADER_NEOGEO_KEY,BEZEL_NEOGEO_KEY],
            (Platform::Arcade,true,true)=>&[SHADER_ARCADE_KEY,BEZEL_ARCADE_KEY],
            (Platform::NeoGeo,false,false)=>&[SCREEN_SIZE_KEY,SHADER_NEOGEO_KEY],
            (Platform::Arcade,false,false)=>&[SCREEN_SIZE_KEY,SHADER_ARCADE_KEY],
            (Platform::NeoGeo,false,true)=>&[SCREEN_SIZE_KEY,SHADER_NEOGEO_KEY,BEZEL_NEOGEO_KEY],
            (Platform::Arcade,false,true)=>&[SCREEN_SIZE_KEY,SHADER_ARCADE_KEY,BEZEL_ARCADE_KEY],
            (Platform::Pce,true,false)=>&[CORE_PCE_KEY,SHADER_PCE_KEY],
            (Platform::Pce,true,true)=>&[CORE_PCE_KEY,SHADER_PCE_KEY,BEZEL_PCE_KEY],
            (Platform::Pce,false,false)=>&[CORE_PCE_KEY,SCREEN_SIZE_KEY,SHADER_PCE_KEY],
            (Platform::Pce,false,true)=>&[CORE_PCE_KEY,SCREEN_SIZE_KEY,SHADER_PCE_KEY,BEZEL_PCE_KEY],
            (Platform::Sega32x,true,false)=>&[SHADER_32X_KEY],
            (Platform::Sega32x,true,true)=>&[SHADER_32X_KEY,BEZEL_32X_KEY],
            (Platform::Sega32x,false,false)=>&[SCREEN_SIZE_KEY,SHADER_32X_KEY],
            (Platform::Sega32x,false,true)=>&[SCREEN_SIZE_KEY,SHADER_32X_KEY,BEZEL_32X_KEY],
            (Platform::N64,true,false)=>&[CORE_N64_KEY,SHADER_N64_KEY],
            (Platform::N64,true,true)=>&[CORE_N64_KEY,SHADER_N64_KEY,BEZEL_N64_KEY],
            (Platform::N64,false,false)=>&[CORE_N64_KEY,SCREEN_SIZE_KEY,SHADER_N64_KEY],
            (Platform::N64,false,true)=>&[CORE_N64_KEY,SCREEN_SIZE_KEY,SHADER_N64_KEY,BEZEL_N64_KEY],
            // No emulator rows: Android runs the game.
            (Platform::Android,_,_)=>&[],
        }
    }

    pub(super) fn core_key_platform(key:usize)->Option<Platform> {
        match key {
            29=>Some(Platform::Gba), 30=>Some(Platform::Gbc), 31=>Some(Platform::Gb),
            41=>Some(Platform::Nes), 42=>Some(Platform::Snes), 43=>Some(Platform::Md),
            crate::settings::CORE_SMS_KEY=>Some(Platform::Sms),
            crate::settings::CORE_GG_KEY=>Some(Platform::Gg),
            crate::settings::CORE_NGP_KEY=>Some(Platform::Ngp),
            crate::settings::CORE_LYNX_KEY=>Some(Platform::Lynx),
            crate::settings::CORE_PICO8_KEY=>Some(Platform::Pico8),
            crate::settings::CORE_PCE_KEY=>Some(Platform::Pce),
            crate::settings::CORE_N64_KEY=>Some(Platform::N64),
            _=>None,
        }
    }

    pub(super) fn load_default_cores(&mut self) {
        let paths=PATHS.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some((storage,_))=paths {
            self.default_cores=Platform::ALL.map(|platform| core_selection::default(&storage,platform));
            self.system_video_modes=Platform::ALL.map(|platform| video_mode::system_mode(&storage,platform,panel_size()));
        }
    }

    /// Settings > Systems' Screen Size: Integer, Original Ratio, Stretch.
    pub(super) fn cycle_system_video_mode(&mut self, platform: Platform, right: bool) {
        let at=platform as usize;
        let now=self.system_video_modes[at];
        let mode=if right { now.bigger_on(platform,panel_size()) } else { now.smaller_on(platform,panel_size()) };
        // At either end the value shown is saved all the same: until then
        // it is only the system's automatic size, and a player who chose
        // it expects every game to start there (EmxPop, 2026-12-06).
        let paths=PATHS.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let Some((root,_))=paths else { return };
        match video_mode::write_system_mode(&root,platform,mode) {
            Ok(()) => self.system_video_modes[at]=mode,
            Err(err) => set_error_message("Couldn't save the screen size.", &err),
        }
    }

    /// The Default Core row goes through the system's cores, with Auto before
    /// them where PokeDaisy plays the Pokemon games.
    pub(super) fn cycle_default_core(&mut self, platform: Platform, right: bool) {
        let Some((storage,library))=PATHS.lock().unwrap_or_else(|e| e.into_inner()).clone()
            else { return };
        let at=platform as usize;
        let choices=core_selection::default_choices(platform);
        let now=choices.iter().position(|choice| *choice==self.default_cores[at]).unwrap_or(0);
        let choice=choices[(now + if right { 1 } else { choices.len()-1 }) % choices.len()];
        let core=choice.unwrap_or(Core::primary_for(platform));
        if !library.join(format!("lib{}_libretro.so", core.as_str())).is_file() {
            set_message(format!("{} isn't installed.", core.text()));
            return;
        }
        if core == Core::Pico8 && !crate::pico8::installed(&storage) {
            set_message(crate::pico8::MISSING.to_string());
            return;
        }
        match core_selection::set_default(&storage,platform,choice) {
            Ok(()) => self.default_cores[at]=choice,
            Err(err) => set_error_message("Couldn't save the default core.", &err),
        }
    }

    /// The heading of Settings > Systems > <system>: the same face as its
    /// row in the Systems list (MENU_TEXT 121..=123 are NES, Super
    /// Nintendo, Mega Drive; 120 is "Screen Size").
    pub(super) fn screen_title(platform:Platform)->usize {
        SYSTEM_TITLES[SYSTEM_ORDER.iter().position(|p| *p==platform).unwrap_or(0)]
    }

    /// Keep persisted per-system settings untouched. This is only the
    /// menu's list of systems which currently have a populated shelf.
    pub(super) fn shelf_systems(&self)->Vec<Platform> {
        populated_systems(|rack|self.shelves.get(rack).is_some_and(|s|!s.carts.is_empty()))
    }

    pub(super) fn pause_screen_rows(&self) -> &'static [usize] {
        // PokeDaisy: its views in Screen Size, first; no bezel (it fills
        // the screen).
        if self.pokedaisy_running() {
            return match self.current_cart_platform() {
                Platform::Gba => &[120,34,29],
                Platform::Gbc => &[120,88,29],
                _ if self.game.as_ref().is_some_and(GameSession::can_change_gb_palette) => &[120,89,36],
                _ => &[120,89],
            };
        }
        // GB/GBC resize with L1/R1; GBA's shoulders belong to the game.
        let bezel=video_mode::bezel_offered(self.current_cart_platform(),panel_size());
        // GBA Video: Shader, Upscaler, Color Correction (Siham 2026-11-10).
        if self.playing_video() {
            return match (fitted_canvas(),bezel) {
                (true,true)=>&[34,136,29,120,90], (true,false)=>&[34,136,29,120],
                (false,true)=>&[34,136,29,90], (false,false)=>&[34,136,29],
            };
        }
        if self.current_cart_platform()==Platform::Gba && fitted_canvas() {
            return if bezel {&[34,29,120,90]} else {&[34,29,120]};
        }
        if self.current_cart_platform()==Platform::Gb &&
            !self.game.as_ref().is_some_and(GameSession::can_change_gb_palette) {
            if bezel {&[89,90]} else {&[89]}
        } else if self.bare_arcade_game() {
            &[120,124]
        } else {
            Self::screen_rows(self.current_cart_platform())
        }
    }

    /// An arcade game whose picture leaves no room for an overlay at any
    /// size (a 4:3 one on a 4:3 screen): no Bezel row for it.
    fn bare_arcade_game(&self) -> bool {
        self.current_cart_platform()==Platform::Arcade && self.game.is_some()
            && !video_mode::custom_offered(Platform::Arcade,panel_size())
            && [VideoMode::Actual,VideoMode::Aspect].into_iter().all(|mode| video_mode::watomsk_fit(
                crate::settings::Bezel::ArcadeClassics,Platform::Arcade,mode,panel_size(),self.home_shape()).is_none())
    }

    pub(super) fn pause_screen_key(&self,row:usize)->Option<usize> {
        if self.pokedaisy_running() {
            let keys: &[usize] = match self.current_cart_platform() {
                Platform::Gba => &[SCREEN_SIZE_KEY,0,22],
                Platform::Gbc => &[SCREEN_SIZE_KEY,21,23],
                _ if self.game.as_ref().is_some_and(GameSession::can_change_gb_palette) => &[SCREEN_SIZE_KEY,1,3],
                _ => &[SCREEN_SIZE_KEY,1],
            };
            return keys.get(row).copied();
        }
        if self.playing_video() {
            let rows=self.pause_screen_rows();
            return rows.get(row).map(|label| match label {
                34=>0, 136=>70, 29=>22, 120=>SCREEN_SIZE_KEY, _=>25,
            });
        }
        if self.current_cart_platform()==Platform::Gba && fitted_canvas() {
            return [0,22,SCREEN_SIZE_KEY,25].get(row).copied();
        }
        if self.current_cart_platform()==Platform::Gb &&
            !self.game.as_ref().is_some_and(GameSession::can_change_gb_palette) {
            [1,27].get(row).copied()
        } else {
            Self::screen_keys(self.current_cart_platform()).get(row).copied()
        }
    }

    /// The paused game's Emulation page, its rows and their Settings keys
    /// (pause_emulation_page).
    pub(super) fn pause_emulation(&self) -> (Vec<usize>, Vec<usize>) {
        let game = self.game.as_ref();
        // Multiplayer: Show Stats alone (its input delay and ping); the
        // pacing and Run-Ahead rows would change the linked game's cadence.
        if game.is_some_and(GameSession::linked) { return (vec![51], vec![10]); }
        let (mut rows, mut keys) = pause_emulation_page(game.map(GameSession::core_kind), self.current_cart_platform(),
            game.is_some_and(GameSession::solar), game.is_some_and(GameSession::motion));
        // Overclock, for every game of a system that has it; an arcade
        // game's board decides.
        let board_has_it = || self.requested_uri.as_deref().and_then(crate::library::arcade_board)
            .is_some_and(|board| crate::game_fixes::arcade_overclocks(&board));
        if game.is_some_and(|game| crate::game_fixes::offered(self.current_cart_platform(), game.core_kind()))
            && (self.current_cart_platform() != Platform::Arcade || board_has_it()) {
            rows.push(218);
            keys.push(crate::settings::OVERCLOCK_KEY);
        }
        (rows, keys)
    }

    pub(super) fn pause_emulation_rows(&self) -> Vec<usize> { self.pause_emulation().0 }

    /// The paused game's Gameplay page, rows and keys (pause_gameplay_page).
    pub(super) fn pause_gameplay(&self) -> (Vec<usize>, Vec<usize>) {
        let (mut rows, mut keys) =
            pause_gameplay_page(self.game.as_ref().map(GameSession::core_kind), self.current_cart_platform());
        // An N64 game that can have several paks: which, under Rumble (Siham 2027-01-02).
        if self.game_pak().is_some() {
            let at = rows.iter().position(|&row| row == 30).map_or(rows.len(), |at| at + 1);
            rows.insert(at, 206);
            keys.insert(at, crate::settings::N64_GAME_PAK_KEY);
        }
        (rows, keys)
    }

    pub(super) fn pause_settings_rows(&self) -> &'static [usize] {
        if self.game.as_ref().is_some_and(GameSession::linked) {
            // Display-only settings cannot alter GBA Link/RFU state: the
            // Screen, and Emulation with Show Stats alone.
            &[32, 49]
        } else if self.game.as_ref().is_some_and(|game| !game.machine_switches().is_empty()) {
            // An arcade machine's own settings (Siham 2026-12-31).
            &[32,33,49,MACHINE_ROW,125,57]
        } else {
            &[32,33,49,125,57]
        }
    }

    /// Volume - / Volume + (#157): slot.'s own volume, 5 % a step, kept
    /// between sessions, shown as a pill at the top like the shaders'.
    pub(super) fn step_volume(&mut self, up: bool) {
        let now = self.settings.volume.min(100) / 5 * 5;
        let next = if up { (now + 5).min(100) } else { now.saturating_sub(5) };
        self.settings.volume = next;
        VOLUME_PERCENT.store(i32::from(next), Ordering::Release);
        self.persist_settings();
        let time = self.born.elapsed().as_millis() as u64;
        self.hud.toast(Toast::Volume(next / 5), time);
    }

    pub(super) fn persist_settings(&self) {
        crate::settings::CoreExtras::store(&self.settings);
        if let Some((root, _)) = PATHS.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let (root, settings) = (root.clone(), self.settings.clone());
            crate::later_write::write(root.join("Settings.json"), move || {
                if let Err(error) = settings.save(&root) {
                    set_error_message("Couldn't save settings.", &error);
                }
            });
        }
    }

    /// Settings > Interface's rows.
    pub(super) fn general_rows(&self) -> Vec<usize> { INTERFACE_PAGE_ROWS.to_vec() }

    /// Interface > Wallpaper's rows shown but idle (Siham 2026-11-09):
    /// Blur over None, a shelf's looks while it shows General's (they are
    /// General's), Delete Wallpaper with nothing to delete.
    pub(super) fn general_row_dimmed(&self, item: usize) -> bool {
        match item {
            BLUR_ROW | HALO_ROW | DARKEN_ROW => self.wallpaper_look_idle(item),
            45 => !self.removable_wallpaper(),
            _ => false,
        }
    }

    pub(super) fn cycle_general_row(&mut self, row: usize, right: bool, confirm: bool) {
        let Some(which)=self.general_rows().get(row).copied() else {return};
        match which {
            85 => self.cycle_appearance(right),
            83 if confirm => {
                self.wallpaper_edit = None;
                self.overlay = ShelfOverlay::WallpaperSettings { row: 0 };
            }
            86 => {
                self.settings.show_recents=!self.settings.show_recents;
                self.rebuild_recents();
                if !self.settings.show_recents && self.wallpaper_edit == Some(RECENTS_RACK) {
                    self.wallpaper_edit = None;
                }
                self.persist_settings();
            }
            177 => {
                // SCROLL -> GRID -> OFF -> SCROLL.
                let (grid, off) = match (self.settings.shelves_off, self.settings.shelves_grid) {
                    (true, _) => (false, false),
                    (false, false) => (true, false),
                    (false, true) => (true, true),
                };
                self.settings.shelves_grid = grid && !off;
                self.settings.shelves_off = off;
                self.persist_settings();
            }
            87 => {
                self.settings.show_titles=!self.settings.show_titles;
                self.selected_title_name.clear();
                self.persist_settings();
            }
            189 => {
                // OFF -> SOFT -> MEDIUM -> STRONG -> OFF (the other way on Left).
                let levels = crate::settings::CART_SHADOW_LEVELS;
                let now = self.settings.cart_shadow;
                self.settings.cart_shadow = if right { (now + 1) % levels } else { (now + levels - 1) % levels };
                self.apply_cart_shadow();
                self.persist_settings();
            }
            156 => {
                self.settings.test_shelf=!self.settings.test_shelf;
                self.rebuild_test_shelf();
                self.persist_settings();
            }
            58 if confirm => self.overlay = ShelfOverlay::InterfaceSettings { row: 0 },
            _ => {}
        }
    }

    pub(super) fn cycle_appearance(&mut self, right: bool) {
        self.settings.appearance=self.settings.appearance.step(right);
        self.apply_appearance();
        self.persist_settings();
    }

    /// The theme's grounds, bars, words and Default wallpapers on screen.
    pub(super) fn apply_appearance(&mut self) {
        menu_style::set_oled(self.settings.appearance.def().black);
        self.upload_pending_bars(usize::MAX);
        self.home_slot_faces=self.home_slot_themes[self.settings.appearance.bar_theme()];
        self.slot_faces=Some(if self.settings.appearance.def().light { self.slot_light_faces }
            else { self.slot_dark_faces });
        self.recolour_footer_text();
        // Default's mosaics take the theme's colours.
        if self.settings.wallpaper.is_mosaic()
            || self.settings.wallpaper_shelves.values().any(|pick| pick.is_mosaic()) {
            let root = PATHS.lock().unwrap_or_else(|e| e.into_inner())
                .as_ref().map(|(root, _)| root.clone());
            self.reload_wallpaper(root.as_deref());
        }
    }

    pub(super) fn change_setting(&mut self, key: usize, right: bool) {
        if key == SCREEN_SIZE_KEY {
            if let ShelfOverlay::ScreenSystemSettings { platform, .. } = self.overlay {
                self.cycle_system_video_mode(platform, right);
            }
            return;
        }
        if let Some(platform)=Self::core_key_platform(key) {
            self.cycle_default_core(platform, right);
            return;
        }
        if matches!(key,2|22) && self.settings.look_shader(Platform::Gba).includes_gba_color() {
            set_message("This shader already corrects color.".into());
            return;
        }
        // A near-square panel has no bar below: Clock & Battery and Icons
        // are TOP or OFF there, the choice under it kept for other panels.
        // Android's own settings: Android's app reads them again.
        if matches!(key, crate::settings::ANDROID_MODE_KEY | crate::settings::ANDROID_HOME_KEY) { return; }
        let changed = match key {
            32 if near_square_panel() => { self.settings.clock_hidden = !self.settings.clock_hidden; true }
            33 if near_square_panel() => { self.settings.icons_hidden = !self.settings.icons_hidden; true }
            crate::settings::ANDROID_PRESS_KEY => {
                self.settings.android_slot_press = crate::settings::step_android_press(
                    self.settings.android_press(super::slot_cap_centre()), right, android_games_closable());
                true
            }
            _ => self.settings.change(key, right),
        };
        if !changed { return; }
        if matches!(key, crate::settings::ANDROID_AUTO_KEY | crate::settings::ANDROID_ALL_APPS_KEY
            | crate::settings::ANDROID_EJECT_KEY | crate::settings::ANDROID_RECENTS_KEY
            | crate::settings::ANDROID_PRESS_KEY) {
            ANDROID_OPTIONS.store(crate::settings::android_options(&self.settings, super::slot_cap_device(),
                super::slot_cap_centre()),
                Ordering::Release);
            // The shelf's Android games listed again with the new choice.
            if !matches!(key, crate::settings::ANDROID_EJECT_KEY | crate::settings::ANDROID_RECENTS_KEY
                | crate::settings::ANDROID_PRESS_KEY) {
                UI_ACTION.lock().unwrap_or_else(|e| e.into_inner()).push_back(ANDROID_GAMES_ACTION);
            }
        }
        // Clock formatting can change independently of Android's next
        // status event. Force one re-render of the existing clock value.
        if key == 28 { self.last_system_status_rev = 0; }
        if Settings::lcd_effect_platform(key).is_some() && self.game.is_some() { self.apply_game_look(); }
        if key == 5 {
            FF_AUDIO_ENABLED.store(self.settings.ff_sound, Ordering::Release);
            AUDIO.lock().unwrap_or_else(|e| e.into_inner()).clear();
        }
        if matches!(key,0|1|21|2|22|23|24) {
            let platform=self.current_cart_platform();
            let view=self.game_settings();
            let colour=view.look_shader(platform).core_colour(view.colour_for(platform));
            if let Some(game) = self.game.as_mut() {
                game.set_colour_correction(colour);
            }
        }
        self.persist_settings();
    }

    /// The Palette row's value face while a palette is on; None shows OFF.
    pub(super) fn palette_value(&self) -> Option<(slot_gfx::TexId, u32, u32)> {
        let scoped = if matches!(self.overlay, ShelfOverlay::PauseScreenSettings { .. }) {
            self.game_settings()
        } else { self.settings.clone() };
        scoped.gb_palettes.then(|| self.palette_values.get(scoped.gb_palette as usize).copied()).flatten()
    }

    /// The value face a Settings key shows, None for an action-only row.
    pub(super) fn setting_value(&self, key: usize) -> Option<usize> {
        if key == SCREEN_SIZE_KEY && self.pokedaisy_running()
            && matches!(self.overlay, ShelfOverlay::PauseScreenSettings { .. }) {
            return Some(pokedaisy_view_value(self.pokedaisy_view.within(self.pokedaisy_zoom_steps())));
        }
        if key == POKEDAISY_INTRO_KEY {
            return Some(pokedaisy_view_value(if self.pokedaisy_intro {
                crate::pokedaisy_view::View::Expand
            } else { crate::pokedaisy_view::View::Original }));
        }
        if key == crate::settings::OVERCLOCK_KEY {
            // An N64 game that may run smoother faster, still OFF.
            let suggested = self.game_emulation.and_then(|profile| profile.overclock_override).is_none()
                && self.game.as_ref().is_some_and(|game| crate::game_fixes::suggests(game.speed(), game.core_kind()));
            return Some(if suggested { OVERCLOCK_VALUES + 2 } else { overclock_value(self.game_overclock()) });
        }
        let profile = if matches!(self.overlay, ShelfOverlay::PauseEmulationSettings { .. }) {
            self.current_emulation()
        } else { EmulationProfile::from_settings(&self.settings) };
        let scoped = if matches!(self.overlay,
            ShelfOverlay::PauseScreenSettings { .. } |
            ShelfOverlay::PauseGameplaySettings { .. } |
            ShelfOverlay::PauseEmulationSettings { .. }) {
            self.game_settings()
        } else { self.settings.clone() };
        let video = match self.overlay {
            ShelfOverlay::ScreenSystemSettings { platform, .. } =>
                self.system_video_modes[platform as usize],
            // Original Ratio shown as Integer while they are the same picture.
            _ => self.game_screen_modes().canonical(self.video_mode),
        };
        setting_face(key, &self.settings, &scoped, &profile,
            self.current_cart_platform(), video, &self.default_cores)
    }

    /// Library's values: the slot. folder's place (nothing without one);
    /// COPYING n% while its first copy runs. (row, face, toggle)
    pub(super) fn library_value_faces(&self) -> Vec<(usize, (slot_gfx::TexId, u32, u32), bool)> {
        // Its place and first copy show on its own page's Location row, the
        // copy in the task pill too (beta16.1): none on Library's row.
        if !SHOW_FOLDER_ON_LIBRARY { return Vec::new(); }
        if SLOT_FOLDER_COPY.load(Ordering::Acquire) >= 0 {
            return vec![(LIBRARY_SLOT_ROW, self.slot_copy_face, false)];
        }
        let place = SLOT_FOLDER.load(Ordering::Acquire);
        if (1..=2).contains(&place) {
            vec![(LIBRARY_SLOT_ROW, self.library_values[usize::from(place) - 1], false)]
        } else { Vec::new() }
    }

    /// Saves & States' values: Share Core Saves and Sync Saves with RomM,
    /// with the exact Settings ON/OFF textures and carets.
    pub(super) fn saves_value_faces(&self) -> Vec<(usize, (slot_gfx::TexId, u32, u32), bool)> {
        let share = if SHARE_SAVES_ENABLED.load(Ordering::Acquire) { 4 } else { 5 };
        // Without RomM it reads OFF; turning it on says where to connect
        // (Siham 2026-11-19).
        let romm = match ROMM_SYNC.load(Ordering::Acquire) {
            2 => self.setting_values[4],
            _ => self.setting_values[5],
        };
        let states = match ROMM_STATES.load(Ordering::Acquire) {
            2 => self.setting_values[4],
            _ => self.setting_values[5],
        };
        vec![(SAVES_SHARE_ROW, self.setting_values[share], true), (SAVES_ROMM_ROW, romm, true),
            (SAVES_STATES_ROW, states, true)]
    }

    /// Saves & States' row shown but idle: Sync States with RomM while Sync
    /// Saves with RomM is off.
    pub(super) fn saves_row_idle(at: usize) -> bool {
        at == SAVES_STATES_ROW && ROMM_STATES.load(Ordering::Acquire) == 3
    }

    /// A value's short form when the whole one has no room at `scale`,
    /// even 10 % smaller, and the short one has more.
    pub(super) fn value_within(&self, value: (slot_gfx::TexId, u32, u32), scale: f32, room: f32)
        -> (slot_gfx::TexId, u32, u32) {
        if value.1 as f32 * scale * 0.9 <= room { return value; }
        self.short_values.iter().find(|(whole, _)| *whole == value.0).map_or(value, |&(_, short)| short)
    }
}

#[cfg(all(test, feature = "runtime-tests"))]
mod screen_page_tests {
    use super::*;

    #[test]
    fn the_cursor_stays_on_the_screen_option_just_changed() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<RomEntry> = serde_json::from_str(r#"[
            {"title":"Mario","platform":"SNES","uri":"content://screen-test/Mario.sfc"}]"#).unwrap();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        engine.open_screen_page();
        engine.screen_ratio_row = Some(true);
        let keys = engine.pause_screen_page().1;
        assert_eq!(keys[0], SCREEN_SIZE_KEY);
        // The option under Screen Ratio, whose change takes that row away.
        engine.overlay = ShelfOverlay::PauseScreenSettings { row: 1 };
        engine.screen_ratio_row = Some(false);
        engine.stay_on_screen_row(keys[1]);
        assert!(matches!(engine.overlay, ShelfOverlay::PauseScreenSettings { row: 0 }));
        assert_eq!(engine.pause_screen_page_key(0), Some(keys[1]), "not on the next one");
        // Opened again: Screen Ratio as the picture now has it.
        engine.open_screen_page();
        assert_eq!(engine.screen_ratio_row, Some(engine.pokedaisy_running() || engine.game_screen_modes().offered()));
    }
}
