use super::*;

#[test]
fn select_b_save_eject_leaves_no_hotkey_held() {
    // #139: Save and Eject on SELECT + B, let go on the shelf.
    let _surface = slot_gfx::TestEgl::new();
    let mut engine = Engine::new(0, None).unwrap();
    engine.hk_mod_down = true;
    engine.hk_chorded = true;
    engine.hk_forwarded = true;
    engine.hk_releases.insert(97, crate::controls::Action::SaveEject);
    engine.handle(Input::Exit);
    assert!(!engine.hk_mod_down && !engine.hk_chorded && !engine.hk_forwarded);
    assert!(engine.hk_releases.is_empty(), "B's release is no hotkey in the next game");
}

#[test]
fn start_as_the_hotkey_button_still_reaches_the_game_when_tapped() {
    // #158: a game button mapped as the Hotkey Button.
    let _surface = slot_gfx::TestEgl::new();
    let mut engine = Engine::new(0, None).unwrap();
    engine.overlay = ShelfOverlay::None;
    assert!(engine.controls.hotkeys.set_button(108));
    // A tap alone: START reaches the game for a frame, then is let go.
    assert!(engine.custom_hotkey(108, true));
    assert_eq!(engine.buttons & ButtonMask::START, 0, "held, it waits for a hotkey");
    assert!(engine.custom_hotkey(108, false));
    assert_ne!(engine.buttons & ButtonMask::START, 0, "the tap is the game's");
    assert_ne!(engine.held_releases & ButtonMask::START, 0, "let go after the frame");
    engine.buttons = 0; engine.unseen_presses = 0; engine.held_releases = 0;
    // START + C, no hotkey: both reach the game.
    assert!(engine.custom_hotkey(108, true));
    assert!(!engine.custom_hotkey(98, true));
    assert_ne!(engine.buttons & ButtonMask::START, 0);
    assert!(engine.custom_hotkey(108, false));
    assert!(engine.hk_releases.is_empty());
    engine.buttons = 0; engine.unseen_presses = 0; engine.held_releases = 0;
    // START + R1 is Save State: START never reaches the game.
    assert!(engine.custom_hotkey(108, true));
    assert!(engine.custom_hotkey(103, true));
    assert_eq!(engine.hk_releases.get(&103), Some(&crate::controls::Action::SaveState));
    assert!(engine.custom_hotkey(103, false));
    assert!(engine.custom_hotkey(108, false));
    assert_eq!(engine.buttons & ButtonMask::START, 0);
    // Y + SELECT, no hotkey: SELECT is only the game's button.
    assert!(engine.controls.hotkeys.set_button(100));
    assert!(engine.custom_hotkey(109, true));
    assert_ne!(engine.buttons & ButtonMask::SELECT, 0);
}

#[test]
fn start_select_saves_and_ejects_when_start_is_the_hotkey_button() {
    // #158: Save and Eject on START + SELECT (its default then).
    let _surface = slot_gfx::TestEgl::new();
    let mut engine = Engine::new(0, None).unwrap();
    engine.overlay = ShelfOverlay::None;
    assert!(engine.controls.hotkeys.set_button(108));
    assert!(engine.custom_hotkey(108, true));
    assert!(engine.custom_hotkey(109, true), "SELECT is the hotkey's, not the game's");
    assert_eq!(engine.buttons & (ButtonMask::SELECT | ButtonMask::START), 0);
    // Save and Eject ran: Input::Exit lets go of the hotkey's keys (#139).
    assert!(!engine.hk_mod_down && engine.hk_releases.is_empty());
}

