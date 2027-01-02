use crate::lcd3x::{LcdEffect, ScreenEffect};
use crate::lcd_cache::{CacheInput, LcdCaches, GAMMA_UNIT, GRAIN_UNIT, LIGHT_UNIT, SHADOW_UNIT, SOURCE_UNIT};
/// The upscaled GBA Video picture's texture unit, kept free of the
/// screen effects' caches (4 to 7).
const HIRES_UNIT: u32 = 3;
use std::cell::RefCell;
use crate::power::{screen_brightness, screen_rect_in};
use crate::quad::Quad;
use crate::shaders::{GAME_FRAG, RECT_VERT};
use crate::royale::Royale;
use crate::user_shader::{UserChain, UserShader};
use std::sync::Arc;
use crate::upscale::{Chain, Support, Upscaler};
use std::cell::Cell;
use crate::surface::{GfxError, OUT_H, out_w};

pub const SCALE: u32 = 3;
pub const SRC_W: u32 = crate::surface::BASE_W / SCALE;
pub const SRC_H: u32 = OUT_H / SCALE;

pub const WHOLE_TEXTURE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

/// One game program, specialised for a single screen effect.
struct GameProgram {
    prog: gl::types::GLuint,
    u_rect: gl::types::GLint,
    u_bright: gl::types::GLint,
    u_uv: gl::types::GLint,
    u_colour_correct: gl::types::GLint,
    u_paper_size: gl::types::GLint,
    u_fbo: gl::types::GLint,
    u_pic: gl::types::GLint,
    u_src: gl::types::GLint,
    u_pt_geo: gl::types::GLint,
    u_pt_r: gl::types::GLint,
    u_dm_fg: gl::types::GLint,
    u_dm_bgc: gl::types::GLint,
    u_dm_lum: gl::types::GLint,
    u_cached: gl::types::GLint,
    u_vignette: gl::types::GLint,
    u_curve: gl::types::GLint,
}

impl GameProgram {
    /// The game shader with its effect fixed: the compiler drops every
    /// other effect, so a light effect stays light on a small GPU instead
    /// of paying for the heaviest one's registers.
    fn new(effect: ScreenEffect, lcd: LcdEffect, hires: bool) -> Result<Self, GfxError> {
        let prog = crate::shaders::program(RECT_VERT, &game_frag(effect, lcd, hires))?;
        let at = |name| crate::gl::uniform_location(prog, name);
        unsafe {
            gl::UseProgram(prog);
            gl::Uniform1i(at("u_game"), 0);
            gl::Uniform2f(at("u_src"), SRC_W as f32, SRC_H as f32);
            gl::Uniform2f(at("u_target"), out_w() as f32, OUT_H as f32);
            gl::Uniform1i(at("u_paper"), 1);
            gl::Uniform1i(at("u_dm_bg"), 2);
            gl::Uniform1i(at("u_hires"), HIRES_UNIT as i32);
            gl::Uniform1i(at("u_pt_cache"), SHADOW_UNIT as i32);
            gl::Uniform1i(at("u_light_cache"), LIGHT_UNIT as i32);
            gl::Uniform1i(at("u_grain"), GRAIN_UNIT as i32);
            // One of the two, as the effect reads (never both).
            gl::Uniform1i(at("u_game_linear"), SOURCE_UNIT as i32);
            gl::Uniform1i(at("u_gdv_glow"), SOURCE_UNIT as i32);
            gl::Uniform1i(at("u_edges"), SOURCE_UNIT as i32);
            // The linear-light cache exists only with 16 units (ES 3).
            let mut units = 0;
            gl::GetIntegerv(gl::MAX_TEXTURE_IMAGE_UNITS, &mut units);
            if units > GAMMA_UNIT as i32 {
                gl::Uniform1i(at("u_gamma"), GAMMA_UNIT as i32);
            }
            // Pixel Transparency's drop shadow: 3,3 at 640x480.
            gl::Uniform2f(at("u_shadow"), 3.0, 3.0);
        }
        Ok(GameProgram {
            prog,
            u_rect: at("u_rect"),
            u_bright: at("u_bright"),
            u_uv: at("u_uv"),
            u_colour_correct: at("u_colour_correct"),
            u_paper_size: at("u_paper_size"),
            u_fbo: at("u_fbo"),
            u_pic: at("u_pic"),
            u_src: at("u_src"),
            u_pt_geo: at("u_pt_geo"),
            u_pt_r: at("u_pt_r"),
            u_dm_fg: at("u_dm_fg"),
            u_dm_bgc: at("u_dm_bgc"),
            u_dm_lum: at("u_dm_lum"),
            u_cached: at("u_cached"),
            u_vignette: at("u_vignette"),
            u_curve: at("u_curve"),
        })
    }
}

/// `hires`: the game read from an upscaled picture (u_hires) instead of
/// its own pixels, for the shaders that take its colour as it is.
/// The game shader's cache pass for `effect` (xBR-lv2 / SABR corner flags,
/// the linear-light game), drawn once per game pixel ahead of the frame.
pub(crate) fn cache_frag(effect: ScreenEffect) -> String {
    format!("#define CACHE_PASS 1\n{}", game_frag(effect, LcdEffect::Off, false))
}

fn game_frag(effect: ScreenEffect, lcd: LcdEffect, hires: bool) -> String {
    format!("#define LCD_FX {}\n{}", lcd as u8, if hires { "#define HIRES 1\n" } else { "" })
        + &GAME_FRAG.replace("uniform float u_mode;",
        &format!("const float u_mode = {:.1};", effect.mode()))
}

const EFFECTS: usize = ScreenEffect::CrtRoyale as usize + 1;
const LCD_EFFECTS: usize = 3;

fn program_slot(effect: ScreenEffect, lcd: LcdEffect, hires: bool) -> usize {
    (effect as usize * LCD_EFFECTS + lcd as usize) * 2 + usize::from(hires)
}

