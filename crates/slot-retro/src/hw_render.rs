//! libretro hardware rendering (SET_HW_RENDER) on slot.'s own GL ES
//! context: the N64's GLideN64 draws its picture with OpenGL ES 3 instead of
//! handing over pixels.
//!
//! The core runs on the GL thread (GameSession on the renderer's thread), so
//! it shares slot.'s context. It draws into a framebuffer of slot.'s, whose
//! picture is copied back to the host's frame through a pixel buffer, the
//! same frame (3.6.0: one frame less lag, what Run-Ahead 1 would win). A
//! handheld whose frames then run too long waits no more on the GPU: each
//! frame asks for its copy and takes the one before, one frame late, as
//! before. Everything after that (the shaders, overlays, save state
//! pictures) sees an ordinary frame, as from any other core.

use std::ffi::{c_char, c_uint, c_void};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gl::types::{GLint, GLsizei, GLuint};

/// libretro's retro_hw_context_type values slot. can give.
pub const CONTEXT_OPENGLES2: c_uint = 2;
pub const CONTEXT_OPENGLES3: c_uint = 4;
pub const CONTEXT_OPENGLES_VERSION: c_uint = 5;

/// retro_hw_render_callback, field for field.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HwRenderCallback {
    pub context_type: c_uint,
    pub context_reset: Option<unsafe extern "C" fn()>,
    pub get_current_framebuffer: Option<unsafe extern "C" fn() -> usize>,
    pub get_proc_address: Option<unsafe extern "C" fn(*const c_char) -> *const c_void>,
    pub depth: bool,
    pub stencil: bool,
    pub bottom_left_origin: bool,
    pub version_major: c_uint,
    pub version_minor: c_uint,
    pub cache_context: bool,
    pub context_destroy: Option<unsafe extern "C" fn()>,
    pub debug_context: bool,
}

/// What video_refresh is given for a frame drawn in the framebuffer.
pub const FRAME_BUFFER_VALID: usize = usize::MAX;

/// Whether slot. can give the core the context it asks for: OpenGL ES 2 or
/// 3, the context Android gives slot. (no desktop GL, no Vulkan).
pub fn accepts(cb: &HwRenderCallback) -> bool {
    match cb.context_type {
        CONTEXT_OPENGLES2 | CONTEXT_OPENGLES3 => true,
        CONTEXT_OPENGLES_VERSION => cb.version_major <= 3,
        _ => false,
    }
}

/// The framebuffer the core draws into, for get_current_framebuffer: one
/// core draws at a time, on the GL thread.
static CURRENT_FBO: AtomicU32 = AtomicU32::new(0);

/// # Safety
/// Called by the core, on the GL thread; it only reads a number.
pub unsafe extern "C" fn current_framebuffer() -> usize {
    CURRENT_FBO.load(Ordering::Relaxed) as usize
}

type GetProc = unsafe extern "C" fn(*const c_char) -> *const c_void;

/// eglGetProcAddress, else the symbol from the GL ES library itself.
///
/// # Safety
/// `name` must be a NUL-terminated C string.
pub unsafe extern "C" fn proc_address(name: *const c_char) -> *const c_void {
    static LIBS: OnceLock<Vec<libloading::Library>> = OnceLock::new();
    let libs = LIBS.get_or_init(|| {
        [
            "libEGL.so",
            "libEGL.so.1",
            "libGLESv3.so",
            "libGLESv2.so",
            "libGLESv2.so.2",
        ]
        .iter()
        .filter_map(|n| libloading::Library::new(n).ok())
        .collect()
    });
    if name.is_null() {
        return std::ptr::null();
    }
    for lib in libs {
        if let Ok(get) = lib.get::<GetProc>(b"eglGetProcAddress\0") {
            let p = get(name);
            if !p.is_null() {
                return p;
            }
        }
    }
    let bytes = std::ffi::CStr::from_ptr(name).to_bytes_with_nul();
    for lib in libs {
        if let Ok(sym) = lib.get::<*const c_void>(bytes) {
            if !sym.is_null() {
                return *sym;
            }
        }
    }
    std::ptr::null()
}

