#![cfg(all(target_os = "linux", feature = "test-support"))]
use slot_gfx::{Compositor, Draw, ScreenEffect, TestEgl, SRC_H, SRC_W};

#[test]
fn real_context_loss_preserves_texture_ids_pixels_and_settings_and_allows_retry() {
    let surface = TestEgl::new();
    let mut gpu = Compositor::new(&surface).unwrap();
    gpu.enable_context_recovery();
    let first = gpu.create_texture(2, 2, &[255; 16]);
    let second = gpu.create_texture_nearest(2, 2, &[127; 16]);
    gpu.update_texture(first, 1, 1, &[255, 0, 0, 255]);
    assert_eq!(gpu.recovery_bytes(), 20);
    let large = gpu.create_texture(256, 256, &[23, 67, 123, 255].repeat(256 * 256));
    let raw_fingerprint = gpu.recovery_fingerprint().unwrap();
    gpu.pack_static_recovery(large);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while gpu.recovery_bytes() >= 256 * 256 * 4 && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let packed_bytes = gpu.recovery_bytes();
    assert!(packed_bytes < 256 * 256);
    assert_eq!(gpu.recovery_fingerprint().unwrap(), raw_fingerprint);
    gpu.fit((960, 640));
    gpu.set_screen_power(0.8);
    gpu.set_screen_effect(ScreenEffect::Lcd3x);
    gpu.set_blue_light(2);
    gpu.set_picture([0.1, 0.1, 0.8, 0.8]);
    gpu.set_game_source_rect([0.1, 0.1, 0.8, 0.8]);
    gpu.set_paper(1, &[128, 128, 128, 255]);
    let frame = [50, 90, 150, 255].repeat((SRC_W * SRC_H) as usize);
    let items = [
        Draw::Game,
        Draw::Tex {
            x: 0.,
            y: 0.,
            w: 100.,
            h: 100.,
            tex: first,
            alpha: 1.,
        },
        Draw::Turned {
            x: 150.,
            y: 20.,
            w: 100.,
            h: 100.,
            tex: second,
            alpha: 0.8,
            turn: 0.2,
        },
        Draw::Shot { tex: second },
        Draw::Tex { x: 300., y: 50., w: 100., h: 100., tex: large, alpha: 1. },
    ];
    let render = |g: &mut Compositor| {
        g.upload_game(&frame);
        g.begin_frame();
        g.draw_list(&items);
        g.read_frame()
    };
    let before = render(&mut gpu);
    assert!(before.iter().any(|v| *v != 0));
    let retained = gpu.recovery_fingerprint().unwrap();
    drop(surface); // GPU object intentionally survives real context destruction.
    let replacement = TestEgl::new();
    // Force a detectable failed upload transaction, then retry from intact CPU data.
    unsafe { gl::Enable(0xffff_ffff) };
    assert!(gpu.restore_after_context_loss(&replacement).is_err());
    assert!(!gpu.graphics_ready());
    assert_eq!(gpu.recovery_bytes(), packed_bytes + 4);
    assert_eq!(gpu.recovery_fingerprint().unwrap(), retained);
    gpu.restore_after_context_loss(&replacement).unwrap();
    assert!(gpu.graphics_ready());
    assert_eq!(gpu.recovery_fingerprint().unwrap(), retained);
    assert_eq!(before, render(&mut gpu));
    drop(replacement);
    let third = TestEgl::new();
    gpu.restore_after_context_loss(&third).unwrap();
    assert_eq!(before, render(&mut gpu));
    assert_eq!(unsafe { gl::GetError() }, gl::NO_ERROR);
    drop(gpu); // Normal destruction while its owning context is current.
}

/// Made on another thread and sent to the GPU only when first drawn, a
/// picture looks as one uploaded at once does, before and after a lost
/// context.
#[test]
fn a_picture_kept_for_its_first_draw_looks_the_same() {
    use slot_gfx::TextureBatch;
    let surface = TestEgl::new();
    let (red, blue) = ([200, 20, 20, 255].repeat(16), [20, 20, 200, 255].repeat(16));
    let draw = |gpu: &mut Compositor, a, b| {
        gpu.begin_frame();
        gpu.draw_list(&[Draw::Tex { x: 0., y: 0., w: 100., h: 100., tex: a, alpha: 1. },
            Draw::Turned { x: 200., y: 50., w: 80., h: 80., tex: b, alpha: 0.7, turn: 0.3 }]);
        gpu.read_frame()
    };
    let mut at_once = Compositor::new(&surface).unwrap();
    at_once.enable_context_recovery();
    let (a, b) = (at_once.create_texture(4, 4, &red), at_once.create_texture(4, 4, &blue));
    let expected = draw(&mut at_once, a, b);
    drop(at_once);

    let [mut words, mut icons] = TextureBatch::split([3, 2]);
    let worker = std::thread::spawn(move || { let tex = icons.create_texture(4, 4, &[9; 64]); (icons, tex) });
    let a = words.create_texture(4, 4, &red);
    let mut gpu = Compositor::new(&surface).unwrap();
    gpu.enable_context_recovery();
    gpu.keep_room(5);
    gpu.defer_uploads(true);
    let later = gpu.create_texture(4, 4, &[7; 64]);
    let given = gpu.create_texture_owned(4, 4, red.clone());
    gpu.defer_uploads(false);
    let (icons, b) = worker.join().unwrap();
    assert!(a != b && b != later);
    gpu.place(words);
    gpu.place(icons);
    // Changed while it still waits: the change is what is drawn.
    gpu.update_texture(b, 4, 4, &blue);
    assert_eq!(expected, draw(&mut gpu, a, b));
    assert_eq!(expected, draw(&mut gpu, given, b), "given over, not copied: the same picture");
    // Given over to a texture that waits, and to one drawn already.
    gpu.update_texture_owned(later, 4, 4, blue.clone());
    assert_eq!(expected, draw(&mut gpu, a, later));
    gpu.update_texture_owned(later, 4, 4, red.clone());
    gpu.update_texture_owned(later, 4, 4, blue.clone());
    assert_eq!(expected, draw(&mut gpu, a, later));
    gpu.upload_waiting(usize::MAX);
    assert_eq!(expected, draw(&mut gpu, a, b));
    // A batch that comes once its empty places were drawn still shows.
    let [mut late] = TextureBatch::split([1]);
    late.create_texture(4, 4, &red);
    let mut after = Compositor::new(&surface).unwrap();
    after.enable_context_recovery();
    after.keep_room(1);
    let other = after.create_texture(4, 4, &blue);
    let [mut same] = TextureBatch::split([1]);
    let first = same.create_texture(4, 4, &red);
    draw(&mut after, first, other);
    after.place(late);
    assert_eq!(expected, draw(&mut after, first, other));
    drop(after);
    drop(surface);
    let replacement = TestEgl::new();
    gpu.restore_after_context_loss(&replacement).unwrap();
    assert_eq!(expected, draw(&mut gpu, a, b));
}