#[test]
fn failed_eject_requires_explicit_discard_and_allows_cancel() {
    let _surface = slot_gfx::TestEgl::new();
    let mut engine = Engine::new(0, None).unwrap();
    engine.inserted = true;
    engine.overlay = ShelfOverlay::EjectFailed { row: 0 };
    engine.key(96, false); // releasing the original eject selection
    assert_eq!(engine.overlay, ShelfOverlay::EjectFailed { row: 0 });
    engine.key(20, true);
    engine.key(96, true);
    assert_eq!(engine.overlay, ShelfOverlay::GameMenu { row: 0 });
    assert!(engine.inserted);
    engine.overlay = ShelfOverlay::EjectFailed { row: 2 };
    engine.key(97, true);
    assert!(engine.inserted);
    assert_eq!(engine.overlay, ShelfOverlay::GameMenu { row: 0 });
    engine.overlay = ShelfOverlay::EjectFailed { row: 0 };
    engine.key(20, true);
    engine.key(20, true);
    assert_eq!(engine.overlay, ShelfOverlay::EjectFailed { row: 2 });
    engine.key(96, true);
    assert!(!engine.inserted);
    assert_eq!(engine.overlay, ShelfOverlay::None);
}

/// An N64 game on screen, its keys as the player presses them.
fn n64_game() -> (tempfile::TempDir, Engine) {
    let d = tempfile::tempdir().unwrap();
    let mut engine = Engine::new(0, None).unwrap();
    engine.game = Some(crate::game::runahead_tests::idle_game(d.path(), Core::Mupen64PlusNext));
    engine.overlay = ShelfOverlay::None;
    (d, engine)
}

/// What the N64 reads as its C buttons held (R2).
const C_BUTTONS: u16 = crate::controls::bit::Z;

#[test]
fn select_r2_held_fast_forwards_an_n64_game() {
    let _surface = slot_gfx::TestEgl::new();
    let (_d, mut engine) = n64_game();
    let mut key = |code, pressed| engine.handle(Input::Key(code, pressed));
    key(109, true);
    key(105, true);
    assert!(engine.ff_held && !engine.ff_latched);
    assert_eq!(engine.buttons, 0, "neither SELECT nor R2 reaches the game");
    // SELECT let go first: R2 still holds it.
    engine.handle(Input::Key(109, false));
    assert!(engine.ff_held);
    engine.handle(Input::Key(105, false));
    assert!(!engine.ff_held && !engine.ff_latched);
    assert_eq!((engine.buttons, engine.select_tap_frames), (0, 0), "SELECT was no tap");
    assert!(!engine.ff_chord);
}

#[test]
fn select_r2_twice_locks_fast_forward_and_r2_stays_the_n64_s_c_buttons() {
    let _surface = slot_gfx::TestEgl::new();
    let (_d, mut engine) = n64_game();
    for (code, pressed) in [(109, true), (105, true), (105, false), (105, true), (105, false), (109, false)] {
        engine.handle(Input::Key(code, pressed));
    }
    assert!(engine.ff_latched && !engine.ff_held);
    engine.handle(Input::Key(105, true));
    assert_eq!(engine.buttons, C_BUTTONS, "C buttons, Fast Forward still locked");
    assert!(engine.ff_latched);
    engine.buttons = 0; engine.unseen_presses = 0;
    engine.handle(Input::Key(105, false));
    assert!(engine.ff_latched && engine.buttons == 0);
    for (code, pressed) in [(109, true), (105, true), (105, false), (109, false)] {
        engine.handle(Input::Key(code, pressed));
    }
    assert!(!engine.ff_latched && !engine.ff_held, "SELECT + R2 again ends it");
}

#[test]
fn r2_alone_never_fast_forwards_an_n64_game() {
    let _surface = slot_gfx::TestEgl::new();
    let (_d, mut engine) = n64_game();
    // R2 first, then SELECT later: the C buttons are held, and let go.
    engine.handle(Input::Key(105, true));
    assert!(!engine.ff_held);
    assert_eq!(engine.buttons, C_BUTTONS);
    engine.c_mode_at = Instant::now().checked_sub(Duration::from_millis(200));
    engine.unseen_presses = 0;
    engine.handle(Input::Key(109, true));
    engine.handle(Input::Key(105, false));
    assert!(!engine.ff_held);
    assert_eq!(engine.buttons, 0, "no C button stays held");
}

