//! Black bars cut off a core's picture (Crop Black Bars, the N64's then
//! every home console's): many N64 games draw a smaller picture than their
//! frame, with black bands around it, PAL games above and below, and a few
//! games of each console (Virtua Racing Deluxe) do the same. Every few frames the edges
//! are measured; a band is cut once it has stayed black for a few seconds,
//! and given back as soon as anything is drawn there, so a dark scene
//! never eats into the picture for long.
//!
//! The measures go on while the option is off, and the last frame is kept
//! whole: turning it on or off shows at once, on a paused game too.

use std::collections::VecDeque;

/// A frame measured every this many frames.
const EVERY: u32 = 10;
/// The measures a band must have held through to be cut: 3 s at 60 fps.
const WINDOW: usize = 18;
/// Darker than this on every channel is black (a TV's black, not quite 0).
const DARK: u8 = 24;
/// At most this share of the frame per edge: more is a dark scene, not a band.
const MOST: u32 = 4;

#[derive(Default)]
pub struct AutoCrop {
    on: bool,
    /// The frame behind the cropped one, whole; empty while nothing is cut.
    whole: Vec<u8>,
    samples: VecDeque<[u32; 4]>,
    frame: u32,
    size: (u32, u32),
    /// The bands found: left, top, right, bottom, in the frame's pixels.
    cut: [u32; 4],
}

impl AutoCrop {
    pub fn new(on: bool) -> Self { Self { on, ..Self::default() } }

    /// The cut now: left, top, right, bottom.
    pub fn cut(&self) -> [u32; 4] { if self.on { self.cut } else { [0; 4] } }

    /// Turns the cut on or off for the frame in `video` too: returns its
    /// new size, or None when it stays as it is.
    pub fn set_on(&mut self, on: bool, video: &mut Vec<u8>) -> Option<(u32, u32)> {
        if on == self.on { return None; }
        self.on = on;
        if self.cut == [0; 4] { return None; }
        if on {
            let (w, h) = self.size;
            return (video.len() == (w * h * 4) as usize).then(|| self.keep(video));
        }
        if self.whole.is_empty() { return None; }
        std::mem::swap(video, &mut self.whole);
        self.whole.clear();
        Some(self.size)
    }

    /// The bands the game leaves now, cut or not.
    pub fn bands(&self) -> [u32; 4] { self.cut }

    /// The whole frame's size while its bands are cut.
    pub fn whole_size(&self) -> Option<(u32, u32)> {
        (self.cut() != [0; 4]).then_some(self.size)
    }

    /// Measures the frame now and then, and cuts `video` (`size`, rows of
    /// 4-byte pixels packed): returns the size left.
    pub fn apply(&mut self, video: &mut Vec<u8>, size: (u32, u32)) -> (u32, u32) {
        let (w, h) = size;
        self.whole.clear();
        if w == 0 || h == 0 || video.len() < (w * h * 4) as usize {
            return size;
        }
        if size != self.size {
            self.samples.clear();
            self.cut = [0; 4];
            self.size = size;
            self.frame = 0;
        }
        if self.frame % EVERY == 0 {
            if let Some(found) = borders(video, w, h) {
                if self.samples.len() == WINDOW {
                    self.samples.pop_front();
                }
                self.samples.push_back(found);
                // Given back at once, cut only once held through the window.
                let least = |i: usize| self.samples.iter().map(|s| s[i]).min().unwrap_or(0);
                let held = [least(0), least(1), least(2), least(3)];
                for i in 0..4 {
                    if held[i] < self.cut[i] || self.samples.len() == WINDOW {
                        self.cut[i] = held[i];
                    }
                }
            }
        }
        self.frame = self.frame.wrapping_add(1);
        if self.cut() == [0; 4] { size } else { self.keep(video) }
    }

    /// Leaves what the cut keeps in `video`, and the whole frame aside.
    fn keep(&mut self, video: &mut Vec<u8>) -> (u32, u32) {
        let [l, t, r, b] = self.cut;
        let (w, h) = self.size;
        let (kw, kh) = (w - l - r, h - t - b);
        self.whole.clear();
        for y in t..h - b {
            let from = ((y * w + l) * 4) as usize;
            self.whole.extend_from_slice(&video[from..from + (kw * 4) as usize]);
        }
        std::mem::swap(video, &mut self.whole);
        (kw, kh)
    }
}

/// The shape of what is left of a `whole` frame shown at `aspect`, once cut
/// down to `shown`: its pixels keep theirs.
pub fn shown_aspect(aspect: f32, whole: (u32, u32), shown: (u32, u32)) -> f32 {
    if whole == shown || whole.0 == 0 || whole.1 == 0 || shown.0 == 0 || shown.1 == 0 {
        return aspect;
    }
    aspect * (shown.0 as f32 / whole.0 as f32) / (shown.1 as f32 / whole.1 as f32)
}

/// Bands worth offering Crop Black Bars for: a twentieth of the frame's
/// lines or columns at least, both edges together.
pub fn worth_cutting(bands: [u32; 4], whole: (u32, u32)) -> bool {
    let [l, t, r, b] = bands;
    l + r > 0 && (l + r) * 20 >= whole.0 || t + b > 0 && (t + b) * 20 >= whole.1
}

