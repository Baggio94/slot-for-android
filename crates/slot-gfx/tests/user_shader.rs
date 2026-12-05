#![cfg(all(target_os = "linux", feature = "test-support"))]
//! A player's own shader on a real OpenGL ES 3 context (Mesa), as on
//! Android. (Desktop GL: user_shader_gl.rs, its own process.)
mod user_shader_common;
use slot_gfx::TestEgl;

#[test]
fn a_players_shader_runs_on_es3() {
    user_shader_common::runs(TestEgl::new_es(), "ES 3");
}