fn rgb(c: u32) -> [f32; 3] {
    [((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
}

fn luma(c: [f32; 3]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

/// How a home console frame (any size) fills the screen. The Game Boy
/// family keeps its 240x160 canvas and the source/picture rects instead.
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum Fit {
    /// The 240x160 canvas drawn over the game area.
    Canvas,
    /// Whole-number multiple of the frame height, at the display aspect.
    Integer(f32),
    /// The full height (or width) at the display aspect.
    Aspect(f32),
    /// RetroArch's integer overscale: the next whole multiple up when the
    /// picture doesn't fit exactly, its edges cut. Hi-res frames (448
    /// lines and up) count lines double.
    Overscale(f32),
    /// The next whole multiple up when it cuts at most `crop` of the
    /// frame's own pixels per edge (8 on home consoles, their TV overscan;
    /// 4 on handhelds), else the one below. The logical frame is
    /// independent of core upscaling.
    SmartInteger(f32, (u32, u32), f32),
    /// The whole screen.
    Stretch,
}

/// Shared game/overlay geometry in output pixels. The aspect is the
/// chosen display shape, while the logical frame measures crop in native dots.
pub fn smart_integer_size(frame: (u32, u32), aspect: f32, out: (f32, f32), crop: f32) -> (f32, f32) {
    let (w, h) = (frame.0.max(1) as f32, frame.1.max(1) as f32);
    let a = if aspect.is_finite() && aspect > 0.0 { aspect } else { w / h };
    let (ow, oh) = (out.0.max(1.0), out.1.max(1.0));
    let fit = (oh / h).min(ow / (h * a));
    if fit < 1.0 {
        // No positive integer fits; preserve the full frame rather than crop
        // an arbitrarily large part of it.
        return (h * fit * a, h * fit);
    }
    let lower = fit.floor();
    let upper = fit.ceil();
    let size = |k: f32| (h * k * a, h * k);
    let (pw, ph) = size(upper);
    let crop_x = (pw - ow).max(0.0) * w / (2.0 * pw);
    let crop_y = (ph - oh).max(0.0) * h / (2.0 * ph);
    if crop_x <= crop + 1e-4 && crop_y <= crop + 1e-4 {
        (pw, ph)
    } else {
        size(lower)
    }
}

/// The texture window that shows a `tex`-sized frame at `fit` on an
/// `out`-sized screen: outside 0..1 is drawn black by the shader.
pub fn fit_window(fit: Fit, tex: (u32, u32), out: (f32, f32)) -> [f32; 4] {
    let (tw, th) = (tex.0.max(1) as f32, tex.1.max(1) as f32);
    let (ow, oh) = out;
    let picture = |aspect: f32| if aspect > 0.0 { aspect } else { tw / th };
    let (pw, ph) = match fit {
        Fit::Canvas | Fit::Stretch => return WHOLE_TEXTURE,
        Fit::Aspect(aspect) => {
            let a = picture(aspect);
            if oh * a <= ow { (oh * a, oh) } else { (ow, ow / a) }
        }
        Fit::SmartInteger(aspect, frame, crop) => smart_integer_size(frame, aspect, out, crop),
        Fit::Overscale(aspect) => {
            let a = picture(aspect);
            let unit = if th >= 400.0 { th / 2.0 } else { th };
            let k = (oh / unit).min(ow / (unit * a));
            // Within a hair of a whole multiple it fits: no cut.
            let k = if (k - k.round()).abs() < 1e-3 { k.round() } else { k.ceil() }.max(1.0);
            (unit * k * a, unit * k)
        }
        Fit::Integer(aspect) => {
            let a = picture(aspect);
            let mut k = (oh / th).floor().max(1.0);
            while k > 1.0 && th * k * a > ow { k -= 1.0; }
            let ph = th * k;
            ((ph * a).min(ow), ph)
        }
    };
    let (w, h) = (ow / pw, oh / ph);
    [(1.0 - w) / 2.0, (1.0 - h) / 2.0, w, h]
}

/// Where a picture sits up and down in a player's overlay hole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align { Top, Middle, Bottom }

/// The texture window that shows a `tex`-sized frame at `fit` inside
/// `bounds` (a share of the `out`-sized screen: x, y, w, h), placed by
/// `align` and centred across. A whole multiple too big for the hole
/// falls back to the largest picture at its shape.
pub fn fit_window_in(fit: Fit, tex: (u32, u32), out: (f32, f32), bounds: [f32; 4], align: Align)
    -> [f32; 4]
{
    let [bx, by, bw, bh] = bounds;
    if bw <= 0.0 || bh <= 0.0 { return fit_window(fit, tex, out); }
    let inner_out = (out.0 * bw, out.1 * bh);
    let mut inner = fit_window(fit, tex, inner_out);
    // Integer-type fits may cut the frame: inside a hole, never.
    if inner[2] < 1.0 - 1e-4 || inner[3] < 1.0 - 1e-4 {
        if !matches!(fit, Fit::Stretch | Fit::Canvas | Fit::Aspect(_)) {
            let (tw, th) = (tex.0.max(1) as f32, tex.1.max(1) as f32);
            let aspect = match fit {
                Fit::Integer(a) | Fit::Overscale(a) | Fit::SmartInteger(a, _, _) | Fit::Aspect(a) => a,
                _ => tw / th,
            };
            inner = fit_window(Fit::Aspect(aspect), tex, inner_out);
        }
    }
    // The picture's share of the hole.
    let (pw, ph) = (1.0 / inner[2], 1.0 / inner[3]);
    let px = (1.0 - pw) / 2.0;
    let py = match align {
        Align::Top => 0.0,
        Align::Middle => (1.0 - ph) / 2.0,
        Align::Bottom => 1.0 - ph,
    };
    // Its share of the screen, then the window that shows it there.
    let (sx, sy, sw, sh) = (bx + px * bw, by + py * bh, pw * bw, ph * bh);
    [-sx / sw, -sy / sh, 1.0 / sw, 1.0 / sh]
}

/// What crt-royale ran on: the frame's serial, its size, the picture size.
type RoyaleKey = (u64, (u32, u32), (u32, u32));

pub struct GamePass {
    context_lost: bool,
    /// Compiled on first use, one per effect and LCD Effect.
    programs: Vec<Option<GameProgram>>,
    game: gl::types::GLuint,
    // Reuse the Android GLES2-compatible RGBA staging pixels each frame.
    // The old per-frame flat_map().collect() allocated ~150 KiB at 60 Hz.
    #[cfg(target_os = "android")]
    rgba_upload: Vec<u8>,
    colour_correct: bool,
    fbo_scale: [f32; 2],
    pic: [f32; 4],
    paper: gl::types::GLuint,
    paper_size: f32,
    paper_pixels: Option<(u32, Vec<u8>)>,
    effect: ScreenEffect,
    lcd: LcdEffect,
    /// Sunlight Shimmer's light, 0..1 over the picture.
    light: [f32; 2],
    /// LCD Effect caches, drawn ahead of the game pass.
    caches: RefCell<LcdCaches>,
    /// What a core's own framebuffer is copied through, and the texture it
    /// is set to.
    copy_fbo: gl::types::GLuint,
    copy_tex: gl::types::GLuint,
    /// Counts game frames uploaded, so the shadow cache follows the game.
    serial: u64,
    /// Dot Matrix: background, dots, then the lightest and darkest shade
    /// the game draws (0xRRGGBB).
    dot_palette: [u32; 4],
    dot_bg: gl::types::GLuint,
    dot_bg_pixels: Option<(u32, Vec<u8>)>,
    power: f32,
    src: [f32; 4],
    /// Canvas rect the whole 240x160 game texture maps to.
    area: [f32; 4],
    /// Where a still goes when it is not `area` (set_still_area).
    still: Option<[f32; 4]>,
    /// The game texture's current size: 240x160, or a home console frame.
    size: (u32, u32),
    /// Screen > Upscaler (GBA Video), as asked and as this context runs it.
    upscaler: Upscaler,
    running: Upscaler,
    support: Option<Support>,
    chain: Option<Chain>,
    /// The upscaled picture, and whether the frame changed since.
    hires: Cell<gl::types::GLuint>,
    stale: Cell<bool>,
    /// The last frame uploaded, to run the upscaler only when it changes.
    last_frame: Vec<u8>,
    chain_runs: Cell<u64>,
    /// crt-royale's passes, built when it is first chosen; the picture
    /// they made for this frame and its size (0 until there is one); what
    /// they last ran on; and whether this context can't run them.
    royale: RefCell<Option<Royale>>,
    royale_pic: Cell<(gl::types::GLuint, (u32, u32))>,
    royale_key: Cell<Option<RoyaleKey>>,
    royale_failed: Cell<bool>,
    /// A player's own shader (3.2.3): what was asked, its passes once
    /// built, the picture they made for this frame (texture, size, drawn
    /// at its own size), what they last ran on, and why it can't run.
    user_shader: Option<Arc<UserShader>>,
    user: RefCell<Option<UserChain>>,
    user_pic: Cell<(gl::types::GLuint, (u32, u32), bool)>,
    user_key: Cell<Option<RoyaleKey>>,
    user_error: RefCell<Option<String>>,
    fit: Fit,
    /// set_any_lines.
    any_lines: bool,
    /// A home console picture at the top of the screen, not centred (a
    /// Watomsk logo sits in the band under it).
    top: bool,
    /// A player's own overlay (3.2.3): the hole the picture goes in, as a
    /// share of the canvas (x, y, w, h), and where it sits in it.
    bounds: Option<([f32; 4], Align)>,
    /// Vignette and Curvature over the picture, 0 (off) to 1.
    crt: [f32; 2],
}

impl GamePass {
    pub(crate) fn abandon_context(&mut self) {
        self.context_lost = true;
        self.caches.get_mut().abandon_context();
        self.drop_royale();
        self.drop_user();
    }

    #[cfg(feature = "test-support")]
    pub(crate) fn hash_recovery(&self, hash: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        self.paper_pixels.hash(hash);
        self.dot_bg_pixels.hash(hash);
    }

    pub(crate) fn recovery_bytes(&self) -> usize {
        self.paper_pixels.as_ref().map_or(0, |p| p.1.len())
            + self.dot_bg_pixels.as_ref().map_or(0, |p| p.1.len())
    }

    pub(crate) fn restore_settings_into(&self, target: &mut Self) {
        target.colour_correct = self.colour_correct;
        target.crt = self.crt;
        target.fbo_scale = self.fbo_scale;
        target.pic = self.pic;
        target.lcd = self.lcd;
        target.set_effect(self.effect);
        target.light = self.light;
        target.dot_palette = self.dot_palette;
        if let Some((size, rgba)) = &self.dot_bg_pixels {
            target.set_dot_background(*size, rgba);
        }
        target.power = self.power;
        target.src = self.src;
        target.area = self.area;
        target.fit = self.fit;
        target.any_lines = self.any_lines;
        if let Some((size, rgba)) = &self.paper_pixels {
            target.set_paper(*size, rgba);
        }
        target.set_upscaler(self.upscaler);
        let _ = target.set_user_shader(self.user_shader.clone());
    }

    pub fn new() -> Result<Self, GfxError> {
        // OpenGL ES 2 only guarantees RGBA, not BGRA texture uploads.
        #[cfg(target_os = "android")]
        let format = gl::RGBA;
        #[cfg(not(target_os = "android"))]
        let format = gl::BGRA;
        let effect = ScreenEffect::Lcd3x;
        let mut programs: Vec<Option<GameProgram>> = (0..EFFECTS * LCD_EFFECTS * 2).map(|_| None).collect();
        programs[program_slot(effect, LcdEffect::Off, false)] = Some(GameProgram::new(effect, LcdEffect::Off, false)?);
        let game = crate::gl::texture(SRC_W, SRC_H, gl::NEAREST, gl::CLAMP_TO_EDGE, format, None);
        let paper = crate::gl::texture(1, 1, gl::NEAREST, gl::REPEAT, gl::RGBA, Some(&[255; 4]));
        let dot_bg = crate::gl::texture(1, 1, gl::NEAREST, gl::REPEAT, gl::RGBA, Some(&[128, 128, 128, 255]));
        Ok(GamePass {
            context_lost: false,
            copy_fbo: 0,
            copy_tex: 0,
            programs,
            game,
            #[cfg(target_os = "android")]
            rgba_upload: vec![0; (SRC_W * SRC_H * 4) as usize],
            colour_correct: false,
            fbo_scale: [1.0, 1.0],
            pic: WHOLE_TEXTURE,
            paper,
            paper_size: 1.0,
            paper_pixels: None,
            effect,
            lcd: LcdEffect::Off,
            light: [0.5, 0.5],
            caches: RefCell::new(LcdCaches::default()),
            serial: 0,
            dot_palette: [0xD9C425, 0x1D6A6B, 0xFFFFFF, 0x000000],
            dot_bg,
            dot_bg_pixels: None,
            power: 1.0,
            src: WHOLE_TEXTURE,
            area: default_area(),
            still: None,
            size: (SRC_W, SRC_H),
            upscaler: Upscaler::Off,
            running: Upscaler::Off,
            support: None,
            chain: None,
            hires: Cell::new(0),
            stale: Cell::new(true),
            last_frame: Vec::new(),
            chain_runs: Cell::new(0),
            royale: RefCell::new(None),
            royale_pic: Cell::new((0, (1, 1))),
            royale_key: Cell::new(None),
            royale_failed: Cell::new(false),
            user_shader: None,
            user: RefCell::new(None),
            user_pic: Cell::new((0, (1, 1), false)),
            user_key: Cell::new(None),
            user_error: RefCell::new(None),
            fit: Fit::Canvas,
            any_lines: false,
            top: false,
            bounds: None,
            crt: [0.0, 0.0],
        })
    }

    /// A home console's Vignette and Curvature over every shader, worked
    /// out in the screen pass itself, no extra pass. Vignette from -1 (GDV
    /// Mini Ultra's at its strongest) through 0 (off) to 1 (crt-royale's
    /// border at twice its own size); Curvature 0 (off) to 1.
    pub fn set_crt(&mut self, vignette: f32, curvature: f32) {
        self.crt = [vignette.clamp(-1.0, 1.0), curvature.clamp(-1.0, 1.0)];
    }

    pub fn set_power(&mut self, t: f32) {
        self.power = t.clamp(0.0, 1.0);
    }

    pub fn set_picture(&mut self, rect: [f32; 4]) {
        self.pic = rect;
    }

    pub fn set_fbo_scale(&mut self, x: f32, y: f32) {
        self.fbo_scale = [x, y];
    }

    pub fn set_effect(&mut self, effect: ScreenEffect) {
        if self.build(effect, self.lcd, false) {
            if self.running != Upscaler::Off { self.build(effect, self.lcd, true); }
            if effect != self.effect { self.drop_royale(); }
            if effect == ScreenEffect::CrtRoyale && !self.context_lost {
                self.support.get_or_insert_with(crate::upscale::probe);
            }
            self.effect = effect;
        }
    }

    /// crt-royale's passes and targets, let go when another shader is
    /// chosen (a few screen-sized textures).
    fn drop_royale(&mut self) {
        if let Some(mut chain) = self.royale.get_mut().take() {
            if self.context_lost { chain.forget() } else { chain.release() }
        }
        self.royale_pic.set((0, (1, 1)));
        self.royale_key.set(None);
        self.royale_failed.set(false);
    }

    /// A player's own shader over the game, or none. Built at once: an
    /// error (a pass that doesn't compile, no OpenGL ES 3) leaves the game
    /// with its own shader, and says why.
    pub fn set_user_shader(&mut self, shader: Option<Arc<UserShader>>) -> Result<(), String> {
        let same = match (&shader, &self.user_shader) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
            (None, None) => true,
            _ => false,
        };
        if same && (self.user.get_mut().is_some() || self.user_error.get_mut().is_some() || shader.is_none()) {
            return match self.user_error.get_mut() { Some(e) => Err(e.clone()), None => Ok(()) };
        }
        self.drop_user();
        self.user_shader = shader;
        let Some(shader) = self.user_shader.clone() else { return Ok(()) };
        if self.context_lost { return Ok(()); }
        let support = *self.support.get_or_insert_with(crate::upscale::probe);
        let made = if !support.passes {
            Err("this screen needs OpenGL ES 3 for it".to_owned())
        } else if !self.build(ScreenEffect::None, self.lcd, false) {
            Err("no picture program".to_owned())
        } else {
            UserChain::new(&shader)
        };
        match made {
            Ok(chain) => { *self.user.get_mut() = Some(chain); Ok(()) }
            Err(e) => { *self.user_error.get_mut() = Some(e.clone()); Err(e) }
        }
    }

    /// Why the player's shader isn't running, if it isn't.
    pub fn user_shader_error(&self) -> Option<String> {
        self.user_error.borrow().clone()
    }

    /// Whether a player's shader made this frame's picture.
    pub fn user_shader_running(&self) -> bool {
        self.user_pic.get().0 != 0
    }

    fn drop_user(&mut self) {
        if let Some(mut chain) = self.user.get_mut().take() {
            if self.context_lost { chain.forget() } else { chain.release() }
        }
        self.user_pic.set((0, (1, 1), false));
        self.user_key.set(None);
        *self.user_error.get_mut() = None;
    }

    /// The picture's share of the game texture (`pic` holds its corners).
    fn picture_crop(pic: [f32; 4]) -> [f32; 4] {
        [pic[0], pic[1], (pic[2] - pic[0]).max(1e-6), (pic[3] - pic[1]).max(1e-6)]
    }

    /// The texture window `src` over the picture alone.
    fn window_on_picture(src: [f32; 4], crop: [f32; 4]) -> [f32; 4] {
        [(src[0] - crop[0]) / crop[2], (src[1] - crop[1]) / crop[3], src[2] / crop[2], src[3] / crop[3]]
    }

    /// Runs the player's shader on the frame when it changed, at the size
    /// the picture takes on screen, before the frame's target is bound.
    fn run_user(&self, quad: &Quad, src: [f32; 4], size: (u32, u32), pic: [f32; 4], area: [f32; 4]) {
        if self.context_lost || self.user_error.borrow().is_some() {
            self.user_pic.set((0, (1, 1), false));
            return;
        }
        let mut chain = self.user.borrow_mut();
        let Some(user) = chain.as_mut() else {
            self.user_pic.set((0, (1, 1), false));
            return;
        };
        let crop = Self::picture_crop(pic);
        let picture = (((crop[2] * size.0 as f32).round() as u32).max(1),
                       ((crop[3] * size.1 as f32).round() as u32).max(1));
        let (_, _, w, h) = screen_rect_in(area, 1.0);
        let window = Self::window_on_picture(src, crop);
        let view = crate::royale::view_size(window, (w * self.fbo_scale[0], h * self.fbo_scale[1]));
        if !user.size_for(picture, view) {
            if let Some(mut broken) = chain.take() { broken.release(); }
            *self.user_error.borrow_mut() = Some("its picture is too big for this screen".into());
            self.user_pic.set((0, (1, 1), false));
            return;
        }
        let key = (self.serial, picture, view);
        if self.user_key.get() != Some(key) || self.user_pic.get().0 == 0 {
            let aspect = if self.fit == Fit::Canvas { picture.0 as f32 / picture.1 as f32 } else {
                let [_, _, ww, wh] = window;
                (w * self.fbo_scale[0] / ww) / (h * self.fbo_scale[1] / wh).max(1.0)
            };
            let tex = user.run(self.game, crop, self.serial, aspect, quad);
            let drawn = user.output_size();
            self.user_pic.set((tex, drawn, drawn != view));
            self.user_key.set(Some(key));
        }
    }

    /// The shader the game pass draws: crt-royale's finished picture shown
    /// as it is (None), or zfast-crt where crt-royale can't run (and for a
    /// still).
    fn shown(&self, still: bool) -> ScreenEffect {
        if !still && self.user_pic.get().0 != 0 {
            return ScreenEffect::None;
        }
        match self.effect {
            ScreenEffect::CrtRoyale if !still && self.royale_pic.get().0 != 0 => ScreenEffect::None,
            ScreenEffect::CrtRoyale => ScreenEffect::ZfastCrt,
            effect => effect,
        }
    }

    /// Runs crt-royale on the frame when it changed: the whole game texture
    /// at the size it takes on screen (full size, whatever the power-on
    /// animation does), before the frame's target is bound.
    fn run_royale(&self, quad: &Quad, src: [f32; 4], size: (u32, u32), area: [f32; 4]) {
        let can = self.effect == ScreenEffect::CrtRoyale && !self.context_lost
            && !self.royale_failed.get() && self.support.is_some_and(|s| s.passes);
        if !can {
            self.royale_pic.set((0, (1, 1)));
            return;
        }
        let (game, size) = self.own_lines(quad, ScreenEffect::CrtRoyale, src, size, area);
        let (_, _, w, h) = screen_rect_in(area, 1.0);
        let view = crate::royale::view_size(src, (w * self.fbo_scale[0], h * self.fbo_scale[1]));
        let mut chain = self.royale.borrow_mut();
        if chain.is_none() {
            *chain = Royale::new();
        }
        let Some(royale) = chain.as_mut() else {
            self.royale_failed.set(true);
            self.royale_pic.set((0, (1, 1)));
            return;
        };
        if !royale.size_for(size, view) {
            if let Some(mut broken) = chain.take() { broken.release(); }
            self.royale_failed.set(true);
            self.royale_pic.set((0, (1, 1)));
            return;
        }
        let key = (self.serial, size, view);
        if self.royale_key.get() != Some(key) || self.royale_pic.get().0 == 0 {
            self.royale_pic.set((royale.run(game, self.serial, quad), view));
            self.royale_key.set(Some(key));
        }
    }

    /// Pixel Transparency / Sunlight Shimmer over the current shader.
    /// Compile what [effect] with [lcd] will need, before it is chosen (a
    /// coming game's screen): nothing else changes. As set_effect then
    /// set_lcd_effect would, with the LCD Effect in use and the coming one.
    pub fn prepare_effect(&mut self, effect: ScreenEffect, lcd: LcdEffect) {
        if self.context_lost { return; }
        let current = self.lcd;
        self.build(effect, current, false);
        self.build(effect, lcd, false);
    }

    pub fn set_lcd_effect(&mut self, lcd: LcdEffect) {
        if self.build(self.effect, lcd, false) {
            if self.running != Upscaler::Off { self.build(self.effect, lcd, true); }
            self.lcd = lcd;
        }
    }

    /// Screen > Upscaler for a GBA Video cart. What this context can't run
    /// falls back: Anime4K to FSR, FSR to Bilinear.
    pub fn set_upscaler(&mut self, upscaler: Upscaler) {
        if upscaler == self.upscaler && (upscaler == Upscaler::Off || self.running != Upscaler::Off) {
            return;
        }
        self.upscaler = upscaler;
        if let Some(mut chain) = self.chain.take() {
            if self.context_lost { chain.forget() } else { chain.release() }
        }
        self.running = Upscaler::Off;
        self.stale.set(true);
        if upscaler == Upscaler::Off || self.context_lost {
            return;
        }
        let support = *self.support.get_or_insert_with(crate::upscale::probe);
        let tries: &[Upscaler] = match upscaler {
            Upscaler::Anime4k => &[Upscaler::Anime4k, Upscaler::Fsr],
            Upscaler::Anime4kFast => &[Upscaler::Anime4kFast, Upscaler::Fsr],
            Upscaler::Fsr => &[Upscaler::Fsr],
            _ => &[],
        };
        for &kind in tries {
            if let Some(chain) = Chain::new(kind, (SRC_W, SRC_H), support) {
                self.chain = Some(chain);
                self.running = kind;
                break;
            }
        }
        if self.running == Upscaler::Off { self.running = Upscaler::Bilinear; }
        // The programs reading the upscaled picture.
        let (effect, lcd) = (self.effect, self.lcd);
        if !self.build(effect, lcd, true) {
            self.running = Upscaler::Off;
        }
    }

    /// The upscaler this context runs (after any fallback), for tests and logs.
    pub fn upscaler_running(&self) -> Upscaler {
        self.running
    }

    /// Whether crt-royale made this frame's picture.
    pub fn crt_royale_running(&self) -> bool {
        self.effect == ScreenEffect::CrtRoyale && self.royale_pic.get().0 != 0
    }

    /// How many times the upscaler ran: once per new picture.
    pub fn upscaler_runs(&self) -> u64 {
        self.chain_runs.get()
    }

    /// Whether the game is drawn from the upscaled picture: a GBA frame on
    /// its canvas, with an upscaler.
    fn upscaled(&self) -> bool {
        self.running != Upscaler::Off && self.fit == Fit::Canvas && self.size == (SRC_W, SRC_H)
    }

    fn build(&mut self, effect: ScreenEffect, lcd: LcdEffect, hires: bool) -> bool {
        if effect == ScreenEffect::CrtRoyale {
            // Its picture is shown through None; zfast-crt stands in
            // where it can't run.
            return self.build(ScreenEffect::ZfastCrt, lcd, hires)
                && self.build(ScreenEffect::None, lcd, hires);
        }
        let slot = &mut self.programs[program_slot(effect, lcd, hires)];
        if slot.is_none() {
            match GameProgram::new(effect, lcd, hires) {
                Ok(program) => *slot = Some(program),
                // Keep the current effect rather than draw nothing.
                Err(_) => return false,
            }
        }
        true
    }

    /// Sunlight Shimmer's light position, 0..1 over the picture.
    pub fn set_light(&mut self, x: f32, y: f32) {
        self.light = [x, y];
    }

    /// Dot Matrix colours, 0xRRGGBB: background, dots, then the lightest
    /// and darkest shade the game draws (they set how dark a dot is).
    pub fn set_dot_palette(&mut self, colours: [u32; 4]) {
        self.dot_palette = colours;
    }

    pub fn has_dot_background(&self) -> bool {
        self.dot_bg_pixels.is_some()
    }

    pub fn has_paper(&self) -> bool {
        self.paper_pixels.is_some()
    }

    /// Dot Matrix background grain, a square RGBA texture.
    pub fn set_dot_background(&mut self, size: u32, rgba: &[u8]) {
        let tex = crate::gl::texture(size, size, gl::LINEAR, gl::REPEAT, gl::RGBA, Some(rgba));
        unsafe { gl::DeleteTextures(1, &self.dot_bg) };
        self.dot_bg = tex;
        self.dot_bg_pixels = Some((size, rgba.to_vec()));
    }

    pub fn set_colour_correction(&mut self, enabled: bool) {
        self.colour_correct = enabled;
    }

    pub fn set_paper(&mut self, size: u32, rgba: &[u8]) {
        let tex = crate::gl::texture(size, size, gl::NEAREST, gl::REPEAT, gl::RGBA, Some(rgba));
        unsafe { gl::DeleteTextures(1, &self.paper) };
        self.paper = tex;
        self.paper_size = size as f32;
        self.paper_pixels = Some((size, rgba.to_vec()));
    }

    pub fn set_source_rect(&mut self, rect: [f32; 4]) {
        self.src = rect;
    }

    /// Where draw_still puts its picture: a fitted frame has no area of its
    /// own, and the last handheld game's was taken. None: the area.
    pub fn set_still_area(&mut self, area: Option<[f32; 4]>) { self.still = area; }

    pub fn still_area(&self) -> [f32; 4] { self.still.unwrap_or(self.area) }

    pub fn set_area(&mut self, area: [f32; 4]) {
        self.area = area;
    }

    pub fn set_fit(&mut self, fit: Fit) {
        self.fit = fit;
    }

    /// The game is drawn at any resolution (Nintendo 64), not pixel by pixel:
    /// the shaders' scanlines may be as many as the screen shows evenly.
    pub fn set_any_lines(&mut self, any: bool) { self.any_lines = any; }

    pub fn set_top(&mut self, top: bool) {
        self.top = top;
    }

    /// The picture inside a player's overlay hole (see Bounds), or the
    /// whole canvas again with None.
    pub fn set_bounds(&mut self, bounds: Option<([f32; 4], Align)>) {
        self.bounds = bounds;
    }

    /// Reallocate the game texture when a frame arrives at another size
    /// (a home console, SNES hi-res, a Mega Drive mode switch).
    fn resize(&mut self, w: u32, h: u32) {
        if self.size == (w, h) {
            return;
        }
        #[cfg(target_os = "android")]
        let format = gl::RGBA;
        #[cfg(not(target_os = "android"))]
        let format = gl::BGRA;
        let tex = crate::gl::texture(w, h, gl::NEAREST, gl::CLAMP_TO_EDGE, format, None);
        unsafe { gl::DeleteTextures(1, &self.game) };
        // Its name may come back for the new one: attached again.
        self.copy_tex = 0;
        self.game = tex;
        self.size = (w, h);
        #[cfg(target_os = "android")]
        self.rgba_upload.resize((w * h * 4) as usize, 0);
    }

    pub fn upload(&mut self, xrgb8888: &[u8]) {
        self.upload_sized(xrgb8888, (SRC_W, SRC_H));
    }

    pub fn upload_sized(&mut self, xrgb8888: &[u8], (w, h): (u32, u32)) {
        if w == 0 || h == 0 || xrgb8888.len() < (w * h * 4) as usize {
            return;
        }
        self.resize(w, h);
        if self.running != Upscaler::Off {
            // A GBA Video picture changes 8 to 12 times a second: the
            // upscaler runs only when it did.
            let frame = &xrgb8888[..(w * h * 4) as usize];
            if self.last_frame.as_slice() != frame {
                self.last_frame.clear();
                self.last_frame.extend_from_slice(frame);
                self.stale.set(true);
            }
        }
        self.serial = self.serial.wrapping_add(1);
        #[cfg(target_os = "android")]
        {
            // ES2 requires RGBA; the libretro frame arrives as XRGB8888
            // in little-endian B,G,R,X order. Conversion is still required,
            // but happens in a persistent buffer without heap churn.
            for (src, dst) in xrgb8888
                .chunks_exact(4)
                .zip(self.rgba_upload.chunks_exact_mut(4))
            {
                dst.copy_from_slice(&[src[2], src[1], src[0], 255]);
            }
        }
        #[cfg(target_os = "android")]
        let pixels = self.rgba_upload.as_ptr();
        #[cfg(not(target_os = "android"))]
        let pixels = xrgb8888.as_ptr();
        #[cfg(target_os = "android")]
        let format = gl::RGBA;
        #[cfg(not(target_os = "android"))]
        let format = gl::BGRA;
        unsafe {
            gl::BindTexture(gl::TEXTURE_2D, self.game);
            gl::PixelStorei(gl::UNPACK_ALIGNMENT, 1);
            gl::TexSubImage2D(
                gl::TEXTURE_2D,
                0,
                0,
                0,
                w as i32,
                h as i32,
                format,
                gl::UNSIGNED_BYTE,
                pixels as *const std::ffi::c_void,
            );
        }
    }

    /// The game's picture copied on the GPU from the framebuffer the core
    /// drew it in: `frame` in its corner, less `cut` (left, top, right,
    /// bottom). Nothing waits for the GPU, no pixel goes through the CPU.
    pub fn take_from(&mut self, fbo: u32, frame: (u32, u32), cut: [u32; 4], bottom_up: bool) {
        let ((fw, fh), [l, t, r, b]) = (frame, cut);
        if fbo == 0 || fw <= l + r || fh <= t + b { return; }
        let (w, h) = (fw - l - r, fh - t - b);
        self.resize(w, h);
        // Not compared with the last one: drawn again whatever it is.
        self.last_frame.clear();
        self.stale.set(true);
        self.serial = self.serial.wrapping_add(1);
        let (top, bottom) = if bottom_up { (fh - t, b) } else { (t, fh - b) };
        unsafe {
            if self.copy_fbo == 0 { gl::GenFramebuffers(1, &mut self.copy_fbo); }
            let scissor = gl::IsEnabled(gl::SCISSOR_TEST) == gl::TRUE;
            if scissor { gl::Disable(gl::SCISSOR_TEST); }
            gl::BindFramebuffer(gl::READ_FRAMEBUFFER, fbo);
            gl::ReadBuffer(gl::COLOR_ATTACHMENT0);
            gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, self.copy_fbo);
            if self.copy_tex != self.game {
                self.copy_tex = self.game;
                gl::FramebufferTexture2D(gl::DRAW_FRAMEBUFFER, gl::COLOR_ATTACHMENT0,
                    gl::TEXTURE_2D, self.game, 0);
                // The alpha a core leaves in its picture means nothing.
                gl::BindTexture(gl::TEXTURE_2D, self.game);
                gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_SWIZZLE_A, gl::ONE as i32);
            }
            gl::BlitFramebuffer(l as i32, top as i32, (fw - r) as i32, bottom as i32,
                0, 0, w as i32, h as i32, gl::COLOR_BUFFER_BIT, gl::NEAREST);
            gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
            if scissor { gl::Enable(gl::SCISSOR_TEST); }
        }
    }

    /// The game texture as it is, for the tests: its width, and its pixels
    /// (R, G, B, A) from the top line.
    #[cfg(any(test, feature = "test-support"))]
    pub fn game_pixels(&self) -> (u32, Vec<u8>) {
        let (w, h) = self.size;
        let mut pixels = vec![0; (w * h * 4) as usize];
        unsafe {
            let mut fbo = 0;
            gl::GenFramebuffers(1, &mut fbo);
            gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
            gl::FramebufferTexture2D(gl::FRAMEBUFFER, gl::COLOR_ATTACHMENT0, gl::TEXTURE_2D, self.game, 0);
            gl::PixelStorei(gl::PACK_ALIGNMENT, 1);
            gl::ReadPixels(0, 0, w as i32, h as i32, gl::RGBA, gl::UNSIGNED_BYTE, pixels.as_mut_ptr().cast());
            gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
            gl::DeleteFramebuffers(1, &fbo);
        }
        (w, pixels)
    }

    /// Where a fitted frame's picture is on the canvas (x, y, w, h in
    /// canvas units): what a finger or a HUD over the picture follows.
    /// None for the Game Boy Advance canvas (its own picture rect).
    pub fn game_rect(&self) -> Option<[f32; 4]> {
        if self.fit == Fit::Canvas { return None; }
        let (window, _, _, canvas) = self.live();
        let [wx, wy, ww, wh] = window;
        if ww <= 0.0 || wh <= 0.0 { return None; }
        let (cw, ch) = (canvas[2], canvas[3]);
        Some([-wx / ww * cw, -wy / wh * ch, cw / ww, ch / wh])
    }

    /// Picture rectangle for UI placement, also for the handheld canvas.
    /// Keep the older game_rect contract unchanged for PokeDaisy.
    pub fn hud_game_rect(&self) -> Option<[f32; 4]> {
        self.game_rect().or_else(|| {
            let [x,y,w,h] = self.area;
            (w > 0.0 && h > 0.0).then_some([x,y,w,h])
        })
    }

    /// What the live game draws with: source rect, texture size, picture
    /// and canvas rects.
    fn live(&self) -> ([f32; 4], (u32, u32), [f32; 4], [f32; 4]) {
        if self.fit != Fit::Canvas {
            // A home console frame fills the whole canvas through its fit window.
            let canvas = [0.0, 0.0, out_w() as f32, OUT_H as f32];
            let out = (canvas[2] * self.fbo_scale[0], canvas[3] * self.fbo_scale[1]);
            let window = match self.bounds {
                Some((bounds, align)) => fit_window_in(self.fit, self.size, out, bounds, align),
                None => {
                    let mut window = fit_window(self.fit, self.size, out);
                    if self.top && window[3] >= 1.0 { window[1] = 0.0; }
                    window
                }
            };
            return (window, self.size, WHOLE_TEXTURE, canvas);
        }
        let src = match self.effect {
            ScreenEffect::Grid => whole_scale_source(self.src, self.area, self.fbo_scale),
            _ => self.src,
        };
        (src, self.size, self.pic, self.area)
    }

    /// Draw the LCD Effect caches for the coming frame, before the frame's
    /// target is bound (switching targets mid-frame costs a small GPU a
    /// copy of the whole frame).
    pub fn prepare(&self, quad: &Quad) {
        let (src, size, pic, area) = self.live();
        self.run_royale(quad, src, size, area);
        self.run_user(quad, src, size, pic, area);
        let effect = self.shown(false);
        let (game, size) = self.own_lines(quad, effect, src, size, area);
        self.update_caches(quad, effect, game, src, size, pic, area, false);
    }

    #[allow(clippy::too_many_arguments)]
    fn update_caches(&self, quad: &Quad, effect: ScreenEffect, tex: gl::types::GLuint, src: [f32; 4],
                     size: (u32, u32), pic: [f32; 4], area: [f32; 4], still: bool)
                     -> crate::lcd_cache::CacheReadout {
        let (_, _, w, h) = screen_rect_in(area, self.power);
        let input = CacheInput {
            effect,
            lcd: self.lcd,
            tex,
            size,
            serial: if still { 0 } else { self.serial },
            pic,
            src,
            out: (w * self.fbo_scale[0], h * self.fbo_scale[1]),
            light: self.light,
        };
        self.caches.borrow_mut().update(quad, &input, still)
    }

    pub fn draw(&self, quad: &Quad) {
        let (src, size, pic, area) = self.live();
        let effect = self.shown(false);
        let (user, drawn, own_size) = self.user_pic.get();
        if user != 0 {
            let readout = self.update_caches(quad, effect, self.game, src, size, pic, area, false);
            let (_, _, w, h) = screen_rect_in(area, self.power);
            let shown = (w * self.fbo_scale[0], h * self.fbo_scale[1]);
            let window = Self::window_on_picture(src, Self::picture_crop(pic));
            // At the size it takes on screen: one texel per pixel. At its
            // own size: stretched, as the preset says.
            let window = if own_size { window } else { crate::royale::pixel_window(window, shown, drawn) };
            self.draw_program(effect, false, user, quad, window, drawn, WHOLE_TEXTURE, area, readout);
            return;
        }
        let (royale, view) = self.royale_pic.get();
        if self.effect == ScreenEffect::CrtRoyale && royale != 0 {
            let readout = self.update_caches(quad, effect, self.game, src, size, pic, area, false);
            let (_, _, w, h) = screen_rect_in(area, self.power);
            let shown = (w * self.fbo_scale[0], h * self.fbo_scale[1]);
            let window = crate::royale::pixel_window(src, shown, view);
            // Curvature bends crt-royale's finished picture: read between
            // its texels, or its mask's columns and rows skip one here and
            // there (dark seams).
            let filter = if self.crt[1] != 0.0 { gl::LINEAR } else { gl::NEAREST } as i32;
            unsafe {
                gl::BindTexture(gl::TEXTURE_2D, royale);
                gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, filter);
                gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, filter);
            }
            self.draw_program(effect, false, royale, quad, window, view, pic, area, readout);
            return;
        }
        if self.upscaled() {
            let hires = self.upscaled_picture(quad);
            if self.running == Upscaler::Bilinear {
                unsafe {
                    gl::BindTexture(gl::TEXTURE_2D, self.game);
                    gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as i32);
                    gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as i32);
                }
            }
            self.draw_hires(hires, quad, src);
            if self.running == Upscaler::Bilinear {
                unsafe {
                    gl::BindTexture(gl::TEXTURE_2D, self.game);
                    gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::NEAREST as i32);
                    gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::NEAREST as i32);
                }
            }
            return;
        }
        let (game, size) = self.own_lines(quad, effect, src, size, area);
        let readout = self.update_caches(quad, effect, game, src, size, pic, area, false);
        unsafe { gl::BindTexture(gl::TEXTURE_2D, game) };
        self.draw_program(effect, false, game, quad, src, size, pic, area, readout);
    }

    /// The game's texture as `effect` reads it, and its size: the console's own
    /// lines for a shader with scanlines, whatever the game was drawn at.
    fn own_lines(&self, quad: &Quad, effect: ScreenEffect, src: [f32; 4], size: (u32, u32), area: [f32; 4])
                 -> (gl::types::GLuint, (u32, u32)) {
        if !effect.scanlines() || self.fit == Fit::Canvas { return (self.game, size); }
        // How high the whole picture is on screen, in its pixels.
        let drawn = if self.any_lines && src[3] > 0.0 { area[3] * self.fbo_scale[1] / src[3] } else { 0.0 };
        self.caches.borrow_mut().lines(quad, self.game, size, self.serial, drawn).unwrap_or((self.game, size))
    }

    /// The upscaled picture, made again when the frame changed.
    fn upscaled_picture(&self, quad: &Quad) -> gl::types::GLuint {
        let Some(chain) = &self.chain else { return self.game };
        if self.stale.get() || self.hires.get() == 0 {
            self.hires.set(chain.run(self.game, quad));
            self.stale.set(false);
            self.chain_runs.set(self.chain_runs.get() + 1);
        }
        self.hires.get()
    }

    fn draw_hires(&self, hires: gl::types::GLuint, quad: &Quad, src: [f32; 4]) {
        let effect = self.shown(false);
        let cache = self.update_caches(quad, effect, self.game, src, self.size, self.pic, self.area, false);
        if self.programs[program_slot(effect, self.lcd, true)].is_none() {
            self.draw_program(effect, false, self.game, quad, src, self.size, self.pic, self.area, cache);
            return;
        }
        unsafe {
            gl::ActiveTexture(gl::TEXTURE0 + HIRES_UNIT);
            gl::BindTexture(gl::TEXTURE_2D, hires);
            gl::ActiveTexture(gl::TEXTURE0);
        }
        self.draw_program(effect, true, self.game, quad, src, self.size, self.pic, self.area, cache);
    }

    pub fn draw_still(&self, tex: gl::types::GLuint, quad: &Quad) {
        let (src, size, pic, area) = (WHOLE_TEXTURE, (SRC_W, SRC_H), self.pic, self.still_area());
        let effect = self.shown(true);
        let readout = self.update_caches(quad, effect, tex, src, size, pic, area, true);
        self.draw_program(effect, false, tex, quad, src, size, pic, area, readout);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_program(&self, effect: ScreenEffect, hires: bool, tex: gl::types::GLuint, quad: &Quad,
                    src: [f32; 4], size: (u32, u32), pic: [f32; 4], area: [f32; 4],
                    cache: crate::lcd_cache::CacheReadout) {
        let Some(p) = &self.programs[program_slot(effect, self.lcd, hires)] else { return };
        let [bg, dots, light, dark] = self.dot_palette.map(rgb);
        let (x, y, w, h) = screen_rect_in(area, self.power);
        unsafe {
            gl::UseProgram(p.prog);
            gl::Uniform2f(p.u_src, size.0 as f32, size.1 as f32);
            gl::Uniform4f(p.u_rect, x, y, w, h);
            gl::Uniform4f(p.u_uv, src[0], src[1], src[2], src[3]);
            gl::Uniform1f(p.u_bright, screen_brightness(self.power));
            // A player's shader drew the picture: its colours stay.
            let user = tex != 0 && tex == self.user_pic.get().0;
            gl::Uniform1f(
                p.u_colour_correct,
                if self.colour_correct && !user { 1.0 } else { 0.0 },
            );
            gl::Uniform1f(p.u_paper_size, self.paper_size);
            gl::Uniform2f(p.u_fbo, self.fbo_scale[0], self.fbo_scale[1]);
            gl::Uniform4f(p.u_pic, pic[0], pic[1], pic[2], pic[3]);
            gl::Uniform4f(p.u_pt_geo, cache.geo[0], cache.geo[1], cache.geo[2], cache.geo[3]);
            gl::Uniform2f(p.u_pt_r, cache.radius[0], cache.radius[1]);
            gl::Uniform3f(p.u_dm_fg, dots[0], dots[1], dots[2]);
            gl::Uniform3f(p.u_dm_bgc, bg[0], bg[1], bg[2]);
            gl::Uniform2f(p.u_dm_lum, luma(light), luma(dark));
            gl::Uniform1f(p.u_cached, if cache.cached { 1.0 } else { 0.0 });
            // Vignette and Curvature stay out of a player's shader.
            let crt = if user { [0.0, 0.0] } else { self.crt };
            gl::Uniform1f(p.u_vignette, crt[0]);
            gl::Uniform1f(p.u_curve, crt[1]);
            self.caches.borrow().bind(effect);
            gl::ActiveTexture(gl::TEXTURE2);
            gl::BindTexture(gl::TEXTURE_2D, self.dot_bg);
            gl::ActiveTexture(gl::TEXTURE1);
            gl::BindTexture(gl::TEXTURE_2D, self.paper);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, tex);
        }
        quad.draw();
    }
}

