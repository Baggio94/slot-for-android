//! Arcade has a coin door instead of a cable. The multiplayer state machine,
//! network, HUD, controller mapping and on-screen controls stay shared.
use super::{
    Compositor, FaceTextures, FaceUpdates, LinkMenu, LinkRow, Marks, Platform, ReleaseFrom, Sprite, CART_SFX,
};
use slot_ui::{
    density, link_hardware::arcade, out_w, CartFace, Draw, TexId, ARROW_LEFT_X, ARROW_RIGHT_X,
    ARROW_Y,
};
mod motion;
use motion::{Frame, Motion};

/// By its system, never its core: FinalBurn Neo plays the Neo Geo too, which
/// keeps its own ports and cable.
pub(super) fn uses(platform: Platform) -> bool {
    platform == Platform::Arcade
}

#[derive(Default)]
pub(super) struct Cabinet {
    textures: Option<Textures>,
    motion: Motion,
    current: Frame,
}

struct Textures {
    theme: usize,
    width: u32,
    scale: f32,
    bar: TexId,
    token: TexId,
    lamps: [[TexId; 4]; 2],
}
impl Cabinet {
    pub fn prepare(&mut self, gpu: &mut Compositor, theme: usize) {
        let width = out_w();
        let scale = density::scale();
        if let Some(t) = self.textures.as_mut() {
            if (t.theme, t.width, t.scale) == (theme, width, scale) {
                return;
            }
            gpu.update_face(t.bar, &arcade::cabinet(width, theme));
            if t.scale != scale {
                gpu.update_face(t.token, &arcade::token());
                for (ids, row) in t.lamps.iter().zip(arcade::lamps()) {
                    for (&id, face) in ids.iter().zip(row) {
                        gpu.update_face(id, &face);
                    }
                }
            }
            t.theme = theme;
            t.width = width;
            t.scale = scale;
        } else {
            let mut upload = |face: CartFace| gpu.create_face(&face);
            self.textures = Some(Textures {
                theme,
                width,
                scale,
                bar: upload(arcade::cabinet(width, theme)),
                token: upload(arcade::token()),
                lamps: arcade::lamps().map(|lights| lights.map(&mut upload)),
            });
        }
    }

    pub fn advance(&mut self, phase: LinkMenu, now: u64) {
        let (frame, fire) = self.motion.advance(phase, now);
        self.current = frame;
        // The existing sound queue is drained on Android outside the GL draw.
        for (play, id) in fire.into_iter().zip([3, 4]) {
            if play {
                CART_SFX
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push_back(id);
            }
        }
    }

    pub fn reset_motion(&mut self) {
        self.motion = Motion::default();
        self.current = Frame::default();
    }

    pub fn confirming(&self) -> bool {
        self.current.confirming
    }

    pub fn draw(&self, out: &mut Vec<Draw>, marks: &Marks, arrows: bool) {
        if let Some(art) = &self.textures {
            draw(out, self.current, art, marks, arrows)
        }
    }
}

fn section(out: &mut Vec<Draw>, tex: TexId, rect: [f32; 4], uv: [f32; 4], alpha: f32) {
    let [x, y, w, h] = rect;
    out.push(Draw::Quad {
        corners: [[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
        tex,
        uv,
        alpha,
    });
}
fn sprite(out: &mut Vec<Draw>, s: Sprite, x: f32, y: f32, alpha: f32) {
    out.push(Draw::Tex {
        x,
        y,
        w: s.w as f32,
        h: s.h as f32,
        tex: s.tex,
        alpha,
    });
}

fn draw(out: &mut Vec<Draw>, f: Frame, t: &Textures, m: &Marks, arrows: bool) {
    let w = t.width as f32;
    let centre = w * 0.5;
    let x = [centre - 62., centre + 62.];
    // Clip the two discs with the front lip at y = 424. Keep the same UV
    // boundary on both sides, including at a fractional panel density.
    section(out, t.bar, [0., 400., w, 24.], [0., 0., 1., 0.3], 1.);
    for (i, c) in f.coins.iter().enumerate() {
        if c.alpha <= 0. || c.travel >= 1. {
            continue;
        }
        let sign = if i == 0 { 1. } else { -1. };
        let arc = (std::f32::consts::PI * f.swap).sin();
        let d = 128. - 36. * slot_ui::ease((c.travel / 0.56).min(1.));
        let size = d * 180. / 128.;
        let mid = x[i] + sign * 124. * f.swap;
        let y = 246. + 228. * c.travel - 10. * (1. - c.alpha) - 13. * arc;
        out.push(Draw::Turned {
            x: mid - size * 0.5,
            y: y - size * 0.5,
            w: size,
            h: size,
            tex: t.token,
            alpha: c.alpha,
            turn: sign * (0.09 * c.travel - 0.16 * arc),
        });
    }
    section(out, t.bar, [0., 424., w, 56.], [0., 0.3, 1., 0.7], 1.);
    for (i, c) in f.coins.iter().enumerate() {
        let mut lamp = |k: usize, a: f32| {
            if a > 0. {
                out.push(Draw::Tex {
                    x: x[i] - 68.,
                    y: 400.,
                    w: 136.,
                    h: 54.,
                    tex: t.lamps[i][k],
                    alpha: a,
                });
            }
        };
        if c.lamp < 1. {
            lamp(0, 1.);
        }
        if f.linked < 1. {
            lamp(1, c.lamp);
        }
        lamp(2, f.linked);
        lamp(3, f.flash);
    }
    if f.linked > 0. {
        let half = m.clicks.w as f32 / 2.;
        let space = 65. + 5. * f.linked;
        for (u, left) in [(0., centre - space - half), (0.5, centre + space)] {
            section(
                out,
                m.clicks.tex,
                [left, 381., half, m.clicks.h as f32],
                [u, 0., 0.5, 1.],
                f.linked,
            )
        }
    }
    if arrows {
        let dx = centre - slot_gfx::BASE_W as f32 * 0.5;
        sprite(out, m.arrow_left, ARROW_LEFT_X + dx, ARROW_Y, 0.7);
        sprite(out, m.arrow_right, ARROW_RIGHT_X + dx, ARROW_Y, 0.7);
    }
}

#[cfg(test)]
mod tests;
