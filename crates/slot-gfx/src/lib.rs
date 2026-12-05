mod bezel;
mod draw;
mod fbdev;
mod fbo;
mod gl;
mod grade;
#[cfg(target_os = "macos")]
mod headless;
#[cfg(feature = "host")]
mod host;
mod lcd3x;
mod lcd_cache;
mod pipeline;
mod power;
mod program_cache;
mod quad;
mod recovery_pixels;
mod royale;
mod shaders;
mod surface;
mod upscale;
mod user_shader;

pub use bezel::{framed, lifted_rect, screen_rect};
pub use draw::{Draw, InkMap, Span, TexId};
pub use fbdev::{egl_error, panel_mode, panel_size, FbdevSurface};
pub use fbo::{canvas_size, Compositor, EndFrameCpuPhases, BACKDROP};
pub use grade::{blue_light_gain, BLUE_LIGHT_MAX};
#[cfg(target_os = "macos")]
pub use headless::HeadlessSurface;
#[cfg(feature = "host")]
pub use host::HostSurface;
pub use lcd3x::{lcd3x_factors, lcd3x_mask, LcdEffect, ScreenEffect};
pub use upscale::Upscaler;
pub use user_shader::{pragma_parameters, Scale, ScaleKind, UserLut, UserPass, UserShader, Wrap};
pub use pipeline::{fit_window, fit_window_in, smart_integer_size, Align, Fit, SCALE, SRC_H, SRC_W, WHOLE_TEXTURE, default_area};
pub use program_cache::set_dir as set_program_cache;
pub use power::{screen_brightness, screen_scale, screen_width};
pub use surface::{blit_rect, blit_rect_fit, fit_rect, fit_scale, GfxError, Surface, OUT_H, out_w, canvas_w_for, set_canvas_for_panel, BASE_W};

#[cfg(all(target_os = "linux", feature = "test-support"))]
mod test_egl;
#[cfg(all(target_os = "linux", feature = "test-support"))]
pub use test_egl::TestEgl;
