//! A player's own shader from the slot. folder (3.2.3): libretro's GLSL
//! format (.glsl, and the passes of a .glslp preset), run the way
//! RetroArch's gl driver runs them: the same uniforms, attributes, pass
//! sizes and version line, so a shader made for RetroArch works as it is.
//!
//! The game picture alone (a Game Boy's 160x144 cut out of its 240x160
//! frame) is copied first: that copy is the Original every pass may read,
//! and the earlier frames (Prev..Prev6) are older copies. The last pass
//! draws the picture at the size it takes on screen, and the game pass
//! shows it as it is, as with crt-royale.
//!
//! Needs OpenGL ES 3 (render targets of any size, sRGB and float ones).

use std::ffi::CString;

/// How a pass sizes its target on one axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScaleKind {
    /// Its input's size times the factor.
    Source,
    /// The picture's size on screen times the factor.
    Viewport,
    /// The factor in pixels.
    Absolute,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub kind: ScaleKind,
    pub factor: f32,
}

/// How a pass reads past its input's edges (wrap_modeN).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wrap {
    /// RetroArch's clamp_to_border: OpenGL ES 3.0 has no border, so its
    /// edge, as RetroArch's GLES builds.
    #[default]
    Border,
    Edge,
    Repeat,
    Mirrored,
}

impl Wrap {
    pub fn parse(value: &str) -> Wrap {
        match value.trim().to_ascii_lowercase().as_str() {
            "clamp_to_edge" => Wrap::Edge,
            "repeat" => Wrap::Repeat,
            "mirrored_repeat" => Wrap::Mirrored,
            _ => Wrap::Border,
        }
    }

    fn gl(self) -> gl::types::GLenum {
        match self {
            Wrap::Border | Wrap::Edge => gl::CLAMP_TO_EDGE,
            Wrap::Repeat => gl::REPEAT,
            Wrap::Mirrored => gl::MIRRORED_REPEAT,
        }
    }
}

/// One pass: its source and what the preset says about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserPass {
    /// The whole .glsl file (vertex and fragment, #if defined(VERTEX)).
    pub source: String,
    /// filter_linearN: how it reads its input (None: nearest, RetroArch's
    /// default with Bilinear Filtering off).
    pub linear: Option<bool>,
    pub wrap: Wrap,
    /// scale_type / scale per axis; None: its input's size, the
    /// picture's on screen for the last pass.
    pub scale: Option<(Scale, Scale)>,
    pub float: bool,
    pub srgb: bool,
    pub alias: Option<String>,
    pub mipmap: bool,
    pub frame_count_mod: u32,
}

/// A preset's lookup texture (textures = "...").
#[derive(Clone, Debug, PartialEq)]
pub struct UserLut {
    pub name: String,
    pub size: (u32, u32),
    pub rgba: Vec<u8>,
    pub linear: bool,
    pub wrap: Wrap,
    pub mipmap: bool,
}

/// A player's shader, ready to compile.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserShader {
    pub passes: Vec<UserPass>,
    pub luts: Vec<UserLut>,
    /// The preset's own parameter values, over each #pragma parameter's
    /// default.
    pub parameters: Vec<(String, f32)>,
    /// filter_linearN past the last pass: how a last pass drawn at its own
    /// size is stretched to the screen.
    pub final_linear: Option<bool>,
}

/// Each `#pragma parameter NAME "Label" default min max [step]` in a
/// source: its name and default.
pub fn pragma_parameters(source: &str) -> Vec<(String, f32)> {
    let mut out = Vec::new();
    for line in source.lines() {
        let Some(rest) = parameter_rest(line.trim()) else { continue };
        let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        if name.is_empty() { continue; }
        let after = &rest[name.len()..];
        // The label is quoted; the numbers follow it.
        let numbers = match (after.find('"'), after.rfind('"')) {
            (Some(a), Some(b)) if b > a => &after[b + 1..],
            _ => after,
        };
        let Some(default) = numbers.split_whitespace().next().and_then(|v| v.parse::<f32>().ok()) else { continue };
        if !out.iter().any(|(n, _)| *n == name) {
            out.push((name, default));
        }
    }
    out
}

/// The version line RetroArch's gl driver gives a source, and the source
/// without its own #version line. A `#version` of 130 and up becomes
/// ES 3's on OpenGL ES, none (or below 130) GLSL ES 1.00's.
fn version_and_body(source: &str, es: bool) -> (String, String) {
    let mut version = None;
    let mut body = String::with_capacity(source.len());
    let mut extensions = String::new();
    for line in source.lines() {
        let t = line.trim_start();
        // Before anything else, as GLSL wants (slot.'s defines come first).
        if t.starts_with("#extension") {
            extensions.push_str(t);
            extensions.push('\n');
            body.push('\n');
            continue;
        }
        // RetroArch blanks its parameter lines before compiling: their
        // quoted labels are refused by strict compilers (Mali).
        if is_parameter_line(t) {
            body.push('\n');
            continue;
        }
        if version.is_none() {
            if let Some(rest) = t.strip_prefix("#version") {
                let n: String = rest.trim_start().chars().take_while(char::is_ascii_digit).collect();
                version = Some(n.parse::<u32>().unwrap_or(100));
                body.push('\n');
                continue;
            }
        }
        body.push_str(line);
        body.push('\n');
    }
    let line = if es {
        match version {
            Some(v) if (130..330).contains(&v) => "#version 300 es\n",
            Some(330) => "#version 310 es\n",
            Some(v) if v > 330 => "#version 320 es\n",
            _ => "#version 100\n",
        }
    } else {
        // Desktop GL (the tests): a core profile.
        "#version 330 core\n"
    };
    (format!("{line}{extensions}"), body)
}

