use super::*;

#[test]
fn lcd_effect_follows_shader_on_every_new_lcd_handheld_and_panel() {
    for (platform, shader) in [(Platform::Gg, SHADER_GG_KEY), (Platform::Ngp, SHADER_NGP_KEY),
        (Platform::Ws, SHADER_WS_KEY), (Platform::Lynx, SHADER_LYNX_KEY)] {
        for panel in PANELS {
            for in_game in [false, true] {
                let (base_rows, base_keys) = if in_game {
                    (Engine::screen_rows_on(platform, panel), Engine::screen_keys_on(platform, panel))
                } else {
                    (Engine::system_rows_on(platform, panel), Engine::system_keys_on(platform, panel))
                };
                let (mut rows, mut keys) = (base_rows.to_vec(), base_keys.to_vec());
                let (look_rows, look_keys) = Engine::look_rows(platform);
                rows.extend(look_rows); keys.extend(look_keys);
                let (extra_rows, extra_keys) = Engine::extra_rows(platform, in_game);
                rows.extend(extra_rows); keys.extend(extra_keys);
                if in_game {
                    Engine::order_game_screen(&mut rows, &mut keys, video_mode::sizes_offered(platform, panel));
                } else {
                    Engine::palette_after_shader(&mut rows, &mut keys);
                    Engine::lcd_after_shader(platform, &mut rows, &mut keys);
                }
                assert_eq!(rows.len(), keys.len());
                let at = keys.iter().position(|&k| k == shader).unwrap() + 1;
                let lcd_at = at + usize::from(in_game && platform == Platform::Ws);
                let lcd = Settings::lcd_effect_key(platform).unwrap();
                assert_eq!(keys[lcd_at], lcd, "{platform:?} {panel:?}");
                assert_eq!(MENU_TEXT[rows[lcd_at]], "LCD Effect");
                assert_eq!(keys.iter().filter(|&&k| k == lcd).count(), 1);
                if platform == Platform::Ws {
                    assert_eq!(keys[if in_game { at } else { at + 1 }], crate::settings::WS_PALETTE_KEY);
                }
            }
        }
    }
    for platform in [Platform::Sms, Platform::Nes, Platform::Snes, Platform::Md, Platform::Pokemini] {
        assert!(!Engine::look_rows(platform).1.iter().any(|&k| Settings::lcd_effect_platform(k).is_some()));
    }
}

#[test]
fn every_game_screen_has_one_order_and_only_distinct_ratios() {
    for platform in Platform::ALL {
        for panel in PANELS {
            let mut rows = Engine::screen_rows_on(platform, panel).to_vec();
            let mut keys = Engine::screen_keys_on(platform, panel).to_vec();
            let (look, look_keys) = Engine::look_rows(platform);
            rows.extend(look); keys.extend(look_keys);
            let (extra, extra_keys) = Engine::extra_rows(platform, true);
            rows.extend(extra); keys.extend(extra_keys);
            let expected: std::collections::BTreeSet<_> = keys.iter().copied()
                .filter(|&key| key != SCREEN_SIZE_KEY).collect();
            let ratio = video_mode::sizes_offered(platform, panel);
            Engine::order_game_screen(&mut rows, &mut keys, ratio);
            assert_eq!(rows.len(), keys.len());
            assert_eq!(keys.iter().filter(|&&k| k == SCREEN_SIZE_KEY).count(), usize::from(ratio));
            if ratio { assert_eq!(rows[0], 120); assert_eq!(keys[0], SCREEN_SIZE_KEY); }
            assert!(rows.windows(2).all(|pair| Engine::screen_rank(pair[0]) <= Engine::screen_rank(pair[1])));
            assert_eq!(expected, keys.iter().copied().filter(|&k| k != SCREEN_SIZE_KEY).collect::<std::collections::BTreeSet<_>>());
        }
    }
    assert_eq!(MENU_TEXT[120], "Screen Ratio");
}

#[test]
fn pokemini_frame_blending_comes_second_to_last() {
    let keys = Engine::system_page_keys(Platform::Pokemini);
    let at = |key| keys.iter().position(|&k| k == key).unwrap();
    let blend = at(Settings::blending_key(Platform::Pokemini));
    assert_eq!(at(crate::settings::POKEMINI_LCD_MODE_KEY) + 1, blend);
    assert_eq!(blend + 1, at(crate::settings::POKEMINI_SHAKE_KEY));
}

