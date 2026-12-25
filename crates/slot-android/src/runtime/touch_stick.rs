//! The N64's touch control (3.6.0), for a handheld without sticks: in an
//! N64 game a finger put anywhere on the screen is the stick's centre, and
//! moving it pushes the first player's stick that way, as far as the ring
//! (NX Redux's floating stick); or a cross appears under it, the N64's
//! D-pad, for the few games that use it while the handheld's own D-pad
//! plays the stick. Either shows while the finger is down. Settings >
//! Systems > Nintendo 64 > Touch Control picks one or turns it off, each
//! game's own in its menu, Settings > Controls > Touchscreen with the rest
//! of touch.
use super::*;
use crate::controls::bit;
use crate::game::{set_touch, Touch};
use crate::settings::TouchControl;
use slot_gfx::TexId;

/// The ring's radius, in canvas pixels (the canvas is 480 high): a full
/// push is a thumb's short slide.
const RADIUS: f32 = 56.0;
const KNOB: f32 = 24.0;
/// The cross's arms: half their width, as a share of the radius, and how far
/// from the middle the finger presses one.
const ARM: f32 = 0.34;
const PRESS: f32 = 16.0;
/// The ring, the cross and the knob: soft white, never hiding the game.
const RING_ALPHA: f32 = 0.35;
const KNOB_ALPHA: f32 = 0.55;

#[derive(Default)]
pub(super) struct TouchStick {
    /// Where the finger came down, and what it is for (canvas pixels).
    held: Option<((f32, f32), Kind)>,
    /// Where the finger is.
    finger: (f32, f32),
    /// The ring's, the knob's and the cross's textures, made the first time
    /// they show.
    art: Option<[TexId; 3]>,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind { Stick, Dpad }

/// The stick's push for a finger `dx`, `dy` from the centre: as far as
/// the ring, y down as libretro's, -0x7fff to 0x7fff on each axis.
pub(super) fn push(dx: f32, dy: f32) -> [i16; 2] {
    let length = (dx * dx + dy * dy).sqrt();
    let scale = if length > RADIUS { RADIUS / length } else { 1.0 };
    let axis = |d: f32| (d * scale / RADIUS * 32767.0).round().clamp(-32767.0, 32767.0) as i16;
    [axis(dx), axis(dy)]
}

/// The D-pad's buttons for a finger `dx`, `dy` from the middle of the
/// cross: one of eight ways, none close to the middle.
fn pressed(dx: f32, dy: f32) -> u16 {
    let length = (dx * dx + dy * dy).sqrt();
    if length < PRESS { return 0; }
    // An eighth of the turn each: half of one is 22.5 degrees.
    let enough = length * std::f32::consts::FRAC_PI_8.sin();
    [(-dx, bit::LEFT), (dx, bit::RIGHT), (-dy, bit::UP), (dy, bit::DOWN)].into_iter()
        .filter(|&(toward, _)| toward > enough).fold(0, |all, (_, button)| all | button)
}

impl TouchStick {
    /// A finger in an N64 game (touch::DOWN, MOVE, UP), canvas pixels: one
    /// that comes down is `control`'s until it lifts; `on` false lets it go
    /// (a menu, the lid, touch off).
    pub(super) fn touch(&mut self, action: u8, x: f32, y: f32, on: bool, control: TouchControl) {
        match action {
            touch::DOWN if on => {
                self.held = match control {
                    TouchControl::Stick => Some(((x, y), Kind::Stick)),
                    TouchControl::Dpad => Some(((x, y), Kind::Dpad)),
                    TouchControl::Off => None,
                };
                self.finger = (x, y);
            }
            touch::MOVE if on => self.finger = (x, y),
            _ => self.held = None,
        }
        set_touch(match self.held {
            Some(((cx, cy), Kind::Stick)) => Touch::Stick(push(self.finger.0 - cx, self.finger.1 - cy)),
            Some(((cx, cy), Kind::Dpad)) => Touch::Dpad(pressed(self.finger.0 - cx, self.finger.1 - cy)),
            None => Touch::Lifted,
        });
    }

    /// The finger lifted (the game ends, slot. leaves the screen).
    pub(super) fn let_go(&mut self) {
        if self.held.take().is_some() { set_touch(Touch::Lifted); }
    }