/// What follows `parameter` on a `#pragma parameter` line (spaces allowed
/// after the `#`), or None for any other line.
fn parameter_rest(trimmed: &str) -> Option<&str> {
    let rest = trimmed.strip_prefix('#')?.trim_start().strip_prefix("pragma")?;
    if !rest.starts_with(char::is_whitespace) { return None; }
    Some(rest.trim_start().strip_prefix("parameter")?.trim_start())
}

fn is_parameter_line(trimmed: &str) -> bool { parameter_rest(trimmed).is_some() }

/// A source's leading #extension lines, and the rest.
fn split_extensions(src: &str) -> (&str, &str) {
    let mut at = 0;
    for line in src.split_inclusive('\n') {
        if !line.trim_start().starts_with("#extension") { break; }
        at += line.len();
    }
    src.split_at(at)
}

const DEFINES: &str = "#define PARAMETER_UNIFORM\n#define _HAS_ORIGINALASPECT_UNIFORMS\n";

/// The vertex and fragment sources of a pass, as RetroArch builds them,
/// with `es` the context's kind and `aliases` every pass's alias.
pub(crate) fn stage_sources(source: &str, es: bool, aliases: &[String]) -> (String, String) {
    let (version, body) = version_and_body(source, es);
    let alias_defines: String = aliases.iter().map(|a| format!("#define {a}_ALIAS\n")).collect();
    // GLSL ES 1.00 has fwidth and dFdx only through an extension most
    // drivers give without asking; Mesa asks.
    let derivatives = if version.starts_with("#version 100") && !version.contains("standard_derivatives")
        && ["fwidth", "dFdx", "dFdy"].iter().any(|f| body.contains(f)) {
        "#extension GL_OES_standard_derivatives : enable\n"
    } else { "" };
    (format!("{version}#define VERTEX\n{DEFINES}{alias_defines}{body}"),
     format!("{version}{derivatives}#define FRAGMENT\n{DEFINES}{alias_defines}{body}"))
}

/// The same frame names RetroArch looks for, with its "ruby" prefix too.
const PREFIXES: [&str; 2] = ["", "ruby"];

/// The textures a pass may read, by where they come from.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Frame {
    Original,
    /// The output of pass N (0-based).
    Pass(usize),
    /// The Original N+1 frames ago (Prev = 0).
    Prev(usize),
}

/// The history RetroArch keeps: Prev, Prev1..Prev6.
const PREV_FRAMES: usize = 7;

/// A frame's three uniforms in a program (sampler, TextureSize, InputSize).
struct FrameUniforms {
    frame: Frame,
    texture: gl::types::GLint,
    texture_size: gl::types::GLint,
    input_size: gl::types::GLint,
}

/// The frame names program `p` (0-based) may read, as RetroArch names
/// them: Orig, PassPrev{p+1}, Pass{i+1}, PassPrev{p-i}, aliases, Prev*.
fn frame_names(p: usize, aliases: &[Option<String>]) -> Vec<(String, Frame)> {
    let pass = p + 1;
    let mut names = vec![("Orig".to_owned(), Frame::Original)];
    if pass > 1 {
        names.push((format!("PassPrev{pass}"), Frame::Original));
    }
    for i in 0..p {
        names.push((format!("Pass{}", i + 1), Frame::Pass(i)));
        names.push((format!("PassPrev{}", pass - (i + 1)), Frame::Pass(i)));
        if let Some(alias) = aliases.get(i).and_then(Option::as_ref) {
            names.push((alias.clone(), Frame::Pass(i)));
        }
    }
    names.push(("Prev".to_owned(), Frame::Prev(0)));
    for i in 1..PREV_FRAMES {
        names.push((format!("Prev{i}"), Frame::Prev(i)));
    }
    names
}

fn location(prog: gl::types::GLuint, name: &str) -> gl::types::GLint {
    for prefix in PREFIXES {
        let at = crate::gl::uniform_location(prog, &format!("{prefix}{name}"));
        if at >= 0 { return at; }
    }
    -1
}

struct Target {
    tex: gl::types::GLuint,
    fbo: gl::types::GLuint,
    size: (u32, u32),
}

const SRGB8_ALPHA8: gl::types::GLenum = 0x8C43;
const FRAMEBUFFER_SRGB: gl::types::GLenum = 0x8DB9;

/// How a texture is read: by the pass that takes it as its input.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sampling {
    linear: bool,
    wrap: Wrap,
    mipmap: bool,
}

