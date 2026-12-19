//! The libretro hardware-render framebuffer on a real OpenGL ES 3 context
//! (Mesa EGL, run by Checks with the slot-gfx EGL tests).
use gl::types::GLuint;
use slot_gfx::Surface;
use slot_retro::hw_render::*;
use std::sync::atomic::{AtomicU32, Ordering};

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
