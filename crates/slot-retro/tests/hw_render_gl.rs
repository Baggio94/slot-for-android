//! The libretro hardware-render framebuffer on a real OpenGL ES 3 context
//! (Mesa EGL, run by Checks with the slot-gfx EGL tests).
use gl::types::GLuint;
use slot_gfx::Surface;
use slot_retro::hw_render::*;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};

/// The core's framebuffer is one for the whole app: one test at a time.
static ONE_CORE: Mutex<()> = Mutex::new(());
static RESETS: AtomicU32 = AtomicU32::new(0);
static DESTROYS: AtomicU32 = AtomicU32::new(0);
unsafe extern "C" fn reset() {
    RESETS.fetch_add(1, Ordering::SeqCst);
}
unsafe extern "C" fn destroy() {
    DESTROYS.fetch_add(1, Ordering::SeqCst);
}

fn callback() -> HwRenderCallback {
    HwRenderCallback {
        context_type: CONTEXT_OPENGLES3,
        context_reset: Some(reset),
        get_current_framebuffer: None,
        get_proc_address: None,
        depth: true,
        stencil: false,
        bottom_left_origin: true,
        version_major: 3,
        version_minor: 0,
        cache_context: false,
        context_destroy: Some(destroy),
        debug_context: false,
    }
}

