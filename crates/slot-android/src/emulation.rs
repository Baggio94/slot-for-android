//! Per-cartridge opt-in latency profiles. Never touch the ROM or RetroArch saves.
use std::{fs, io, path::{Path, PathBuf}};
use serde::{Deserialize, Serialize};
use crate::{core_selection, settings::{self, Settings, Shader, Bezel, Blending, LcdEffect, Upscaler}};
use slot_store::{Core, Platform};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EmulationProfile {
    pub show_fps: bool,
    // None means a legacy per-game profile inherits global Show Stats.
    // A newly edited profile persists its own explicit ON/OFF selection.
    pub show_fps_override: Option<bool>,
    /// Show Stats' corner (settings::stats_place), with show_fps_override.
    pub stats_corner: u8,
    // Frame Pacing RESPONSIVE (Choreographer loop) instead of NATIVE.
    pub responsive_loop: bool,
    pub run_ahead_frames: u8,
    /// Frame Pacing and Run-Ahead changed in this game; the others follow
    /// Settings > Emulation, whatever else was changed in the game.
    #[serde(default)]
    pub pacing_own: bool,
    #[serde(default)]
    pub run_ahead_own: bool,
    // U1 pause menus: all are optional and inherit the corresponding
    // global preference until this specific ROM+core is edited.
    pub screen_shader: Option<Shader>,
    pub screen_bezel: Option<Bezel>,
    /// The player's own overlay chosen in game (custom_overlay::id of its
    /// name), 0 for one of slot.'s (then screen_bezel): 3.2.3.
    #[serde(default)]
    pub screen_overlay: Option<u32>,
    /// The player's own shader chosen in game (custom_shader's id of its
    /// name), 0 for one of slot.'s (then screen_shader): 3.2.3.
    #[serde(default)]
    pub screen_custom_shader: Option<u32>,
    pub colour_correction_override: Option<bool>,
    pub gb_palettes_override: Option<bool>,
    pub ff_speed_override: Option<u8>,
    pub ff_sound_override: Option<bool>,
    /// Fast Forward Sound's Steady, this game's own.
    pub ff_steady_override: Option<bool>,
    pub rewind_override: Option<bool>,
    pub rewind_speed_override: Option<u8>,
    pub turbo_override: Option<bool>, // original KONKR "X/Y Buttons"
    pub rumble_override: Option<bool>,
    pub rumble_level_override: Option<u8>,
    pub eject_save_override: Option<bool>,
    // Boktai's sun: 0..=10, SUN_AUTO for the time of day, or SUN_SENSOR
    // for the light sensor. None follows the handheld (sensor if it has
    // one).
    pub sun: Option<u8>,
    // Tilt and gyro games' sensitivity, MOTION_MIN..=MOTION_MAX; None is
    // MOTION_DEFAULT, the sensors as they read (Siham 2026-11-12).
    pub motion: Option<u8>,
    // Frame Blending, LCD Effect and Dither Blending changed in game are
    // this game's; Settings > Systems keeps each system's default (Siham
    // 2026-11-10).
    pub blending_override: Option<Blending>,
    pub lcd_effect_override: Option<LcdEffect>,
    pub dither_override: Option<bool>,
    /// A GBA Video cart's Upscaler (Siham 2026-11-10).
    pub upscaler_override: Option<Upscaler>,
    /// The 3.0 systems' own picture options changed in game are this
    /// game's too; Settings > Systems keeps each system's default (Siham
    /// 2026-11-22). Sound and language stay the system's.
    pub sprite_limit_override: Option<bool>,
    pub left_bar_override: Option<bool>,
    pub ws_palette_override: Option<u8>,
    pub pokemini_palette_override: Option<u8>,
    pub pokemini_filter_override: Option<u8>,
    pub pokemini_lcd_mode_override: Option<u8>,
    pub pokemini_shake_override: Option<bool>,
    /// A home console game's Vignette and Curvature (tens of percent),
    /// changed in game (Siham 2026-11-27).
    #[serde(default)]
    pub vignette_override: Option<u8>,
    #[serde(default)]
    pub curvature_override: Option<u8>,
    /// A home console game's Crop Black Bars (Siham 2026-12-25); the N64's
    /// is its system's.
    #[serde(default)]
    pub crop_bars_override: Option<bool>,
    /// A Nintendo 64 game's Widescreen (Siham 2026-12-25): its system's
    /// until changed in the game, for one that doesn't draw well wide.
    #[serde(default)]
    pub n64_widescreen_override: Option<bool>,
    /// A Nintendo 64 game's HD Textures (Siham 2026-12-26), when the player
    /// put a pack for it in Textures/N64: on unless turned off in the game.
    #[serde(default)]
    pub n64_textures_override: Option<bool>,
    /// A Nintendo 64 game's Touch Control: the D-pad for the few that use it.
    #[serde(default)]
    pub n64_touch_override: Option<u8>,
    /// A Nintendo 64 game's Pak (settings::PAK_*): AUTO's until changed in the game.
    #[serde(default)]
    pub n64_pak_override: Option<u8>,
    /// A game's Overclock in percent, changed in game (else its list's).
    #[serde(default)]
    pub overclock_override: Option<u8>,
}

pub const MOTION_MIN: u8 = 1;
pub const MOTION_MAX: u8 = 10;
pub const MOTION_DEFAULT: u8 = 5;
/// How much a sensitivity level scales a tilt or a turn: 1.0 at the
/// default, each step the same feel (x1.41 below it, x1.32 above), from
/// 0.25 at 1 to 4.0 at 10.
pub fn motion_factor(level: u8) -> f32 {
    let steps = f32::from(level.clamp(MOTION_MIN, MOTION_MAX)) - f32::from(MOTION_DEFAULT);
    2f32.powf(steps / if steps < 0.0 { 2.0 } else { 2.5 })
}

pub const SUN_SENSOR: u8 = 11;
pub const SUN_AUTO: u8 = 12;
/// Local time of day in minutes, from Android's status clock; u32::MAX
/// until the first one arrives.
pub static LOCAL_MINUTES: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(u32::MAX);
/// "HH:MM" from the status clock, in minutes since midnight.
pub fn set_local_clock(clock: &str) {
    let mut parts = clock.split(':').map(|part| part.parse::<u32>().ok());
    if let (Some(Some(hours)), Some(Some(minutes)), None) =
        (parts.next(), parts.next(), parts.next()) {
        if hours < 24 && minutes < 60 {
            LOCAL_MINUTES.store(hours * 60 + minutes, std::sync::atomic::Ordering::Relaxed);
        }
    }
}
/// AUTO: the sun follows the clock, as the real cartridge follows the
/// sky. Night until 6:00, full at 13:00, night again from 20:00. Without
/// a clock yet, half the gauge.
pub fn auto_sun(minutes: u32, top: u8) -> u8 {
    const RISE: f32 = 6.0 * 60.0;
    const SET: f32 = 20.0 * 60.0;
    if minutes == u32::MAX { return top.div_ceil(2); }
    let minutes = minutes as f32;
    if minutes <= RISE || minutes >= SET { return 0; }
    let day = std::f32::consts::PI * (minutes - RISE) / (SET - RISE);
    (f32::from(top) * day.sin()).round() as u8
}
/// Night, like RetroArch, or the real light when the handheld can
/// measure it. Each Boktai calibrates its sensor in the dark once and
/// counts its bars from there: calibrated under a manual sun, its gauge
/// never fills.
pub fn default_sun(light_sensor: bool) -> u8 {
    if light_sensor { SUN_SENSOR } else { 0 }
}
/// The highest manual sun: one per bar of the game's gauge, 8 in
/// Boktai 1 and 10 in Boktai 2 and 3.
pub fn sun_top(boktai1: bool) -> u8 {
    if boktai1 { 8 } else { 10 }
}
/// The light a solar cartridge reads for a manual sun, None for SENSOR.
/// Sun N shows N bars, measured on a KPA with the game calibrated at 0.
/// Boktai 1 (8 bars) uses mGBA's own steps (0x16 + GBA_LUX_LEVELS),
/// leaving out the two that repeated a bar (106 and 161). Boktai 2 (10
/// bars) showed 2 bars at 33, 3 at 39 and 45, 4 at 56, 5 at 68, 6 at 80,
/// 7 from 91 (flickering with 6 right there), 8 at 114, 9 at 137 and 10
/// from 183; 1 lies below 33.
pub fn sun_luminance(sun: u8, boktai1: bool) -> Option<u8> {
    const BOKTAI1: [u8; 9] = [22, 27, 33, 40, 49, 64, 84, 131, 205];
    const LATER: [u8; 11] = [22, 27, 33, 45, 56, 68, 80, 96, 114, 137, 183];
    if sun == SUN_SENSOR { return None; }
    let top = sun_top(boktai1);
    let sun = if sun == SUN_AUTO {
        auto_sun(LOCAL_MINUTES.load(std::sync::atomic::Ordering::Relaxed), top)
    } else { sun };
    let sun = usize::from(sun.min(top));
    Some(if boktai1 { BOKTAI1[sun] } else { LATER[sun] })
}
/// The brightest light a game accepts: from 254, Boktai 2 reads the
/// cartridge's answer as no sun at all and its gauge drains to 0.
pub const MAX_LUMINANCE: u8 = 253;
/// mGBA's own conversion of light sensor lux (cbrt(lux) * 8).
pub fn lux_luminance(lux: f32) -> u8 {
    (lux.max(0.0).cbrt() * 8.0).min(f32::from(MAX_LUMINANCE)) as u8
}