fn sample(tex: gl::types::GLuint, s: Sampling) {
    let mag = if s.linear { gl::LINEAR } else { gl::NEAREST };
    let min = match (s.mipmap, s.linear) {
        (true, true) => gl::LINEAR_MIPMAP_LINEAR,
        (true, false) => gl::NEAREST_MIPMAP_NEAREST,
        (false, _) => mag,
    };
    unsafe {
        gl::BindTexture(gl::TEXTURE_2D, tex);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, min as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, mag as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, s.wrap.gl() as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, s.wrap.gl() as i32);
    }
}

/// A render target: RGBA8, sRGB or half float as the pass asks, RGBA8
/// where this context can't render to that.
fn target(size: (u32, u32), srgb: bool, float: bool) -> Option<Target> {
    let tries: &[(gl::types::GLenum, gl::types::GLenum)] = match (float, srgb) {
        (true, _) => &[(gl::RGBA16F, gl::HALF_FLOAT), (gl::RGBA8, gl::UNSIGNED_BYTE)],
        (false, true) => &[(SRGB8_ALPHA8, gl::UNSIGNED_BYTE), (gl::RGBA8, gl::UNSIGNED_BYTE)],
        (false, false) => &[(gl::RGBA8, gl::UNSIGNED_BYTE)],
    };
    for &(format, kind) in tries {
        unsafe {
            let mut tex = 0;
            gl::GenTextures(1, &mut tex);
            gl::BindTexture(gl::TEXTURE_2D, tex);
            gl::TexImage2D(gl::TEXTURE_2D, 0, format as i32, size.0 as i32, size.1 as i32, 0,
                gl::RGBA, kind, std::ptr::null());
            for (name, value) in [(gl::TEXTURE_MIN_FILTER, gl::NEAREST), (gl::TEXTURE_MAG_FILTER, gl::NEAREST),
                                  (gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE), (gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE)] {
                gl::TexParameteri(gl::TEXTURE_2D, name, value as i32);
            }
            let mut fbo = 0;
            gl::GenFramebuffers(1, &mut fbo);
            gl::BindFramebuffer(gl::FRAMEBUFFER, fbo);
            gl::FramebufferTexture2D(gl::FRAMEBUFFER, gl::COLOR_ATTACHMENT0, gl::TEXTURE_2D, tex, 0);
            let done = gl::CheckFramebufferStatus(gl::FRAMEBUFFER) == gl::FRAMEBUFFER_COMPLETE;
            while gl::GetError() != gl::NO_ERROR {}
            let made = Target { tex, fbo, size };
            if done { return Some(made); }
            drop_target(&made);
        }
    }
    None
}

fn drop_target(t: &Target) {
    unsafe {
        gl::DeleteFramebuffers(1, &t.fbo);
        gl::DeleteTextures(1, &t.tex);
    }
}

fn compile(kind: gl::types::GLenum, src: &str) -> Result<gl::types::GLuint, String> {
    let csrc = CString::new(src).map_err(|_| "a nul byte in the shader".to_owned())?;
    unsafe {
        let id = gl::CreateShader(kind);
        gl::ShaderSource(id, 1, &csrc.as_ptr(), std::ptr::null());
        gl::CompileShader(id);
        let mut ok = 0;
        gl::GetShaderiv(id, gl::COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let log = info_log(id, false);
            gl::DeleteShader(id);
            return Err(log);
        }
        Ok(id)
    }
}

fn info_log(id: gl::types::GLuint, program: bool) -> String {
    let mut len = 0;
    let mut buf = vec![0u8; 1024];
    unsafe {
        if program {
            gl::GetProgramInfoLog(id, buf.len() as i32, &mut len, buf.as_mut_ptr() as *mut _);
        } else {
            gl::GetShaderInfoLog(id, buf.len() as i32, &mut len, buf.as_mut_ptr() as *mut _);
        }
    }
    buf.truncate(len.max(0) as usize);
    let log = String::from_utf8_lossy(&buf).trim().to_owned();
    if log.is_empty() { "no log".into() } else { log }
}

/// Links a pass, VertexCoord at 0 (a desktop context wants attribute 0
/// in use).
fn link(vert: &str, frag: &str) -> Result<gl::types::GLuint, String> {
    let vs = compile(gl::VERTEX_SHADER, vert)?;
    let fs = match compile(gl::FRAGMENT_SHADER, frag) {
        Ok(fs) => fs,
        Err(e) => { unsafe { gl::DeleteShader(vs) }; return Err(e); }
    };
    unsafe {
        let p = gl::CreateProgram();
        gl::AttachShader(p, vs);
        gl::AttachShader(p, fs);
        let name = CString::new("VertexCoord").unwrap();
        gl::BindAttribLocation(p, 0, name.as_ptr());
        gl::LinkProgram(p);
        gl::DeleteShader(vs);
        gl::DeleteShader(fs);
        let mut ok = 0;
        gl::GetProgramiv(p, gl::LINK_STATUS, &mut ok);
        if ok == 0 {
            let log = info_log(p, true);
            gl::DeleteProgram(p);
            return Err(log);
        }
        Ok(p)
    }
}

