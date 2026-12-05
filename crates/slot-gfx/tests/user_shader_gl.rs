#![cfg(all(target_os = "linux", feature = "test-support"))]
//! A player's own shader on desktop OpenGL (Mesa), as on the host build.
mod user_shader_common;
use slot_gfx::TestEgl;

#[test]
fn a_players_shader_runs_on_desktop_gl() {
    user_shader_common::runs(TestEgl::new(), "GL");
}