/// The black bands around a frame: left, top, right, bottom. None for a
/// frame black (or nearly) everywhere at its edges, which tells nothing.
pub fn borders(video: &[u8], w: u32, h: u32) -> Option<[u32; 4]> {
    let px = |x: u32, y: u32| {
        let o = ((y * w + x) * 4) as usize;
        video[o].max(video[o + 1]).max(video[o + 2]) <= DARK
    };
    let row_black = |y: u32| (0..w).step_by(4).all(|x| px(x, y));
    let col_black = |x: u32| (0..h).step_by(4).all(|y| px(x, y));
    let (most_w, most_h) = (w / MOST, h / MOST);
    let top = (0..most_h).take_while(|&y| row_black(y)).count() as u32;
    let bottom = (0..most_h).take_while(|&y| row_black(h - 1 - y)).count() as u32;
    let left = (0..most_w).take_while(|&x| col_black(x)).count() as u32;
    let right = (0..most_w).take_while(|&x| col_black(w - 1 - x)).count() as u32;
    if top == most_h || bottom == most_h || left == most_w || right == most_w {
        return None;
    }
    // Even counts: the picture keeps whole pairs of lines.
    Some([left & !1, top & !1, right & !1, bottom & !1])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: u32, h: u32, cut: [u32; 4], lit: u8) -> Vec<u8> {
        let mut v = vec![0u8; (w * h * 4) as usize];
        for y in cut[1]..h - cut[3] {
            for x in cut[0]..w - cut[2] {
                let o = ((y * w + x) * 4) as usize;
                v[o] = lit; v[o + 1] = lit; v[o + 2] = lit;
            }
        }
        v
    }

    #[test]
    fn bands_are_measured_and_dark_frames_tell_nothing() {
        assert_eq!(borders(&frame(320, 240, [16, 12, 16, 12], 200), 320, 240), Some([16, 12, 16, 12]));
        assert_eq!(borders(&frame(320, 240, [0, 0, 0, 0], 200), 320, 240), Some([0; 4]));
        assert_eq!(borders(&frame(320, 240, [0, 0, 0, 0], 10), 320, 240), None);
    }

    #[test]
    fn a_band_is_cut_once_held_and_given_back_at_once() {
        let mut crop = AutoCrop::new(true);
        let bands = [8, 24, 8, 24];
        let mut size = (320, 240);
        for _ in 0..(EVERY as usize * WINDOW) {
            let mut v = frame(320, 240, bands, 200);
            size = crop.apply(&mut v, (320, 240));
        }
        assert_eq!(crop.cut(), bands);
        assert_eq!(size, (304, 192));
        assert_eq!(crop.whole_size(), Some((320, 240)));
        assert!((shown_aspect(4.0 / 3.0, (320, 240), size) - 304.0 / 192.0).abs() < 1e-5, "square pixels stay square");
        // The cut picture starts with the picture's first lit pixel.
        let mut v = frame(320, 240, bands, 200);
        crop.apply(&mut v, (320, 240));
        assert_eq!(v[0], 200);
        // Something drawn in the band: the band comes back on the next measure.
        for _ in 0..EVERY {
            let mut v = frame(320, 240, [8, 0, 8, 24], 200);
            size = crop.apply(&mut v, (320, 240));
        }
        assert_eq!(crop.cut()[1], 0);
        assert_eq!(size, (304, 216));
    }

    #[test]
    fn only_a_game_that_leaves_bands_is_offered_the_row() {
        // Virtua Racing Deluxe: 14 lines above and below its 224.
        assert!(worth_cutting([0, 14, 0, 14], (320, 224)));
        assert!(worth_cutting([16, 0, 16, 0], (320, 240)));
        assert!(!worth_cutting([0; 4], (320, 224)));
        assert!(!worth_cutting([0, 2, 0, 2], (256, 224)), "a line or two is no band");
    }

    #[test]
    fn turned_on_or_off_the_paused_picture_changes_at_once() {
        let bands = [16, 12, 16, 12];
        let mut crop = AutoCrop::new(false);
        let mut v = Vec::new();
        for _ in 0..(EVERY as usize * WINDOW) {
            v = frame(320, 240, bands, 200);
            assert_eq!(crop.apply(&mut v, (320, 240)), (320, 240), "off: nothing cut");
        }
        assert_eq!((crop.cut(), crop.whole_size()), ([0; 4], None));
        assert_eq!(crop.bands(), bands, "known, for the menu's row");
        // Paused: no new frame comes.
        assert_eq!(crop.set_on(true, &mut v), Some((288, 216)));
        assert_eq!(v.len(), 288 * 216 * 4);
        assert!(v.iter().enumerate().all(|(i, &p)| i % 4 == 3 || p == 200), "the bands are gone");
        assert_eq!(crop.set_on(false, &mut v), Some((320, 240)));
        assert!(v == frame(320, 240, bands, 200), "the whole frame is back");
        assert_eq!(crop.set_on(false, &mut v), None);
        // A game without bands changes nothing.
        let mut crop = AutoCrop::new(true);
        let mut v = frame(320, 240, [0; 4], 200);
        crop.apply(&mut v, (320, 240));
        assert_eq!(crop.set_on(false, &mut v), None);
    }
}
