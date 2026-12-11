// Interface > Status Bar > Pixel: what Android reports becomes icons, the
// bottom bar lifts the shelf, and a real frame shows the bar where it is set.
use super::*;
use slot_ui::pixel_bar::Icon;

#[test]
fn what_android_reports_becomes_the_bars_icons_in_order() {
    assert!(pixel_icons(0).is_empty());
    // Wi-Fi with two rings, Bluetooth, a working SleepManager, a stopped BasicSync.
    let state = 1 | (2 << 1) | (1 << 3) | (1 << 4) | (1 << 5) | (1 << 6);
    assert_eq!(pixel_icons(state), [Icon::Moon(true), Icon::Sync(false), Icon::Wifi(2), Icon::Bluetooth]);
    let all = 1 | (3 << 1) | (1 << 3) | (1 << 4) | (1 << 6) | (1 << 7) | (1 << 8) | (1 << 9) | (1 << 10);
    assert_eq!(pixel_icons(all), [Icon::Trophy, Icon::Moon(false), Icon::Sync(true), Icon::Syncthing(true),
                                  Icon::Wifi(3), Icon::Bluetooth]);
}

#[test]
fn the_shelf_moves_up_by_the_bars_height_and_only_what_has_a_place_does() {
    let tex = slot_gfx::TexId::from_raw(1);
    let up = |d: Draw| lifted_by(d, 40.0);
    assert_eq!(up(Draw::Rect { x: 1.0, y: 100.0, w: 5.0, h: 6.0, colour: [0.0; 4] }),
               Draw::Rect { x: 1.0, y: 60.0, w: 5.0, h: 6.0, colour: [0.0; 4] });
    assert_eq!(up(Draw::Tex { x: 1.0, y: 100.0, w: 5.0, h: 6.0, tex, alpha: 0.5 }),
               Draw::Tex { x: 1.0, y: 60.0, w: 5.0, h: 6.0, tex, alpha: 0.5 });
    assert_eq!(up(Draw::Turned { x: 1.0, y: 100.0, w: 5.0, h: 6.0, tex, alpha: 1.0, turn: 0.1 }),
               Draw::Turned { x: 1.0, y: 60.0, w: 5.0, h: 6.0, tex, alpha: 1.0, turn: 0.1 });
    assert_eq!(up(Draw::Ink(None)), Draw::Ink(None));
    assert_eq!(up(Draw::Game), Draw::Game);
}