/// The largest 3:2 rect centred on the canvas: the whole canvas on a 3:2
/// panel, full height on a wider one, full width on a narrower one.
pub fn default_area() -> [f32; 4] {
    let (cw, ch) = (out_w() as f32, OUT_H as f32);
    let s = (cw / SRC_W as f32).min(ch / SRC_H as f32);
    let (w, h) = (SRC_W as f32 * s, SRC_H as f32 * s);
    [(cw - w) / 2.0, (ch - h) / 2.0, w, h]
}

fn whole_scale_source(src: [f32; 4], area: [f32; 4], fbo: [f32; 2]) -> [f32; 4] {
    let (x, w) = whole_scale(src[0], src[2], SRC_W as f32, area[2] * fbo[0]);
    let (y, h) = whole_scale(src[1], src[3], SRC_H as f32, area[3] * fbo[1]);
    [x, y, w, h]
}

fn whole_scale(at: f32, len: f32, texels: f32, out: f32) -> (f32, f32) {
    let shown = len * texels;
    let scale = (out / shown).ceil();
    let trim = scale * shown - out;
    if trim >= 0.1 * shown {
        return (at, len);
    }
    let top = (trim / 2.0).floor();
    (at + top / scale / texels, out / scale / texels)
}

impl Drop for GamePass {
    fn drop(&mut self) {
        if self.context_lost {
            if let Some(chain) = self.chain.as_mut() { chain.forget(); }
            if let Some(royale) = self.royale.get_mut() { royale.forget(); }
            if let Some(user) = self.user.get_mut() { user.forget(); }
            return;
        }
        if let Some(chain) = self.chain.as_mut() { chain.release(); }
        if let Some(royale) = self.royale.get_mut() { royale.release(); }
        if let Some(user) = self.user.get_mut() { user.release(); }
        unsafe {
            gl::DeleteTextures(1, &self.game);
            if self.copy_fbo != 0 { gl::DeleteFramebuffers(1, &self.copy_fbo); }
            gl::DeleteTextures(1, &self.paper);
            gl::DeleteTextures(1, &self.dot_bg);
            for program in self.programs.iter().flatten() {
                gl::DeleteProgram(program.prog);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_effect_gets_its_own_constant_mode() {
        for effect in [ScreenEffect::None, ScreenEffect::ZfastLcd, ScreenEffect::SharpBilinear,
                       ScreenEffect::DotMatrix, ScreenEffect::XbrLv2, ScreenEffect::DotMatrixColour] {
            let frag = game_frag(effect, LcdEffect::SunlightShimmer, false);
            assert!(!frag.contains("uniform float u_mode;"));
            assert!(frag.contains(&format!("const float u_mode = {:.1};", effect.mode())));
            assert!(frag.starts_with("#define LCD_FX 2\n"));
        }
        assert_eq!(EFFECTS, 27);
        assert_eq!(program_slot(ScreenEffect::CrtRoyale, LcdEffect::SunlightShimmer, true),
                   EFFECTS * LCD_EFFECTS * 2 - 1);
        assert!(game_frag(ScreenEffect::Lcd3x, LcdEffect::Off, true).contains("#define HIRES 1\n"));
    }

    #[test]
    fn original_ratio_pillarboxes_a_4_3_picture_on_3_2() {
        let [x, y, w, h] = fit_window(Fit::Aspect(4.0 / 3.0), (256, 224), (960.0, 640.0));
        assert!((h - 1.0).abs() < 1e-6 && y.abs() < 1e-6);
        // 853.3 of 960 columns show the picture.
        assert!((w - 960.0 / (640.0 * 4.0 / 3.0)).abs() < 1e-5);
        assert!((x + w / 2.0 - 0.5).abs() < 1e-6);
    }

    #[test]
    fn overscale_takes_the_next_whole_multiple_and_cuts_the_edges() {
        // SNES at 8:7 on the Retroid Pocket Classic: x5, 1280x1120.
        let [x, y, w, h] = fit_window(Fit::Overscale(256.0 / 224.0), (256, 224), (1240.0, 1080.0));
        assert!((1080.0 / h - 1120.0).abs() < 1e-2 && (1240.0 / w - 1280.0).abs() < 1e-2);
        assert!(x > 0.0 && y > 0.0, "the window crops the picture");
        // The same picture size for a hi-res interlaced frame.
        let [_, _, w2, h2] = fit_window(Fit::Overscale(256.0 / 224.0), (512, 448), (1240.0, 1080.0));
        assert!((w - w2).abs() < 1e-6 && (h - h2).abs() < 1e-6);
        // NES on a 720x720 square: x3, 768x720.
        let [_, _, w, h] = fit_window(Fit::Overscale(256.0 / 240.0), (256, 240), (720.0, 720.0));
        assert!((720.0 / w - 768.0).abs() < 1e-2 && (720.0 / h - 720.0).abs() < 1e-2);
    }

    #[test]
    fn smart_integer_limits_native_crop_on_both_axes() {
        let rpc = (1240.0, 1080.0);
        assert_eq!(smart_integer_size((256, 224), 8.0 / 7.0, rpc, 4.0), (1280.0, 1120.0));
        assert_eq!(smart_integer_size((144, 224), 9.0 / 14.0, rpc, 4.0), (720.0, 1120.0));
        assert_eq!(smart_integer_size((248, 224), 248.0 / 224.0, rpc, 4.0), (1240.0, 1120.0));
        assert_eq!(smart_integer_size((256, 224), 8.0 / 7.0, (720.0, 720.0), 4.0), (512.0, 448.0));
        assert_eq!(smart_integer_size((240, 160), 1.5, (960.0, 640.0), 4.0), (960.0, 640.0));
        assert_eq!(smart_integer_size((160, 144), 10.0 / 9.0, rpc, 4.0), (1120.0, 1008.0));
        assert_eq!(smart_integer_size((256, 224), 8.0 / 7.0, (1239.0, 1080.0), 4.0), (1024.0, 896.0));
        // Home consoles: up to 8 per edge, their overscan. The RG Rotate's
        // 720 width shows 240 of 256 columns at 3x, as before 3.0.1; the
        // KONKR's 640 lines 219 of 224 (SNES and Mega Drive at 3x).
        let (w, h) = smart_integer_size((256, 224), 8.0 / 7.0, (720.0, 720.0), 8.0);
        assert!((w - 768.0).abs() < 0.01 && h == 672.0, "{w}x{h}");
        assert_eq!(smart_integer_size((256, 224), 4.0 / 3.0, (960.0, 640.0), 8.0).1, 672.0);
        assert_eq!(smart_integer_size((256, 224), 8.0 / 7.0, rpc, 8.0), (1280.0, 1120.0));
        assert_eq!(smart_integer_size((320, 224), 4.0 / 3.0, rpc, 8.0).1, 896.0, "27 columns: too many");
        let fit = Fit::SmartInteger(8.0 / 7.0, (256, 224), 4.0);
        assert_eq!(fit_window(fit, (256, 224), rpc), fit_window(fit, (512, 448), rpc));
    }

    #[test]
    fn integer_keeps_whole_line_multiples() {
        // 224 lines on a 640-line panel: twice, 448 lines tall.
        let [_, _, _, h] = fit_window(Fit::Integer(4.0 / 3.0), (256, 224), (960.0, 640.0));
        assert!((640.0 / h - 448.0).abs() < 1e-3);
        // A hi-res interlaced frame keeps the same picture size.
        let [_, _, _, h2] = fit_window(Fit::Integer(4.0 / 3.0), (512, 448), (960.0, 640.0));
        assert!((h - h2).abs() < 1e-6);
    }

    #[test]
    fn stretch_and_canvas_show_the_whole_texture() {
        assert_eq!(fit_window(Fit::Stretch, (320, 224), (960.0, 640.0)), WHOLE_TEXTURE);
        assert_eq!(fit_window(Fit::Canvas, (240, 160), (960.0, 640.0)), WHOLE_TEXTURE);
    }

    /// The picture's screen rect (share of the screen) a window shows.
    fn shown(window: [f32; 4]) -> [f32; 4] {
        let [x, y, w, h] = window;
        [-x / w, -y / h, 1.0 / w, 1.0 / h]
    }

    #[test]
    fn a_picture_goes_in_its_overlay_hole() {
        let close = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4);
        // A 4:3 hole in the top three quarters of a 3:2 screen.
        let hole = [1.0 / 6.0, 0.0, 2.0 / 3.0, 0.75];
        let out = (960.0, 640.0);
        let got = shown(fit_window_in(Fit::Aspect(4.0 / 3.0), (256, 224), out, hole, Align::Top));
        assert!(close(got, hole), "{got:?}");
        // Stretch fills the hole whatever its shape.
        let got = shown(fit_window_in(Fit::Stretch, (256, 224), out, [0.1, 0.2, 0.5, 0.3], Align::Middle));
        assert!(close(got, [0.1, 0.2, 0.5, 0.3]), "{got:?}");
        // A narrower picture is centred across; at the bottom when asked.
        let got = shown(fit_window_in(Fit::Aspect(1.0), (256, 224), out, [0.0, 0.0, 1.0, 1.0], Align::Bottom));
        assert!(close(got, [1.0 / 6.0, 0.0, 2.0 / 3.0, 1.0]), "{got:?}");
        let got = shown(fit_window_in(Fit::Aspect(2.0), (256, 224), out, [0.0, 0.0, 1.0, 1.0], Align::Bottom));
        assert!(close(got, [0.0, 0.25, 1.0, 0.75]), "{got:?}");
        // Integer: whole multiples of 224 lines in a 480-pixel hole -> 2x.
        let got = shown(fit_window_in(Fit::Integer(8.0 / 7.0), (256, 224), out, [0.0, 0.0, 1.0, 0.75], Align::Top));
        assert!((got[3] * 640.0 - 448.0).abs() < 0.01, "{got:?}");
        // Never cut inside a hole: an overscale too big falls back to the shape.
        let got = shown(fit_window_in(Fit::Overscale(8.0 / 7.0), (256, 224), out, [0.0, 0.0, 1.0, 0.5], Align::Middle));
        assert!(got[3] <= 0.5 + 1e-4 && got[1] >= -1e-4, "{got:?}");
    }
}
