#![cfg(all(target_os = "linux", feature = "test-support"))]
//! Vignette and Curvature over every home console shader (Mesa).
use slot_gfx::{canvas_size, Compositor, Draw, Fit, ScreenEffect, TestEgl};

/// A frame of plain light grey, B,G,R,X.
fn frame((w, h): (u32, u32)) -> Vec<u8> {
    vec![[200u8, 200, 200, 0]; (w * h) as usize].concat()
}

const HOME: [ScreenEffect; 14] = [ScreenEffect::None, ScreenEffect::SharpBilinear, ScreenEffect::ZfastCrt,
    ScreenEffect::CrtPi, ScreenEffect::CrtGdvMiniUltra, ScreenEffect::CrtGeomDeluxe, ScreenEffect::Fakelottes,
    ScreenEffect::CrtAperture, ScreenEffect::CrtEasymode, ScreenEffect::CrtHyllian, ScreenEffect::Sabr,
    ScreenEffect::SuperEagle, ScreenEffect::XbrLv2, ScreenEffect::CrtRoyale];

#[test]
fn vignette_and_curvature_darken_and_bend_every_home_shader() {
    let surface = TestEgl::new();
    let mut gpu = Compositor::new(&surface).unwrap();
    gpu.fit((960, 640));
    gpu.set_game_fit(Fit::Aspect(4.0 / 3.0));
    let size = (256, 224);
    let (w, h) = canvas_size((960, 640));
    let (w, h) = (w as usize, h as usize);
    let shots = std::env::var("CRT_SHOTS").ok();
    for effect in HOME {
        gpu.set_screen_effect(effect);
        let mut shot = |gpu: &mut Compositor, vignette: f32, curve: f32| {
            gpu.set_crt(vignette, curve);
            for _ in 0..2 {
                gpu.upload_game_sized(&frame(size), size);
                gpu.begin_frame();
                gpu.draw_list(&[Draw::Game]);
            }
            assert_eq!(gpu.gl_error(), 0, "{effect:?}: no GL error");
            let frame = gpu.read_frame();
            if let Some(dir) = &shots {
                std::fs::write(format!("{dir}/{effect:?}-{vignette}-{curve}-{w}x{h}.rgba"), &frame).unwrap();
            }
            frame
        };
        // The 4:3 picture on 3:2: from x = w/2 - 2h/3 to w/2 + 2h/3.
        let (x0, x1) = (w / 2 - 2 * h / 3, w / 2 + 2 * h / 3);
        let luma = |s: &[u8], x: usize, y: usize| {
            let o = (y * w + x) * 4;
            s[o] as u32 + s[o + 1] as u32 + s[o + 2] as u32
        };
        let rows = |s: &[u8], x: usize| (h / 2 - 4..h / 2 + 4).map(|y| luma(s, x, y)).sum::<u32>();
        let plain = shot(&mut gpu, 0.0, 0.0);
        let dark = shot(&mut gpu, -1.0, 0.0);
        let border = shot(&mut gpu, 1.0, 0.0);
        let bent = shot(&mut gpu, 0.0, -1.0);
        let sphere = shot(&mut gpu, 0.0, 0.5);
        // Vignette (GDV, below 0): the picture's edge darker, its centre as
        // it was.
        assert!(rows(&dark, x0 + 2) * 2 < rows(&plain, x0 + 2), "{effect:?}: vignette edge");
        assert!(rows(&dark, w / 2) * 10 >= rows(&plain, w / 2) * 9, "{effect:?}: vignette centre");
        // crt-royale's border (above 0): a dark rim, the picture inside it
        // untouched.
        assert!(rows(&border, x0 + 2) * 2 < rows(&plain, x0 + 2), "{effect:?}: border edge");
        assert_eq!(rows(&border, x0 + 60), rows(&plain, x0 + 60), "{effect:?}: inside the border");
        assert_eq!(rows(&border, w / 2), rows(&plain, w / 2), "{effect:?}: border centre");
        // Curvature: the picture's corner falls outside the tube (black).
        let corner = luma(&bent, x0 + 1, 1);
        assert!(corner < 10, "{effect:?}: curved corner {corner}");
        // crt-royale's sphere (above 0) curves it too.
        let corner = luma(&sphere, x0 + 1, 1);
        assert!(corner < 10, "{effect:?}: sphere corner {corner}");
        // Geom Deluxe rounds its own corners.
        assert!(effect == ScreenEffect::CrtGeomDeluxe || luma(&plain, x0 + 1, 1) > 100, "{effect:?}: flat corner");
        // Outside the picture: black either way.
        assert!(x0 < 3 || luma(&bent, x0 - 2, h / 2) < 10);
        let _ = x1;
    }
}