#[test]
fn a_frame_drawn_in_the_framebuffer_comes_back_the_same_frame_and_upright() {
    let _one = ONE_CORE.lock().unwrap_or_else(PoisonError::into_inner);
    let egl = slot_gfx::TestEgl::new_es();
    gl::load_with(|name| egl.proc_address(name));
    let mut hw = HwRender::new(callback());
    assert!(hw.start(4, 2));
    assert_eq!(RESETS.load(Ordering::SeqCst), 1);
    assert_ne!(unsafe { current_framebuffer() }, 0);
    // The core draws: top row red, bottom row blue (GL's rows go up).
    let draw = |top: [f32; 3], bottom: [f32; 3]| unsafe {
        gl::BindFramebuffer(gl::FRAMEBUFFER, current_framebuffer() as GLuint);
        gl::Enable(gl::SCISSOR_TEST);
        gl::Scissor(0, 1, 4, 1);
        gl::ClearColor(top[0], top[1], top[2], 1.0);
        gl::Clear(gl::COLOR_BUFFER_BIT);
        gl::Scissor(0, 0, 4, 1);
        gl::ClearColor(bottom[0], bottom[1], bottom[2], 1.0);
        gl::Clear(gl::COLOR_BUFFER_BIT);
        gl::Disable(gl::SCISSOR_TEST);
    };
    let mut out = Vec::new();
    hw.before_run();
    draw([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    assert_eq!(hw.read_frame(4, 2, &mut out), Some((4, 2)), "back the frame it is drawn");
    assert!(hw.same_frame());
    // Red on top, as B, G, R, X bytes.
    assert_eq!(&out[0..4], &[0, 0, 255, 0]);
    assert_eq!(&out[16..20], &[255, 0, 0, 0]);
    hw.before_run();
    draw([0.0, 1.0, 0.0], [0.0, 1.0, 0.0]);
    assert_eq!(hw.read_frame(4, 2, &mut out), Some((4, 2)));
    assert_eq!(&out[0..4], &[0, 255, 0, 0], "the second frame's own picture");
    restore_frontend_state();
    let mut bound = 0;
    unsafe { gl::GetIntegerv(gl::FRAMEBUFFER_BINDING, &mut bound) };
    assert_eq!(bound, 0);
    hw.stop();
    assert_eq!(DESTROYS.load(Ordering::SeqCst), 1);
    assert_eq!(unsafe { current_framebuffer() }, 0);
}

/// A 4x4 picture, its lines (from the top) in these colours, at half alpha.
fn lines(colours: [[f32; 3]; 4]) {
    unsafe {
        gl::BindFramebuffer(gl::FRAMEBUFFER, current_framebuffer() as GLuint);
        gl::Enable(gl::SCISSOR_TEST);
        for (line, [r, g, b]) in colours.into_iter().enumerate() {
            gl::Scissor(0, 3 - line as i32, 4, 1);
            gl::ClearColor(r, g, b, 0.5);
            gl::Clear(gl::COLOR_BUFFER_BIT);
        }
        gl::Disable(gl::SCISSOR_TEST);
        gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
    }
}

const RED: [f32; 3] = [1.0, 0.0, 0.0];
const GREEN: [f32; 3] = [0.0, 1.0, 0.0];
const BLUE: [f32; 3] = [0.0, 0.0, 1.0];
const BLACK: [f32; 3] = [0.0; 3];

#[test]
fn a_picture_left_on_the_gpu_is_shown_upright_without_its_bands_and_opaque() {
    let _one = ONE_CORE.lock().unwrap_or_else(PoisonError::into_inner);
    let egl = slot_gfx::TestEgl::new_es();
    gl::load_with(|name| egl.proc_address(name));
    let mut hw = HwRender::new(HwRenderCallback { context_reset: None, context_destroy: None, ..callback() });
    assert!(hw.start(4, 4));
    let mut gpu = slot_gfx::Compositor::new(&egl).unwrap();
    // Twice, the second time at another size: its texture is a new one.
    for (cut, shown) in [([0, 1, 0, 1], vec![RED, GREEN]), ([1, 0, 1, 1], vec![BLACK, RED, GREEN])] {
        hw.before_run();
        lines([BLACK, RED, GREEN, BLACK]);
        restore_frontend_state();
        let picture = hw.drawn(4, 4, cut).unwrap();
        gpu.take_game_from(picture.fbo, picture.frame, picture.cut, picture.bottom_up);
        let (width, pixels) = gpu.game_pixels();
        assert_eq!(width, 4 - cut[0] - cut[2]);
        let seen: Vec<Vec<u8>> = pixels.chunks_exact(width as usize * 4).map(|row| row[0..3].to_vec()).collect();
        let want: Vec<Vec<u8>> = shown.iter().map(|c| c.iter().map(|v| (v * 255.0) as u8).collect()).collect();
        assert_eq!(seen, want, "top line first, bands {cut:?} gone");
    }
    drop(gpu);
    hw.stop();
}

#[test]
fn a_picture_made_wider_in_play_has_room_in_the_same_framebuffer() {
    let _one = ONE_CORE.lock().unwrap_or_else(PoisonError::into_inner);
    let egl = slot_gfx::TestEgl::new_es();
    gl::load_with(|name| egl.proc_address(name));
    let resets = RESETS.load(Ordering::SeqCst);
    let mut hw = HwRender::new(callback());
    assert!(hw.start(4, 4));
    let before = unsafe { current_framebuffer() };
    hw.glance((4, 4));
    assert!(hw.grow(6, 4));
    assert_eq!((hw.size(), unsafe { current_framebuffer() }), ((6, 4), before), "the name the core knows");
    assert!(hw.grow(4, 2), "back to a smaller one: the room stays");
    assert_eq!(hw.size(), (6, 4));
    assert_eq!(RESETS.load(Ordering::SeqCst), resets + 1, "the core's own objects are left alone");
    unsafe {
        gl::BindFramebuffer(gl::FRAMEBUFFER, before as GLuint);
        gl::ClearColor(0.0, 1.0, 0.0, 1.0);
        gl::Clear(gl::COLOR_BUFFER_BIT);
        gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
    }
    let mut out = Vec::new();
    assert_eq!(hw.glanced(&mut out), None, "the old picture went with the old size");
    assert_eq!(hw.read_now((6, 4), &mut out), Some((6, 4)));
    assert_eq!(&out[5 * 4..5 * 4 + 3], &[0, 255, 0], "its last column too");
    hw.stop();
}

#[test]
fn a_glance_at_the_picture_waits_for_nothing_and_a_pause_reads_the_last_one() {
    let _one = ONE_CORE.lock().unwrap_or_else(PoisonError::into_inner);
    let egl = slot_gfx::TestEgl::new_es();
    gl::load_with(|name| egl.proc_address(name));
    let mut hw = HwRender::new(HwRenderCallback { context_reset: None, context_destroy: None, ..callback() });
    assert!(hw.start(4, 4));
    let mut out = Vec::new();
    assert_eq!(hw.glanced(&mut out), None, "nothing asked");
    lines([RED, GREEN, GREEN, GREEN]);
    hw.glance((4, 4));
    unsafe { gl::Finish() };
    lines([BLUE; 4]);
    assert_eq!(hw.glanced(&mut out), Some((4, 4)));
    assert_eq!(&out[0..3], &[0, 0, 255], "the picture it was asked of, its top line first");
    assert_eq!(hw.glanced(&mut out), None, "told once");
    assert_eq!(hw.read_now((4, 4), &mut out), Some((4, 4)));
    assert_eq!(&out[0..3], &[255, 0, 0], "the last one");
    // Its pixels asked every frame again (Frame Blending turned on).
    hw.glance((4, 4));
    hw.before_run();
    lines([GREEN; 4]);
    assert_eq!(hw.read_frame(4, 4, &mut out), Some((4, 4)));
    assert_eq!(&out[0..3], &[0, 255, 0]);
    hw.stop();
}

#[test]
fn a_core_that_keeps_its_vertices_in_memory_still_draws_after_slots_menu() {
    let _one = ONE_CORE.lock().unwrap_or_else(PoisonError::into_inner);
    let egl = slot_gfx::TestEgl::new_es();
    gl::load_with(|name| egl.proc_address(name));
    let mut hw = HwRender::new(HwRenderCallback { context_reset: None, context_destroy: None, ..callback() });
    assert!(hw.start(4, 4));
    let program = unsafe {
        let shader = |kind, text: &str| {
            let id = gl::CreateShader(kind);
            gl::ShaderSource(id, 1, &text.as_ptr().cast(), &(text.len() as i32));
            gl::CompileShader(id);
            id
        };
        let program = gl::CreateProgram();
        gl::AttachShader(program, shader(gl::VERTEX_SHADER,
            "#version 300 es\nlayout(location = 5) in vec4 at;\nvoid main() { gl_Position = at; }"));
        gl::AttachShader(program, shader(gl::FRAGMENT_SHADER,
            "#version 300 es\nprecision mediump float;\nout vec4 c;\nvoid main() { c = vec4(1.0, 0.0, 0.0, 1.0); }"));
        gl::LinkProgram(program);
        program
    };
    // Mupen64Plus-Next's GLideN64 on a Mali GPU: no buffer of its own.
    let corners: [f32; 16] = [-1., -1., 0., 1., 1., -1., 0., 1., -1., 1., 0., 1., 1., 1., 0., 1.];
    let mut out = Vec::new();
    for frame in 0..3 {
        // slot.'s menu, drawn from its own buffer, which stays bound.
        let mut buffer = 0;
        unsafe {
            gl::GenBuffers(1, &mut buffer);
            gl::BindBuffer(gl::ARRAY_BUFFER, buffer);
            gl::BufferData(gl::ARRAY_BUFFER, 8, std::ptr::null(), gl::STATIC_DRAW);
            gl::EnableVertexAttribArray(0);
            gl::VertexAttribPointer(0, 2, gl::FLOAT, gl::FALSE, 0, std::ptr::null());
        }
        hw.before_run();
        unsafe {
            gl::BindFramebuffer(gl::FRAMEBUFFER, current_framebuffer() as GLuint);
            gl::Viewport(0, 0, 4, 4);
            gl::ClearColor(0.0, 0.0, 0.0, 1.0);
            gl::Clear(gl::COLOR_BUFFER_BIT);
            gl::UseProgram(program);
            gl::EnableVertexAttribArray(5);
            gl::VertexAttribPointer(5, 4, gl::FLOAT, gl::FALSE, 0, corners.as_ptr().cast());
            gl::DrawArrays(gl::TRIANGLE_STRIP, 0, 4);
        }
        assert_eq!(hw.read_frame(4, 4, &mut out), Some((4, 4)));
        assert_eq!(&out[0..4], &[0, 0, 255, 0], "frame {frame}: red, not black");
        restore_frontend_state();
    }
    hw.stop();
}

static CORES_TEXTURE: AtomicU32 = AtomicU32::new(0);
/// As the N64 cores: what they had goes, by its old name, then comes again.
unsafe extern "C" fn make_again() {
    let mut texture = CORES_TEXTURE.load(Ordering::SeqCst);
    gl::DeleteTextures(1, &texture);
    gl::GenTextures(1, &mut texture);
    gl::BindTexture(gl::TEXTURE_2D, texture);
    CORES_TEXTURE.store(texture, Ordering::SeqCst);
}

#[test]
fn an_n64_game_shows_again_after_android_took_its_graphics_away() {
    let _one = ONE_CORE.lock().unwrap_or_else(PoisonError::into_inner);
    let egl = slot_gfx::TestEgl::new_es();
    gl::load_with(|name| egl.proc_address(name));
    let mut hw = HwRender::new(HwRenderCallback {
        context_reset: Some(make_again), context_destroy: None, ..callback()
    });
    // A name from before the framebuffer's comes to the core.
    let mut before = 0;
    unsafe { gl::GenTextures(1, &mut before) };
    CORES_TEXTURE.store(before, Ordering::SeqCst);
    assert!(hw.start(4, 4));
    let framebuffer = unsafe { current_framebuffer() };
    let mut out = Vec::new();
    lines([RED; 4]);
    hw.glance((4, 4));
    // Another context, empty: nothing of the first one is there.
    drop(egl);
    let egl = slot_gfx::TestEgl::new_es();
    gl::load_with(|name| egl.proc_address(name));
    assert!(hw.context_lost());
    assert_eq!(unsafe { gl::GetError() }, gl::NO_ERROR, "slot.'s recovery looks at the next error");
    assert_eq!(unsafe { current_framebuffer() }, framebuffer, "the core may have kept it");
    assert_eq!(hw.glanced(&mut out), None, "asked of the lost one");
    let core = CORES_TEXTURE.load(Ordering::SeqCst);
    // slot.'s own objects come after, beside the core's.
    let mut gpu = slot_gfx::Compositor::new(&egl).unwrap();
    assert_ne!(unsafe { gl::IsTexture(core) }, 0);
    for colour in [GREEN, BLUE] {
        hw.before_run();
        lines([colour; 4]);
        assert_eq!(hw.read_frame(4, 4, &mut out), Some((4, 4)));
        assert_eq!(out[0..3], [colour[2], colour[1], colour[0]].map(|v| (v * 255.0) as u8));
        restore_frontend_state();
        let picture = hw.drawn(4, 4, [0; 4]).unwrap();
        gpu.take_game_from(picture.fbo, picture.frame, picture.cut, picture.bottom_up);
        assert_eq!(gpu.game_pixels().1[0..3], colour.map(|v| (v * 255.0) as u8));
    }
    drop(gpu);
    hw.stop();
}