fn entries() -> Vec<RomEntry> {
    let json: Vec<String> = ["Pokemon Emerald", "Metroid Fusion"].iter().map(|n| format!(
        r#"{{"title":"{n}","platform":"GBA","uri":"content://roms/{n}.gba","code":"AXXE"}}"#)).collect();
    serde_json::from_str(&format!("[{}]", json.join(","))).unwrap()
}

// These tests keep to their own engine: they do not write the shared status
// (the task pill, the clock, the notice waiting for a shelf), which other tests
// read while they run alongside, and they move the engine's clocks back instead
// of waiting.
use slot_ui::pixel_bar as bar;
use std::time::{Duration, Instant};

/// A few frames: each takes what it takes, so none of these tests depends on
/// how fast a machine draws.
fn frames(engine: &mut Engine, n: usize) {
    for _ in 0..n {
        engine.draw(0, || {});
    }
}

/// `ms` ago.
fn ago(ms: u64) -> Instant {
    Instant::now().checked_sub(Duration::from_millis(ms)).unwrap()
}

/// The bright cyan of the Wi-Fi icon, counted in the top and the bottom
/// eighth of a rendered frame: (top, bottom).
fn wifi_pixels(engine: &mut Engine) -> (usize, usize) {
    frames(engine, 3);
    let rgba = engine.gpu.read_frame();
    let (w, h) = panel_size();
    let (w, h) = (w as usize, h as usize);
    let cyan = |y0: usize, y1: usize| (y0..y1).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|&(x, y)| {
        let at = (y * w + x) * 4;
        rgba[at + 2] > 200 && rgba[at + 1] > 150 && rgba[at] < 130
    }).count();
    (cyan(0, h / 8), cyan(h - h / 8, h))
}

#[test]
fn a_real_frame_shows_the_pixel_bar_at_the_top_or_bottom_and_none_otherwise() {
    let _surface = slot_gfx::TestEgl::new();
    menu_style::set_palette(None);
    let mut engine = Engine::new(1, Some(&entries())).unwrap();
    PIXEL_ICONS.store(1 | (3 << 1), Ordering::Release);
    // The Status Bar (the default): none of the bar's cyan.
    let (top, bottom) = wifi_pixels(&mut engine);
    assert_eq!((top, bottom), (0, 0), "Status Bar draws no LED icons here");
    // Pixel Bar at the top, then at the bottom, then OFF.
    engine.settings.info_bar = 1;
    let (top, bottom) = wifi_pixels(&mut engine);
    assert!(top > 30 && bottom == 0, "top: {top} {bottom}");
    engine.settings.pixel_bottom = true;
    let (top, bottom) = wifi_pixels(&mut engine);
    assert!(bottom > 30 && top == 0, "bottom: {top} {bottom}");
    engine.settings.info_bar = 2;
    assert_eq!(wifi_pixels(&mut engine), (0, 0), "OFF draws neither bar");
    assert!(!engine.pixel_bar.animating);
}

#[test]
fn touches_follow_the_shelf_up_only_with_the_bar_at_the_bottom() {
    let _surface = slot_gfx::TestEgl::new();
    let mut engine = Engine::new(1, Some(&entries())).unwrap();
    assert_eq!(engine.pixel_bar_lift(), 0.0, "Status Bar");
    engine.settings.info_bar = 1;
    assert_eq!(engine.pixel_bar_lift(), 0.0, "Pixel Bar at the top");
    engine.settings.pixel_bottom = true;
    assert_eq!(engine.pixel_bar_lift(), slot_ui::pixel_bar::BAR_H, "at the bottom");
    engine.settings.info_bar = 2;
    assert_eq!(engine.pixel_bar_lift(), 0.0, "OFF");
}

/// An engine with the Pixel Bar on, no task, and its first selection's moment
/// over, so the bar shows what it settles on.
fn pixel_engine() -> Engine {
    menu_style::set_palette(None);
    let mut engine = Engine::new(1, Some(&entries())).unwrap();
    engine.settings.info_bar = 1;
    engine.settings.show_titles = true;
    // No task, and the shared one is not read again.
    engine.task_pill.clear();
    engine.task_pill_rev = TASK_PILL_REV.load(Ordering::Acquire);
    frames(&mut engine, 2);
    engine.pixel_bar.game_since = Some(ago(3000));
    frames(&mut engine, 1);
    engine
}

/// The text now at the left of the bar, with the colour of each part.
fn spans(engine: &Engine) -> Vec<(String, bar::Rgb)> {
    engine.pixel_bar.strip.as_ref().map(|s| s.2.clone()).unwrap_or_default()
}

fn task(engine: &mut Engine, words: &str) {
    engine.task_pill = vec![(1, 0.5, words.to_string())];
    engine.task_pill_rev = TASK_PILL_REV.load(Ordering::Acquire);
}

#[test]
fn no_status_bar_state_shows_over_the_open_cart_or_menus_unless_the_status_bar_is_on() {
    let _surface = slot_gfx::TestEgl::new();
    menu_style::set_palette(None);
    let mut engine = Engine::new(1, Some(&entries())).unwrap();
    task(&mut engine, "LABELS 4/8");
    let pill_draws = |engine: &mut Engine, overlay: ShelfOverlay| {
        engine.overlay = overlay;
        let mut out = Vec::new();
        engine.draw_menu_task_pill(&mut out);
        out.len()
    };
    for (name, overlay) in [("the open cart", ShelfOverlay::Core), ("Settings", ShelfOverlay::Settings { row: 0 }),
                            ("a menu", ShelfOverlay::Menu { row: 0 })] {
        engine.settings.info_bar = 0;
        assert!(pill_draws(&mut engine, overlay.clone()) > 0, "the Status Bar's sync state shows over {name}");
        engine.settings.info_bar = 1;
        assert_eq!(pill_draws(&mut engine, overlay.clone()), 0, "not with the Pixel Bar, over {name}");
        engine.settings.info_bar = 2;
        assert_eq!(pill_draws(&mut engine, overlay), 0, "nor with the bars OFF, over {name}");
    }
}

#[test]
fn a_new_console_and_a_letter_jump_show_in_the_bar_then_the_title_comes_back() {
    let _surface = slot_gfx::TestEgl::new();
    let mut engine = pixel_engine();
    let title = engine.pixel_bar.title.1.clone();
    assert!(!title.is_empty());
    assert_eq!(spans(&engine), [(title.clone(), bar::TEXT)], "the title");

    // A new console: its name, in amber, for a moment.
    engine.platform_shown_at = Some(Instant::now());
    frames(&mut engine, 2);
    assert_eq!(spans(&engine), [(Platform::ALL[engine.active].name().to_string(), bar::AMBER)]);
    engine.platform_shown_at = Some(ago(2400));
    frames(&mut engine, 2);
    assert_eq!(spans(&engine), [(title.clone(), bar::TEXT)], "then the title again");

    // A letter jump: the letter in red before the title; it waits, then slides out
    // with the title, and the title carries on alone.
    engine.show_selected_letter();
    frames(&mut engine, 2);
    let letter = engine.shelves[engine.active].selected_letter().unwrap();
    let with_letter = [(format!("[{letter}] "), bar::LETTER), (title.clone(), bar::TEXT)];
    assert_eq!(spans(&engine), with_letter);
    let cols = bar::letter_cols(&format!("[{letter}] ")) as u64;
    engine.pixel_bar.letter = Some((letter, ago(bar::START_HOLD_MS + 80 * (cols / 2))));
    frames(&mut engine, 1);
    assert_eq!(spans(&engine), with_letter, "still there while it slides out");
    engine.pixel_bar.letter = Some((letter, ago(bar::START_HOLD_MS + 80 * cols + 200)));
    frames(&mut engine, 2);
    assert_eq!(spans(&engine), [(title, bar::TEXT)], "gone: only the title stays");
}

#[test]
fn a_status_message_waits_for_the_events_comes_back_after_them_and_then_goes() {
    let _surface = slot_gfx::TestEgl::new();
    let mut engine = pixel_engine();
    let title = engine.pixel_bar.title.1.clone();
    task(&mut engine, "LABELS 4/8");
    frames(&mut engine, 2);
    assert_eq!(spans(&engine), [("LABELS 4/8".to_string(), bar::AMBER)], "the message holds the left");
    // A letter jump comes first; the message returns after it.
    engine.show_selected_letter();
    frames(&mut engine, 2);
    assert_eq!(spans(&engine).len(), 2, "the letter and the title: {:?}", spans(&engine));
    let letter = engine.pixel_bar.letter.unwrap().0;
    engine.pixel_bar.letter = Some((letter, ago(bar::START_HOLD_MS + 80 * 24 + 200)));
    frames(&mut engine, 2);
    assert_eq!(spans(&engine), [("LABELS 4/8".to_string(), bar::AMBER)], "the message is back");
    // Its moment passes.
    if let Some((_, _, began)) = engine.pixel_bar.message.as_mut() { *began = ago(PIXEL_MESSAGE_MS + 300); }
    frames(&mut engine, 2);
    assert_eq!(spans(&engine), [(title, bar::TEXT)], "and it goes after its moment");
}

/// The rows of a frame where the console and letter names stand, between the
/// carts and the slot.
fn name_band(engine: &mut Engine) -> Vec<u8> {
    frames(engine, 2);
    let (w, h) = panel_size();
    let (w, h) = (w as usize, h as usize);
    let rgba = engine.gpu.read_frame();
    rgba[(h * 78 / 100) * w * 4..(h * 87 / 100) * w * 4].to_vec()
}

#[test]
fn with_the_pixel_bar_the_names_do_not_stand_under_the_carts() {
    let _surface = slot_gfx::TestEgl::new();
    // The Status Bar: a new console's name shows under the carts.
    let mut engine = pixel_engine();
    engine.settings.info_bar = 0;
    let quiet = name_band(&mut engine);
    engine.platform_shown_at = Some(ago(500));
    assert!(name_band(&mut engine) != quiet, "under the carts with the Status Bar");
    // The Pixel Bar: nothing there, a console or a letter.
    let mut engine = pixel_engine();
    let quiet = name_band(&mut engine);
    engine.platform_shown_at = Some(ago(500));
    assert!(name_band(&mut engine) == quiet, "not with the Pixel Bar: the console is in the bar");
    engine.platform_shown_at = None;
    engine.show_selected_letter();
    engine.letter_shown_at = Some(ago(500));
    assert!(name_band(&mut engine) == quiet, "nor the letter");
}

#[test]
fn the_frame_takes_the_slots_housing_colour_and_covers_its_bevel() {
    let _surface = slot_gfx::TestEgl::new();
    let engine = pixel_engine();
    assert!(!engine.slot_edges.is_empty(), "the slot bars' edges were read when they were loaded");
    let edge = engine.slot_edge();
    assert_eq!(edge.tint[3], 1.0);
    assert!(edge.tint[..3].iter().all(|c| (0.0..=1.0).contains(c)));
    assert!((0.0..=7.0).contains(&edge.bevel), "a bevel of a few units: {}", edge.bevel);
    assert!(engine.slot_edges.iter().all(|(_, e)| e.bevel <= 7.0), "every console's");
}

#[test]
fn another_game_ends_the_consoles_name_at_once() {
    let _surface = slot_gfx::TestEgl::new();
    let mut engine = pixel_engine();
    engine.platform_shown_at = Some(Instant::now());
    frames(&mut engine, 2);
    let name = Platform::ALL[engine.active].name().to_string();
    assert_eq!(spans(&engine), [(name, bar::AMBER)], "the console's name");
    // The next game on the shelf, a moment later: the title, straight away.
    let at = engine.shelves[engine.active].index;
    engine.shelves[engine.active].select(1 - at.min(1));
    frames(&mut engine, 2);
    let title = engine.pixel_bar.title.1.clone();
    assert!(!title.is_empty());
    assert_eq!(spans(&engine), [(title, bar::TEXT)], "the name goes at once");
    assert!(engine.platform_shown_at.is_none());
}

#[test]
fn the_shadow_under_a_top_bar_is_one_smooth_ramp_not_steps() {
    let _surface = slot_gfx::TestEgl::new();
    let mut engine = pixel_engine();
    let mut top = Vec::new();
    engine.pixel_bar_draws(false, &mut top);
    let shadow = engine.pixel_bar.shadow.expect("made for a top bar");
    let ramp: Vec<&Draw> = top.iter().filter(|d| matches!(d, Draw::Tex { tex, .. } if *tex == shadow)).collect();
    assert_eq!(ramp.len(), 1, "one quad, filtered by the GPU");
    assert!(matches!(ramp[0], Draw::Tex { y, h, .. } if *y == slot_ui::pixel_bar::BAR_H && *h > 6.0));
    assert!(!top.iter().any(|d| matches!(d, Draw::Rect { colour, .. } if colour[..3] == [0.0, 0.0, 0.0] && colour[3] < 0.4)),
        "no stacked bands");
    let mut bottom = Vec::new();
    engine.pixel_bar_draws(true, &mut bottom);
    assert!(!bottom.iter().any(|d| matches!(d, Draw::Tex { tex, .. } if *tex == shadow)), "none under a bottom bar");
}

#[test]
fn the_closed_rotate_shows_the_pixel_bar_at_its_own_size_in_place_of_the_grown_status() {
    let _surface = slot_gfx::TestEgl::new();
    let mut engine = pixel_engine();
    let base = |d: &Draw| matches!(d, Draw::Tex { w, h, .. }
        if (*w - (out_w() as f32 - 2.0 * bar::FRAME)).abs() < 0.01 && (*h - bar::Matrix::panel_h()).abs() < 0.01);
    // The Pixel Bar: unzoomed, full size, fading with the cover.
    let mut commands = Vec::new();
    engine.push_lid_status_bar(false, 0.5, &mut commands);
    assert!(commands.iter().any(base), "the bar is drawn at its own size: {commands:?}");
    let frame_alpha = commands.iter().find_map(|d| match d { Draw::Rect { colour, h, .. } if *h == bar::BAR_H => Some(colour[3]), _ => None });
    assert_eq!(frame_alpha, Some(0.5), "faded with the cover");
    // The Status Bar grows its own, not the Pixel Bar; OFF shows none.
    engine.settings.info_bar = 0;
    let mut status = Vec::new();
    engine.push_lid_status_bar(false, 1.0, &mut status);
    assert!(!status.iter().any(base), "no Pixel Bar with the Status Bar");
    engine.settings.info_bar = 2;
    let mut none = Vec::new();
    engine.push_lid_status_bar(false, 1.0, &mut none);
    assert!(none.is_empty(), "nothing with OFF");
}

/// The cyan Wi-Fi LEDs in the top band of a frame with the lid closed.
fn lid_wifi(cover: u8) -> usize {
    let mut engine = pixel_engine();
    PIXEL_ICONS.store(1 | (3 << 1), Ordering::Release);
    engine.settings.rotate_shelf_cover = cover;
    engine.lid_covered = true;
    engine.lid_t = 1.0;
    wifi_pixels(&mut engine).0
}

#[test]
fn a_frame_with_the_lid_closed_has_the_pixel_bar_over_the_covers_that_show_the_status() {
    let _surface = slot_gfx::TestEgl::new();
    assert!(lid_wifi(0) > 30, "Drifting Shelf");
    assert!(lid_wifi(1) > 30, "Last Played: over its cover");
    assert!(lid_wifi(2) > 30, "Random Cart: over its cover");
    assert_eq!(lid_wifi(3), 0, "Black hides the status, as the Status Bar's is hidden");
}

/// The lowest row, outside the bar, where the Full Cart cover has bright text.
fn lowest_text_row(engine: &mut Engine, bottom: bool) -> (usize, usize) {
    engine.settings.pixel_bottom = bottom;
    engine.settings.rotate_game_cover = 1;
    engine.settings.rotate_game_info = 3;
    engine.lid_covered = true;
    engine.lid_t = 1.0;
    for _ in 0..2 { engine.draw_lid_game(); }
    let rgba = engine.gpu.read_frame();
    let (w, h) = panel_size();
    let (w, h) = (w as usize, h as usize);
    let bar_px = (bar::BAR_H * h as f32 / OUT_H as f32).ceil() as usize;
    let (from, to) = if bottom { (h / 10, h - bar_px) } else { (bar_px + 12, h) };
    let bright = |x: usize, y: usize| { let at = (y * w + x) * 4; rgba[at] as u32 + rgba[at + 1] as u32 + rgba[at + 2] as u32 > 600 };
    let lowest = (from..to).rev().find(|&y| (w / 4..w * 3 / 4).filter(|&x| bright(x, y)).count() > 6).unwrap_or(0);
    (lowest, h - bar_px)
}

#[test]
fn full_cart_in_a_game_moves_up_clear_of_a_bar_at_the_bottom() {
    let _surface = slot_gfx::TestEgl::new();
    let mut engine = pixel_engine();
    let (top_text, _) = lowest_text_row(&mut engine, false);
    let (bottom_text, bar_top) = lowest_text_row(&mut engine, true);
    let (_, h) = panel_size();
    let lift = (bar::BAR_H * h as f32 / OUT_H as f32) as usize;
    assert!(top_text > 0 && bottom_text > 0, "text found: {top_text} {bottom_text}");
    assert!(bottom_text + 4 < bar_top, "the text ends above the bar: {bottom_text} vs {bar_top}");
    assert!(top_text.abs_diff(bottom_text + lift) <= 4, "moved up by the bar's height: {top_text} {bottom_text} {lift}");
}

#[test]
fn a_shelf_notice_shows_in_the_bar_instead_of_under_the_cart() {
    let _surface = slot_gfx::TestEgl::new();
    let notice = |engine: &mut Engine, ms: u64| {
        engine.shelf_toast = Some(("ADDED TO FAVORITES".to_string(), false, ago(ms)));
    };
    // The Status Bar: the notice shows under the cart.
    let mut engine = pixel_engine();
    engine.settings.info_bar = 0;
    let quiet = name_band(&mut engine);
    notice(&mut engine, 500);
    assert!(name_band(&mut engine) != quiet, "under the cart with the Status Bar");
    // The Pixel Bar: in the bar, in amber, and nothing under the cart.
    let mut engine = pixel_engine();
    let title = engine.pixel_bar.title.1.clone();
    let quiet = name_band(&mut engine);
    notice(&mut engine, 500);
    assert!(name_band(&mut engine) == quiet, "not under the cart with the Pixel Bar");
    assert_eq!(spans(&engine), [("ADDED TO FAVORITES".to_string(), bar::AMBER)]);
    // Then the bar goes back to the title.
    notice(&mut engine, 3000);
    frames(&mut engine, 2);
    assert_eq!(spans(&engine), [(title, bar::TEXT)]);
}