/// The core's last picture, still on the GPU: slot. copies it to its own
/// texture there, as RetroArch draws it, and nobody waits for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpuPicture {
    pub fbo: GLuint,
    /// The whole picture, from the framebuffer's corner.
    pub frame: (u32, u32),
    /// What Crop Black Bars takes off it: left, top, right, bottom.
    pub cut: [u32; 4],
    /// GL's rows go up from the picture's bottom.
    pub bottom_up: bool,
}

/// A core's GL picture: its framebuffer and the copies back.
pub struct HwRender {
    pub cb: HwRenderCallback,
    fbo: GLuint,
    color: GLuint,
    depth: GLuint,
    size: (u32, u32),
    pbo: [GLuint; 2],
    /// The pixel buffer the GPU fills this frame, and the size it holds
    /// in each buffer (0: none asked yet).
    next: usize,
    asked: [(u32, u32); 2],
    /// The context was given to the core (context_reset called).
    live: bool,
    /// The picture is read back the frame it is drawn (false: one late).
    same_frame: bool,
    /// When this frame's retro_run started, and how many recent frames ran
    /// too long while waiting on the GPU (falls by one on a frame in time).
    run_started: Option<Instant>,
    too_long: u32,
    /// A copy asked now and then to look at the picture's edges (the first
    /// pixel buffer), read once the GPU says it is there: its GLsync, kept
    /// as a number (the core's host moves between threads), and its size.
    glance: Option<(usize, (u32, u32))>,
}

/// A frame's run and copy past this leaves too little of a 60 Hz frame for
/// the rest (slot.'s drawing, audio).
const FRAME_TOO_LONG: Duration = Duration::from_millis(14);
/// A wait on the GPU this short isn't what makes the frame long.
const WAIT_THAT_COUNTS: Duration = Duration::from_millis(1);
/// About half a second of long frames, more than the odd hiccup.
const TOO_LONG_FRAMES: u32 = 30;

/// Whether the frame's copy stops waiting on the GPU: after enough frames
/// that ran too long, each with a wait that counted. `too_long` goes up
/// on such a frame and down on one in time.
fn give_up_same_frame(too_long: &mut u32, frame: Duration, wait: Duration) -> bool {
    if frame > FRAME_TOO_LONG && wait > WAIT_THAT_COUNTS {
        *too_long += 1;
    } else {
        *too_long = too_long.saturating_sub(1);
    }
    *too_long >= TOO_LONG_FRAMES
}

impl HwRender {
    pub fn new(cb: HwRenderCallback) -> Self {
        HwRender {
            cb,
            fbo: 0,
            color: 0,
            depth: 0,
            size: (0, 0),
            pbo: [0; 2],
            next: 0,
            asked: [(0, 0); 2],
            live: false,
            same_frame: true,
            run_started: None,
            too_long: 0,
            glance: None,
        }
    }

