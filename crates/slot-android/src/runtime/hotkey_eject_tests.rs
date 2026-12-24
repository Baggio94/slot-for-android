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
