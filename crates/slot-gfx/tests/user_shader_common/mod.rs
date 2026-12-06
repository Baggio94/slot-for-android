//! A player's own libretro GLSL shader, checked on ES 3 and desktop GL.
use slot_gfx::{canvas_size, Compositor, Draw, Fit, Scale, ScaleKind, TestEgl, UserPass, UserShader};
use std::sync::Arc;

/// RetroArch's usual template: COMPAT macros, VertexCoord, TexCoord,
/// MVPMatrix.
const HEAD: &str = r#"
#if defined(VERTEX)
#if __VERSION__ >= 130
#define COMPAT_VARYING out
#define COMPAT_ATTRIBUTE in
#else
#define COMPAT_VARYING varying
#define COMPAT_ATTRIBUTE attribute
#endif
COMPAT_ATTRIBUTE vec4 VertexCoord;
COMPAT_ATTRIBUTE vec4 COLOR;
COMPAT_ATTRIBUTE vec4 TexCoord;
COMPAT_VARYING vec4 TEX0;
uniform mat4 MVPMatrix;
void main() { gl_Position = MVPMatrix * VertexCoord; TEX0.xy = TexCoord.xy; }
#elif defined(FRAGMENT)
#if __VERSION__ >= 130
#define COMPAT_VARYING in
#define COMPAT_TEXTURE texture
out vec4 FragColor;
#else
#define COMPAT_VARYING varying
#define FragColor gl_FragColor
#define COMPAT_TEXTURE texture2D
#endif
#ifdef GL_ES
precision mediump float;
#endif
uniform sampler2D Texture;
uniform vec2 TextureSize;
uniform vec2 InputSize;
uniform vec2 OutputSize;
uniform int FrameCount;
COMPAT_VARYING vec4 TEX0;
"#;

/// Pass 1: the colours turned round, twice as big.
fn invert() -> String {
    format!("#version 130\n{HEAD}void main() {{ FragColor = vec4(1.0 - COMPAT_TEXTURE(Texture, TEX0.xy).rgb, 1.0); }}\n#endif\n")
}

/// Pass 2: red from the game's green (OrigTexture), green from pass 1's
/// red (by its alias), blue from a parameter the preset sets to 1.
fn mix() -> String {
    format!("{HEAD}uniform sampler2D OrigTexture;\nuniform sampler2D INVERTEDTexture;\n\
        #pragma parameter BLUE \"Blue\" 0.25 0.0 1.0 0.05\n\
        #ifdef PARAMETER_UNIFORM\nuniform float BLUE;\n#else\n#define BLUE 0.25\n#endif\n\
        void main() {{ FragColor = vec4(COMPAT_TEXTURE(OrigTexture, TEX0.xy).g, \
        COMPAT_TEXTURE(INVERTEDTexture, TEX0.xy).r, BLUE, 1.0); }}\n#endif\n")
}

fn shader() -> UserShader {
    let twice = Scale { kind: ScaleKind::Source, factor: 2.0 };
    UserShader {
        passes: vec![
            UserPass { source: invert(), scale: Some((twice, twice)), alias: Some("INVERTED".into()), ..Default::default() },
            UserPass { source: mix(), ..Default::default() },
        ],
        parameters: vec![("BLUE".into(), 1.0)],
        ..Default::default()
    }
}

/// A `w`x`h` picture, green with a red box in the middle, inside a
/// `tex`-sized black frame, B,G,R,X.
fn frame(tex: (u32, u32), (w, h): (u32, u32)) -> Vec<u8> {
    let (x0, y0) = ((tex.0 - w) / 2, (tex.1 - h) / 2);
    let mut out = Vec::new();
    for y in 0..tex.1 {
        for x in 0..tex.0 {
            let inside = x >= x0 && x < x0 + w && y >= y0 && y < y0 + h;
            let (px, py) = (x.wrapping_sub(x0), y.wrapping_sub(y0));
            let boxed = inside && px > w / 3 && px < 2 * w / 3 && py > h / 3 && py < 2 * h / 3;
            let (r, g, b) = if boxed { (255u8, 0u8, 0u8) } else if inside { (0, 255, 0) } else { (0, 0, 0) };
            out.extend_from_slice(&[b, g, r, 0]);
        }
    }
    out
}