/// A pass's program and what it binds.
struct Pass {
    prog: gl::types::GLuint,
    spec: UserPass,
    mvp: gl::types::GLint,
    texture: gl::types::GLint,
    input_size: gl::types::GLint,
    texture_size: gl::types::GLint,
    output_size: gl::types::GLint,
    final_size: gl::types::GLint,
    frame_count: gl::types::GLint,
    frame_direction: gl::types::GLint,
    aspect: [gl::types::GLint; 2],
    frames: Vec<FrameUniforms>,
    luts: Vec<(usize, gl::types::GLint)>,
    parameters: Vec<(gl::types::GLint, f32)>,
    /// Attributes fed the quad's corners (VertexCoord, every *TexCoord),
    /// and those held at white (COLOR).
    corners: Vec<gl::types::GLuint>,
    white: Vec<gl::types::GLuint>,
    out: Option<Target>,
}

const CORNERS: [f32; 8] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0];

/// RetroArch's MVPMatrix for its passes: 0..1 onto the whole target.
const MVP: [f32; 16] = [2.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, -1.0, -1.0, 0.0, 1.0];

const COPY_VERT: &str = "in vec2 a_pos;\nout vec2 v_uv;\nuniform vec4 u_crop;\n\
    void main() { v_uv = u_crop.xy + a_pos * u_crop.zw; gl_Position = vec4(a_pos * 2.0 - 1.0, 0.0, 1.0); }\n";
const COPY_FRAG: &str = "in vec2 v_uv;\nout vec4 o_colour;\nuniform sampler2D u_tex;\n\
    void main() { o_colour = vec4(texture(u_tex, v_uv).rgb, 1.0); }\n";

/// The largest target side.
const MAX_SIDE: u32 = 4096;

/// A player's shader on this context: its programs, built once, and
/// targets sized for one picture and one screen size.
pub(crate) struct UserChain {
    passes: Vec<Pass>,
    luts: Vec<(gl::types::GLuint, (u32, u32))>,
    copy: gl::types::GLuint,
    copy_crop: gl::types::GLint,
    copy_tex: gl::types::GLint,
    /// The Original and the earlier ones, newest at `newest`.
    history: Vec<Target>,
    newest: usize,
    /// How many earlier frames a pass reads (0: none).
    prev_wanted: usize,
    vbo: gl::types::GLuint,
    vao: gl::types::GLuint,
    picture: (u32, u32),
    view: (u32, u32),
    final_linear: Option<bool>,
    runs: u64,
}

impl UserChain {
    /// Compiles every pass, or says why one doesn't.
    pub fn new(shader: &UserShader) -> Result<UserChain, String> {
        if shader.passes.is_empty() {
            return Err("no pass".into());
        }
        let es = crate::gl::es();
        let mut chain = UserChain {
            passes: Vec::new(), luts: Vec::new(), copy: 0, copy_crop: -1, copy_tex: -1,
            history: Vec::new(), newest: 0, prev_wanted: 0, vbo: 0, vao: 0,
            picture: (0, 0), view: (0, 0), final_linear: shader.final_linear, runs: 0,
        };
        let head = crate::upscale::version_line();
        match crate::gl::program(&format!("{head}{COPY_VERT}"), &format!("{head}{COPY_FRAG}")) {
            Ok(p) => {
                chain.copy = p;
                chain.copy_crop = crate::gl::uniform_location(p, "u_crop");
                chain.copy_tex = crate::gl::uniform_location(p, "u_tex");
            }
            Err(e) => return Err(format!("{e:?}")),
        }
        let aliases: Vec<String> = shader.passes.iter().filter_map(|p| p.alias.clone()).collect();
        let alias_at: Vec<Option<String>> = shader.passes.iter().map(|p| p.alias.clone()).collect();
        let mut defaults: Vec<(String, f32)> = Vec::new();
        for pass in &shader.passes {
            for (name, value) in pragma_parameters(&pass.source) {
                if !defaults.iter().any(|(n, _)| *n == name) { defaults.push((name, value)); }
            }
        }
        for (name, value) in &shader.parameters {
            match defaults.iter_mut().find(|(n, _)| n == name) {
                Some(slot) => slot.1 = *value,
                None => defaults.push((name.clone(), *value)),
            }
        }
        for (i, spec) in shader.passes.iter().enumerate() {
            let (vert, frag) = stage_sources(&spec.source, es, &aliases);
            let prog = match link(&vert, &frag) {
                Ok(p) => p,
                // GLSL ES 1.00 shaders written with ES 3's words, or the
                // other way round: the other version once.
                Err(first) if es => {
                    let other = if vert.starts_with("#version 100") { "#version 300 es\n" } else { "#version 100\n" };
                    // ES 3 wants a float precision before the first vec4
                    // (FragColor, declared ahead of the shader's own).
                    let precision = if other.contains("300") { "precision highp float;\nprecision highp int;\n" } else { "" };
                    let swap = |s: &str, fragment: bool| {
                        let rest = &s[s.find('\n').map_or(0, |n| n + 1)..];
                        // The #extension lines stay first.
                        let (ext, rest) = split_extensions(rest);
                        format!("{other}{ext}{}{rest}", if fragment { precision } else { "" })
                    };
                    match link(&swap(&vert, false), &swap(&frag, true)) {
                        Ok(p) => p,
                        Err(second) => {
                            chain.release();
                            let _ = second;
                            return Err(format!("pass {}: {first}", i + 1));
                        }
                    }
                }
                Err(e) => { chain.release(); return Err(format!("pass {}: {e}", i + 1)); }
            };
            chain.passes.push(Self::pass(prog, spec, i, &alias_at, shader, &defaults));
        }
        chain.prev_wanted = chain.passes.iter().flat_map(|p| &p.frames)
            .filter_map(|f| match f.frame { Frame::Prev(n) => Some(n + 1), _ => None })
            .max().unwrap_or(0);
        for lut in &shader.luts {
            chain.luts.push((Self::lut_texture(lut), lut.size));
        }
        unsafe {
            gl::GenBuffers(1, &mut chain.vbo);
            gl::BindBuffer(gl::ARRAY_BUFFER, chain.vbo);
            gl::BufferData(gl::ARRAY_BUFFER, std::mem::size_of_val(&CORNERS) as isize,
                CORNERS.as_ptr() as *const _, gl::STATIC_DRAW);
            if !es { gl::GenVertexArrays(1, &mut chain.vao); }
            while gl::GetError() != gl::NO_ERROR {}
        }
        Ok(chain)
    }