/// In GameEmulationLocal: whether the game's pacing and Run-Ahead are its own.
const PACING_OWN: &str = "pacing_own";
const RUN_AHEAD_OWN: &str = "run_ahead_own";

impl EmulationProfile {
    pub fn from_settings(settings: &Settings) -> Self {
        Self { show_fps: settings.show_fps,
            show_fps_override: None,
            stats_corner: settings.stats_corner,
            responsive_loop: settings.responsive_loop,
            run_ahead_frames: settings.run_ahead_frames,
            pacing_own: false, run_ahead_own: false,
            screen_shader: None, screen_bezel: None, screen_overlay: None, screen_custom_shader: None,
            colour_correction_override: None,
            gb_palettes_override: None, ff_speed_override: None,
            ff_sound_override: None, ff_steady_override: None, rewind_override: None,
            rewind_speed_override: None,
            turbo_override: None, rumble_override: None, rumble_level_override: None,
            eject_save_override: None, sun: None, motion: None,
            blending_override: None, lcd_effect_override: None, dither_override: None,
            upscaler_override: None,
            sprite_limit_override: None, left_bar_override: None, ws_palette_override: None,
            pokemini_palette_override: None, pokemini_filter_override: None,
            pokemini_lcd_mode_override: None, pokemini_shake_override: None,
            vignette_override: None, curvature_override: None,
            crop_bars_override: None, n64_widescreen_override: None, n64_textures_override: None,
            n64_touch_override: None, n64_pak_override: None,
            overclock_override: None }
    }
    /// Settings > Emulation as the game runs with it: its own choice, else
    /// the global one, for each of its rows.
    pub fn take_globals(&mut self, settings: &Settings) {
        if !self.pacing_own { self.responsive_loop = settings.responsive_loop; }
        if !self.run_ahead_own { self.run_ahead_frames = settings.run_ahead_frames; }
        match self.show_fps_override {
            Some(on) => self.show_fps = on,
            None => (self.show_fps, self.stats_corner) = (settings.show_fps, settings.stats_corner),
        }
    }
    /// Materialise the *current* game's per-ROM settings without mutating
    /// Settings.json or any other game's configured defaults.
    pub fn apply_visual_and_gameplay(&self, settings: &mut Settings, platform: Platform) {
        if let Some(shader)=self.screen_shader {
            // Non-destructive migration for GBA per-game profiles saved before
            // the official LCD Grid V2 replaced Slot's old Grid entry.
            let shader=if platform==Platform::Gba && shader==Shader::Grid {
                Shader::LcdGridV2
            } else { shader };
            settings.set_shader_for(platform,shader);
        }
        if let Some(value)=self.colour_correction_override {
            settings.set_colour_for(platform,value);
        }
        if let Some(value)=self.screen_bezel {settings.set_bezel_for(platform,value);}
        // The game's own overlay; one gone from the folder or of another
        // shape than this screen leaves the system's choice (Siham
        // 2026-12-05).
        match self.screen_overlay {
            Some(0)=>settings.set_custom_overlay_for(platform,None),
            Some(id)=>if let Some(entry)=crate::custom_overlay::find_id(platform,id) {
                settings.set_custom_overlay_for(platform,Some(entry.name));
            },
            None=>{}
        }
        // Likewise the game's own shader.
        match self.screen_custom_shader {
            Some(0)=>settings.set_custom_shader_for(platform,None),
            Some(id)=>if let Some(entry)=crate::custom_shader::find_id(platform,id) {
                settings.set_custom_shader_for(platform,Some(entry.name));
            },
            None=>{}
        }
        if let Some(value)=self.gb_palettes_override { settings.gb_palettes=value; }
        if let Some(value)=self.ff_speed_override { settings.ff_speed=value; }
        if let Some(value)=self.ff_sound_override { settings.ff_sound=value; }
        if let Some(value)=self.ff_steady_override { settings.ff_steady=value; }
        if let Some(value)=self.rewind_override { settings.rewind=value; }
        if let Some(speed)=self.rewind_speed_override { settings.rewind_speed=speed; }
        if let Some(value)=self.turbo_override { settings.turbo=value; }
        if let Some(value)=self.rumble_override { settings.rumble=value; }
        if let Some(level)=self.rumble_level_override { settings.rumble_level=level.clamp(1,4); }
        if let Some(value)=self.eject_save_override { settings.eject_save=value; }
        if let Some(value)=self.blending_override { *settings.blending_mut(platform)=value; }
        if let Some(value)=self.lcd_effect_override { settings.set_lcd_effect_for(platform,value); }
        if let Some(value)=self.dither_override {
            settings.set_dither_for(platform,value);
        }
        if let Some(value)=self.upscaler_override {
            if platform==Platform::Gba { settings.upscaler_gbav=value; }
        }
        if let Some(value)=self.sprite_limit_override {
            match platform {
                Platform::Sms => settings.no_sprite_limit_sms=value,
                Platform::Gg => settings.no_sprite_limit_gg=value,
                Platform::Nes => settings.no_sprite_limit_nes=value,
                Platform::Snes => settings.no_sprite_limit_snes=value,
                Platform::Md => settings.no_sprite_limit_md=value,
                Platform::Pce => settings.no_sprite_limit_pce=value,
                _ => {}
            }
        }
        if let Some(value)=self.left_bar_override {
            match platform {
                Platform::Sms => settings.hide_left_bar_sms=value,
                Platform::Nes => settings.hide_left_bar_nes=value,
                _ => {}
            }
        }
        if platform==Platform::Ws {
            if let Some(value)=self.ws_palette_override { settings.ws_palette=value; }
        }
        if let Some(value)=self.vignette_override { settings.set_crt_look(platform,false,value); }
        if let Some(value)=self.curvature_override { settings.set_crt_look(platform,true,value); }
        if let Some(value)=self.crop_bars_override { settings.crop_bars=value; }
        if let Some(value)=self.n64_widescreen_override { settings.n64_keep_4_3=!value; }
        if let Some(value)=self.n64_textures_override { settings.n64_no_textures=!value; }
        if let Some(value)=self.n64_touch_override { settings.n64_touch=value; }
        if platform==Platform::N64 { settings.n64_game_pak=self.n64_pak_override; }
        if self.overclock_override.is_some() { settings.overclock=self.overclock_override; }
        if platform==Platform::Pokemini {
            if let Some(value)=self.pokemini_palette_override { settings.pokemini_palette=value; }
            if let Some(value)=self.pokemini_filter_override { settings.pokemini_lcd_filter=value; }
            if let Some(value)=self.pokemini_lcd_mode_override { settings.pokemini_lcd_mode=value; }
            if let Some(value)=self.pokemini_shake_override { settings.pokemini_no_shake=value; }
        }
    }