#[test]
fn nes_snes_mega_drive_and_pc_engine_keep_their_sprite_limit_unless_turned_off() {
    use crate::settings::{SPRITE_LIMIT_MD_KEY, SPRITE_LIMIT_NES_KEY, SPRITE_LIMIT_PCE_KEY, SPRITE_LIMIT_SNES_KEY};
    for (platform, key, core, option, removed) in [
        (Platform::Nes, SPRITE_LIMIT_NES_KEY, Core::Fceumm, "fceumm_nospritelimit", "enabled"),
        (Platform::Nes, SPRITE_LIMIT_NES_KEY, Core::Nestopia, "nestopia_nospritelimit", "enabled"),
        (Platform::Snes, SPRITE_LIMIT_SNES_KEY, Core::Snes9x, "snes9x_reduce_sprite_flicker", "enabled"),
        (Platform::Snes, SPRITE_LIMIT_SNES_KEY, Core::Bsnes, "bsnes_ppu_no_sprite_limit", "ON"),
        (Platform::Md, SPRITE_LIMIT_MD_KEY, Core::GenesisPlusGx, "genesis_plus_gx_no_sprite_limit", "enabled"),
        (Platform::Md, SPRITE_LIMIT_MD_KEY, Core::Picodrive, "picodrive_sprlim", "enabled"),
        (Platform::Pce, SPRITE_LIMIT_PCE_KEY, Core::BeetlePceFast, "pce_fast_nospritelimit", "enabled"),
        (Platform::Pce, SPRITE_LIMIT_PCE_KEY, Core::BeetlePce, "pce_nospritelimit", "enabled"),
    ] {
        let keys = Engine::system_page_keys(platform);
        let at = keys.iter().position(|&k| k == key).unwrap();
        assert_eq!(MENU_TEXT[Engine::system_page_rows(platform)[at]], "Sprite Limit");
        assert!(Engine::extra_rows(platform, true).1.contains(&key), "{platform:?}: in game too");
        let mut s = Settings::default();
        let value = |s: &Settings| crate::settings::CoreExtras::of(s).options(platform, core)
            .into_iter().find(|(name, _)| *name == option).map(|(_, value)| value);
        assert_ne!(value(&s), Some(removed), "{core:?}: as on the console");
        assert!(s.change(key, true));
        assert_eq!(value(&s), Some(removed), "{core:?}: less flicker");
        assert_ne!(crate::settings::CoreExtras::of(&s).for_netplay().options(platform, core)
            .into_iter().find(|(name, _)| *name == option).map(|(_, value)| value), Some(removed),
            "{core:?}: two consoles keep the limit");
    }
}

#[test]
fn the_nes_page_offers_hide_side_bars() {
    let keys = Engine::system_page_keys(Platform::Nes);
    let at = keys.iter().position(|&k| k == crate::settings::LEFT_BAR_NES_KEY).unwrap();
    assert_eq!(MENU_TEXT[Engine::system_page_rows(Platform::Nes)[at]], "Hide Side Bars");
    let mut extras = crate::settings::CoreExtras::default();
    extras.hide_left_bar_nes = true;
    for (core, prefix, filter) in [
        (Core::Fceumm, "fceumm", "fceumm_sndlowpass"),
        (Core::Nestopia, "nestopia", "nestopia_audio_filter"),
    ] {
        let options = extras.options(Platform::Nes, core);
        assert_eq!(options.len(), 4, "{core:?}: both side bars, audio filter and sprite limit");
        for side in ["h_left", "h_right"] {
            let key = format!("{prefix}_overscan_{side}");
            assert_eq!(options.iter().find(|(name, _)| *name == key).map(|(_, value)| *value),
                Some("8"), "{core:?}: {key}");
        }
        assert_eq!(options.iter().find(|(name, _)| *name == filter).map(|(_, value)| *value),
            Some("disabled"), "{core:?}: audio OFF by default");
        extras.nes_audio_filter = true;
        assert_eq!(extras.options(Platform::Nes, core).iter()
            .find(|(name, _)| *name == filter).map(|(_, value)| *value),
            Some("enabled"), "{core:?}: audio filter ON");
        extras.nes_audio_filter = false;
    }
}

#[test]
fn a_games_own_option_shows_its_own_value() {
    use crate::settings::*;
    let system = Settings::default();
    let mut game = system.clone();
    game.hide_left_bar_sms = !system.hide_left_bar_sms;
    game.no_sprite_limit_gg = !system.no_sprite_limit_gg;
    game.ws_palette = 2;
    game.pokemini_no_shake = !system.pokemini_no_shake;
    let profile = EmulationProfile::from_settings(&system);
    for (key, cart) in [(LEFT_BAR_SMS_KEY, Platform::Sms), (SPRITE_LIMIT_GG_KEY, Platform::Gg),
        (WS_PALETTE_KEY, Platform::Ws), (POKEMINI_SHAKE_KEY, Platform::Pokemini)] {
        let shown = |scoped: &Settings| setting_face(key, &system, scoped, &profile, cart,
            VideoMode::Aspect, &[]);
        assert_ne!(shown(&game), shown(&system), "key {key}: the game's own value");
    }
}

#[test]
fn each_system_page_is_titled_with_its_own_name() {
    // Reported on 2.0.0: NES showed "Screen Size", SNES "NES" and Mega
    // Drive "Super Nintendo".
    for platform in Platform::ALL {
        assert_eq!(MENU_TEXT[Engine::screen_title(platform)], platform.name(),
            "Settings > Systems > {platform:?} heading");
    }
    for (platform, title) in SYSTEM_ORDER.iter().zip(SYSTEM_TITLES) {
        assert_eq!(MENU_TEXT[title], platform.name(), "Systems list row");
    }
}