/// A Nintendo 64 game at 2x to 4x: as many scanlines as the screen shows all
/// alike, not one per row of the picture (the Retroid Pocket Nova showed
/// bands fifteen pixels wide), nor 237 of 4.05 pixels once Crop Black Bars
/// cut it (one in twenty was thicker, 3.5.0-carts4).
#[test]
fn a_nintendo_64_games_scanlines_are_even_black_bars_cut_or_not() {
    let surface = TestEgl::new();
    for panel in [(1280, 960), (960, 640)] {
        let mut gpu = Compositor::new(&surface).unwrap();
        gpu.fit(panel);
        gpu.set_game_any_lines(true);
        let (w, h) = canvas_size(panel);
        let (w, h) = (w as usize, h as usize);
        for lines in [240u32, 237, 224] {
            // The pixels of a scanline, whole: 960/4, 640/3.
            let each = (h as f32 / lines as f32).round() as usize;
            gpu.set_game_fit(Fit::Aspect(320.0 / lines as f32));
            for effect in HOME.into_iter().filter(|effect| effect.scanlines()) {
                gpu.set_screen_effect(effect);
                for times in 2..=4 {
                    let size = (320 * times, lines * times);
                    let grey = [150u8, 150, 150, 0].repeat((size.0 * size.1) as usize);
                    for _ in 0..2 {
                        gpu.upload_game_sized(&grey, size);
                        gpu.begin_frame();
                        gpu.draw_list(&[Draw::Game]);
                    }
                    assert_eq!(gpu.gl_error(), 0, "{effect:?}: no GL error");
                    let shot = gpu.read_frame();
                    // Each scanline's light, in the middle of the picture.
                    let row = |y: usize| (w * 2 / 5..w * 3 / 5).map(|x| {
                        let o = (y * w + x) * 4;
                        shot[o] as f64 + shot[o + 1] as f64 + shot[o + 2] as f64
                    }).sum::<f64>();
                    let light: Vec<f64> = (h / 4 / each..h * 3 / 4 / each)
                        .map(|line| (0..each).map(|y| row(line * each + y)).sum()).collect();
                    let mean = light.iter().sum::<f64>() / light.len() as f64;
                    let off = light.iter().map(|one| (one / mean - 1.0).abs()).fold(0.0, f64::max);
                    assert!(off < 0.05, "{effect:?}, {lines} lines at {times}x on {panel:?}: {off}");
                }
            }
        }
    }
}

/// CRT Geom Deluxe's halo is as high at 4x as at 1x: a bright line (letters)
/// left copies of itself five lines above and below (3.5.0-carts4).
#[test]
fn a_bright_line_has_no_copies_above_and_below_in_high_resolution() {
    let surface = TestEgl::new();
    let panel = (1280, 960);
    let mut gpu = Compositor::new(&surface).unwrap();
    gpu.fit(panel);
    gpu.set_game_fit(Fit::Aspect(4.0 / 3.0));
    gpu.set_game_any_lines(true);
    let (w, h) = canvas_size(panel);
    let (w, h) = (w as usize, h as usize);
    for effect in HOME.into_iter().filter(|effect| effect.scanlines()) {
        gpu.set_screen_effect(effect);
        // How bright the picture is four to seven lines from a white one.
        let mut near = |times: u32| {
            let size = (320 * times, 240 * times);
            let game: Vec<u8> = (0..size.1).flat_map(|y| {
                let v = if y / times == 120 { 255 } else { 40 };
                [v, v, v, 0].repeat(size.0 as usize)
            }).collect();
            for _ in 0..2 {
                gpu.upload_game_sized(&game, size);
                gpu.begin_frame();
                gpu.draw_list(&[Draw::Game]);
            }
            let shot = gpu.read_frame();
            // Their light over two lines, against the background's.
            let row = |y: usize| shot[(y * w + w / 2) * 4 + 1] as f64;
            let line = h as f64 / 240.0;
            let light = |from: f64, lines: f64| {
                let rows = (from * line) as usize..((from + lines) * line) as usize;
                rows.clone().map(row).sum::<f64>() / rows.len() as f64
            };
            let near = [113.0, 114.0, 115.0, 124.0, 125.0, 126.0].map(|at| light(at, 2.0));
            near.into_iter().fold(0.0, f64::max) - light(60.0, 40.0)
        };
        let (plain, high) = (near(1), near(4));
        assert!(high <= plain + 3.0, "{effect:?}: {high:.1} beside the line at 4x, {plain:.1} at 1x");
    }
}