#[test]
fn another_hotkey_button_fast_forwards_an_n64_game_with_r2() {
    let _surface = slot_gfx::TestEgl::new();
    let (_d, mut engine) = n64_game();
    assert!(engine.controls.hotkeys.set_button(108));
    for pressed in [true, false] {
        engine.handle(Input::Key(105, pressed));
        assert!(!engine.ff_held, "R2 alone is the C buttons");
    }
    engine.buttons = 0; engine.unseen_presses = 0; engine.held_releases = 0;
    engine.handle(Input::Key(108, true));
    engine.handle(Input::Key(105, true));
    assert!(engine.ff_held);
    assert_eq!(engine.buttons, 0);
    engine.handle(Input::Key(105, false));
    engine.handle(Input::Key(108, false));
    assert!(!engine.ff_held);
    assert_eq!(engine.buttons, 0);
}

#[test]
fn a_hotkey_the_player_gave_r2_stays_theirs_on_the_n64() {
    use crate::controls::{Action, Combo};
    let _surface = slot_gfx::TestEgl::new();
    let (_d, mut engine) = n64_game();
    engine.controls.hotkeys.set(Action::Screenshot, Combo { modifier: true, key: 105 }).unwrap();
    engine.handle(Input::Key(109, true));
    engine.handle(Input::Key(105, true));
    assert!(engine.screenshot_requested && !engine.ff_held);
    engine.handle(Input::Key(105, false));
    assert_eq!(engine.buttons, 0);
}

#[test]
fn select_r2_changes_nothing_on_the_other_consoles() {
    let _surface = slot_gfx::TestEgl::new();
    let (d, mut engine) = n64_game();
    engine.game = Some(crate::game::runahead_tests::idle_game(d.path(), Core::Mgba));
    engine.handle(Input::Key(109, true));
    engine.handle(Input::Key(105, true));
    assert!(!engine.ff_held, "SELECT + R2 is the palette's");
    engine.handle(Input::Key(105, false));
    engine.handle(Input::Key(109, false));
    engine.handle(Input::Key(105, true));
    assert!(engine.ff_held, "R2 alone, as always");
    engine.handle(Input::Key(105, false));
    assert!(!engine.ff_held);
}

#[test]
fn with_a_right_stick_r2_alone_fast_forwards_an_n64_game() {
    let _surface = slot_gfx::TestEgl::new();
    let (_d, mut engine) = n64_game();
    let r2 = |engine: &mut Engine| {
        engine.handle(Input::Key(105, true));
        let fast = engine.ff_held;
        engine.unseen_presses = 0;
        engine.handle(Input::Key(105, false));
        assert!(!engine.ff_held && engine.buttons == 0, "nothing stays held");
        engine.ff_last_release = None;
        fast
    };
    // A trigger sent as a right stick, at rest at its end or pulled from
    // its centre, is no stick.
    engine.pad_sticks(1, [0, 0, -32767, -32767]);
    engine.pad_sticks(1, [0, 0, 0, 0]);
    engine.pad_sticks(1, [0, 0, 32767, 0]);
    assert!(!r2(&mut engine), "R2 is still the C buttons");
    engine.pad_sticks(1, [0, 0, 0, -30000]);
    assert!(r2(&mut engine), "the right stick plays the C buttons");
    assert_eq!(engine.controls.hotkeys.label(crate::controls::Action::FastForward), "R2 (hold)");
    // SELECT + R2 still does too, and L2 is still Z.
    engine.handle(Input::Key(109, true));
    assert!(r2(&mut engine));
    engine.handle(Input::Key(109, false));
    engine.handle(Input::Key(104, true));
    assert_eq!(engine.buttons & crate::controls::bit::C, crate::controls::bit::C);
}

#[test]
fn r2_held_as_c_buttons_is_let_go_after_the_right_stick_is_first_pushed() {
    let _surface = slot_gfx::TestEgl::new();
    let (_d, mut engine) = n64_game();
    engine.handle(Input::Key(105, true));
    engine.unseen_presses = 0;
    engine.pad_sticks(1, [0; 4]);
    engine.pad_sticks(1, [0, 0, -32767, 0]);
    engine.handle(Input::Key(105, false));
    assert_eq!(engine.buttons, 0);
}

