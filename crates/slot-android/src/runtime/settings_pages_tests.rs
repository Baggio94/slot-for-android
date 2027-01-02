//! Every settings page has one value per row, on every system and core
//! (3.2.0-beta9 drew Run-Ahead's value under PICO-8's two Emulation rows),
//! and the paused game offers only what its core does (3.2.0-beta11 audit).
use super::*;

const PANELS: [(u32, u32); 6] = [(960, 640), (1920, 1080), (1280, 960), (720, 720), (1240, 1080), (1080, 1920)];

#[test]
fn every_systems_page_has_a_value_per_row() {
    for platform in Platform::ALL {
        for panel in PANELS {
            assert_eq!(Engine::screen_rows_on(platform, panel).len(), Engine::screen_keys_on(platform, panel).len(),
                "{platform:?} Screen on {panel:?}");
            assert_eq!(Engine::system_rows_on(platform, panel).len(), Engine::system_keys_on(platform, panel).len(),
                "{platform:?} Settings > Systems on {panel:?}");
        }
        let (rows, keys) = Engine::system_page(platform);
        assert_eq!(rows.len(), keys.len(), "{platform:?} system page");
        for in_game in [false, true] {
            let (rows, keys) = Engine::extra_rows(platform, in_game);
            assert_eq!(rows.len(), keys.len(), "{platform:?} own options");
        }
        let (rows, keys) = Engine::look_rows(platform);
        assert_eq!(rows.len(), keys.len(), "{platform:?} look rows");
    }
    assert_eq!(INTERFACE_PAGE_ROWS.len(), INTERFACE_PAGE_KEYS.len());
    assert_eq!(ROTATE_ROWS.len(), ROTATE_KEYS.len());
    assert_eq!(GAMEPLAY_ROWS.len(), GAMEPLAY_KEYS.len());
}

#[test]
fn frontend_animation_is_under_auto_save_on_eject_and_not_in_a_games_menu() {
    assert_eq!(MENU_TEXT[214], "Frontend Animation");
    assert_eq!(GAMEPLAY_ROWS[4..], [39, 214]);
    assert_eq!(GAMEPLAY_KEYS[4..], [9, crate::settings::FRONTEND_ANIMATION_KEY]);
    for platform in Platform::ALL {
        assert!(!pause_gameplay_page(None, platform).0.contains(&214), "{platform:?}");
        assert!(!Engine::system_page(platform).0.contains(&214), "{platform:?}");
    }
}

#[test]
fn every_paused_games_page_has_a_value_per_row() {
    let cores = Core::ALL.into_iter().map(Some).chain([None]);
    for core in cores {
        for platform in Platform::ALL {
            for (solar, motion) in [(false, false), (true, false), (false, true)] {
                let (rows, keys) = pause_emulation_page(core, platform, solar, motion);
                assert_eq!(rows.len(), keys.len(), "{core:?} {platform:?} Emulation");
            }
            let (rows, keys) = pause_gameplay_page(core, platform);
            assert_eq!(rows.len(), keys.len(), "{core:?} {platform:?} Gameplay");
        }
    }
}