    fn pass(prog: gl::types::GLuint, spec: &UserPass, p: usize, aliases: &[Option<String>],
            shader: &UserShader, parameters: &[(String, f32)]) -> Pass {
        let at = |name: &str| location(prog, name);
        let mut frames: Vec<FrameUniforms> = Vec::new();
        for (base, frame) in frame_names(p, aliases) {
            let found = FrameUniforms {
                frame,
                texture: at(&format!("{base}Texture")),
                texture_size: at(&format!("{base}TextureSize")),
                input_size: at(&format!("{base}InputSize")),
            };
            if found.texture >= 0 || found.texture_size >= 0 || found.input_size >= 0 {
                frames.push(found);
            }
        }
        let luts = shader.luts.iter().enumerate()
            .map(|(k, lut)| (k, crate::gl::uniform_location(prog, &lut.name)))
            .filter(|&(_, l)| l >= 0).collect();
        let parameters = parameters.iter()
            .map(|(name, value)| (crate::gl::uniform_location(prog, name), *value))
            .filter(|&(l, _)| l >= 0).collect();
        let (mut corners, mut white) = (Vec::new(), Vec::new());
        unsafe {
            let mut count = 0;
            gl::GetProgramiv(prog, gl::ACTIVE_ATTRIBUTES, &mut count);
            for k in 0..count.max(0) as u32 {
                let mut buf = [0u8; 128];
                let (mut len, mut size, mut kind) = (0, 0, 0);
                gl::GetActiveAttrib(prog, k, buf.len() as i32, &mut len, &mut size, &mut kind,
                    buf.as_mut_ptr() as *mut _);
                let name = String::from_utf8_lossy(&buf[..len.max(0) as usize]).into_owned();
                let Ok(cname) = CString::new(name.clone()) else { continue };
                let loc = gl::GetAttribLocation(prog, cname.as_ptr());
                if loc < 0 { continue; }
                if name.eq_ignore_ascii_case("color") || name == "COLOR" {
                    white.push(loc as u32);
                } else {
                    corners.push(loc as u32);
                }
            }
        }
        Pass {
            prog,
            spec: spec.clone(),
            mvp: at("MVPMatrix"),
            texture: at("Texture"),
            input_size: at("InputSize"),
            texture_size: at("TextureSize"),
            output_size: at("OutputSize"),
            final_size: at("FinalViewportSize"),
            frame_count: at("FrameCount"),
            frame_direction: at("FrameDirection"),
            aspect: [at("OriginalAspect"), at("OriginalAspectRotated")],
            frames,
            luts,
            parameters,
            corners,
            white,
            out: None,
        }
    }

    fn lut_texture(lut: &UserLut) -> gl::types::GLuint {
        let mut tex = 0;
        unsafe {
            gl::GenTextures(1, &mut tex);
            gl::BindTexture(gl::TEXTURE_2D, tex);
            gl::PixelStorei(gl::UNPACK_ALIGNMENT, 1);
            let ok = lut.rgba.len() >= (lut.size.0 * lut.size.1 * 4) as usize;
            gl::TexImage2D(gl::TEXTURE_2D, 0, gl::RGBA8 as i32, lut.size.0 as i32, lut.size.1 as i32, 0,
                gl::RGBA, gl::UNSIGNED_BYTE, if ok { lut.rgba.as_ptr() as *const _ } else { std::ptr::null() });
            if lut.mipmap { gl::GenerateMipmap(gl::TEXTURE_2D); }
        }
        sample(tex, Sampling { linear: lut.linear, wrap: lut.wrap, mipmap: lut.mipmap });
        tex
    }

    /// Each pass's target size for a `picture`-sized Original shown
    /// `view` big, as RetroArch sizes them.
    fn sizes(&self, picture: (u32, u32), view: (u32, u32)) -> Vec<(u32, u32)> {
        sizes(self.passes.iter().map(|p| p.spec.scale), picture, view)
    }

