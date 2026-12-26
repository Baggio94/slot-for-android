#![cfg(all(target_os = "linux", feature = "test-support"))]
//! A game drawn straight on the screen looks as it did through the canvas.
use slot_gfx::{Compositor, Draw, Fit, LcdEffect, ScreenEffect, TestEgl};
use std::sync::{Mutex, PoisonError};

static GL: Mutex<()> = Mutex::new(());
const WINDOW: (u32, u32) = (960, 640);

const EVERY: [ScreenEffect; 27] = [
    ScreenEffect::None, ScreenEffect::Lcd3x, ScreenEffect::Grid, ScreenEffect::Dot,
    ScreenEffect::Simpletex, ScreenEffect::LcdGridV2, ScreenEffect::LcdGridV2Gba,
    ScreenEffect::ZfastLcd, ScreenEffect::Lcd1x, ScreenEffect::SimpletexGba, ScreenEffect::Agb001,
    ScreenEffect::Ags001, ScreenEffect::SharpBilinear, ScreenEffect::ZfastCrt, ScreenEffect::CrtPi,
    ScreenEffect::CrtGdvMiniUltra, ScreenEffect::CrtGeomDeluxe, ScreenEffect::Fakelottes,
    ScreenEffect::CrtAperture, ScreenEffect::DotMatrix, ScreenEffect::CrtEasymode,
    ScreenEffect::CrtHyllian, ScreenEffect::Sabr, ScreenEffect::SuperEagle, ScreenEffect::XbrLv2,
    ScreenEffect::DotMatrixColour, ScreenEffect::CrtRoyale,
];

/// A picture with an edge on every pixel, B,G,R,X.
fn busy((w, h): (u32, u32)) -> Vec<u8> {
    (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            [(x * 7) as u8, (y * 5) as u8, ((x ^ y) * 9) as u8, 0]
        })
        .collect()
}

fn shot(gpu: &mut Compositor, size: (u32, u32), items: &[Draw], straight: bool) -> Vec<u8> {
    gpu.upload_game_sized(&busy(size), size);
    match straight {
        true => gpu.begin_screen(WINDOW),
        false => gpu.begin_frame(),
    }
    gpu.draw_list(items);
    gpu.end_frame(WINDOW);
    assert_eq!(gpu.gl_error(), 0);
    gpu.read_window(WINDOW)
}

#[test]
fn every_shader_looks_the_same_without_the_canvas() {
    let _one = GL.lock().unwrap_or_else(PoisonError::into_inner);
    let surface = TestEgl::new_es();
    let mut gpu = Compositor::new(&surface).unwrap();
    gpu.fit(WINDOW);
    gpu.set_game_fit(Fit::Aspect(4.0 / 3.0));
    // A see-through sprite over the game: an overlay, a message.
    let half = gpu.create_texture(2, 2, &[255, 40, 0, 128].repeat(4));
    let items = [Draw::Game, Draw::Tex { x: 100.0, y: 60.0, w: 333.0, h: 77.0, tex: half, alpha: 0.6 }];
    for effect in EVERY {
        gpu.set_screen_effect(effect);
        for size in [(256, 224), (320, 240), (160, 144)] {
            gpu.set_lcd_effect(LcdEffect::Off);
            // The first pictures may still come from the shader's stand-in.
            shot(&mut gpu, size, &items, false);
            let canvas = shot(&mut gpu, size, &items, false);
            assert!(!gpu.drew_on_screen());
            let straight = shot(&mut gpu, size, &items, true);
            assert!(gpu.drew_on_screen());
            assert!(canvas.chunks(4).any(|p| p[0] > 60), "{effect:?} {size:?}: nothing drawn");
            // The driver flips the screen's rows, not the canvas's: a shader's
            // sums may round the other way, one step of 255 on a few values.
            // The two edge smoothers choose by a threshold, 4 steps at most.
            let most = match effect {
                ScreenEffect::None | ScreenEffect::SharpBilinear => 0,
                ScreenEffect::Sabr | ScreenEffect::XbrLv2 => 4,
                _ => 1,
            };
            let gaps: Vec<u8> = canvas.iter().zip(&straight).map(|(a, b)| a.abs_diff(*b)).filter(|d| *d > 0).collect();
            let worst = gaps.iter().copied().max().unwrap_or(0);
            assert!(worst <= most, "{effect:?} {size:?}: {worst} steps apart");
            assert!(gaps.len() * 100 < canvas.len(), "{effect:?} {size:?}: {} values differ", gaps.len());
        }
    }
}

#[test]
fn blue_light_and_another_screen_shape_keep_the_canvas() {
    let _one = GL.lock().unwrap_or_else(PoisonError::into_inner);
    let surface = TestEgl::new_es();
    let mut gpu = Compositor::new(&surface).unwrap();
    gpu.fit(WINDOW);
    gpu.set_blue_light(5);
    let warm = shot(&mut gpu, (256, 224), &[Draw::Game], true);
    assert!(!gpu.drew_on_screen());
    assert!(warm == shot(&mut gpu, (256, 224), &[Draw::Game], false));
    gpu.set_blue_light(0);
    // A 4:3 panel shows the 3:2 canvas between two bands.
    gpu.fit((640, 480));
    gpu.begin_screen((640, 480));
    assert!(!gpu.drew_on_screen());
}