#[test]
fn each_system_page_changes_only_its_own_system() {
    // Default core, shader, colour/palette and overlay keys of each page.
    let own: [(Platform, &[usize]); 6] = [
        (Platform::Gba, &[29, 0, 22, 25]),
        (Platform::Gbc, &[30, 21, 23, 26]),
        (Platform::Gb, &[31, 1, 3, 27]),
        (Platform::Nes, &[41, 47, 44]),
        (Platform::Snes, &[42, 48, 45]),
        (Platform::Md, &[43, 49, 46]),
    ];
    for (platform, keys) in own {
        for panel in PANELS {
            for key in Engine::system_keys_on(platform, panel) {
                assert!(*key == SCREEN_SIZE_KEY || keys.contains(key),
                    "Settings > Systems > {platform:?} on {panel:?} shows key {key}");
                if let Some(core) = Engine::core_key_platform(*key) {
                    assert_eq!(core, platform, "default core row of {platform:?}");
                }
            }
        }
    }
}

const PANELS: [(u32, u32); 7] = [(960, 640), (1240, 1080), (1920, 1080),
    (720, 720), (1024, 768), (1280, 720), (1920, 1152)];

#[test]
fn every_system_has_its_settings_page_on_every_screen() {
    // The screens slot. ships on (systems_table_tests::SCREENS).
    assert_eq!(PANELS, crate::systems_table_tests::SCREENS.map(|(_, panel)| panel));
    let mut order = SYSTEM_ORDER.to_vec();
    order.sort_by_key(|p| *p as usize);
    assert_eq!(order, Platform::ALL, "Settings > Systems lists every system once");
    // Android runs its games itself: no emulator rows, no game menu.
    for platform in Platform::ALL.into_iter().filter(|p| !p.external()) {
        for panel in PANELS {
            // The Pokemon mini's rows may all be its own options.
            assert!(!Engine::system_keys_on(platform, panel).is_empty()
                || !Engine::extra_rows(platform, false).1.is_empty(), "{platform:?} on {panel:?}");
            assert!(!Engine::screen_keys_on(platform, panel).is_empty()
                || !Engine::extra_rows(platform, true).1.is_empty(), "{platform:?} game menu on {panel:?}");
        }
    }
}

fn menu_keys() -> Vec<(String, usize, Platform)> {
    let mut keys = Vec::new();
    for platform in Platform::ALL {
        for panel in PANELS {
            let system = (Engine::system_rows_on(platform, panel),
                Engine::system_keys_on(platform, panel));
            let screen = (Engine::screen_rows_on(platform, panel),
                Engine::screen_keys_on(platform, panel));
            assert_eq!(system.0.len(), system.1.len(),
                "Settings > Systems > {platform:?} on {panel:?}: rows and values differ");
            assert_eq!(screen.0.len(), screen.1.len(),
                "{platform:?} game menu Screen on {panel:?}: rows and values differ");
            for key in system.1 {
                keys.push((format!("Settings > Systems > {platform:?} on {panel:?}"), *key, platform));
            }
            for key in screen.1 {
                keys.push((format!("{platform:?} game menu > Screen on {panel:?}"), *key, platform));
            }
        }
        let (look_rows, look_keys) = Engine::look_rows(platform);
        assert_eq!(look_rows.len(), look_keys.len());
        for key in look_keys {
            keys.push((format!("{platform:?} LCD Effect / Frame Blending"), key, platform));
        }
        // The 3.0 systems' own options, each with a label and a value.
        for in_game in [false, true] {
            let (rows, extras) = Engine::extra_rows(platform, in_game);
            assert_eq!(rows.len(), extras.len(), "{platform:?}: own options' rows and values differ");
            assert!(rows.iter().all(|&row| row < MENU_TEXT.len()), "{platform:?}: own option label");
            for key in extras {
                keys.push((format!("{platform:?} own options (in game {in_game})"), key, platform));
            }
        }
        for key in GAMEPLAY_KEYS {
            keys.push(("Gameplay".into(), key, platform));
        }
        for key in INTERFACE_KEYS.into_iter().chain(EMULATION_KEYS).chain(16..=20)
            // 85 is Android's "Lock the screen" right, not a setting.
            .chain(ROTATE_KEYS.into_iter().filter(|&key| key != 85)) {
            keys.push(("Interface/Emulation/General".into(), key, platform));
        }
    }
    // A GBA Video cart's Screen: Shader, Upscaler, Color Correction.
    for key in [0, 70, 22] {
        keys.push(("GBA Video game menu > Screen".into(), key, Platform::Gba));
    }
    assert_eq!(GAMEPLAY_ROWS.len(), GAMEPLAY_KEYS.len());
    assert_eq!(INTERFACE_ROWS.len(), INTERFACE_KEYS.len());
    keys
}