    /// Sizes the targets; false when one can't be made.
    pub fn size_for(&mut self, picture: (u32, u32), view: (u32, u32)) -> bool {
        let wanted_history = self.prev_wanted + 1;
        if self.picture == picture && self.view == view
            && self.passes.iter().all(|p| p.out.is_some()) && self.history.len() == wanted_history {
            return true;
        }
        let mut previous = 0;
        unsafe { gl::GetIntegerv(gl::FRAMEBUFFER_BINDING, &mut previous) };
        let sizes = self.sizes(picture, view);
        let mut ok = true;
        for (pass, size) in self.passes.iter_mut().zip(sizes) {
            if let Some(old) = pass.out.take() { drop_target(&old); }
            pass.out = target(size, pass.spec.srgb, pass.spec.float);
            ok &= pass.out.is_some();
        }
        for old in self.history.drain(..) { drop_target(&old); }
        for _ in 0..wanted_history {
            match target(picture, false, false) {
                Some(t) => self.history.push(t),
                None => { ok = false; break; }
            }
        }
        self.newest = 0;
        // Each texture read as its reader asks.
        let first = self.passes.first().map(|p| p.spec.clone()).unwrap_or_default();
        let reading = |s: &UserPass| Sampling { linear: s.linear == Some(true), wrap: s.wrap, mipmap: s.mipmap };
        for t in &self.history { sample(t.tex, reading(&first)); }
        for k in 0..self.passes.len() {
            let Some(tex) = self.passes[k].out.as_ref().map(|t| t.tex) else { continue };
            let s = match self.passes.get(k + 1) {
                Some(next) => reading(&next.spec),
                None => Sampling { linear: self.final_linear == Some(true), wrap: Wrap::Edge, mipmap: false },
            };
            sample(tex, s);
        }
        unsafe {
            gl::BindFramebuffer(gl::FRAMEBUFFER, previous as u32);
            while gl::GetError() != gl::NO_ERROR {}
        }
        self.picture = picture;
        self.view = view;
        ok
    }

    /// The last pass's size: the picture on screen, or its own.
    pub fn output_size(&self) -> (u32, u32) {
        self.passes.last().and_then(|p| p.out.as_ref()).map_or(self.view, |t| t.size)
    }

