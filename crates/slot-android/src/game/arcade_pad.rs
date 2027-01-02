//! What an arcade game's panel has, from the core's own words for each
//! control (FinalBurn Neo): how many buttons, pedals, a wheel, a second
//! stick. slot. then gives the pedals L2 and R2, the wheel the stick, and
//! a second stick the face buttons on a handheld without one.

use slot_retro::InputName;

use super::n64::Dpad;
use crate::controls::{bit, Panel};

const FULL: i16 = 0x7fff;
const FACES: u16 = bit::A | bit::B | bit::X | bit::Y;
/// The core's bits for L2 and R2.
const PEDALS: u16 = bit::C | bit::Z;
/// A right stick this far off its centre is being pushed.
const AWAKE: i32 = 6_500;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ArcadePad {
    /// The core's joypad bits the game has a use for.
    used: u16,
    pub panel: Panel,
    /// A wheel, a trackball or an analog lever, on the left stick.
    left: bool,
    /// A second lever (Robotron: 2084) or a sight, on the right stick.
    right: bool,
}

impl ArcadePad {
    pub(super) fn of(names: &[InputName]) -> Option<Self> {
        if names.is_empty() { return None; }
        let mut pad = Self::default();
        let mut punches = false;
        for input in names {
            // The core's own: a stick playing a D-pad, several buttons at once.
            if input.name.contains("(Fake") || input.name.starts_with("Buttons ") { continue; }
            if input.stick {
                if input.index == 0 { pad.left = true; } else { pad.right = true; }
                continue;
            }
            let button = 1u16 << input.id;
            pad.used |= button;
            let name = input.name.to_ascii_lowercase();
            punches |= (button == bit::Y && name.contains("punch"))
                || (button == bit::X && name.contains("weak punch"));
        }
        pad.panel = if punches { Panel::Fighter }
            else if pad.used & (bit::L | bit::R) == 0 { Panel::Row }
            else { Panel::Six };
        Some(pad)
    }

    pub(crate) fn uses(&self, core: u16) -> bool { self.used & core != 0 }

    /// A pedal: slot. leaves it L2 or R2.
    pub(crate) fn pedals(&self) -> bool { self.uses(PEDALS) }

    /// The core's buttons and sticks for a frame. A pushed stick wins over
    /// the D-pad, whose keys Android sends for it too; the core turns the
    /// wheel with the D-pad by itself.
    pub(super) fn sticks(&self, core: u16, real: [i16; 4], dpad: &mut Dpad) -> (u16, [i16; 4]) {
        let mut out = (core, [0; 4]);
        if self.left {
            out.0 = dpad.without_stick(core, [real[0], real[1]]);
            out.1[..2].copy_from_slice(&real[..2]);
        }
        if self.right {
            let pushed = real[2..].iter().any(|axis| i32::from(*axis).abs() >= AWAKE);
            let axis = |plus: u16, minus: u16| match (core & plus != 0, core & minus != 0) {
                (true, false) => FULL,
                (false, true) => -FULL,
                _ => 0,
            };
            if pushed { out.1[2..].copy_from_slice(&real[2..]); }
            else if !self.uses(FACES) {
                out.1[2] = axis(bit::A, bit::Y);
                out.1[3] = axis(bit::B, bit::X);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(core: u16, name: &str) -> InputName {
        InputName { stick: false, index: 0, id: core.trailing_zeros() as u8, name: name.into() }
    }
    fn stick(index: u8, id: u8, name: &str) -> InputName {
        InputName { stick: true, index, id, name: name.into() }
    }

    #[test]
    fn a_street_fighter_a_mortal_kombat_and_a_three_button_game_are_told_apart() {
        let sf2 = [button(bit::Y, "Weak Punch"), button(bit::X, "Medium Punch"), button(bit::L, "Strong Punch"),
            button(bit::B, "Weak Kick"), button(bit::A, "Medium Kick"), button(bit::R, "Strong Kick"),
            button(bit::C, "Buttons 3x Punch"), button(bit::Z, "Buttons 3x Kick"),
            stick(0, 0, "Left/Right (Fake Left Stick)")];
        let pad = ArcadePad::of(&sf2).unwrap();
        assert_eq!((pad.panel, pad.pedals(), pad.left), (Panel::Fighter, false, false), "L2 and R2 stay slot.'s");
        let mk = [button(bit::Y, "High Punch"), button(bit::X, "High Kick"), button(bit::L, "Block"),
            button(bit::B, "Low Punch"), button(bit::A, "Low Kick")];
        assert_eq!(ArcadePad::of(&mk).unwrap().panel, Panel::Fighter);
        let shooter = [button(bit::B, "Button 1"), button(bit::A, "Button 2"), button(bit::Y, "Button 3")];
        assert_eq!(ArcadePad::of(&shooter).unwrap().panel, Panel::Row);
        let six = [button(bit::B, "Button 1"), button(bit::Y, "Button 3"), button(bit::R, "Button 5"),
            button(bit::L, "Button 6")];
        assert_eq!(ArcadePad::of(&six).unwrap().panel, Panel::Six);
        assert_eq!(ArcadePad::of(&[]), None, "a core that says nothing");
    }

    #[test]
    fn outrun_has_its_pedals_and_its_wheel_follows_the_stick() {
        let outrun = [button(bit::Z, "Accelerator"), button(bit::C, "Brake"), button(bit::B, "Gear Shift"),
            stick(0, 0, "Steering"), button(bit::LEFT, "Steering (Fake Digital Left)")];
        let pad = ArcadePad::of(&outrun).unwrap();
        assert!(pad.pedals() && pad.uses(bit::Z) && pad.uses(bit::C));
        let mut dpad = Dpad::default();
        // Half a turn is half a turn, not the full one of Android's D-pad key.
        assert_eq!(pad.sticks(bit::RIGHT | bit::Z, [0x4000, 0, 0, 0], &mut dpad), (bit::Z, [0x4000, 0, 0, 0]));
        // The D-pad alone reaches the core, which turns the wheel with it.
        assert_eq!(pad.sticks(bit::LEFT, [0; 4], &mut Dpad::default()), (bit::LEFT, [0; 4]));
    }

    #[test]
    fn robotron_fires_with_the_face_buttons_where_there_is_no_right_stick() {
        let robotron = [button(bit::UP, "Up"), button(bit::LEFT, "Left"),
            stick(1, 0, "Left/Right (Right Stick)"), stick(1, 1, "Up/Down (Right Stick)")];
        let pad = ArcadePad::of(&robotron).unwrap();
        let mut dpad = Dpad::default();
        assert_eq!(pad.sticks(bit::UP | bit::A, [0; 4], &mut dpad), (bit::UP | bit::A, [0, 0, FULL, 0]));
        assert_eq!(pad.sticks(bit::X | bit::Y, [0; 4], &mut dpad).1, [0, 0, -FULL, -FULL]);
        assert_eq!(pad.sticks(bit::A, [0, 0, 0, 0x7000], &mut dpad).1, [0, 0, 0, 0x7000], "a real one wins");
        // A game whose face buttons do something keeps them.
        let both = [button(bit::B, "Jump"), stick(1, 0, "Turn (analog)")];
        assert_eq!(ArcadePad::of(&both).unwrap().sticks(bit::B, [0; 4], &mut dpad).1, [0; 4]);
    }
}