    /// Screen/Gameplay pause edits are scoped to the current cart and core.
    /// Using the existing global Settings::change() preserves Slot's exact
    /// cycling rules, including its KONKR X/Y Buttons naming/values.
    pub fn change_visual_and_gameplay(&mut self, global: &Settings,
        platform: Platform, key: usize, right: bool) -> bool
    {
        let mut view=global.clone();
        self.apply_visual_and_gameplay(&mut view,platform);
        // Menu key 1 inherited shared GB/GBC shader from RC1. Route
        // GBC to its new key without altering the GBA or GB settings.
        let actual_key=match (platform,key) {
            (Platform::Gbc,1)=>21,
            (Platform::Gba,2)=>22,
            (Platform::Gbc,2)=>23,
            (Platform::Gb,2)=>24,
            (_,25..=27|44..=46)=>Settings::bezel_key(platform),
            (_,47..=49)=>Settings::home_shader_key(platform).unwrap_or(key),
            _=>key,
        };
        if let Some(owner) = Settings::lcd_effect_platform(actual_key) {
            if owner != platform { return false; }
        }
        if !view.change(actual_key,right) { return false; }
        match key {
            0 if platform==Platform::Gba => {
                self.screen_shader=Some(view.shader_gba);
                self.screen_custom_shader=Some(view.custom_shader_for(platform)
                    .map_or(0,crate::custom_overlay::id));
            }
            // The paused game's rows send each system's own key (21 GBC
            // shader, 22/23/24 corrections); 1 and 2 are the old shared ones.
            1|21|47..=49|settings::SHADER_SMS_KEY|settings::SHADER_GG_KEY
            |settings::SHADER_NGP_KEY|settings::SHADER_WS_KEY
            |settings::SHADER_LYNX_KEY|settings::SHADER_POKEMINI_KEY
            |settings::SHADER_PICO8_KEY|settings::SHADER_NEOGEO_KEY|settings::SHADER_PCE_KEY
            |settings::SHADER_32X_KEY|settings::SHADER_N64_KEY|settings::SHADER_ARCADE_KEY
                if platform!=Platform::Gba => {
                self.screen_shader=Some(view.shader_for(platform));
                self.screen_custom_shader=Some(view.custom_shader_for(platform)
                    .map_or(0,crate::custom_overlay::id));
            }
            2|22|23|24 => self.colour_correction_override=Some(view.colour_for(platform)),
            25..=27|44..=46|settings::BEZEL_SMS_KEY..=settings::BEZEL_POKEMINI_KEY
            |settings::BEZEL_NEOGEO_KEY|settings::BEZEL_PCE_KEY|settings::BEZEL_PICO8_KEY
            |settings::BEZEL_32X_KEY|settings::BEZEL_N64_KEY|settings::BEZEL_ARCADE_KEY =>
            {
                self.screen_bezel=Some(view.bezel_for(platform));
                self.screen_overlay=Some(view.custom_overlay_for(platform)
                    .map_or(0,crate::custom_overlay::id));
            }
            3 if platform==Platform::Gb =>
                self.gb_palettes_override=Some(view.gb_palettes),
            4 => self.ff_speed_override=Some(view.ff_speed),
            5 => {
                self.ff_sound_override=Some(view.ff_sound);
                self.ff_steady_override=Some(view.ff_steady);
            },
            6 => {
                self.rewind_override=Some(view.rewind);
                self.rewind_speed_override=Some(view.rewind_speed);
            },
            7 => self.turbo_override=Some(view.turbo),
            8 => {
                self.rumble_override=Some(view.rumble);
                self.rumble_level_override=Some(view.rumble_level);
            },
            9 => self.eject_save_override=Some(view.eject_save),
            60..=65|settings::BLENDING_SMS_KEY|settings::BLENDING_GG_KEY
            |settings::BLENDING_NGP_KEY|settings::BLENDING_WS_KEY
            |settings::BLENDING_LYNX_KEY|settings::BLENDING_POKEMINI_KEY
            |settings::BLENDING_PICO8_KEY|settings::BLENDING_NEOGEO_KEY|settings::BLENDING_PCE_KEY
            |settings::BLENDING_32X_KEY|settings::BLENDING_N64_KEY|settings::BLENDING_ARCADE_KEY =>
                self.blending_override=Some(view.blending_for(platform)),
            k if Settings::lcd_effect_platform(k) == Some(platform) =>
                self.lcd_effect_override=Some(view.lcd_effect_for(platform)),
            69 if platform==Platform::Md => self.dither_override=Some(view.dither_blend_md),
            settings::DITHER_32X_KEY if platform==Platform::Sega32x =>
                self.dither_override=Some(view.dither_blend_32x),
            k if Settings::crt_platform(k).is_some_and(|(p, _)| p == platform) => {
                let (_, curve) = Settings::crt_platform(k).unwrap_or((platform, false));
                let value = view.crt_look(platform, curve);
                if curve { self.curvature_override=Some(value) } else { self.vignette_override=Some(value) }
            }
            70 if platform==Platform::Gba => self.upscaler_override=Some(view.upscaler_gbav),
            settings::SPRITE_LIMIT_SMS_KEY|settings::SPRITE_LIMIT_GG_KEY
                if matches!(platform,Platform::Sms|Platform::Gg) =>
                self.sprite_limit_override=Some(if platform==Platform::Gg
                    {view.no_sprite_limit_gg} else {view.no_sprite_limit_sms}),
            settings::SPRITE_LIMIT_NES_KEY if platform==Platform::Nes =>
                self.sprite_limit_override=Some(view.no_sprite_limit_nes),
            settings::SPRITE_LIMIT_SNES_KEY if platform==Platform::Snes =>
                self.sprite_limit_override=Some(view.no_sprite_limit_snes),
            settings::SPRITE_LIMIT_MD_KEY if platform==Platform::Md =>
                self.sprite_limit_override=Some(view.no_sprite_limit_md),
            settings::SPRITE_LIMIT_PCE_KEY if platform==Platform::Pce =>
                self.sprite_limit_override=Some(view.no_sprite_limit_pce),
            settings::CROP_BARS_KEY if crate::video_mode::home_console(platform) =>
                self.crop_bars_override=Some(view.crop_bars),
            settings::N64_WIDESCREEN_KEY if platform==Platform::N64 =>
                self.n64_widescreen_override=Some(!view.n64_keep_4_3),
            settings::N64_TEXTURES_KEY if platform==Platform::N64 =>
                self.n64_textures_override=Some(!view.n64_no_textures),
            settings::N64_TOUCH_KEY if platform==Platform::N64 =>
                self.n64_touch_override=Some(view.n64_touch),
            settings::LEFT_BAR_SMS_KEY if platform==Platform::Sms =>
                self.left_bar_override=Some(view.hide_left_bar_sms),
            settings::LEFT_BAR_NES_KEY if platform==Platform::Nes =>
                self.left_bar_override=Some(view.hide_left_bar_nes),
            settings::WS_PALETTE_KEY if platform==Platform::Ws =>
                self.ws_palette_override=Some(view.ws_palette),
            settings::POKEMINI_PALETTE_KEY if platform==Platform::Pokemini =>
                self.pokemini_palette_override=Some(view.pokemini_palette),
            settings::POKEMINI_FILTER_KEY if platform==Platform::Pokemini =>
                self.pokemini_filter_override=Some(view.pokemini_lcd_filter),
            settings::POKEMINI_LCD_MODE_KEY if platform==Platform::Pokemini =>
                self.pokemini_lcd_mode_override=Some(view.pokemini_lcd_mode),
            settings::POKEMINI_SHAKE_KEY if platform==Platform::Pokemini =>
                self.pokemini_shake_override=Some(view.pokemini_no_shake),
            _ => return false,
        }
        true
    }