    /// Copies the picture (`crop` of `game`, a share of it) as the newest
    /// Original, then runs the passes on it; the finished picture.
    pub fn run(&mut self, game: gl::types::GLuint, crop: [f32; 4], frame: u64, aspect: f32,
               quad: &crate::quad::Quad) -> gl::types::GLuint {
        if self.history.is_empty() || self.passes.iter().any(|p| p.out.is_none()) {
            return 0;
        }
        let size2 = |(w, h): (u32, u32)| [w as f32, h as f32];
        unsafe {
            let mut fbo = 0;
            let mut viewport = [0i32; 4];
            gl::GetIntegerv(gl::FRAMEBUFFER_BINDING, &mut fbo);
            gl::GetIntegerv(gl::VIEWPORT, viewport.as_mut_ptr());
            let blend = gl::IsEnabled(gl::BLEND) == gl::TRUE;
            let scissor = gl::IsEnabled(gl::SCISSOR_TEST) == gl::TRUE;
            gl::Disable(gl::BLEND);
            gl::Disable(gl::SCISSOR_TEST);

            // The newest Original: the oldest copy written over.
            self.newest = (self.newest + 1) % self.history.len();
            let original = &self.history[self.newest];
            gl::BindFramebuffer(gl::FRAMEBUFFER, original.fbo);
            gl::Viewport(0, 0, original.size.0 as i32, original.size.1 as i32);
            gl::UseProgram(self.copy);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, game);
            gl::Uniform1i(self.copy_tex, 0);
            gl::Uniform4f(self.copy_crop, crop[0], crop[1], crop[2], crop[3]);
            if !crate::gl::es() { gl::Disable(FRAMEBUFFER_SRGB); }
            quad.draw();
            let original = (original.tex, original.size);
            let prev = |n: usize| {
                let len = self.history.len();
                // Before there are that many frames, the oldest there is.
                let back = (n + 1).min(len - 1);
                let t = &self.history[(self.newest + len - back) % len];
                (t.tex, t.size)
            };

            if self.vao != 0 { gl::BindVertexArray(self.vao); }
            gl::BindBuffer(gl::ARRAY_BUFFER, self.vbo);
            let mut source = original;
            let mut outputs: Vec<(gl::types::GLuint, (u32, u32))> = Vec::with_capacity(self.passes.len());
            for pass in &self.passes {
                let Some(out) = &pass.out else { break };
                if !crate::gl::es() {
                    if pass.spec.srgb { gl::Enable(FRAMEBUFFER_SRGB) } else { gl::Disable(FRAMEBUFFER_SRGB) }
                }
                if pass.spec.mipmap {
                    gl::BindTexture(gl::TEXTURE_2D, source.0);
                    gl::GenerateMipmap(gl::TEXTURE_2D);
                }
                gl::BindFramebuffer(gl::FRAMEBUFFER, out.fbo);
                gl::Viewport(0, 0, out.size.0 as i32, out.size.1 as i32);
                gl::ClearColor(0.0, 0.0, 0.0, 1.0);
                gl::Clear(gl::COLOR_BUFFER_BIT);
                gl::UseProgram(pass.prog);
                gl::ActiveTexture(gl::TEXTURE0);
                gl::BindTexture(gl::TEXTURE_2D, source.0);
                if pass.texture >= 0 { gl::Uniform1i(pass.texture, 0); }
                let mut unit = 1u32;
                if pass.mvp >= 0 { gl::UniformMatrix4fv(pass.mvp, 1, gl::FALSE, MVP.as_ptr()); }
                if pass.input_size >= 0 { gl::Uniform2fv(pass.input_size, 1, size2(source.1).as_ptr()); }
                if pass.texture_size >= 0 { gl::Uniform2fv(pass.texture_size, 1, size2(source.1).as_ptr()); }
                if pass.output_size >= 0 { gl::Uniform2fv(pass.output_size, 1, size2(out.size).as_ptr()); }
                if pass.final_size >= 0 { gl::Uniform2fv(pass.final_size, 1, size2(self.view).as_ptr()); }
                if pass.frame_count >= 0 {
                    let count = match pass.spec.frame_count_mod {
                        0 => frame % 1_000_000_000,
                        m => frame % u64::from(m),
                    };
                    gl::Uniform1i(pass.frame_count, count as i32);
                }
                if pass.frame_direction >= 0 { gl::Uniform1i(pass.frame_direction, 1); }
                for at in pass.aspect { if at >= 0 { gl::Uniform1f(at, aspect); } }
                for &(k, at) in &pass.luts {
                    gl::ActiveTexture(gl::TEXTURE0 + unit);
                    gl::BindTexture(gl::TEXTURE_2D, self.luts[k].0);
                    gl::Uniform1i(at, unit as i32);
                    unit += 1;
                }
                for f in &pass.frames {
                    let (tex, dims) = match f.frame {
                        Frame::Original => original,
                        Frame::Pass(i) => outputs.get(i).copied().unwrap_or(original),
                        Frame::Prev(n) => prev(n),
                    };
                    if f.texture >= 0 {
                        gl::ActiveTexture(gl::TEXTURE0 + unit);
                        gl::BindTexture(gl::TEXTURE_2D, tex);
                        gl::Uniform1i(f.texture, unit as i32);
                        unit += 1;
                    }
                    if f.texture_size >= 0 { gl::Uniform2fv(f.texture_size, 1, size2(dims).as_ptr()); }
                    if f.input_size >= 0 { gl::Uniform2fv(f.input_size, 1, size2(dims).as_ptr()); }
                }
                for &(at, value) in &pass.parameters { gl::Uniform1f(at, value); }
                for &loc in &pass.corners {
                    gl::EnableVertexAttribArray(loc);
                    gl::VertexAttribPointer(loc, 2, gl::FLOAT, gl::FALSE, 0, std::ptr::null());
                }
                for &loc in &pass.white {
                    gl::DisableVertexAttribArray(loc);
                    gl::VertexAttrib4f(loc, 1.0, 1.0, 1.0, 1.0);
                }
                gl::DrawArrays(gl::TRIANGLE_STRIP, 0, 4);
                for &loc in &pass.corners {
                    if loc != crate::quad::POS_LOCATION { gl::DisableVertexAttribArray(loc); }
                }
                gl::ActiveTexture(gl::TEXTURE0);
                outputs.push((out.tex, out.size));
                source = (out.tex, out.size);
            }
            if self.vao != 0 { gl::BindVertexArray(0); }
            if !crate::gl::es() { gl::Disable(FRAMEBUFFER_SRGB); }
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindFramebuffer(gl::FRAMEBUFFER, fbo as u32);
            gl::Viewport(viewport[0], viewport[1], viewport[2], viewport[3]);
            if blend { gl::Enable(gl::BLEND); }
            if scissor { gl::Enable(gl::SCISSOR_TEST); }
            self.runs += 1;
            source.0
        }
    }

    pub fn release(&mut self) {
        unsafe {
            for pass in self.passes.drain(..) {
                gl::DeleteProgram(pass.prog);
                if let Some(out) = &pass.out { drop_target(out); }
            }
            for t in self.history.drain(..) { drop_target(&t); }
            for (tex, _) in self.luts.drain(..) { gl::DeleteTextures(1, &tex); }
            if self.copy != 0 { gl::DeleteProgram(self.copy); }
            if self.vbo != 0 { gl::DeleteBuffers(1, &self.vbo); }
            if self.vao != 0 { gl::DeleteVertexArrays(1, &self.vao); }
        }
        self.copy = 0;
        self.vbo = 0;
        self.vao = 0;
    }

    /// The context is gone: nothing to delete.
    pub fn forget(&mut self) {
        self.passes.clear();
        self.history.clear();
        self.luts.clear();
        self.copy = 0;
        self.vbo = 0;
        self.vao = 0;
    }
}