    pub fn live(&self) -> bool {
        self.live
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The framebuffer at the core's largest picture, then context_reset:
    /// the core makes its own GL objects. False when GL refused it.
    pub fn start(&mut self, width: u32, height: u32) -> bool {
        self.release();
        unsafe {
            gl::GenTextures(1, &mut self.color);
            gl::GenFramebuffers(1, &mut self.fbo);
            if self.cb.depth || self.cb.stencil {
                gl::GenRenderbuffers(1, &mut self.depth);
            }
            gl::GenBuffers(2, self.pbo.as_mut_ptr());
        }
        self.build(width, height)
    }

    /// Android took the GL context away and gave another one: the
    /// framebuffer again, then context_reset, which has the core make its
    /// objects again too (GLideN64 is told so in the three N64 cores, and
    /// context_destroy isn't called, as RetroArch does). To be called
    /// before anything else is made in the new context: the core first
    /// deletes its objects by their old names. slot.'s own keep theirs,
    /// which none of the core's had.
    pub fn context_lost(&mut self) -> bool {
        if self.fbo == 0 {
            return true;
        }
        // The sync object went with its context.
        self.glance = None;
        let (w, h) = self.size;
        let rebuilt = self.build(w, h);
        // What the core deleted that this context never had is no error of
        // slot.'s, which checks its own next. (A context lost again answers
        // an error for ever.)
        for _ in 0..64 {
            if unsafe { gl::GetError() } == gl::NO_ERROR { break; }
        }
        rebuilt
    }

    /// The core draws larger pictures from now on (the N64's Widescreen or
    /// Resolution changed in play): the framebuffer grows for them. Its name
    /// stays, which the core's own objects know. Called while the core runs.
    pub fn grow(&mut self, width: u32, height: u32) -> bool {
        let (w, h) = (width.max(self.size.0), height.max(self.size.1));
        if self.fbo == 0 || (w, h) == self.size { return true; }
        self.forget_glance();
        self.make_room(w, h)
    }

    /// slot.'s objects, whose names are known, then the core's.
    fn build(&mut self, width: u32, height: u32) -> bool {
        if !self.make_room(width, height) { return false; }
        clear_frontend_state();
        if let Some(reset) = self.cb.context_reset {
            unsafe { reset() };
        }
        self.live = true;
        restore_frontend_state();
        true
    }

    fn make_room(&mut self, width: u32, height: u32) -> bool {
        let (w, h) = (width.clamp(1, 4096), height.clamp(1, 4096));
        unsafe {
            gl::BindTexture(gl::TEXTURE_2D, self.color);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::NEAREST as GLint);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::NEAREST as GLint);
            gl::TexParameteri(
                gl::TEXTURE_2D,
                gl::TEXTURE_WRAP_S,
                gl::CLAMP_TO_EDGE as GLint,
            );
            gl::TexParameteri(
                gl::TEXTURE_2D,
                gl::TEXTURE_WRAP_T,
                gl::CLAMP_TO_EDGE as GLint,
            );
            gl::TexImage2D(
                gl::TEXTURE_2D,
                0,
                gl::RGBA8 as GLint,
                w as GLsizei,
                h as GLsizei,
                0,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                std::ptr::null(),
            );
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::BindFramebuffer(gl::FRAMEBUFFER, self.fbo);
            gl::FramebufferTexture2D(
                gl::FRAMEBUFFER,
                gl::COLOR_ATTACHMENT0,
                gl::TEXTURE_2D,
                self.color,
                0,
            );
            if self.cb.depth || self.cb.stencil {
                gl::BindRenderbuffer(gl::RENDERBUFFER, self.depth);
                gl::RenderbufferStorage(
                    gl::RENDERBUFFER,
                    gl::DEPTH24_STENCIL8,
                    w as GLsizei,
                    h as GLsizei,
                );
                gl::BindRenderbuffer(gl::RENDERBUFFER, 0);
                gl::FramebufferRenderbuffer(
                    gl::FRAMEBUFFER,
                    gl::DEPTH_STENCIL_ATTACHMENT,
                    gl::RENDERBUFFER,
                    self.depth,
                );
            }
            let complete = gl::CheckFramebufferStatus(gl::FRAMEBUFFER) == gl::FRAMEBUFFER_COMPLETE;
            if complete {
                gl::Viewport(0, 0, w as GLsizei, h as GLsizei);
                gl::ClearColor(0.0, 0.0, 0.0, 1.0);
                gl::Clear(gl::COLOR_BUFFER_BIT | gl::DEPTH_BUFFER_BIT | gl::STENCIL_BUFFER_BIT);
            }
            gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
            if !complete {
                self.release();
                return false;
            }
            for &pbo in &self.pbo {
                gl::BindBuffer(gl::PIXEL_PACK_BUFFER, pbo);
                gl::BufferData(
                    gl::PIXEL_PACK_BUFFER,
                    (w * h * 4) as isize,
                    std::ptr::null(),
                    gl::STREAM_READ,
                );
            }
            gl::BindBuffer(gl::PIXEL_PACK_BUFFER, 0);
        }
        self.size = (w, h);
        self.next = 0;
        self.asked = [(0, 0); 2];
        CURRENT_FBO.store(self.fbo, Ordering::Relaxed);
        true
    }

    /// The core lets its GL objects go (context_destroy), then slot.'s go.
    pub fn stop(&mut self) {
        if self.live {
            clear_frontend_state();
            if let Some(destroy) = self.cb.context_destroy {
                unsafe { destroy() };
            }
            self.live = false;
        }
        self.release();
        restore_frontend_state();
    }

    fn release(&mut self) {
        self.forget_glance();
        unsafe {
            if self.pbo[0] != 0 {
                gl::DeleteBuffers(2, self.pbo.as_ptr());
            }
            if self.fbo != 0 {
                gl::DeleteFramebuffers(1, &self.fbo);
            }
            if self.depth != 0 {
                gl::DeleteRenderbuffers(1, &self.depth);
            }
            if self.color != 0 {
                gl::DeleteTextures(1, &self.color);
            }
        }
        if CURRENT_FBO.load(Ordering::Relaxed) == self.fbo {
            CURRENT_FBO.store(0, Ordering::Relaxed);
        }
        self.fbo = 0;
        self.color = 0;
        self.depth = 0;
        self.pbo = [0; 2];
        self.size = (0, 0);
        self.asked = [(0, 0); 2];
    }

    /// Before retro_run: the core's framebuffer is the one it draws into,
    /// and nothing slot. drew with is left in its way.
    pub fn before_run(&mut self) {
        clear_frontend_state();
        CURRENT_FBO.store(self.fbo, Ordering::Relaxed);
        self.run_started = Some(Instant::now());
    }

    /// Whether the picture still comes back the frame it is drawn.
    pub fn same_frame(&self) -> bool {
        self.same_frame
    }

    /// The picture the core just drew, left on the GPU.
    pub fn drawn(&self, width: u32, height: u32, cut: [u32; 4]) -> Option<GpuPicture> {
        let frame = (width.min(self.size.0), height.min(self.size.1));
        (self.fbo != 0 && frame.0 > 0 && frame.1 > 0).then_some(GpuPicture {
            fbo: self.fbo, frame, cut, bottom_up: self.cb.bottom_left_origin,
        })
    }

    /// Asks for the whole picture without waiting for it (`glanced`).
    pub fn glance(&mut self, (w, h): (u32, u32)) {
        if self.glance.is_some() || self.fbo == 0 { return; }
        unsafe {
            self.ask(0, w, h);
            gl::BindBuffer(gl::PIXEL_PACK_BUFFER, 0);
            let done = gl::FenceSync(gl::SYNC_GPU_COMMANDS_COMPLETE, 0);
            if !done.is_null() { self.glance = Some((done as usize, (w, h))); }
        }
    }

    /// The picture last asked with `glance`, into `out`, once it is there.
    pub fn glanced(&mut self, out: &mut Vec<u8>) -> Option<(u32, u32)> {
        let (done, (w, h)) = self.glance?;
        unsafe {
            let state = gl::ClientWaitSync(done as gl::types::GLsync, 0, 0);
            if state == gl::TIMEOUT_EXPIRED { return None; }
            self.forget_glance();
            if state == gl::WAIT_FAILED { return None; }
            let got = self.copy_out(0, w, h, out);
            gl::BindBuffer(gl::PIXEL_PACK_BUFFER, 0);
            got
        }
    }

    /// The picture still in the core's framebuffer, waited for: a paused
    /// game's, a state's.
    pub fn read_now(&mut self, (w, h): (u32, u32), out: &mut Vec<u8>) -> Option<(u32, u32)> {
        if self.fbo == 0 || w == 0 || h == 0 { return None; }
        self.forget_glance();
        unsafe {
            self.ask(0, w, h);
            let got = self.copy_out(0, w, h, out);
            gl::BindBuffer(gl::PIXEL_PACK_BUFFER, 0);
            got
        }
    }

    fn forget_glance(&mut self) {
        if let Some((done, _)) = self.glance.take() { unsafe { gl::DeleteSync(done as gl::types::GLsync) }; }
        self.asked = [(0, 0); 2];
    }

    /// The picture's corner of the framebuffer into a pixel buffer, which
    /// stays bound.
    unsafe fn ask(&self, which: usize, w: u32, h: u32) {
        gl::BindFramebuffer(gl::READ_FRAMEBUFFER, self.fbo);
        gl::ReadBuffer(gl::COLOR_ATTACHMENT0);
        gl::PixelStorei(gl::PACK_ALIGNMENT, 4);
        gl::PixelStorei(gl::PACK_ROW_LENGTH, 0);
        gl::BindBuffer(gl::PIXEL_PACK_BUFFER, self.pbo[which]);
        gl::ReadPixels(
            0,
            0,
            w as GLsizei,
            h as GLsizei,
            gl::RGBA,
            gl::UNSIGNED_BYTE,
            std::ptr::null_mut(),
        );
        gl::BindFramebuffer(gl::READ_FRAMEBUFFER, 0);
    }

    /// A frame the core drew (width x height, from the framebuffer's
    /// corner): asked into this frame's pixel buffer, and read into `out`
    /// as XRGB8888 (B, G, R, X bytes) from the top row, this frame's, or
    /// the frame before's once the handheld can't wait for the GPU.
    /// Returns the size written, None while no frame is back yet.
    pub fn read_frame(&mut self, width: u32, height: u32, out: &mut Vec<u8>) -> Option<(u32, u32)> {
        if self.fbo == 0 {
            return None;
        }
        let (w, h) = (width.min(self.size.0), height.min(self.size.1));
        if w == 0 || h == 0 {
            return None;
        }
        let now = self.next;
        let before = 1 - now;
        if self.glance.is_some() { self.forget_glance(); }
        unsafe { self.ask(now, w, h) };
        self.asked[now] = (w, h);
        if self.same_frame {
            let waited = Instant::now();
            let got = unsafe { self.copy_out(now, w, h, out) };
            unsafe { gl::BindBuffer(gl::PIXEL_PACK_BUFFER, 0) };
            let wait = waited.elapsed();
            let frame = self.run_started.map_or(Duration::ZERO, |start| start.elapsed());
            if give_up_same_frame(&mut self.too_long, frame, wait) {
                // From the next frame on, one frame late: this one is
                // asked again in the other buffer's turn.
                self.same_frame = false;
                self.asked[before] = (0, 0);
                self.next = before;
                eprintln!("slot-retro: GL picture read one frame late ({} ms frames)", frame.as_millis());
            }
            return got;
        }
        self.next = before;
        let (bw, bh) = self.asked[before];
        let got = if bw == 0 || bh == 0 {
            None
        } else {
            unsafe { self.copy_out(before, bw, bh, out) }
        };
        unsafe { gl::BindBuffer(gl::PIXEL_PACK_BUFFER, 0) };
        got
    }

    unsafe fn copy_out(
        &self,
        which: usize,
        w: u32,
        h: u32,
        out: &mut Vec<u8>,
    ) -> Option<(u32, u32)> {
        let len = (w * h * 4) as usize;
        gl::BindBuffer(gl::PIXEL_PACK_BUFFER, self.pbo[which]);
        let mapped = gl::MapBufferRange(gl::PIXEL_PACK_BUFFER, 0, len as isize, gl::MAP_READ_BIT)
            as *const u8;
        if mapped.is_null() {
            return None;
        }
        let src = std::slice::from_raw_parts(mapped, len);
        out.resize(len, 0);
        let row = (w * 4) as usize;
        for y in 0..h as usize {
            // GL's rows go up from the bottom unless the core draws its
            // picture upside down (bottom_left_origin false).
            let from = if self.cb.bottom_left_origin {
                h as usize - 1 - y
            } else {
                y
            };
            rgba_to_xrgb(
                &src[from * row..from * row + row],
                &mut out[y * row..y * row + row],
            );
        }
        gl::UnmapBuffer(gl::PIXEL_PACK_BUFFER);
        Some((w, h))
    }
}