#[test]
fn a_paused_game_offers_only_what_its_core_does() {
    // Run-Ahead
    for core in [Core::Bsnes, Core::PokeDaisy, Core::Pico8, Core::Fake08] {
        assert!(!pause_emulation_page(Some(core), Platform::Snes, false, false).0.contains(&55), "{core:?}");
    }
    assert!(pause_emulation_page(Some(Core::Snes9x), Platform::Snes, false, false).0.contains(&55));
    assert!(!pause_emulation_page(None, Platform::Pico8, false, false).0.contains(&55));
    for core in [Core::Mupen64PlusNext, Core::ParallelN64, Core::Joey64] {
        assert!(!pause_emulation_page(Some(core), Platform::N64, false, false).0.contains(&55), "{core:?}");
        assert!(!pause_gameplay_page(Some(core), Platform::N64).0.contains(&37), "{core:?}");
    }
    // Sun and Sensitivity keep their own values.
    let (rows, keys) = pause_emulation_page(Some(Core::Mgba), Platform::Gba, true, false);
    assert_eq!((rows.last(), keys.last()), (Some(&119), Some(&SUN_KEY)));
    let (rows, keys) = pause_emulation_page(Some(Core::Mgba), Platform::Gba, false, true);
    assert_eq!((rows.last(), keys.last()), (Some(&137), Some(&MOTION_KEY)));
    // Rumble: only where a core rumbles.
    for platform in [Platform::Nes, Platform::Snes, Platform::Md, Platform::Sms, Platform::Gg,
        Platform::Ngp, Platform::Ws, Platform::Lynx, Platform::Pico8] {
        assert!(!pause_gameplay_page(None, platform).0.contains(&30), "{platform:?}");
    }
    for platform in [Platform::Gb, Platform::Gbc, Platform::Gba, Platform::Pokemini, Platform::N64] {
        assert!(pause_gameplay_page(None, platform).0.contains(&30), "{platform:?}");
    }
    // Rewind: not on the player's own PICO-8.
    assert!(!pause_gameplay_page(Some(Core::Pico8), Platform::Pico8).0.contains(&37));
    assert!(pause_gameplay_page(Some(Core::Fake08), Platform::Pico8).0.contains(&37));
    // Multiplayer: not on bsnes nor Gearsystem.
    assert!(!core_has_multiplayer(Core::Bsnes) && !core_has_multiplayer(Core::Gearsystem));
    for core in [Core::Snes9x, Core::Fceumm, Core::Nestopia, Core::GenesisPlusGx, Core::Picodrive,
        Core::Mgba, Core::Gpsp, Core::Gambatte] {
        assert!(core_has_multiplayer(core), "{core:?}");
    }
    // Cheats: not where the cores apply none.
    for platform in [Platform::Pokemini, Platform::Pico8, Platform::NeoGeo] {
        assert!(!cheats_offered(platform), "{platform:?}");
        let rows = pause_rows_with(false, false, multiplayer_offered(platform), cheats_offered(platform));
        assert!(!rows.contains(&PauseRow::Cheats) && rows.contains(&PauseRow::SaveEject));
    }
    assert!(pause_rows_with(false, false, true, true).contains(&PauseRow::Cheats));
    // The Lynx's and Neo Geo Pocket's: slot. writes them itself (3.5.0).
    assert!(cheats_offered(Platform::Lynx) && cheats_offered(Platform::Ngp));
    // The PC Engine's, on Beetle PCE Fast (3.2.2).
    assert!(cheats_offered(Platform::Pce));
    assert!(core_cheats_offered(Platform::Pce, Core::BeetlePceFast));
    assert!(!core_cheats_offered(Platform::Pce, Core::BeetlePce));
    // The Neo Geo's: FinalBurn Neo's own files, none with Geolith (3.2.2).
    assert!(core_cheats_offered(Platform::NeoGeo, Core::FbNeo));
    assert!(!core_cheats_offered(Platform::NeoGeo, Core::Geolith));
}

#[test]
fn interface_has_no_cart_shadow_row_and_its_value_still_names_the_levels() {
    // Always SOFT since 3.3.0 (Siham 2026-12-06): no row.
    assert!(!INTERFACE_PAGE_ROWS.iter().any(|&r| MENU_TEXT[r] == "Cart Shadow"));
    assert!(!INTERFACE_PAGE_KEYS.contains(&CART_SHADOW_KEY));
    // Status Bar stays the page's last row, where B on its page returns.
    assert_eq!(MENU_TEXT[INTERFACE_PAGE_ROWS[INTERFACE_STATUS_ROW]], "Status Bar");
    assert_eq!(INTERFACE_STATUS_ROW, INTERFACE_PAGE_ROWS.len() - 1);
    let mut s = Settings::default();
    let face = |s: &Settings| setting_face(CART_SHADOW_KEY, s, s, &Default::default(),
        Platform::Gba, VideoMode::Aspect, &[]).map(|i| SETTING_VALUE_NAMES[i]);
    // SOFT is what a fresh install shows, then MEDIUM, STRONG and OFF.
    let names: Vec<_> = (1..4).chain([0]).map(|n| { s.cart_shadow = n; face(&s) }).collect();
    assert_eq!(names, [Some("SOFT"), Some("MEDIUM"), Some("STRONG"), Some("OFF")]);
}