/// Each pass's target size, RetroArch's way: a scale on the input's size
/// (the Original's for the first pass), the picture's on screen or a fixed
/// size; with none, the input's size, or the screen's for the last pass.
fn sizes(scales: impl Iterator<Item = Option<(Scale, Scale)>>, picture: (u32, u32), view: (u32, u32))
    -> Vec<(u32, u32)>
{
    let scales: Vec<_> = scales.collect();
    let last = scales.len().saturating_sub(1);
    let mut input = picture;
    let mut out = Vec::with_capacity(scales.len());
    for (i, scale) in scales.into_iter().enumerate() {
        let axis = |s: Scale, from: u32, screen: u32| -> u32 {
            let v = match s.kind {
                ScaleKind::Source => from as f32 * s.factor,
                ScaleKind::Viewport => screen as f32 * s.factor,
                ScaleKind::Absolute => s.factor,
            };
            (v as u32).clamp(1, MAX_SIDE)
        };
        let size = match scale {
            Some((x, y)) => (axis(x, input.0, view.0), axis(y, input.1, view.1)),
            None if i == last => (view.0.clamp(1, MAX_SIDE), view.1.clamp(1, MAX_SIDE)),
            None => input,
        };
        out.push(size);
        input = size;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameters_come_from_the_pragmas() {
        let src = "#pragma parameter BRIGHT \"Brightness\" 1.2 0.0 2.0 0.05\n\
                   #pragma parameter MASK_DARK \"Mask, dark (%)\" 0.5 0.0 1.0 0.1\n\
                   #pragma parameter BRIGHT \"again\" 9.0 0.0 9.0 1.0\n\
                   #pragma parameter BROKEN\n";
        assert_eq!(pragma_parameters(src), vec![("BRIGHT".into(), 1.2), ("MASK_DARK".into(), 0.5)]);
    }

    #[test]
    fn the_version_line_is_retroarchs() {
        let (v, body) = version_and_body("#version 130\nvoid main(){}\n", true);
        assert_eq!(v, "#version 300 es\n");
        assert!(!body.contains("#version"));
        assert_eq!(version_and_body("void main(){}\n", true).0, "#version 100\n");
        assert_eq!(version_and_body("#version 110\n", true).0, "#version 100\n");
        assert_eq!(version_and_body("#version 330 core\n", true).0, "#version 310 es\n");
        let (vert, frag) = stage_sources("#version 120\nx\n", true, &["LINEARIZE".into()]);
        assert!(vert.starts_with("#version 100\n#define VERTEX\n#define PARAMETER_UNIFORM\n"));
        assert!(frag.contains("#define FRAGMENT\n") && frag.contains("#define LINEARIZE_ALIAS\n"));
    }

    #[test]
    fn parameter_lines_never_reach_the_compiler() {
        // Mali refuses their quotes ("Unknown character"); RetroArch blanks them.
        let src = "#version 130\n#pragma parameter BLUE \"Blue\" 0.0 0.0 1.0 0.1\n  #  pragma   parameter X \"x\" 1 0 2 1\n#pragma optimize(on)\nvoid main(){}\n";
        let (_, body) = version_and_body(src, true);
        assert!(!body.contains('"') && !body.contains("parameter"), "{body}");
        assert!(body.contains("#pragma optimize(on)"));
        assert_eq!(body.lines().count(), src.lines().count(), "line numbers kept");
        assert_eq!(pragma_parameters(src).len(), 2);
    }

    #[test]
    fn passes_are_sized_as_in_retroarch() {
        let src = |f| Some((Scale { kind: ScaleKind::Source, factor: f }, Scale { kind: ScaleKind::Source, factor: f }));
        let vp = Some((Scale { kind: ScaleKind::Viewport, factor: 1.0 }, Scale { kind: ScaleKind::Viewport, factor: 0.5 }));
        let abs = Some((Scale { kind: ScaleKind::Absolute, factor: 64.0 }, Scale { kind: ScaleKind::Source, factor: 1.0 }));
        // A Game Boy picture shown 711x640.
        assert_eq!(sizes([src(2.0), None, abs, None].into_iter(), (160, 144), (711, 640)),
            vec![(320, 288), (320, 288), (64, 288), (711, 640)]);
        assert_eq!(sizes([vp].into_iter(), (160, 144), (711, 640)), vec![(711, 320)]);
        assert_eq!(sizes([None].into_iter(), (256, 224), (853, 640)), vec![(853, 640)]);
    }

    #[test]
    fn frames_are_named_as_in_retroarch() {
        let aliases = [Some("LINEAR".to_owned()), None, None];
        let names = frame_names(2, &aliases);
        let find = |n: &str| names.iter().find(|(m, _)| m == n).map(|x| x.1);
        assert_eq!(find("Orig"), Some(Frame::Original));
        assert_eq!(find("PassPrev3"), Some(Frame::Original));
        assert_eq!(find("Pass1"), Some(Frame::Pass(0)));
        assert_eq!(find("PassPrev2"), Some(Frame::Pass(0)));
        assert_eq!(find("Pass2"), Some(Frame::Pass(1)));
        assert_eq!(find("PassPrev1"), Some(Frame::Pass(1)));
        assert_eq!(find("LINEAR"), Some(Frame::Pass(0)));
        assert_eq!(find("Prev"), Some(Frame::Prev(0)));
        assert_eq!(find("Prev6"), Some(Frame::Prev(6)));
        assert_eq!(find("Pass3"), None);
        assert_eq!(Wrap::parse("REPEAT"), Wrap::Repeat);
        assert_eq!(Wrap::parse("clamp_to_border"), Wrap::Border);
    }
}