    pub fn sanitize(mut self) -> Self {
        if self.run_ahead_frames > 2 { self.run_ahead_frames = 0; }
        if self.rewind_speed_override.is_some_and(|speed|
            !settings::REWIND_SPEEDS.contains(&speed)) {
            self.rewind_speed_override=None;
        }
        if !settings::SPEEDS.contains(&self.ff_speed_override.unwrap_or(2)) {
            self.ff_speed_override=None;
        }
        if self.sun.is_some_and(|sun| sun > SUN_AUTO) { self.sun = None; }
        if self.motion.is_some_and(|m| !(MOTION_MIN..=MOTION_MAX).contains(&m)) {
            self.motion = None;
        }
        self
    }
    pub fn change(&mut self, key: usize, right: bool) -> bool {
        let before = *self;
        match key {
            10 => {
                (self.show_fps, self.stats_corner) =
                    settings::step_stats(self.show_fps, self.stats_corner, right);
                self.show_fps_override = Some(self.show_fps);
            },
            11 => {
                self.responsive_loop = !self.responsive_loop;
                self.pacing_own = true;
            },
            12 => {
                self.run_ahead_frames = settings::cycle_u8(self.run_ahead_frames, 2, right);
                self.run_ahead_own = true;
            },
            _ => return false,
        }
        *self != before
    }
    /// The game's motion sensitivity.
    pub fn motion(&self) -> u8 {
        self.motion.unwrap_or(MOTION_DEFAULT).clamp(MOTION_MIN, MOTION_MAX)
    }
    /// One step up or down, stopping at the ends.
    pub fn change_motion(&mut self, up: bool) {
        let level = self.motion();
        self.motion = Some(if up { (level + 1).min(MOTION_MAX) }
            else { level.saturating_sub(1).max(MOTION_MIN) });
    }
    /// The game's sun, `top` being its highest manual level.
    pub fn sun(&self, light_sensor: bool, top: u8) -> u8 {
        match self.sun {
            Some(SUN_SENSOR) if !light_sensor => default_sun(false),
            Some(SUN_SENSOR) => SUN_SENSOR,
            Some(SUN_AUTO) => SUN_AUTO,
            Some(sun) => sun.min(top),
            None => default_sun(light_sensor),
        }
    }
    /// 0, 1 … top, SENSOR when the handheld has a light sensor, AUTO,
    /// then round to 0 again: in the menu and with the in-game shortcuts.
    pub fn change_sun(&mut self, light_sensor: bool, top: u8, right: bool) {
        let sensor = light_sensor as u8;
        let at = match self.sun(light_sensor, top) {
            SUN_SENSOR => top + 1,
            SUN_AUTO => top + 1 + sensor,
            sun => sun,
        };
        let next = settings::cycle_u8(at, top + 1 + sensor, right);
        self.sun = Some(match next {
            next if next <= top => next,
            next if next == top + 1 + sensor => SUN_AUTO,
            _ => SUN_SENSOR,
        });
    }
    fn legacy_path(root: &Path, uri: &str) -> PathBuf {
        core_selection::game_file(&root.join("GameEmulation"), uri, ".json")
    }
    fn path(root: &Path, uri: &str, core: Core) -> PathBuf {
        core_selection::game_file(&root.join("GameEmulation"), uri, &format!(".{}.json", core.as_str()))
    }
    /// Core-specific profiles supersede old ROM-only JSON files. Reading an
    /// old profile never migrates or deletes it: the other core can still
    /// inherit it until the user customizes or resets that core explicitly.
    pub fn load(root: &Path, uri: &str, core: Core) -> Option<Self> {
        let value: serde_json::Value = match fs::read(Self::path(root, uri, core)) {
            Ok(bytes) => {
                let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
                // A reset must mask legacy ROM-only overrides for this core.
                if value.get("inherit_global").and_then(|v| v.as_bool()) == Some(true) {
                    return None;
                }
                value
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound =>
                serde_json::from_slice(&fs::read(Self::legacy_path(root, uri)).ok()?).ok()?,
            Err(_) => return None,
        };
        let native = settings::legacy_pacing_is_native(&value);
        serde_json::from_value::<Self>(value).ok().map(|mut profile| {
            if native { profile.responsive_loop = false; }
            profile.take_device_fields(root, uri, core);
            profile.sanitize()
        })
    }

    /// A game's Frame Pacing, Run-Ahead and overlay belong to the handheld
    /// (its chip and screen): kept in GameEmulationLocal, which the slot.
    /// folder never copies. A profile from another handheld takes this
    /// one's own, its global ones when it has none for the game (Siham
    /// 2026-11-16, slot. 2.5).
    fn local_path(root: &Path, uri: &str, core: Core) -> PathBuf {
        root.join("GameEmulationLocal").join(format!("{}.{}.json", core_selection::key(uri), core.as_str()))
    }
    fn take_device_fields(&mut self, root: &Path, uri: &str, core: Core) {
        let local = fs::read(Self::local_path(root, uri, core)).ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
        match local {
            Some(local) => {
                if let Some(v) = local.get("responsive_loop").and_then(|v| v.as_bool()) { self.responsive_loop = v; }
                if let Some(v) = local.get("run_ahead_frames").and_then(|v| v.as_u64()) { self.run_ahead_frames = v.min(2) as u8; }
                let own = |key| local.get(key).and_then(|v| v.as_bool()).unwrap_or(true);
                (self.pacing_own, self.run_ahead_own) = (own(PACING_OWN), own(RUN_AHEAD_OWN));
                self.screen_bezel = local.get("screen_bezel").cloned()
                    .and_then(|v| serde_json::from_value::<Option<Bezel>>(v).ok()).flatten();
            }
            // Before this handheld kept any (2.4's files, tests): as saved.
            None if !root.join("GameEmulationLocal").is_dir() =>
                (self.pacing_own, self.run_ahead_own) = (true, true),
            None => {
                (self.pacing_own, self.run_ahead_own) = (false, false);
                if let Some((responsive, ahead)) = settings::device_pacing(root) {
                    self.responsive_loop = responsive;
                    self.run_ahead_frames = ahead;
                }
                self.screen_bezel = None;
            }
        }
    }
    fn save_device_fields(&self, root: &Path, uri: &str, core: Core) -> io::Result<()> {
        let data = serde_json::to_vec(&serde_json::json!({
            "responsive_loop": self.responsive_loop,
            "run_ahead_frames": self.run_ahead_frames,
            PACING_OWN: self.pacing_own,
            RUN_AHEAD_OWN: self.run_ahead_own,
            "screen_bezel": self.screen_bezel,
        })).map_err(io::Error::other)?;
        Self::atomic_write(&Self::local_path(root, uri, core), &data)
    }
    /// The first 2.5 start on a handheld: its games' own pacing and overlays
    /// so far are this handheld's.
    pub fn keep_device_fields_once(root: &Path) {
        let local = root.join("GameEmulationLocal");
        if local.exists() { return; }
        let _ = fs::create_dir_all(&local);
        let Ok(dir) = fs::read_dir(root.join("GameEmulation")) else { return };
        for file in dir.flatten() {
            let name = file.file_name();
            let Some(name) = name.to_str() else { continue };
            // `<key>.<core>.json`: the per-core profiles.
            if name.matches('.').count() != 2 || !name.ends_with(".json") { continue; }
            let Ok(bytes) = fs::read(file.path()) else { continue };
            let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else { continue };
            if value.get("inherit_global").is_some() { continue; }
            let keep = serde_json::json!({
                "responsive_loop": value.get("responsive_loop").cloned().unwrap_or(serde_json::json!(false)),
                "run_ahead_frames": value.get("run_ahead_frames").cloned().unwrap_or(serde_json::json!(0)),
                "screen_bezel": value.get("screen_bezel").cloned().unwrap_or(serde_json::Value::Null),
            });
            let _ = slot_store::atomic_write(&local.join(name), keep.to_string().as_bytes());
        }
    }
    /// Before 3.5.0 any change in a game, its shader say, kept the Frame
    /// Pacing and Run-Ahead of the moment for it, and Settings > Emulation no
    /// longer reached it. Once, with the global ones of then: what differs
    /// was this game's own choice, the rest follows.
    pub fn free_inherited_pacing_once(root: &Path, responsive: bool, run_ahead: u8) {
        let local = root.join("GameEmulationLocal");
        let done = local.join(".pacing-own");
        if done.exists() { return; }
        let Ok(dir) = fs::read_dir(&local) else { return };
        let mut kept = true;
        for file in dir.flatten() {
            if file.path().extension().is_none_or(|e| e != "json") { continue; }
            let Ok(bytes) = fs::read(file.path()) else { continue };
            let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(&bytes) else { continue };
            let Some(map) = value.as_object_mut() else { continue };
            let pacing = map.get("responsive_loop").and_then(|v| v.as_bool()).is_some_and(|v| v != responsive);
            let ahead = map.get("run_ahead_frames").and_then(|v| v.as_u64()).is_some_and(|v| v != u64::from(run_ahead));
            if map.contains_key(PACING_OWN) { continue; }
            map.insert(PACING_OWN.into(), pacing.into());
            map.insert(RUN_AHEAD_OWN.into(), ahead.into());
            kept &= slot_store::atomic_write(&file.path(), value.to_string().as_bytes()).is_ok();
        }
        if kept { let _ = slot_store::atomic_write(&done, b"1"); }
    }
    fn atomic_write(path: &Path, data: &[u8]) -> io::Result<()> {
        fs::create_dir_all(path.parent().expect("app-owned profile path"))?;
        // fsync before and after the rename: a power cut keeps either the
        // previous profile or the new one, never an empty file.
        slot_store::atomic_write(path, data)
    }
    pub fn save(self, root: &Path, uri: &str, core: Core) -> io::Result<()> {
        let profile = self.sanitize();
        profile.save_device_fields(root, uri, core)?;
        let data = serde_json::to_vec_pretty(&profile).map_err(io::Error::other)?;
        Self::atomic_write(&Self::path(root, uri, core), &data)
    }
    /// Reset only the selected core. A tiny marker masks an earlier per-ROM
    /// profile without rewriting or deleting that legacy file (or the other
    /// core's profile). With no legacy profile, removal restores inheritance.
    pub fn clear(root: &Path, uri: &str, core: Core) -> io::Result<()> {
        let path = Self::path(root, uri, core);
        let _ = fs::remove_file(Self::local_path(root, uri, core));
        if Self::legacy_path(root, uri).exists() {
            Self::atomic_write(&path, br#"{"inherit_global":true}"#)
        } else {
            match fs::remove_file(path) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                result => result,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_3_0_picture_options_changed_in_game_are_this_games() {
        let global = Settings::default();
        let mut profile = EmulationProfile::from_settings(&global);
        assert!(profile.change_visual_and_gameplay(&global, Platform::Gg, settings::SPRITE_LIMIT_GG_KEY, true));
        let mut view = global.clone();
        profile.apply_visual_and_gameplay(&mut view, Platform::Gg);
        assert_ne!(view.no_sprite_limit_gg, global.no_sprite_limit_gg, "this game's sprite limit");
        assert_eq!(view.no_sprite_limit_sms, global.no_sprite_limit_sms, "the Master System keeps its own");
        let mut mini = EmulationProfile::from_settings(&global);
        assert!(mini.change_visual_and_gameplay(&global, Platform::Pokemini, settings::POKEMINI_PALETTE_KEY, true));
        let mut view = global.clone();
        mini.apply_visual_and_gameplay(&mut view, Platform::Pokemini);
        assert_ne!(view.pokemini_palette, global.pokemini_palette);
        // Sound and language are the system's, never a game's.
        assert!(!mini.change_visual_and_gameplay(&global, Platform::Pokemini, settings::FM_SMS_KEY, true));
    }

    #[test]
    fn a_games_pacing_and_overlay_from_another_handheld_are_this_ones() {
        let root = std::env::temp_dir().join(format!("slot-profile-device-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        EmulationProfile::keep_device_fields_once(&root);
        let uri = "content://roms/a";
        let mine = EmulationProfile { responsive_loop: true, run_ahead_frames: 1,
            pacing_own: true, run_ahead_own: true,
            screen_bezel: Some(Bezel::None), ..EmulationProfile::default() };
        mine.clone().save(&root, uri, Core::Mgba).unwrap();
        // Another handheld's profile for the game comes through the folder.
        let theirs = EmulationProfile { responsive_loop: false, run_ahead_frames: 0,
            screen_bezel: Some(Bezel::Default), turbo_override: Some(true), ..EmulationProfile::default() };
        fs::write(EmulationProfile::path(&root, uri, Core::Mgba), serde_json::to_vec(&theirs).unwrap()).unwrap();
        let loaded = EmulationProfile::load(&root, uri, Core::Mgba).unwrap();
        assert!(loaded.responsive_loop);
        assert_eq!(loaded.run_ahead_frames, 1);
        assert_eq!(loaded.screen_bezel, Some(Bezel::None));
        assert_eq!(loaded.turbo_override, Some(true), "a taste follows");
        // A game this handheld never set: its global pacing, no overlay of its own.
        fs::remove_file(EmulationProfile::local_path(&root, uri, Core::Mgba)).unwrap();
        let fresh = EmulationProfile::load(&root, uri, Core::Mgba).unwrap();
        assert_eq!(fresh.screen_bezel, None);
        let _ = fs::remove_dir_all(&root);
    }
    #[test]
    fn frame_pacing_changed_in_settings_reaches_a_game_whose_shader_was_changed() {
        let root = std::env::temp_dir().join(format!("slot-profile-pacing-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let mut settings = Settings { responsive_loop: false, run_ahead_frames: 0, ..Settings::default() };
        let uri = "content://roms/a";
        let mut game = EmulationProfile::from_settings(&settings);
        game.screen_shader = Some(Shader::CrtRoyale);
        game.save(&root, uri, Core::Mgba).unwrap();
        settings.responsive_loop = true;
        settings.run_ahead_frames = 1;
        let mut game = EmulationProfile::load(&root, uri, Core::Mgba).unwrap();
        game.take_globals(&settings);
        assert_eq!((game.responsive_loop, game.run_ahead_frames), (true, 1));
        assert_eq!(game.screen_shader, Some(Shader::CrtRoyale));
        // Changed in the game: its own from then on, and that row alone.
        assert!(game.change(11, true));
        game.save(&root, uri, Core::Mgba).unwrap();
        settings.run_ahead_frames = 2;
        let mut game = EmulationProfile::load(&root, uri, Core::Mgba).unwrap();
        game.take_globals(&settings);
        assert_eq!((game.responsive_loop, game.run_ahead_frames), (false, 2));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn games_kept_at_the_old_global_pacing_follow_settings_again_and_a_choice_stays() {
        let root = std::env::temp_dir().join(format!("slot-profile-free-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let local = root.join("GameEmulationLocal");
        fs::create_dir_all(&local).unwrap();
        let old = |uri: &str, responsive: bool, ahead: u8| {
            EmulationProfile::default().save(&root, uri, Core::Mgba).unwrap();
            fs::write(EmulationProfile::local_path(&root, uri, Core::Mgba),
                format!(r#"{{"responsive_loop":{responsive},"run_ahead_frames":{ahead},"screen_bezel":null}}"#)).unwrap();
        };
        old("same", false, 0);
        old("chosen", true, 2);
        EmulationProfile::free_inherited_pacing_once(&root, false, 0);
        let now = Settings { responsive_loop: true, run_ahead_frames: 1, ..Settings::default() };
        let pacing = |uri: &str, settings: &Settings| {
            let mut game = EmulationProfile::load(&root, uri, Core::Mgba).unwrap();
            game.take_globals(settings);
            (game.responsive_loop, game.run_ahead_frames)
        };
        assert_eq!(pacing("same", &now), (true, 1));
        assert_eq!(pacing("chosen", &now), (true, 2));
        // Once: a later start with other globals changes nothing of it.
        EmulationProfile::free_inherited_pacing_once(&root, true, 2);
        let native = Settings { responsive_loop: false, run_ahead_frames: 0, ..Settings::default() };
        assert_eq!(pacing("chosen", &native), (true, 2));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn motion_sensitivity_steps_between_its_ends() {
        let mut profile = EmulationProfile::default();
        assert_eq!(profile.motion(), MOTION_DEFAULT);
        assert_eq!(motion_factor(profile.motion()), 1.0, "the default leaves the sensors alone");
        profile.change_motion(true);
        assert_eq!(profile.motion(), 6);
        for _ in 0..10 { profile.change_motion(true); }
        assert_eq!(profile.motion(), MOTION_MAX);
        for _ in 0..20 { profile.change_motion(false); }
        assert_eq!(profile.motion(), MOTION_MIN);
        assert_eq!(motion_factor(MOTION_MIN), 0.25);
        assert!((motion_factor(MOTION_MAX) - 4.0).abs() < 1e-5);
        assert!((motion_factor(3) - 0.5).abs() < 1e-6);
        assert_eq!(EmulationProfile { motion: Some(42), ..profile }.sanitize().motion, None);
    }

    #[test]
    fn sun_follows_the_handheld_until_chosen() {
        let mut profile=EmulationProfile::default();
        assert_eq!(profile.sun(true, 10), SUN_SENSOR);
        assert_eq!(profile.sun(false, 10), 0, "night, to calibrate in the dark");
        profile.change_sun(true, 10, true);
        assert_eq!(profile.sun(true, 10), SUN_AUTO, "after SENSOR comes AUTO");
        profile.change_sun(true, 10, true);
        assert_eq!(profile.sun(true, 10), 0, "after AUTO comes 0");
        profile.change_sun(false, 10, false);
        assert_eq!(profile.sun(false, 10), SUN_AUTO, "AUTO closes the round");
        profile.change_sun(false, 10, false);
        assert_eq!(profile.sun(false, 10), 10);
        assert_eq!(profile.sun(false, 8), 8, "Boktai 1 stops at 8 bars");
        profile.change_sun(true, 8, true);
        assert_eq!(profile.sun(true, 8), SUN_SENSOR, "SENSOR follows 8 in Boktai 1");
        profile.change_sun(true, 8, true);
        assert_eq!(profile.sun(true, 8), SUN_AUTO, "then AUTO");
        profile.change_sun(true, 8, true);
        assert_eq!(profile.sun(true, 8), 0, "then 0 again");
        profile.change_sun(true, 8, false);
        assert_eq!(profile.sun(true, 8), SUN_AUTO, "and back the other way");
        profile.change_sun(false, 8, false);
        assert_eq!(profile.sun(false, 8), 8, "no SENSOR without a light sensor");
        assert_eq!(EmulationProfile { sun: Some(SUN_AUTO), ..profile }.sanitize().sun,
            Some(SUN_AUTO));
        profile.sun=Some(SUN_SENSOR);
        assert_eq!(profile.sun(false, 10), 0, "no light sensor on this handheld");
        assert_eq!(sun_luminance(SUN_SENSOR, true), None);
        assert_eq!(sun_luminance(0, true), Some(0x16));
        assert_eq!(sun_luminance(7, true), Some(0x16 + 109));
        assert_eq!(sun_luminance(8, true), Some(0x16 + 183));
        assert_eq!(sun_luminance(10, true), Some(0x16 + 183));
        assert_eq!(sun_luminance(0, false), Some(22));
        assert_eq!(sun_luminance(5, false), Some(68));
        assert_eq!(sun_luminance(10, false), Some(183));
        assert_eq!(lux_luminance(1000.0), 80);
        assert_eq!(lux_luminance(1e9), MAX_LUMINANCE);
        assert_eq!(EmulationProfile { sun: Some(40), ..profile }.sanitize().sun, None);
    }
    #[test]
    fn auto_sun_follows_the_clock() {
        let at = |h: u32, m: u32| auto_sun(h * 60 + m, 10);
        assert_eq!(at(3, 0), 0);
        assert_eq!(at(6, 0), 0);
        assert_eq!(at(9, 30), 7);
        assert_eq!(at(13, 0), 10, "full at 13:00");
        assert_eq!(at(16, 30), 7);
        assert_eq!(at(20, 0), 0);
        assert_eq!(auto_sun(13 * 60, 8), 8);
        assert_eq!(auto_sun(u32::MAX, 10), 5, "half the gauge without a clock");
        set_local_clock("bad");
        set_local_clock("25:00");
        assert_eq!(LOCAL_MINUTES.load(std::sync::atomic::Ordering::Relaxed), u32::MAX);
        set_local_clock("13:00");
        assert_eq!(sun_luminance(SUN_AUTO, false), Some(183));
        assert_eq!(sun_luminance(SUN_AUTO, true), Some(0x16 + 183));
    }
    #[test]
    fn old_per_game_gba_grid_becomes_grid_v2_without_changing_gb() {
        let profile=EmulationProfile {
            screen_shader: Some(Shader::Grid), ..Default::default()
        };
        let mut gba=Settings::default();
        profile.apply_visual_and_gameplay(&mut gba,Platform::Gba);
        assert_eq!(gba.shader_gba,Shader::LcdGridV2);
        let mut gb=Settings::default();
        profile.apply_visual_and_gameplay(&mut gb,Platform::Gb);
        assert_eq!(gb.shader_gb,Shader::Grid);
    }

    #[test]
    fn legacy_globals_inherited_until_game_is_customized() {
        let mut settings = Settings::default();
        settings.responsive_loop = true;
        let mut profile = EmulationProfile::from_settings(&settings);
        assert!(profile.responsive_loop);
        assert!(profile.change(12, true));
        assert_eq!(profile.run_ahead_frames, 1);
        assert!(profile.change(12, true));
        assert_eq!(profile.run_ahead_frames, 2);
        assert!(profile.change(12, true));
        assert_eq!(profile.run_ahead_frames, 0);
        assert_eq!(EmulationProfile::default().show_fps_override, None);
    }

    #[test]
    fn old_per_game_pacing_modes_become_native() {
        let root = std::env::temp_dir().join(format!(
            "slot-konkr-emulation-pacing-{}", std::process::id()));
        let uri = "content://roms/pacing";
        let path = EmulationProfile::path(&root, uri, Core::Mgba);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        for old in [r#"{"responsive_pacing":true,"run_ahead_frames":1}"#,
            r#"{"responsive_pacing":true,"display_sync_pacing":true}"#,
            r#"{"hybrid_pacing":true}"#, r#"{"retroarch_clock_pacing":true}"#,
            r#"{"retroarch_sync_pacing":false,"responsive_loop":true}"#] {
            fs::write(&path, old).unwrap();
            let p = EmulationProfile::load(&root, uri, Core::Mgba).unwrap();
            assert!(!p.responsive_loop, "{old}");
        }
        fs::write(&path,
            r#"{"retroarch_sync_pacing":true,"responsive_loop":true,"run_ahead_frames":1}"#)
            .unwrap();
        let kept = EmulationProfile::load(&root, uri, Core::Mgba).unwrap();
        assert!(kept.responsive_loop && kept.run_ahead_frames == 1);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn per_game_frame_pacing_toggles_and_roundtrips_without_global_changes() {
        let globals = Settings::first_install_defaults();
        let mut profile = EmulationProfile::from_settings(&globals);
        assert!(!profile.responsive_loop);
        assert!(profile.change(11, true));
        assert!(profile.responsive_loop);
        let json = serde_json::to_string(&profile).unwrap();
        let restored: EmulationProfile = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, profile);
        assert!(!globals.responsive_loop);
        assert!(profile.change(11, false) && !profile.responsive_loop);
    }

    #[test]
    fn widescreen_is_turned_off_for_one_n64_game_alone() {
        let globals = Settings::first_install_defaults();
        assert!(settings::CoreExtras::of(&globals).n64_widescreen, "on for every game");
        let mut profile = EmulationProfile::from_settings(&globals);
        assert!(profile.change_visual_and_gameplay(&globals, Platform::N64, settings::N64_WIDESCREEN_KEY, true));
        let kept: EmulationProfile =
            serde_json::from_str(&serde_json::to_string(&profile).unwrap()).unwrap();
        let mut view = globals.clone();
        kept.apply_visual_and_gameplay(&mut view, Platform::N64);
        assert!(!settings::CoreExtras::of(&view).n64_widescreen, "4:3 in this game");
        assert!(settings::CoreExtras::of(&globals).n64_widescreen, "the others stay wide");
        // Another game with a profile of its own follows the system's.
        let other = EmulationProfile::from_settings(&globals);
        let mut off = globals.clone();
        off.n64_keep_4_3 = true;
        other.apply_visual_and_gameplay(&mut off, Platform::N64);
        assert!(!settings::CoreExtras::of(&off).n64_widescreen);
    }

    #[test]
    fn hd_textures_are_turned_off_and_on_for_one_n64_game_alone() {
        let globals = Settings::first_install_defaults();
        assert!(settings::CoreExtras::of(&globals).n64_textures, "a pack put in the folder is used");
        let mut profile = EmulationProfile::from_settings(&globals);
        let seen: Vec<_> = (0..2).map(|_| {
            assert!(profile.change_visual_and_gameplay(&globals, Platform::N64, settings::N64_TEXTURES_KEY, true));
            let kept: EmulationProfile =
                serde_json::from_str(&serde_json::to_string(&profile).unwrap()).unwrap();
            let mut view = globals.clone();
            kept.apply_visual_and_gameplay(&mut view, Platform::N64);
            settings::CoreExtras::of(&view).n64_textures
        }).collect();
        assert_eq!(seen, [false, true]);
        assert!(!profile.change_visual_and_gameplay(&globals, Platform::Gba, settings::N64_TEXTURES_KEY, true));
        assert!(!serde_json::to_string(&globals).unwrap().contains("textures"), "never a system setting");
    }

    #[test]
    fn touch_control_is_each_n64_games_own() {
        use settings::TouchControl;
        let globals = Settings::first_install_defaults();
        assert_eq!(globals.n64_touch_control(), TouchControl::Stick);
        let mut profile = EmulationProfile::from_settings(&globals);
        let seen: Vec<_> = (0..3).map(|_| {
            assert!(profile.change_visual_and_gameplay(&globals, Platform::N64, settings::N64_TOUCH_KEY, true));
            let mut view = globals.clone();
            profile.apply_visual_and_gameplay(&mut view, Platform::N64);
            view.n64_touch_control()
        }).collect();
        assert_eq!(seen, [TouchControl::Dpad, TouchControl::Off, TouchControl::Stick]);
        assert!(!profile.change_visual_and_gameplay(&globals, Platform::Gba, settings::N64_TOUCH_KEY, true));
    }

    #[test]
    fn crop_black_bars_is_each_home_console_games_own() {
        let globals = Settings::first_install_defaults();
        assert!(!globals.crop_bars, "no game is cut unless asked");
        for platform in settings::CRT_PLATFORMS.into_iter().chain([Platform::Sega32x, Platform::Arcade]) {
            let mut profile = EmulationProfile::from_settings(&globals);
            assert!(profile.change_visual_and_gameplay(&globals, platform, settings::CROP_BARS_KEY, true));
            let kept: EmulationProfile =
                serde_json::from_str(&serde_json::to_string(&profile).unwrap()).unwrap();
            let mut view = globals.clone();
            kept.apply_visual_and_gameplay(&mut view, platform);
            assert!(settings::CoreExtras::of(&view).crops_bars(platform), "{platform:?}");
            assert!(!settings::CoreExtras::of(&globals).crops_bars(platform));
            // Off again: the game's own Off.
            assert!(profile.change_visual_and_gameplay(&view, platform, settings::CROP_BARS_KEY, true));
            assert_eq!(profile.crop_bars_override, Some(false));
        }
        let mut profile = EmulationProfile::from_settings(&globals);
        assert!(!profile.change_visual_and_gameplay(&globals, Platform::Gba, settings::CROP_BARS_KEY, true));
        assert!(settings::CoreExtras::of(&globals).crops_bars(Platform::N64), "the N64's row, on");
    }

    #[test]
    fn home_vignette_curvature_and_neo_geo_pce_looks_are_per_game() {
        // 3.2.1: Vignette +5 out of the box, the Neo Geo's off.
        assert_eq!(Settings::first_install_defaults().crt_vignette, settings::VIGNETTE_3_2_1);
        let mut globals = Settings::first_install_defaults();
        globals.crt_vignette = [0; 6];
        for platform in settings::CRT_PLATFORMS {
            let mut profile = EmulationProfile::from_settings(&globals);
            for curve in [false, true] {
                let key = Settings::crt_key(platform, curve).unwrap();
                assert!(profile.change_visual_and_gameplay(&globals, platform, key, true), "{platform:?}");
                assert!(!profile.change_visual_and_gameplay(&globals, Platform::Gba, key, true));
            }
            let mut view = globals.clone();
            profile.apply_visual_and_gameplay(&mut view, platform);
            // Right from OFF: crt-royale's +1 (code 11), on both lines.
            assert_eq!((view.crt_look(platform, false), view.crt_look(platform, true)), (11, 11));
            assert_eq!(globals.crt_look(platform, false), 0);
        }
        for (platform, shader, bezel, blending) in [
            (Platform::NeoGeo, settings::SHADER_NEOGEO_KEY, settings::BEZEL_NEOGEO_KEY, settings::BLENDING_NEOGEO_KEY),
            (Platform::Pce, settings::SHADER_PCE_KEY, settings::BEZEL_PCE_KEY, settings::BLENDING_PCE_KEY),
            (Platform::Arcade, settings::SHADER_ARCADE_KEY, settings::BEZEL_ARCADE_KEY, settings::BLENDING_ARCADE_KEY)]
        {
            let mut profile = EmulationProfile::from_settings(&globals);
            assert!(profile.change_visual_and_gameplay(&globals, platform, shader, true), "{platform:?} shader");
            assert!(profile.change_visual_and_gameplay(&globals, platform, bezel, true), "{platform:?} bezel");
            assert!(profile.change_visual_and_gameplay(&globals, platform, blending, true), "{platform:?} blending");
            assert!(profile.screen_shader.is_some() && profile.screen_bezel.is_some() && profile.blending_override.is_some());
        }
    }
    #[test]
    fn new_handheld_lcd_effect_overrides_are_per_game() {
        let globals = Settings::first_install_defaults();
        for platform in [Platform::Gg, Platform::Ngp, Platform::Ws, Platform::Lynx] {
            let key = Settings::lcd_effect_key(platform).unwrap();
            let mut profile = EmulationProfile::from_settings(&globals);
            assert!(profile.change_visual_and_gameplay(&globals, platform, key, true));
            let mut view = globals.clone();
            profile.apply_visual_and_gameplay(&mut view, platform);
            assert_eq!(view.lcd_effect_for(platform), settings::LcdEffect::Transparency);
            assert_eq!(globals.lcd_effect_for(platform), settings::LcdEffect::Off);
            assert!(!profile.change_visual_and_gameplay(&globals, Platform::Pokemini, key, true));
            assert_eq!(serde_json::from_str::<EmulationProfile>(&serde_json::to_string(&profile).unwrap()).unwrap(), profile);
        }
    }
    #[test]
    fn in_game_lcd_effect_blending_and_dither_stay_the_games() {
        let globals = Settings::first_install_defaults();
        let mut profile = EmulationProfile::from_settings(&globals);
        assert!(profile.change_visual_and_gameplay(&globals, Platform::Gbc, 67, true));
        assert!(profile.change_visual_and_gameplay(&globals, Platform::Gbc, 61, true));
        assert!(profile.change_visual_and_gameplay(&globals, Platform::Md, 69, true));
        assert!(!profile.change_visual_and_gameplay(&globals, Platform::Gb, 69, true));
        assert_eq!(globals.lcd_effect_gbc, settings::LcdEffect::Off);
        assert_eq!(globals.blending_gbc, settings::Blending::Off);
        let mut view = globals.clone();
        profile.apply_visual_and_gameplay(&mut view, Platform::Gbc);
        assert_eq!(view.lcd_effect_gbc, settings::LcdEffect::Transparency);
        assert_eq!(view.blending_gbc, settings::Blending::Mix);
        assert_eq!(view.lcd_effect_gba, globals.lcd_effect_gba);
        let json = serde_json::to_string(&profile).unwrap();
        assert_eq!(serde_json::from_str::<EmulationProfile>(&json).unwrap(), profile);
        let legacy: EmulationProfile = serde_json::from_str("{}").unwrap();
        assert_eq!((legacy.lcd_effect_override, legacy.blending_override, legacy.dither_override),
            (None, None, None));
    }

    #[test]
    fn new_game_profiles_inherit_native_pacing_and_no_runahead() {
        let fresh = Settings::first_install_defaults();
        let game = EmulationProfile::from_settings(&fresh);
        assert!(!game.responsive_loop);
        assert_eq!(game.run_ahead_frames, 0);
        let mut responsive = fresh.clone();
        responsive.responsive_loop = true;
        responsive.run_ahead_frames = 1;
        let game = EmulationProfile::from_settings(&responsive);
        assert!(game.responsive_loop && game.run_ahead_frames == 1);
    }

    #[test]
    fn old_game_profiles_inherit_global_stats_until_explicitly_changed() {
        let old: EmulationProfile = serde_json::from_str(
            r#"{"show_fps":false,"display_sync_pacing":true,"responsive_pacing":true}"#
        ).unwrap();
        assert_eq!(old.show_fps_override, None);
        assert!(!old.show_fps);
        let mut profile = EmulationProfile::from_settings(&Settings::default());
        assert_eq!(profile.show_fps_override, None);
        assert!(profile.change(10, true));
        assert_eq!(profile.show_fps_override, Some(true));
        for _ in 0..4 { assert!(profile.change(10, true)); }
        assert_eq!(profile.show_fps_override, Some(false));
    }

    #[test]
    fn a_game_keeps_its_own_corner_for_its_stats() {
        let mut globals = Settings::default();
        (globals.show_fps, globals.stats_corner) = (true, 3);
        // Saved before the corners: the global place.
        let mut game: EmulationProfile = serde_json::from_str("{}").unwrap();
        game.take_globals(&globals);
        assert_eq!((game.show_fps, game.stats_corner), (true, 3));
        // Turned on for this game before the corners: where it was.
        let mut old: EmulationProfile = serde_json::from_str(
            r#"{"show_fps":true,"show_fps_override":true}"#).unwrap();
        old.take_globals(&globals);
        assert_eq!((old.show_fps, old.stats_corner), (true, 0));
        // Moved in the game: the global one stays.
        assert!(old.change(10, true));
        let mut kept: EmulationProfile =
            serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
        kept.take_globals(&globals);
        assert_eq!((kept.show_fps, kept.stats_corner), (true, 1));
    }

    #[test]
    fn rewind_speed_inherits_global_until_per_game_is_customized() {
        let mut global=Settings::default();
        global.rewind_speed=3;
        let mut profile=EmulationProfile::from_settings(&global);
        let legacy: EmulationProfile=serde_json::from_str(
            r#"{"rewind_override":true,"ff_speed_override":4}"#).unwrap();
        assert_eq!(legacy.rewind_speed_override,None);
        let mut scoped=global.clone();
        legacy.apply_visual_and_gameplay(&mut scoped,Platform::Gba);
        assert_eq!(scoped.rewind_speed,3);
        assert!(profile.change_visual_and_gameplay(&global,Platform::Gba,6,true));
        assert_eq!(profile.rewind_override,Some(true));
        assert_eq!(profile.rewind_speed_override,Some(5));
        assert_eq!(global.rewind_speed,3);
        let mut scoped=global.clone();
        profile.apply_visual_and_gameplay(&mut scoped,Platform::Gba);
        assert_eq!(scoped.rewind_speed,5);
        assert_eq!(scoped.ff_speed,global.ff_speed);
        assert_eq!(scoped.run_ahead_frames,global.run_ahead_frames);
        let json=serde_json::to_string(&profile).unwrap();
        assert_eq!(serde_json::from_str::<EmulationProfile>(&json).unwrap(),profile);
    }

    #[test]
    fn pause_screen_and_gameplay_edits_never_change_global_defaults() {
        let baseline=Settings::default();
        let global=baseline.clone();
        let mut p=EmulationProfile::from_settings(&global);
        assert!(p.change_visual_and_gameplay(&global,Platform::Gba,0,true));
        assert!(p.change_visual_and_gameplay(&global,Platform::Gba,2,true));
        assert!(p.change_visual_and_gameplay(&global,Platform::Gba,7,true));
        assert_eq!(baseline,global,"Pause edits never mutate Settings.json");
        assert_eq!(p.screen_shader,Some(Shader::SharpBilinear));
        assert_eq!(p.colour_correction_override,Some(true));
        assert_eq!(p.turbo_override,Some(!global.turbo));
        let mut effective=global.clone();
        p.apply_visual_and_gameplay(&mut effective,Platform::Gba);
        assert_eq!(effective.shader_gba,Shader::SharpBilinear);
        assert_eq!(effective.shader_gb,global.shader_gb);
        assert!(!effective.turbo);
        assert!(effective.colour_correction);
    }

    #[test]
    fn gbc_screen_override_does_not_touch_gb_or_gba_defaults() {
        let global=Settings::default();
        let mut profile=EmulationProfile::from_settings(&global);
        assert!(profile.change_visual_and_gameplay(&global,Platform::Gbc,1,true));
        assert!(profile.change_visual_and_gameplay(&global,Platform::Gbc,2,true));
        assert!(profile.change_visual_and_gameplay(&global,Platform::Gbc,26,true));
        let mut scoped=global.clone();
        profile.apply_visual_and_gameplay(&mut scoped,Platform::Gbc);
        assert_ne!(scoped.shader_gbc,global.shader_gbc);
        assert_eq!(scoped.shader_gb,global.shader_gb);
        assert_eq!(scoped.shader_gba,global.shader_gba);
        assert!(scoped.colour_correction_gbc);
        assert_eq!(scoped.colour_correction_gb,global.colour_correction_gb);
        assert_eq!(scoped.bezel_gbc,Bezel::Color);
        assert_eq!(global,Settings::default());
    }

    #[test]
    fn the_paused_games_own_screen_keys_are_saved_for_that_game() {
        let global=Settings::default();
        for (platform,shader,colour) in [(Platform::Gba,0,22),(Platform::Gbc,21,23),(Platform::Gb,1,24)] {
            let mut p=EmulationProfile::from_settings(&global);
            assert!(p.change_visual_and_gameplay(&global,platform,colour,true),"{platform:?}");
            assert_eq!(p.colour_correction_override,Some(!global.colour_for(platform)));
            assert!(p.change_visual_and_gameplay(&global,platform,shader,true),"{platform:?}");
            let mut scoped=global.clone();
            p.apply_visual_and_gameplay(&mut scoped,platform);
            assert_ne!(scoped.shader_for(platform),global.shader_for(platform),"{platform:?}");
            assert_ne!(scoped.colour_for(platform),global.colour_for(platform),"{platform:?}");
        }
    }

    #[test]
    fn new_per_game_visual_overrides_are_absent_in_all_legacy_json() {
        let p:EmulationProfile=serde_json::from_str(
            r#"{"responsive_pacing":true,"run_ahead_frames":1}"#).unwrap();
        assert_eq!(p.screen_shader,None);
        assert_eq!(p.ff_speed_override,None);
        assert_eq!(p.turbo_override,None);
        let mut s=Settings::default();
        p.apply_visual_and_gameplay(&mut s,Platform::Gba);
        assert_eq!(s,Settings::default());
    }

    #[test]
    fn profiles_are_isolated_by_cartridge_uri_and_reset_cleanly() {
        let root = std::env::temp_dir().join(format!(
            "slot-konkr-emulation-{}", std::process::id()));
        let a = "content://game/A";
        let b = "content://game/B";
        let mut profile = EmulationProfile::default();
        profile.run_ahead_frames = 1;
        profile.show_fps = true;
        profile.show_fps_override = Some(true);
        profile.save(&root, a, Core::Mgba).unwrap();
        assert_eq!(EmulationProfile::load(&root, a, Core::Mgba), Some(profile));
        assert_eq!(EmulationProfile::load(&root, b, Core::Mgba), None);
        EmulationProfile::clear(&root, a, Core::Mgba).unwrap();
        assert_eq!(EmulationProfile::load(&root, a, Core::Mgba), None);
        let _ = fs::remove_dir_all(root);
    }
    #[test]
    fn legacy_json_survives_core_isolation_and_explicit_resets() {
        let root = std::env::temp_dir().join(format!(
            "slot-konkr-emulation-legacy-{}", std::process::id()));
        let uri = "content://roms/advance-wars-2";
        let legacy = EmulationProfile::legacy_path(&root, uri);
        fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        let bytes = br#"{"responsive_pacing":true,"display_sync_pacing":true,"run_ahead_frames":1}"#;
        fs::write(&legacy, bytes).unwrap();
        let inherited = EmulationProfile::load(&root, uri, Core::Mgba).unwrap();
        assert_eq!(EmulationProfile::load(&root, uri, Core::Gpsp), Some(inherited));
        assert_eq!(inherited.show_fps_override, None);

        let mut mgba = inherited;
        mgba.run_ahead_frames = 2;
        mgba.show_fps_override = Some(false);
        mgba.save(&root, uri, Core::Mgba).unwrap();
        assert_eq!(EmulationProfile::load(&root, uri, Core::Mgba), Some(mgba));
        // This handheld keeps its own pacing from here on: none for that core.
        let inherited = EmulationProfile { pacing_own: false, run_ahead_own: false, ..inherited };
        assert_eq!(EmulationProfile::load(&root, uri, Core::Gpsp), Some(inherited));

        EmulationProfile::clear(&root, uri, Core::Mgba).unwrap();
        assert_eq!(EmulationProfile::load(&root, uri, Core::Mgba), None);
        assert_eq!(EmulationProfile::load(&root, uri, Core::Gpsp), Some(inherited));
        EmulationProfile::clear(&root, uri, Core::Gpsp).unwrap();
        assert_eq!(EmulationProfile::load(&root, uri, Core::Gpsp), None);
        assert_eq!(fs::read(&legacy).unwrap().as_slice(), bytes);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn profiles_for_each_core_and_each_rom_do_not_collide() {
        let root = std::env::temp_dir().join(format!(
            "slot-konkr-emulation-scope-{}", std::process::id()));
        let uri = "content://roms/virtua-tennis";
        let other = "content://roms/advance-wars-2";
        let mut one = EmulationProfile::default();
        one.run_ahead_frames = 1;
        let mut two = one;
        two.run_ahead_frames = 2;
        one.save(&root, uri, Core::Mgba).unwrap();
        two.save(&root, uri, Core::Gpsp).unwrap();
        assert_eq!(EmulationProfile::load(&root, uri, Core::Mgba), Some(one));
        assert_eq!(EmulationProfile::load(&root, uri, Core::Gpsp), Some(two));
        assert_eq!(EmulationProfile::load(&root, other, Core::Mgba), None);
        EmulationProfile::clear(&root, uri, Core::Gpsp).unwrap();
        assert_eq!(EmulationProfile::load(&root, uri, Core::Mgba), Some(one));
        assert_eq!(EmulationProfile::load(&root, uri, Core::Gpsp), None);
        let _ = fs::remove_dir_all(root);
    }


    #[test]
    fn a_gba_video_game_keeps_its_own_upscaler() {
        let global = Settings::default().as_gba_video();
        let mut profile = EmulationProfile::from_settings(&global);
        assert!(profile.change_visual_and_gameplay(&global, Platform::Gba, 70, true));
        assert_eq!(profile.upscaler_override, Some(Upscaler::Anime4kFast));
        assert!(profile.change_visual_and_gameplay(&global, Platform::Gba, 0, true));
        let mut view = global.clone();
        profile.apply_visual_and_gameplay(&mut view, Platform::Gba);
        assert_eq!(view.upscaler_gbav, Upscaler::Anime4kFast);
        assert_ne!(view.shader_gba, Shader::Lcd3x);
        // Another system never stores an upscaler.
        assert!(!EmulationProfile::from_settings(&global)
            .change_visual_and_gameplay(&global, Platform::Gbc, 70, true));
    }
}