fn face(settings: &Settings, key: usize, cart: Platform, video: VideoMode) -> Option<usize> {
    setting_face(key, settings, settings, &EmulationProfile::from_settings(settings),
        cart, video, &Platform::ALL.map(|platform| Some(Core::default_for(platform))))
}

#[test]
fn interface_shelves_reads_scroll_grid_or_off() {
    let mut s = Settings::default();
    let name = |s: &Settings| SETTING_VALUE_NAMES[face(s, SHELVES_LAYOUT_KEY, Platform::Gba, VideoMode::Aspect).unwrap()];
    assert_eq!(name(&s), "SCROLL");
    s.shelves_grid = true;
    assert_eq!(name(&s), "GRID");
    s.shelves_grid = false;
    s.shelves_off = true;
    assert_eq!(name(&s), "OFF");
    let old: Settings = serde_json::from_str(r#"{"shelves_grid":true}"#).unwrap();
    assert!(old.shelves_grid && !old.shelves_off);
}

#[test]
fn home_consoles_show_vignette_and_curvature_under_their_shader() {
    for platform in crate::settings::CRT_PLATFORMS {
        let (rows, keys) = Engine::system_page(platform);
        let shader = keys.iter().position(|&k| Some(k) == Settings::home_shader_key(platform)).unwrap();
        assert_eq!(&rows[shader + 1..shader + 3], &[187, 188], "{platform:?}: {rows:?}");
        assert_eq!(keys[shader + 1], Settings::crt_key(platform, false).unwrap());
        assert_eq!(keys[shader + 2], Settings::crt_key(platform, true).unwrap());
    }
    let (rows, _) = Engine::system_page(Platform::Gba);
    assert!(!rows.contains(&187) && !rows.contains(&188));
    let (rows, keys) = Engine::system_page(Platform::NeoGeo);
    assert!(rows.contains(&185) && keys.contains(&crate::settings::NEOGEO_REGION_KEY));
    let (rows, keys) = Engine::system_page(Platform::Pce);
    assert!(rows.contains(&186) && keys.contains(&crate::settings::PCE_PAD_KEY));
    let s = Settings::default();
    assert_eq!(SETTING_VALUE_NAMES[face(&s, crate::settings::NEOGEO_REGION_KEY, Platform::NeoGeo, VideoMode::Aspect).unwrap()], "USA", "USA unless chosen, as RetroArch");
    assert_eq!(SETTING_VALUE_NAMES[face(&s, crate::settings::PCE_PAD_KEY, Platform::Pce, VideoMode::Aspect).unwrap()], "2 BUTTONS");
    assert_eq!(SETTING_VALUE_NAMES[face(&s, crate::settings::VIGNETTE_NES_KEY, Platform::Nes, VideoMode::Aspect).unwrap()], "OFF");
}

#[test]
fn crop_black_bars_is_the_screen_pages_last_row_but_on_the_nintendo_64() {
    use crate::settings::{CROP_BARS_KEY, N64_CROP_KEY};
    for platform in Platform::ALL.into_iter().filter(|&platform| video_mode::home_console(platform)) {
        let page = |crop: bool| {
            let (mut rows, mut keys) = Engine::look_rows(platform);
            let (extra_rows, extra_keys) = Engine::extra_rows(platform, true);
            rows.extend(extra_rows); keys.extend(extra_keys);
            if crop { rows.insert(0, 208); keys.insert(0, CROP_BARS_KEY); }
            Engine::order_game_screen(&mut rows, &mut keys, true);
            (rows, keys)
        };
        if platform == Platform::N64 {
            assert_eq!(page(false).1.iter().position(|&key| key == N64_CROP_KEY), Some(1));
            continue;
        }
        let ((without, _), (rows, keys)) = (page(false), page(true));
        assert_eq!((rows.last(), keys.last()), (Some(&208), Some(&CROP_BARS_KEY)), "{platform:?}");
        assert_eq!(rows[..rows.len() - 1], without, "{platform:?}: no other row moves");
    }
}

#[test]
fn hiding_the_side_bars_narrows_the_paused_picture_at_once() {
    use crate::settings::{LEFT_BAR_NES_KEY, LEFT_BAR_SMS_KEY, SPRITE_LIMIT_NES_KEY};
    for (platform, key, whole, left) in [(Platform::Nes, LEFT_BAR_NES_KEY, (256, 240), 240),
        (Platform::Sms, LEFT_BAR_SMS_KEY, (256, 192), 248)] {
        // Shown in the pause, and placed again: the columns keep their width.
        assert!(Engine::extra_rows(platform, true).1.contains(&key), "{platform:?}");
        assert!(Engine::previewed_extra(key) && Engine::reshapes_picture(key), "{platform:?}");
        let shape = |frame| video_mode::home_aspect(platform, 4.0 / 3.0, frame, false);
        let narrower = shape((left, whole.1)) / shape(whole);
        assert!((narrower - left as f32 / 256.0).abs() < 1e-3, "{platform:?}: {narrower}");
    }
    assert!(!Engine::reshapes_picture(SPRITE_LIMIT_NES_KEY), "the same picture");
}

#[test]
fn the_n64_page_offers_resolution_and_pak_read_at_game_start() {
    use crate::settings::{N64_PAK_KEY, N64_RESOLUTION_KEY};
    let (rows, keys) = Engine::system_page(Platform::N64);
    assert!(rows.contains(&205) && keys.contains(&N64_RESOLUTION_KEY), "{rows:?}");
    assert!(rows.contains(&206) && keys.contains(&N64_PAK_KEY), "{rows:?}");
    // One order in Settings and in game (Siham 2026-12-26); in game no Pak,
    // and Widescreen, 60 FPS and HD Textures only where a game has them.
    let order = [120, 207, 208, 205, 124, 187, 188, 209, 219, 126];
    // HD Textures is a page there, a value in game.
    let of_games: Vec<_> = order.iter().copied().filter(|&row| row != 219).collect();
    let page: Vec<_> = rows.iter().copied().filter(|row| of_games.contains(row)).collect();
    assert_eq!(page, of_games.iter().copied().filter(|row| rows.contains(row)).collect::<Vec<_>>());
    assert!(rows.iter().position(|&r| r == 126) < rows.iter().position(|&r| r == 206), "{rows:?}");
    let (mut game, mut game_keys) = Engine::extra_rows(Platform::N64, true);
    assert_eq!(game, [205, 208]);
    for row in [209, 207, 219, 126, 188, 187, 124] { game.push(row); game_keys.push(0); }
    Engine::order_game_screen(&mut game, &mut game_keys, true);
    assert_eq!(game, order);
    // A 4:3 screen the picture fills has no Screen Ratio.
    assert!(!video_mode::sizes_offered(Platform::N64, (640, 480)));
    assert_eq!(MENU_TEXT[219], "HD Textures");
    assert_eq!(MENU_TEXT[205], "Resolution");
    assert_eq!(MENU_TEXT[206], "Pak");
    let mut s = Settings::default();
    let name = |s: &Settings, key| SETTING_VALUE_NAMES[face(s, key, Platform::N64, VideoMode::Aspect).unwrap()];
    assert_eq!(name(&s, N64_RESOLUTION_KEY), "2×", "640x480 unless chosen, as RetroArch");
    assert_eq!(name(&s, N64_PAK_KEY), "AUTO");
    let mut seen = Vec::new();
    for _ in 0..4 {
        assert!(s.change(N64_RESOLUTION_KEY, true));
        seen.push(name(&s, N64_RESOLUTION_KEY));
    }
    assert_eq!(seen, ["3×", "4×", "NATIVE", "2×"]);
    let pak = |s: &crate::settings::Settings, rumbles| {
        let mut extras = crate::settings::CoreExtras::of(s);
        extras.n64_rumbles = rumbles;
        extras.options(Platform::N64, slot_store::Core::Joey64).into_iter()
            .find(|(key, _)| *key == "mupen64plus-pak1").unwrap().1
    };
    assert_eq!((pak(&s, false), pak(&s, true)), ("memory", "rumble"), "AUTO: the game's own");
    assert!(s.change(N64_PAK_KEY, true));
    assert_eq!(name(&s, N64_PAK_KEY), "CONTROLLER PAK");
    assert_eq!((pak(&s, false), pak(&s, true)), ("memory", "memory"));
    assert!(s.change(N64_PAK_KEY, true));
    assert_eq!(name(&s, N64_PAK_KEY), "RUMBLE PAK");
    assert_eq!((pak(&s, false), pak(&s, true)), ("rumble", "rumble"));
    // The game's own choice comes first, and isn't the system's.
    let own = crate::emulation::EmulationProfile { n64_pak_override: Some(crate::settings::PAK_CONTROLLER), ..Default::default() };
    let mut view = s.clone();
    own.apply_visual_and_gameplay(&mut view, Platform::N64);
    assert_eq!(pak(&view, true), "memory");
    assert_eq!(name(&view, crate::settings::N64_GAME_PAK_KEY), "CONTROLLER PAK");
    let mut extras = crate::settings::CoreExtras::of(&s);
    extras.n64_transfer_pak = true;
    assert_eq!(extras.pak_in(), crate::settings::PAK_TRANSFER);
    for (chosen, now) in [(1, 1), (2, 2), (3, 3)] {
        extras.n64_game_pak = Some(chosen);
        assert_eq!(extras.pak_in(), now);
    }
    extras.n64_transfer_pak = false;
    assert_eq!(extras.pak_in(), crate::settings::PAK_RUMBLE, "its Game Boy cart is gone: the system's");
    view.n64_game_pak = Some(3);
    assert_eq!(name(&view, crate::settings::N64_GAME_PAK_KEY), "TRANSFER PAK");
    let extras = crate::settings::CoreExtras::of(&s);
    for core in [slot_store::Core::Mupen64PlusNext, slot_store::Core::Joey64] {
        let options = extras.options(Platform::N64, core);
        assert!(options.contains(&("mupen64plus-43screensize", "640x480")), "{core:?}");
        assert!(options.contains(&("mupen64plus-pak1", "rumble")), "{core:?}");
        assert!(options.contains(&("mupen64plus-EnableLegacyBlending", "False")), "Mario Tennis shows every player to pick");
    }
    let options = extras.options(Platform::N64, slot_store::Core::ParallelN64);
    assert!(options.contains(&("parallel-n64-pak1", "rumble")));
    assert!(options.contains(&("parallel-n64-aspectratiohint", "normal")));
    assert_eq!(MENU_TEXT[207], "Widescreen");
    assert_eq!(name(&s, crate::settings::N64_WIDESCREEN_KEY), "ON", "on unless turned off");
    assert!(s.change(crate::settings::N64_WIDESCREEN_KEY, true));
    assert_eq!(name(&s, crate::settings::N64_WIDESCREEN_KEY), "OFF");
    assert_eq!(MENU_TEXT[208], "Crop Black Bars");
    assert_eq!(name(&s, crate::settings::N64_CROP_KEY), "ON", "on unless turned off");
    assert!(s.change(crate::settings::N64_CROP_KEY, true));
    assert_eq!(name(&s, crate::settings::N64_CROP_KEY), "OFF");
    assert_eq!(MENU_TEXT[209], "60 FPS");
    assert_eq!(name(&s, crate::settings::N64_SIXTY_FPS_KEY), "OFF", "off unless turned on");
    assert!(s.change(crate::settings::N64_SIXTY_FPS_KEY, true));
    assert_eq!(name(&s, crate::settings::N64_SIXTY_FPS_KEY), "ON");
    use crate::settings::N64_TOUCH_KEY;
    assert_eq!(MENU_TEXT[215], "Touch Control");
    assert!(keys.contains(&N64_TOUCH_KEY), "on a touchscreen handheld");
    assert_eq!(name(&s, N64_TOUCH_KEY), "STICK");
    assert!(s.change(N64_TOUCH_KEY, true));
    assert_eq!(name(&s, N64_TOUCH_KEY), "D-PAD");
    assert!(s.change(N64_TOUCH_KEY, true));
    assert_eq!(name(&s, N64_TOUCH_KEY), "OFF");
    assert!(s.touchscreen, "the rest of touch stays");
    use crate::settings::{N64_STICK_RANGE_KEY, N64_STICK_ZONE_KEY};
    assert_eq!((MENU_TEXT[216], MENU_TEXT[217]), ("Stick Dead Zone", "Stick Range"));
    let mut steps = |key| (0..8).map(|_| { let now = name(&s, key); s.change(key, true); now }).collect::<Vec<_>>();
    assert_eq!(steps(N64_STICK_ZONE_KEY), ["20%", "25%", "30%", "5%", "10%", "15%", "20%", "25%"]);
    assert_eq!(steps(N64_STICK_RANGE_KEY), ["100%", "110%", "120%", "130%", "140%", "150%", "80%", "90%"]);
    // A game's Overclock: OFF, 125 %, 150 %, 200 %.
    assert_eq!(MENU_TEXT[218], "Overclock");
    assert_eq!([100, 125, 150, 200].map(|p| SETTING_VALUE_NAMES[overclock_value(p)]), ["OFF", "125%", "150%", "200%"]);
    assert_eq!(SETTING_VALUE_NAMES[OVERCLOCK_VALUES + 2], "OFF (TRY 200%)", "an N64 game that may run smoother");
    // Rotate's values stay last.
    assert_eq!(SETTING_VALUE_NAMES[ROTATE_VALUES], "INSERTED CART");
    assert_eq!(SETTING_VALUE_NAMES[CART_SHADOW_VALUES], "SOFT");
}

#[test]
fn every_settings_row_shows_its_value() {
    for (menu, key, platform) in menu_keys() {
        let mut settings = Settings::default();
        let mut seen = std::collections::BTreeSet::new();
        // Walk every choice the row offers, both ways.
        for step in 0..40 {
            seen.insert(face(&settings, key, platform, VideoMode::Aspect));
            for video in [VideoMode::Actual, VideoMode::Aspect, VideoMode::Stretch] {
                let value = face(&settings, key, platform, video).unwrap_or_else(||
                    panic!("{menu}: key {key} shows no value"));
                assert!(value < THEME_VALUES + slot_ui::themes::all().len(),
                    "{menu}: key {key} points at value {value}, past the names");
            }
            settings.change(key, step < 20);
        }
        // Screen Size and Default Core keep their own files, and General
        // (16-20) changes through cycle_general_row, not Settings::change.
        let own_file = key == SCREEN_SIZE_KEY || Engine::core_key_platform(key).is_some()
            || (16..=20).contains(&key);
        assert!(own_file || seen.len() > 1, "{menu}: key {key} never changes its value");
    }
}

#[test]
fn every_core_and_bezel_has_a_name() {
    for core in Core::ALL {
        assert!(core_value(core) < SETTING_VALUE_NAMES.len(), "{core:?}");
        if matches!(core, Core::Fake08 | Core::Pico8) {
            assert_eq!(SETTING_VALUE_NAMES[core_value(core)], core.text(), "{core:?}");
        }
    }
    // Every core a Default Core row goes through, by its own name.
    for platform in PANELS.iter().flat_map(|panel| Platform::ALL.map(|platform| (platform, *panel)))
        .flat_map(|(platform, panel)| Engine::system_keys_on(platform, panel))
        .filter_map(|key| Engine::core_key_platform(*key)) {
        for core in crate::core_selection::default_choices(platform).into_iter().flatten() {
            assert_eq!(SETTING_VALUE_NAMES[core_value(core)], core.text(), "{platform:?}");
        }
    }
    assert_eq!(SETTING_VALUE_NAMES[AUTO_VALUE], "AUTO");
    use crate::settings::Bezel;
    for bezel in Bezel::GB.into_iter().chain(Bezel::GBC).chain(Bezel::GBA)
        .chain(Bezel::NES).chain(Bezel::SNES).chain(Bezel::MD)
        .chain(Bezel::SMS).chain(Bezel::GG).chain(Bezel::NGP).chain(Bezel::WS)
        .chain(Bezel::LYNX).chain(Bezel::POKEMINI) {
        assert!(bezel_value(bezel) < SETTING_VALUE_NAMES.len(), "{bezel:?}");
    }
    // slot.'s own: each its own name, AUTO for the two that follow the game.
    assert_eq!(SETTING_VALUE_NAMES[bezel_value(Bezel::NgpAuto)], "AUTO");
    // list.txt names slot.'s overlays as the menus do.
    for platform in Platform::ALL {
        for &bezel in Bezel::list(platform) {
            assert_eq!(bezel.list_name(), SETTING_VALUE_NAMES[bezel_value(bezel)], "{bezel:?}");
        }
    }
    assert_eq!(SETTING_VALUE_NAMES[bezel_value(Bezel::WsColor)], "WONDERSWAN COLOR");
    assert_eq!(SETTING_VALUE_NAMES[bezel_value(Bezel::PokemonMini)], "POKEMON MINI");
    assert_eq!(SETTING_VALUE_NAMES[ROTATE_VALUES], "INSERTED CART");
}

#[test]
fn androids_page_holds_its_own_settings_only() {
    use crate::settings::*;
    // A handheld without a slot cap: On Eject, for SELECT+START.
    let (rows, keys) = Engine::android_page(false, true);
    assert_eq!(rows, [195, 196, 197, 200, 198, 199]);
    assert_eq!(keys, [ANDROID_AUTO_KEY, ANDROID_ALL_APPS_KEY, ANDROID_EJECT_KEY, ANDROID_RECENTS_KEY,
        ANDROID_MODE_KEY, ANDROID_HOME_KEY]);
    // With a slot cap: its press and its hold, the hold on On Eject's key.
    let (rows, keys) = Engine::android_page(true, true);
    assert_eq!(rows, [195, 196, 201, 202, 200, 198, 199]);
    assert_eq!(keys, [ANDROID_AUTO_KEY, ANDROID_ALL_APPS_KEY, ANDROID_PRESS_KEY, ANDROID_EJECT_KEY,
        ANDROID_RECENTS_KEY, ANDROID_MODE_KEY, ANDROID_HOME_KEY]);
    assert_eq!(MENU_TEXT[201], "Slot Cap Press");
    assert_eq!(MENU_TEXT[202], "Slot Cap Hold");
    // Android 14 and later: no app stops another, so neither On Eject nor
    // In Recent Apps; the slot cap's press only, KEEP OPEN or NONE.
    let (rows, keys) = Engine::android_page(false, false);
    assert_eq!(rows, [195, 196, 198, 199]);
    assert_eq!(keys, [ANDROID_AUTO_KEY, ANDROID_ALL_APPS_KEY, ANDROID_MODE_KEY, ANDROID_HOME_KEY]);
    let (rows, keys) = Engine::android_page(true, false);
    assert_eq!(rows, [195, 196, 201, 198, 199]);
    assert_eq!(keys, [ANDROID_AUTO_KEY, ANDROID_ALL_APPS_KEY, ANDROID_PRESS_KEY, ANDROID_MODE_KEY,
        ANDROID_HOME_KEY]);
    assert_eq!(step_android_press(PRESS_KEEP_OPEN, true, true), PRESS_CLOSE_GAME);
    assert_eq!(step_android_press(PRESS_CLOSE_GAME, true, true), PRESS_NONE);
    assert_eq!(step_android_press(PRESS_NONE, true, true), PRESS_KEEP_OPEN);
    assert_eq!(step_android_press(PRESS_NONE, false, true), PRESS_CLOSE_GAME);
    assert_eq!(step_android_press(PRESS_KEEP_OPEN, true, false), PRESS_NONE);
    assert_eq!(step_android_press(PRESS_NONE, true, false), PRESS_KEEP_OPEN);
    assert_eq!(SETTING_VALUE_NAMES[ANDROID_VALUES + 5], "NONE");
    // Games found by Android, not every app, left open on eject, in the
    // recent apps.
    // The slot cap's press does nothing by default on the KONKR's MODE, as
    // over a ROM, and keeps the game open on a centre button (its Back
    // would close many games); held, the game stays open (Siham 2026-12-12).
    let s = Settings::default();
    assert_eq!(s.android_press(false), PRESS_NONE);
    assert_eq!(s.android_press(true), PRESS_KEEP_OPEN);
    assert_eq!(android_options(&s, true, false), 1);
    assert_eq!(android_options(&s, true, true), 1 | 16);
    for (key, bit) in [(ANDROID_AUTO_KEY, 1), (ANDROID_ALL_APPS_KEY, 2), (ANDROID_EJECT_KEY, 4),
        (ANDROID_RECENTS_KEY, 8), (ANDROID_PRESS_KEY, 16)] {
        let mut changed = s.clone();
        assert!(changed.change(key, true));
        assert_eq!(android_options(&changed, true, false), 1 ^ bit);
    }
    // A choice made is kept on every handheld.
    let mut chosen = s.clone();
    chosen.android_slot_press = PRESS_NONE;
    assert_eq!(chosen.android_press(true), PRESS_NONE);
    // Without a slot cap, MODE's press does as SELECT+START (On Eject).
    assert_eq!(android_options(&s, false, false), 1 | 16);
    let mut closing = s.clone();
    closing.android_close_on_eject = true;
    assert_eq!(android_options(&closing, false, false), 1 | 4 | 32);
    // The last two open Android's settings: nothing of slot.'s changes.
    for key in [ANDROID_MODE_KEY, ANDROID_HOME_KEY] {
        assert!(!s.clone().change(key, true));
    }
    // Frontend Animation: off (straight in) until chosen.
    assert!(!s.frontend_animation);
    let mut animated = s.clone();
    assert!(animated.change(FRONTEND_ANIMATION_KEY, true));
    assert!(animated.frontend_animation);
}

/// The rows added in 3.5.0 on the narrowest screens (the RG Rotate's square
/// one): beside its label and the carets, a value has room at 10 % smaller
/// at most, in its short form if it has one. Nothing scrolls.
#[test]
fn the_new_rows_fit_a_square_screen() {
    let caret = |right| slot_ui::quick_caret_face(right).w as f32;
    let pad = slot_ui::MENU_PAD as f32 * 0.79;
    let w = |text: &str| slot_ui::quick_face_width(text) as f32 * 0.79;
    let short = |value: &'static str| SHORT_VALUES.iter().find(|(whole, _)| *whole == value).map_or(value, |v| v.1);
    let rows = [
        (205, vec!["NATIVE", "2×", "3×", "4×"]), (206, vec!["AUTO", "CONTROLLER PAK", "RUMBLE PAK", "TRANSFER PAK"]),
        (207, vec!["ON", "OFF"]), (208, vec!["ON", "OFF"]), (209, vec!["ON", "OFF"]),
        (214, vec!["ON", "OFF"]), (215, vec!["STICK", "D-PAD", "OFF"]), (216, vec!["20%"]), (217, vec!["100%"]), (219, vec!["ON", "OFF"]),
    ];
    let mut long = Vec::new();
    for (text, values) in rows {
        let label = label_on(MENU_TEXT[text], 480);
        for value in values {
            // draw_values' arithmetic.
            let room = 480.0 - 34.0 - 22.0 - (37.0 + w(label) + 18.0 + caret(false) + 8.0 - pad);
            let fits = |value: &str| w(value) * 0.9 <= room;
            if !fits(value) && !fits(short(value)) { long.push(format!("{label} / {value}: {} > {room}", w(value) * 0.9)); }
        }
    }
    // Controls > Port's row on a handheld without a stick.
    for value in ["Stick", "N64 D-Pad"] {
        let room = 480.0 - 34.0 - 22.0 - (37.0 + w("D-Pad") - pad + 18.0 + caret(false) + 8.0);
        if w(value) * 0.9 > room { long.push(format!("D-Pad / {value}")); }
    }
    // SAVE FAILED's rows and the headings stand alone.
    for text in [203, 204, 211, 212, 213] {
        if w(MENU_TEXT[text]) > 480.0 - 74.0 + pad { long.push(MENU_TEXT[text].into()); }
    }
    assert!(long.is_empty(), "{long:#?}");
}