pub fn runs(surface: TestEgl, name: &str) {
    let mut gpu = Compositor::new(&surface).unwrap();
    gpu.fit((960, 640));
    let (cw, ch) = canvas_size((960, 640));
    let (cw, ch) = (cw as usize, ch as usize);
    let shader = Arc::new(shader());
    assert_eq!(gpu.set_user_shader(Some(shader.clone())), Ok(()), "{name}: compiles");

    // A home console frame at Original Ratio.
    let size = (256, 224);
    gpu.set_game_fit(Fit::Aspect(4.0 / 3.0));
    for _ in 0..2 {
        gpu.upload_game_sized(&frame(size, size), size);
        gpu.begin_frame();
        gpu.draw_list(&[Draw::Game]);
    }
    assert!(gpu.user_shader_running(), "{name}: runs");
    assert_eq!(gpu.gl_error(), 0, "{name}: no GL error");
    let shot = gpu.read_frame();
    let px = |x: usize, y: usize| { let o = (y * cw + x) * 4; [shot[o], shot[o + 1], shot[o + 2]] };
    // The box: no green in the game, its red turned round = 0; blue 1.
    assert_eq!(px(cw / 2, ch / 2), [0, 0, 255], "{name}: the box");
    // The green around it: game green 1, its red turned round 1.
    assert_eq!(px(cw / 2, ch / 10), [255, 255, 255], "{name}: around the box");
    // Beside the 4:3 picture on a 3:2 screen: black.
    assert_eq!(px(5, ch / 2), [0, 0, 0], "{name}: the band beside");

    // A Game Boy picture in its 240x160 frame (the handhelds' canvas).
    let tex = (240, 160);
    let (w, h) = (160u32, 144u32);
    gpu.set_game_fit(Fit::Canvas);
    let (x, y) = ((tex.0 - w) as f32 / (2.0 * tex.0 as f32), (tex.1 - h) as f32 / (2.0 * tex.1 as f32));
    gpu.set_picture([x, y, 1.0 - x, 1.0 - y]);
    gpu.set_game_source_rect([x, y, 1.0 - 2.0 * x, 1.0 - 2.0 * y]);
    // 711x640 in the middle of the screen (the canvas is 720x480).
    let (vw, vh) = (slot_gfx::out_w() as f32, slot_gfx::OUT_H as f32);
    let area_w = vh * 160.0 / 144.0;
    gpu.set_game_area([(vw - area_w) / 2.0, 0.0, area_w, vh]);
    let aw = area_w * cw as f32 / vw;
    for _ in 0..2 {
        gpu.upload_game(&frame(tex, (w, h)));
        gpu.begin_frame();
        gpu.draw_list(&[Draw::Game]);
    }
    assert!(gpu.user_shader_running(), "{name}: runs on the Game Boy");
    let shot = gpu.read_frame();
    if let Ok(path) = std::env::var("USER_SHADER_SHOT") { std::fs::write(path, &shot).unwrap(); }
    let px = |x: usize, y: usize| { let o = (y * cw + x) * 4; [shot[o], shot[o + 1], shot[o + 2]] };
    assert_eq!(px(cw / 2, ch / 2), [0, 0, 255], "{name}: Game Boy box");
    // Only the picture went through: its edge is the game's green, never
    // the frame's black around it.
    assert_eq!(px(cw / 2, 2), [255, 255, 255], "{name}: Game Boy picture edge");
    assert_eq!(px(cw / 2 - aw as usize / 2 + 2, ch / 2), [255, 255, 255], "{name}: left edge");

    // Upright, as without it: red over blue, left half brighter.
    let halves = |(w, h): (u32, u32)| -> Vec<u8> {
        (0..w * h).flat_map(|i| {
            let (x, y) = (i % w, i / w);
            let k = if x < w / 2 { 255u8 } else { 120 };
            if y < h / 2 { [0, 0, k, 0] } else { [k, 0, 0, 0] }
        }).collect()
    };
    let copy = format!("{HEAD}void main() {{ FragColor = COMPAT_TEXTURE(Texture, TEX0.xy); }}\n#endif\n");
    let twice = Scale { kind: ScaleKind::Source, factor: 2.0 };
    let upright = UserShader { passes: vec![
        UserPass { source: copy.clone(), scale: Some((twice, twice)), ..Default::default() },
        UserPass { source: copy, ..Default::default() }], ..Default::default() };
    let size = (256, 224);
    gpu.set_game_fit(Fit::Aspect(4.0 / 3.0));
    gpu.set_screen_effect(slot_gfx::ScreenEffect::None);
    let mut shots = Vec::new();
    for shader in [None, Some(Arc::new(upright))] {
        assert_eq!(gpu.set_user_shader(shader), Ok(()));
        for _ in 0..2 {
            gpu.upload_game_sized(&halves(size), size);
            gpu.begin_frame();
            gpu.draw_list(&[Draw::Game]);
        }
        shots.push(gpu.read_frame());
    }
    for (x, y) in [(cw / 2 - 100, ch / 4), (cw / 2 + 100, ch / 4), (cw / 2 - 100, 3 * ch / 4), (cw / 2 + 100, 3 * ch / 4)] {
        let o = (y * cw + x) * 4;
        assert_eq!(shots[0][o..o + 3], shots[1][o..o + 3], "{name}: upright at {x},{y}");
    }

    // One that doesn't compile: said, and the game keeps its own shader.
    let broken = UserShader { passes: vec![UserPass { source: format!("{HEAD}void main() {{ nope; }}\n#endif\n"),
        ..Default::default() }], ..Default::default() };
    let err = gpu.set_user_shader(Some(Arc::new(broken))).unwrap_err();
    assert!(err.starts_with("pass 1"), "{name}: {err}");
    gpu.begin_frame();
    gpu.draw_list(&[Draw::Game]);
    assert!(!gpu.user_shader_running());
    assert_eq!(gpu.gl_error(), 0);
    // None lets it go.
    assert_eq!(gpu.set_user_shader(None), Ok(()));
    assert_eq!(gpu.user_shader_error(), None);
}
