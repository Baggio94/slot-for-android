//! The N64's sticks in Multiplayer (3.6.0). Cable lockstep carries one
//! u16 of buttons per frame; an N64 player also has a stick and the
//! right stick's C buttons. Each console sends its sticks for a frame just
//! before that frame's buttons, on the same reliable, in-order link, so a
//! console that has the other's buttons for a frame has its sticks too
//! (the UDP fast lane, which carries buttons alone, stays off). Both
//! consoles play the sticks as sent, cut to 8 bits an axis (the N64's own
//! stick has fewer steps), their own included, so the two run the same.
//!
//! `KIND_STICKS` frame u64, left x, left y, right x, right y (i8 each)

use std::collections::BTreeMap;

pub const KIND_STICKS: u8 = super::balance::KIND_BALANCE + 1;
pub const STICKS_PACKET_LEN: usize = 13;
/// An i8 step in libretro's -0x7fff..0x7fff.
const STEP: i32 = 258;

pub fn encode(frame: u64, axes: [i8; 4]) -> [u8; STICKS_PACKET_LEN] {
    let mut out = [0; STICKS_PACKET_LEN];
    out[0] = KIND_STICKS;
    out[1..9].copy_from_slice(&frame.to_le_bytes());
    for (at, axis) in axes.into_iter().enumerate() { out[9 + at] = axis as u8; }
    out
}

pub fn decode(buf: &[u8]) -> Option<(u64, [i8; 4])> {
    if buf.len() != STICKS_PACKET_LEN || buf[0] != KIND_STICKS { return None; }
    let frame = u64::from_le_bytes(buf[1..9].try_into().ok()?);
    Some((frame, [buf[9] as i8, buf[10] as i8, buf[11] as i8, buf[12] as i8]))
}

/// libretro's axes cut to 8 bits.
pub fn narrow(axes: [i16; 4]) -> [i8; 4] {
    axes.map(|axis| {
        let value = i32::from(axis);
        let rounded = (value + value.signum() * STEP / 2) / STEP;
        rounded.clamp(-127, 127) as i8
    })
}

/// 8-bit axes back to libretro's range.
pub fn widen(axes: [i8; 4]) -> [i16; 4] {
    axes.map(|axis| (i32::from(axis) * STEP).clamp(-0x7fff, 0x7fff) as i16)
}

/// Both players' sticks, by frame.
#[derive(Debug, Default)]
pub struct Sticks {
    now: [i8; 4],
    mine: BTreeMap<u64, [i8; 4]>,
    theirs: BTreeMap<u64, [i8; 4]>,
}

impl Sticks {
    /// This console's sticks as the player holds them now.
    pub fn hold(&mut self, axes: [i16; 4]) { self.now = narrow(axes); }

    /// This console's buttons go out for `frame`: its sticks with them,
    /// the packet to send first.
    pub fn sent(&mut self, frame: u64) -> [u8; STICKS_PACKET_LEN] {
        self.mine.insert(frame, self.now);
        encode(frame, self.now)
    }

    pub fn heard(&mut self, frame: u64, axes: [i8; 4]) { self.theirs.insert(frame, axes); }

    /// The sticks of `frame`, this console's and the other's (centred for a
    /// frame nobody sent: the first frames of the input delay).
    pub fn at(&self, frame: u64) -> ([i16; 4], [i16; 4]) {
        let of = |map: &BTreeMap<u64, [i8; 4]>| widen(map.get(&frame).copied().unwrap_or_default());
        (of(&self.mine), of(&self.theirs))
    }

    /// `frame` ran: what came before it is done with.
    pub fn forget_before(&mut self, frame: u64) {
        self.mine = self.mine.split_off(&frame);
        self.theirs = self.theirs.split_off(&frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frames_sticks_cross_the_link_whole() {
        let packet = encode(70_000, [127, -127, 0, -1]);
        assert_eq!(decode(&packet), Some((70_000, [127, -127, 0, -1])));
        assert_eq!(decode(&packet[..12]), None);
    }

    #[test]
    fn both_consoles_play_the_same_8_bit_sticks() {
        let full = narrow([0x7fff, -0x7fff, 0, 129]);
        assert_eq!(full, [127, -127, 0, 1]);
        assert_eq!(widen(full), [0x7fff - 1, -(0x7fff - 1), 0, 258]);
        assert_eq!(narrow(widen([-64, 5, 127, -127])), [-64, 5, 127, -127], "the same both ways");
    }

    #[test]
    fn each_frame_keeps_the_sticks_sent_with_its_buttons() {
        let mut sticks = Sticks::default();
        sticks.hold([0x7fff, 0, 0, 0]);
        let packet = sticks.sent(3);
        assert_eq!(decode(&packet), Some((3, [127, 0, 0, 0])));
        sticks.hold([0; 4]);
        sticks.sent(4);
        sticks.heard(3, [0, -127, 0, 0]);
        assert_eq!(sticks.at(3), (widen([127, 0, 0, 0]), widen([0, -127, 0, 0])));
        assert_eq!(sticks.at(1), ([0; 4], [0; 4]), "the delay's first frames: centred");
        sticks.forget_before(4);
        assert_eq!(sticks.at(3), ([0; 4], [0; 4]));
        assert_eq!(sticks.at(4).0, [0; 4]);
    }
}
