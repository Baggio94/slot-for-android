//! The N64's touch stick (3.6.0), for a handheld without sticks: in an N64
//! game a finger put anywhere on the screen is the stick's centre, and
//! moving it pushes the first player's stick that way, as far as the ring
//! (NX Redux's floating stick). A ring and a knob show under the finger
//! while it is down. Settings > Systems > Nintendo 64 > Touch Stick turns
//! it off, Settings > Controls > Touchscreen with the rest of touch.
use super::*;
use slot_gfx::TexId;

/// The ring's radius, in canvas pixels (the canvas is 480 high): a full
/// push is a thumb's short slide.
const RADIUS: f32 = 56.0;
const KNOB: f32 = 24.0;
/// The ring and the knob: soft white, never hiding the game.
const RING_ALPHA: f32 = 0.35;
const KNOB_ALPHA: f32 = 0.55;

#[derive(Default)]
pub(super) struct TouchStick {
    /// Where the finger came down, and where it is (canvas pixels).
    centre: Option<(f32, f32)>,
    finger: (f32, f32),
    /// The ring's and the knob's textures, made the first time they show.
    art: Option<(TexId, TexId)>,
}

/// The stick's push for a finger `dx`, `dy` from the centre: as far as
/// the ring, y down as libretro's, -0x7fff to 0x7fff on each axis.
pub(super) fn push(dx: f32, dy: f32) -> [i16; 2] {
    let length = (dx * dx + dy * dy).sqrt();
    let scale = if length > RADIUS { RADIUS / length } else { 1.0 };
    let axis = |d: f32| (d * scale / RADIUS * 32767.0).round().clamp(-32767.0, 32767.0) as i16;
    [axis(dx), axis(dy)]
}

impl TouchStick {
    /// A finger in an N64 game (touch::DOWN, MOVE, UP), canvas pixels;
    /// `on` false lets the stick go (a menu, the lid, touch off).
    pub(super) fn touch(&mut self, action: u8, x: f32, y: f32, on: bool) {
        match action {
            touch::DOWN if on => {
                self.centre = Some((x, y));
                self.finger = (x, y);
            }
            touch::MOVE if on && self.centre.is_some() => self.finger = (x, y),
            touch::MOVE if on => {}
            _ => self.centre = None,
        }
        crate::game::set_touch_stick(self.centre.map(|(cx, cy)| push(self.finger.0 - cx, self.finger.1 - cy)));
    }

    /// The stick let go (the game ends, slot. leaves the screen).
    pub(super) fn let_go(&mut self) {
        if self.centre.take().is_some() { crate::game::set_touch_stick(None); }
    }

    /// The ring around the centre, the knob under the finger (held in it).
    pub(super) fn draw(&mut self, gpu: &mut Compositor, out: &mut Vec<Draw>) {
        let Some((cx, cy)) = self.centre else { return };
        let (ring, knob) = *self.art.get_or_insert_with(|| (disc(gpu, 0.86), disc(gpu, 0.0)));
        out.push(Draw::Tex { x: cx - RADIUS, y: cy - RADIUS, w: 2.0 * RADIUS, h: 2.0 * RADIUS,
            tex: ring, alpha: RING_ALPHA });
        let [px, py] = push(self.finger.0 - cx, self.finger.1 - cy);
        let (kx, ky) = (cx + f32::from(px) / 32767.0 * RADIUS, cy + f32::from(py) / 32767.0 * RADIUS);
        out.push(Draw::Tex { x: kx - KNOB, y: ky - KNOB, w: 2.0 * KNOB, h: 2.0 * KNOB,
            tex: knob, alpha: KNOB_ALPHA });
    }
}

/// A white disc, its middle `hole` (a share of the radius) left clear.
fn disc(gpu: &mut Compositor, hole: f32) -> TexId {
    const N: u32 = 96;
    let r = N as f32 / 2.0;
    let mut rgba = vec![255u8; (N * N * 4) as usize];
    for y in 0..N {
        for x in 0..N {
            let (dx, dy) = (x as f32 + 0.5 - r, y as f32 + 0.5 - r);
            let d = (dx * dx + dy * dy).sqrt();
            let a = (r - d + 0.5).clamp(0.0, 1.0) * (d - r * hole + 0.5).clamp(0.0, 1.0);
            rgba[((y * N + x) * 4 + 3) as usize] = (a * 255.0).round() as u8;
        }
    }
    gpu.create_texture(N, N, &rgba)
}

#[cfg(test)]
mod tests {
    use super::{push, RADIUS};

    #[test]
    fn the_touch_stick_pushes_as_far_as_its_ring() {
        assert_eq!(push(0.0, 0.0), [0, 0]);
        assert_eq!(push(RADIUS / 2.0, 0.0), [16384, 0], "half way, half a push");
        assert_eq!(push(0.0, -RADIUS * 3.0), [0, -32767], "past the ring: a full push up");
        let [x, y] = push(RADIUS * 2.0, RADIUS * 2.0);
        assert!((x - 23170).abs() <= 1 && x == y, "a diagonal stays on the ring");
    }
}