impl Drop for HwRender {
    fn drop(&mut self) {
        // The GL objects go with the context when there is none any more:
        // the session ends on the GL thread, which calls stop() first.
        if self.live || self.fbo != 0 {
            self.stop();
        }
    }
}

/// RGBA bytes to the host's XRGB8888 little-endian words (B, G, R, X).
fn rgba_to_xrgb(src: &[u8], dst: &mut [u8]) {
    for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        d[0] = s[2];
        d[1] = s[1];
        d[2] = s[0];
        d[3] = 0;
    }
}

/// Before the core draws: slot.'s own drawing leaves its corner buffer
/// bound and its attribute on (it sets both again at each draw). A core
/// that hands its vertices over from its own memory (Mupen64Plus-Next and
/// Joey64 on a Mali GPU) would have GL look for them in slot.'s buffer:
/// not one triangle drawn, a black game under a working menu, no GL error.
pub fn clear_frontend_state() {
    restore_frontend_state();
    unsafe {
        let mut attributes = 0;
        gl::GetIntegerv(gl::MAX_VERTEX_ATTRIBS, &mut attributes);
        for index in 0..attributes.clamp(0, 32) as GLuint {
            gl::DisableVertexAttribArray(index);
        }
    }
}

/// After the core drew: the state slot.'s compositor starts from. The core
/// keeps its own (Mupen64Plus-Next binds it again at each retro_run).
pub fn restore_frontend_state() {
    unsafe {
        gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
        gl::UseProgram(0);
        gl::BindVertexArray(0);
        gl::BindBuffer(gl::ARRAY_BUFFER, 0);
        gl::BindBuffer(gl::ELEMENT_ARRAY_BUFFER, 0);
        gl::BindBuffer(gl::PIXEL_PACK_BUFFER, 0);
        gl::BindBuffer(gl::PIXEL_UNPACK_BUFFER, 0);
        for unit in (0..8).rev() {
            gl::ActiveTexture(gl::TEXTURE0 + unit);
            gl::BindTexture(gl::TEXTURE_2D, 0);
            gl::BindSampler(unit, 0);
        }
        for cap in [
            gl::DEPTH_TEST,
            gl::STENCIL_TEST,
            gl::SCISSOR_TEST,
            gl::CULL_FACE,
            gl::BLEND,
            gl::POLYGON_OFFSET_FILL,
            gl::SAMPLE_ALPHA_TO_COVERAGE,
            gl::SAMPLE_COVERAGE,
        ] {
            gl::Disable(cap);
        }
        gl::ColorMask(gl::TRUE, gl::TRUE, gl::TRUE, gl::TRUE);
        gl::DepthMask(gl::TRUE);
        gl::StencilMask(0xff);
        gl::FrontFace(gl::CCW);
        gl::BlendEquation(gl::FUNC_ADD);
        gl::BlendFunc(gl::ONE, gl::ZERO);
        gl::PixelStorei(gl::UNPACK_ROW_LENGTH, 0);
        gl::PixelStorei(gl::PACK_ROW_LENGTH, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static RESETS: AtomicU32 = AtomicU32::new(0);
    static DESTROYS: AtomicU32 = AtomicU32::new(0);
    unsafe extern "C" fn reset() {
        RESETS.fetch_add(1, Ordering::SeqCst);
    }
    unsafe extern "C" fn destroy() {
        DESTROYS.fetch_add(1, Ordering::SeqCst);
    }

    fn callback(bottom_left: bool) -> HwRenderCallback {
        HwRenderCallback {
            context_type: CONTEXT_OPENGLES3,
            context_reset: Some(reset),
            get_current_framebuffer: None,
            get_proc_address: None,
            depth: true,
            stencil: false,
            bottom_left_origin: bottom_left,
            version_major: 3,
            version_minor: 0,
            cache_context: false,
            context_destroy: Some(destroy),
            debug_context: false,
        }
    }

    #[test]
    fn the_picture_comes_back_late_only_after_many_long_frames() {
        let ms = Duration::from_millis;
        let mut too_long = 0;
        // Long frames whose GPU wait is tiny: waiting isn't the cause.
        for _ in 0..100 { assert!(!give_up_same_frame(&mut too_long, ms(20), Duration::ZERO)); }
        // A few long ones among frames in time: kept.
        for _ in 0..100 {
            assert!(!give_up_same_frame(&mut too_long, ms(15), ms(3)));
            assert!(!give_up_same_frame(&mut too_long, ms(10), ms(3)));
        }
        // Half a second of them: one frame late from then on.
        let gave_up = (0..TOO_LONG_FRAMES).any(|_| give_up_same_frame(&mut too_long, ms(15), ms(3)));
        assert!(gave_up);
    }

    #[test]
    fn only_gl_es_contexts_are_given() {
        let mut cb = callback(true);
        assert!(accepts(&cb));
        cb.context_type = CONTEXT_OPENGLES2;
        assert!(accepts(&cb));
        cb.context_type = CONTEXT_OPENGLES_VERSION;
        cb.version_major = 3;
        assert!(accepts(&cb));
        cb.version_major = 4;
        assert!(!accepts(&cb));
        cb.context_type = 1; // desktop OpenGL
        assert!(!accepts(&cb));
        cb.context_type = 6; // Vulkan
        assert!(!accepts(&cb));
    }
}
