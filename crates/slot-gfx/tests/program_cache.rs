#![cfg(all(target_os = "linux", feature = "test-support"))]
//! Linked programs kept on disk, on a real OpenGL ES 3 context (Mesa): a
//! second start loads them and draws the same picture as compiling them.
use slot_gfx::{Compositor, Draw, ScreenEffect, TestEgl, SRC_H, SRC_W};

fn frame() -> Vec<u8> {
    let mut out = Vec::with_capacity((SRC_W * SRC_H * 4) as usize);
    for y in 0..SRC_H {
        for x in 0..SRC_W {
            out.extend_from_slice(&[(x * 7) as u8, (y * 5) as u8, ((x ^ y) * 3) as u8, 0]);
        }
    }
    out
}

fn shot(effect: ScreenEffect) -> Vec<u8> {
    let surface = TestEgl::new_es();
    let mut gpu = Compositor::new(&surface).unwrap();
    gpu.fit((960, 640));
    gpu.set_screen_effect(effect);
    gpu.upload_game(&frame());
    gpu.begin_frame();
    gpu.draw_list(&[Draw::Game]);
    gpu.read_frame()
}

#[test]
fn kept_programs_draw_like_compiled_ones() {
    let dir = std::env::temp_dir().join(format!("slot-program-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    slot_gfx::set_program_cache(dir.clone());
    let first = shot(ScreenEffect::SharpBilinear);
    // The binaries are written off the GL thread.
    let mut kept = 0;
    for _ in 0..100 {
        kept = std::fs::read_dir(&dir).map(|d| d.filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "bin")).count()).unwrap_or(0);
        if kept > 0 { std::thread::sleep(std::time::Duration::from_millis(200)); break; }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(kept > 0, "programs kept on disk");
    let second = shot(ScreenEffect::SharpBilinear);
    assert_eq!(first, second, "a kept program draws the same picture");
    // A damaged file is dropped and the program compiled again.
    for entry in std::fs::read_dir(&dir).unwrap().filter_map(Result::ok) {
        if entry.path().extension().is_some_and(|x| x == "bin") {
            std::fs::write(entry.path(), b"SLPB-damaged-binary-file").unwrap();
        }
    }
    assert_eq!(shot(ScreenEffect::SharpBilinear), first, "a damaged file falls back to compiling");
    let _ = std::fs::remove_dir_all(&dir);
}
