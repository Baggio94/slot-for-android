//! The N64 pad on a handheld without a stick (3.6.0): the D-pad moves the
//! control stick; R2 held (slot.'s Z bit, runtime n64_trigger) turns A, Y,
//! B and X into the C buttons (right, left, down, up) and gives the D-pad
//! back to the N64's own D-pad. Mupen64Plus-Next reads the stick and the C
//! buttons from libretro's left and right sticks.

use crate::controls::bit;

/// A full push of a stick on one axis.
const FULL: i16 = 0x7fff;
/// Each axis of a diagonal: about 66 of the N64 stick's 80 on both, as far
/// as its octagonal gate lets a real stick go.
const DIAGONAL: i16 = 0x6999;

/// slot.'s buttons for an N64 game, before Controls: the face buttons that
/// play C buttons while R2 is held taken out, and the right stick they
/// push (right X, right Y). None for the stick when R2 is not held.
pub(super) fn c_buttons(slot: u16) -> (u16, Option<[i16; 2]>) {
    if slot & bit::Z == 0 {
        return (slot, None);
    }
    let axis = |plus: bool, minus: bool| match (plus, minus) {
        (true, false) => FULL,
        (false, true) => -FULL,
        _ => 0,
    };
    let x = axis(slot & bit::A != 0, slot & bit::Y != 0);
    let y = axis(slot & bit::B != 0, slot & bit::X != 0);
    (
        slot & !(bit::A | bit::B | bit::X | bit::Y | bit::Z),
        Some([x, y]),
    )
}

/// The core's buttons and sticks (left X, left Y, right X, right Y) for
/// a frame: the D-pad becomes the stick unless R2 holds the C buttons.
pub(super) fn sticks(core: u16, c: Option<[i16; 2]>) -> (u16, [i16; 4]) {
    if let Some([cx, cy]) = c {
        return (core, [0, 0, cx, cy]);
    }
    let dpad = bit::UP | bit::DOWN | bit::LEFT | bit::RIGHT;
    let x = i16::from(core & bit::RIGHT != 0) - i16::from(core & bit::LEFT != 0);
    let y = i16::from(core & bit::DOWN != 0) - i16::from(core & bit::UP != 0);
    let push = if x != 0 && y != 0 { DIAGONAL } else { FULL };
    (core & !dpad, [x * push, y * push, 0, 0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_d_pad_pushes_the_stick_and_leaves_the_n64_d_pad_alone() {
        assert_eq!(sticks(bit::RIGHT | bit::B, None), (bit::B, [FULL, 0, 0, 0]));
        assert_eq!(sticks(bit::UP, None), (0, [0, -FULL, 0, 0]));
        assert_eq!(
            sticks(bit::UP | bit::LEFT, None),
            (0, [-DIAGONAL, -DIAGONAL, 0, 0])
        );
        assert_eq!(sticks(bit::LEFT | bit::RIGHT, None), (0, [0, 0, 0, 0]));
    }

    #[test]
    fn r2_held_makes_the_face_buttons_c_buttons_and_the_d_pad_the_n64_s() {
        let (slot, c) = c_buttons(bit::Z | bit::A | bit::X | bit::UP | bit::START);
        assert_eq!(
            slot,
            bit::UP | bit::START,
            "A and X play C buttons, not A and B"
        );
        assert_eq!(c, Some([FULL, -FULL]), "C right and C up");
        assert_eq!(
            sticks(bit::UP | bit::START, c),
            (bit::UP | bit::START, [0, 0, FULL, -FULL])
        );
        let (slot, c) = c_buttons(bit::Y | bit::B);
        assert_eq!(
            (slot, c),
            (bit::Y | bit::B, None),
            "without R2 they are B and A"
        );
    }
}