    /// The ring around the centre and the knob under the finger (held in
    /// it), or the cross and a light on the arms it presses.
    pub(super) fn draw(&mut self, gpu: &mut Compositor, out: &mut Vec<Draw>) {
        let Some(((cx, cy), kind)) = self.held else { return };
        let [ring, knob, cross] = *self.art.get_or_insert_with(||
            [shape(gpu, disc(0.86)), shape(gpu, disc(0.0)), shape(gpu, arms)]);
        out.push(Draw::Tex { x: cx - RADIUS, y: cy - RADIUS, w: 2.0 * RADIUS, h: 2.0 * RADIUS,
            tex: if kind == Kind::Stick { ring } else { cross }, alpha: RING_ALPHA });
        let (dx, dy) = (self.finger.0 - cx, self.finger.1 - cy);
        let mut light = |x: f32, y: f32, r: f32| out.push(Draw::Tex {
            x: cx + x - r, y: cy + y - r, w: 2.0 * r, h: 2.0 * r, tex: knob, alpha: KNOB_ALPHA });
        match kind {
            Kind::Stick => {
                let [x, y] = push(dx, dy).map(|axis| f32::from(axis) / 32767.0 * RADIUS);
                light(x, y, KNOB);
            }
            Kind::Dpad => {
                let (buttons, r) = (pressed(dx, dy), RADIUS * ARM * 0.7);
                let far = RADIUS - RADIUS * ARM;
                for (button, x, y) in [(bit::LEFT, -far, 0.0), (bit::RIGHT, far, 0.0), (bit::UP, 0.0, -far), (bit::DOWN, 0.0, far)] {
                    if buttons & button != 0 { light(x, y, r); }
                }
            }
        }
    }
}

/// The cross in a square of radius 1, its ends rounded: how far inside its
/// edge a point is.
fn arms(x: f32, y: f32) -> f32 {
    const ROUND: f32 = 0.12;
    let arm = |along: f32, across: f32| {
        let (a, b) = (along.abs() - (1.0 - ROUND), across.abs() - (ARM - ROUND));
        ROUND - a.max(0.0).hypot(b.max(0.0)) - a.max(b).min(0.0)
    };
    arm(x, y).max(arm(y, x))
}

/// A disc of radius 1, its middle `hole` left clear: the same.
fn disc(hole: f32) -> impl Fn(f32, f32) -> f32 {
    move |x, y| { let d = x.hypot(y); (1.0 - d).min(if hole > 0.0 { d - hole } else { 1.0 }) }
}

/// A white shape in a square of radius 1, its edges smoothed.
fn shape(gpu: &mut Compositor, inside: impl Fn(f32, f32) -> f32) -> TexId {
    const N: u32 = 96;
    let r = N as f32 / 2.0;
    let mut rgba = vec![255u8; (N * N * 4) as usize];
    for y in 0..N {
        for x in 0..N {
            let at = |v: u32| (v as f32 + 0.5 - r) / r;
            let a = (inside(at(x), at(y)) * r + 0.5).clamp(0.0, 1.0);
            rgba[((y * N + x) * 4 + 3) as usize] = (a * 255.0).round() as u8;
        }
    }
    gpu.create_texture(N, N, &rgba)
}

#[cfg(test)]
mod tests {
    use super::{arms, bit, pressed, push, RADIUS};

    #[test]
    fn the_touch_stick_pushes_as_far_as_its_ring() {
        assert_eq!(push(0.0, 0.0), [0, 0]);
        assert_eq!(push(RADIUS / 2.0, 0.0), [16384, 0], "half way, half a push");
        assert_eq!(push(0.0, -RADIUS * 3.0), [0, -32767], "past the ring: a full push up");
        let [x, y] = push(RADIUS * 2.0, RADIUS * 2.0);
        assert!((x - 23170).abs() <= 1 && x == y, "a diagonal stays on the ring");
    }

    #[test]
    fn the_touch_dpad_presses_one_of_eight_ways() {
        assert_eq!(pressed(3.0, -4.0), 0, "a finger just put down presses nothing");
        assert_eq!(pressed(0.0, -40.0), bit::UP);
        assert_eq!(pressed(200.0, 30.0), bit::RIGHT, "past the cross too, a little askew");
        assert_eq!(pressed(-30.0, 30.0), bit::LEFT | bit::DOWN);
        assert_eq!(pressed(30.0, -20.0), bit::RIGHT | bit::UP);
    }

    #[test]
    fn the_cross_has_four_arms_and_empty_corners() {
        for (x, y) in [(0.0, 0.0), (0.9, 0.0), (-0.9, 0.0), (0.0, 0.9), (0.0, -0.9)] { assert!(arms(x, y) > 0.0); }
        for (x, y) in [(0.7, 0.7), (-0.5, 0.5), (1.0, 0.33)] { assert!(arms(x, y) < 0.0, "{x} {y}"); }
    }
}