#[test]
fn select_and_r2_pressed_together_fast_forward_whichever_came_first() {
    let _surface = slot_gfx::TestEgl::new();
    for button in [109, 108] {
        let (_d, mut engine) = n64_game();
        assert!(engine.controls.hotkeys.set_button(button));
        engine.handle(Input::Key(105, true));
        engine.handle(Input::Key(button, true));
        assert!(engine.ff_held, "{button}");
        assert_eq!((engine.buttons, engine.unseen_presses), (0, 0), "R2 is no longer the game's");
        engine.handle(Input::Key(105, false));
        engine.handle(Input::Key(button, false));
        assert!(!engine.ff_held && engine.buttons == 0 && engine.select_tap_frames == 0, "{button}");
        // With a C button already held, R2 stays the game's.
        engine.handle(Input::Key(105, true));
        engine.handle(Input::Key(96, true));
        engine.handle(Input::Key(button, true));
        assert!(!engine.ff_held, "{button}");
    }
}

#[test]
fn the_shelf_never_flashes_before_the_game_s_screen_goes_off() {
    let _surface = slot_gfx::TestEgl::new();
    let entries: Vec<RomEntry> = serde_json::from_str(
        r#"[{"title":"Eject","platform":"GBA","uri":"content://eject-test/Eject.gba","code":"AFRE"}]"#).unwrap();
    let d = tempfile::tempdir().unwrap();
    let mut engine = Engine::new(1, Some(&entries)).unwrap();
    engine.size = (960, 640);
    engine.active = engine.shelves.iter().position(|shelf| !shelf.carts.is_empty()).unwrap();
    engine.game = Some(crate::game::runahead_tests::idle_game(d.path(), Core::Mgba));
    engine.overlay = ShelfOverlay::None;
    engine.inserted = true;
    engine.progress = 1.0;
    engine.screen_power = 1.0;
    engine.gpu.set_screen_power(1.0);
    engine.gpu.upload_game_sized(&[255; 4 * 4 * 4], (4, 4));
    // MODE held long enough: the game leaves during this very frame.
    engine.mode_down_at = Some(Instant::now() - Duration::from_millis(700));
    engine.draw(0, || {});
    assert!(engine.game.is_none() && engine.exiting_screen, "ejected");
    let picture = engine.gpu.read_frame();
    // The CRT's own picture: the game over the cart in its slot.
    let mut commands = Vec::new();
    engine.push_hold_scene(&mut commands);
    assert!(commands.iter().any(|item| matches!(item, slot_gfx::Draw::Game)), "the game is in it");
    engine.draw_hold_scene();
    assert!(picture == engine.gpu.read_frame(), "the shelf was seen instead of the game's last picture");
}

#[test]
fn a_swipe_back_in_a_game_opens_the_menu_and_never_ejects() {
    let _surface = slot_gfx::TestEgl::new();
    let d = tempfile::tempdir().unwrap();
    let mut engine = Engine::new(0, None).unwrap();
    engine.game = Some(crate::game::runahead_tests::idle_game(d.path(), Core::Mgba));
    engine.overlay = ShelfOverlay::None;
    engine.handle(Input::BackGesture);
    assert!(matches!(engine.overlay, ShelfOverlay::GameMenu { .. }), "the menu");
    engine.overlay = ShelfOverlay::PauseScreenSettings { row: 0 };
    engine.handle(Input::BackGesture);
    assert!(engine.screen_closing, "Screen's page closes, with its animation");
    engine.screen_closing = false;
    engine.overlay = ShelfOverlay::PauseSettings { row: 0 };
    engine.handle(Input::BackGesture);
    assert!(matches!(engine.overlay, ShelfOverlay::GameMenu { .. }), "a page back");
    assert!(engine.game.is_some(), "still in");
}

#[test]
fn an_arcade_games_settings_have_its_machines_own_page() {
    let _surface = slot_gfx::TestEgl::new();
    let d = tempfile::tempdir().unwrap();
    let mut engine = Engine::new(0, None).unwrap();
    engine.game = Some(crate::game::runahead_tests::idle_machine(d.path()));
    let labels: Vec<_> = engine.pause_settings_rows().iter().map(|&row| MENU_TEXT[row]).collect();
    assert_eq!(labels, ["SCREEN", "GAMEPLAY", "Emulation", "Machine", "Controls", "Reset to global"]);
    engine.overlay = ShelfOverlay::PauseSettings { row: 3 };
    let press = |engine: &mut Engine, code| { engine.handle(Input::Key(code, true)); engine.handle(Input::Key(code, false)); };
    press(&mut engine, 96);
    assert!(matches!(engine.overlay, ShelfOverlay::PauseMachineSettings { row: 0 }));
    let page = |engine: &mut Engine| { engine.prepare_controls(); engine.page_words() };
    assert_eq!(page(&mut engine), ["Difficulty=Normal", "Lives=3"]);
    press(&mut engine, 22);
    assert_eq!(page(&mut engine), ["Difficulty=Hard", "Lives=3", "Restart Game=To Apply", "Reset to Default="]);
    for _ in 0..3 { press(&mut engine, 20); }
    press(&mut engine, 96);
    assert_eq!(page(&mut engine), ["Difficulty=Normal", "Lives=3", "Restart Game=To Apply"]);
    // B: back on its row; restarting goes to the game.
    press(&mut engine, 97);
    assert!(matches!(engine.overlay, ShelfOverlay::PauseSettings { row: 3 }));
    engine.overlay = ShelfOverlay::PauseMachineSettings { row: 2 };
    press(&mut engine, 96);
    assert!(matches!(engine.overlay, ShelfOverlay::None));
    // Any other system's game has no such row.
    engine.game = Some(crate::game::runahead_tests::idle_game(d.path(), Core::Mgba));
    assert!(!engine.pause_settings_rows().contains(&MACHINE_ROW));
}

#[test]
fn a_message_in_the_game_menu_takes_its_buttons_place_then_gives_it_back() {
    // An Android toast covered the buttons (Siham 2026-12-28).
    let _surface = slot_gfx::TestEgl::new();
    let (_d, mut engine) = n64_game();
    for overlay in [ShelfOverlay::GameMenu { row: 0 }, ShelfOverlay::EjectFailed { row: 0 },
        ShelfOverlay::PauseSettings { row: 0 }, ShelfOverlay::PauseGameplaySettings { row: 0 },
        ShelfOverlay::PauseEmulationSettings { row: 0 }, ShelfOverlay::Cheats { row: 0 }] {
        engine.overlay = overlay;
        engine.shelf_toast = None;
        assert_eq!(engine.menu_feedback_alpha(), 1.0);
        *SHELF_TOAST_REQUEST.lock().unwrap() = Some(("Couldn't save this game's settings.".into(), false, Instant::now()));
        let (_, first) = engine.prepare_shelf_toast();
        assert!(engine.shelf_toast.is_some(), "{overlay:?} shows it");
        assert!(first.is_none(), "it fades in");
        // Well in: the message alone, where the buttons were.
        engine.shelf_toast.as_mut().unwrap().2 = Instant::now() - Duration::from_millis(1000);
        let Some(Draw::Tex { y, h, alpha, .. }) = engine.prepare_shelf_toast().1 else { panic!("no message on {overlay:?}") };
        assert_eq!(alpha, 1.0);
        assert_eq!(engine.menu_feedback_alpha(), 0.0, "{overlay:?}: its buttons are gone meanwhile");
        assert_eq!(y + h / 2.0, engine.legend_y() + HINT_H as f32 / 2.0);
        assert!(y + h <= OUT_H as f32);
        // Gone: the buttons are back.
        engine.shelf_toast.as_mut().unwrap().2 = Instant::now() - Duration::from_secs(4);
        assert!(engine.prepare_shelf_toast().1.is_none());
        assert_eq!(engine.menu_feedback_alpha(), 1.0);
    }
    // The game itself keeps Android's toast.
    engine.overlay = ShelfOverlay::None;
    assert!(!engine.pause_feedback_menu());
}
