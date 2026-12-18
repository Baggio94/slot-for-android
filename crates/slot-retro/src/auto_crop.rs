//! Black bars cut off a core's picture (3.6.0, the N64's Crop Black Bars):
//! many N64 games draw a smaller picture than their frame, with black
//! bands around it, PAL games above and below. Every few frames the edges
//! are measured; a band is cut once it has stayed black for a few seconds,
//! and given back as soon as anything is drawn there, so a dark scene
//! never eats into the picture for long.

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
    samples: VecDeque<[u32; 4]>,
    frame: u32,
    size: (u32, u32),
    /// The cut now: left, top, right, bottom, in the frame's pixels.
    cut: [u32; 4],
}

impl AutoCrop {
    pub fn new() -> Self { Self::default() }

    /// The cut now: left, top, right, bottom.
    pub fn cut(&self) -> [u32; 4] { self.cut }

    /// The cropped picture's shape against the whole frame's: the display
    /// aspect times this is the cropped picture's.
    pub fn aspect_scale(&self) -> f32 {
        let (w, h) = self.size;
        if w == 0 || h == 0 || self.cut == [0; 4] {
            return 1.0;
        }
        let [l, t, r, b] = self.cut;
        let kept_w = (w - l - r) as f32 / w as f32;
        let kept_h = (h - t - b) as f32 / h as f32;
        kept_w / kept_h
    }

    /// Measures the frame now and then, and cuts `video` (`size`, rows of
    /// 4-byte pixels packed) in place: returns the size left.
    pub fn apply(&mut self, video: &mut [u8], size: (u32, u32)) -> (u32, u32) {
        let (w, h) = size;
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
        let [l, t, r, b] = self.cut;
        if self.cut == [0; 4] {
            return size;
        }
        let (kw, kh) = (w - l - r, h - t - b);
        let row = (w * 4) as usize;
        let kept = (kw * 4) as usize;
        for y in 0..kh as usize {
            let from = (y + t as usize) * row + l as usize * 4;
            video.copy_within(from..from + kept, y * kept);
        }
        (kw, kh)
    }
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
        let mut crop = AutoCrop::new();
        let bands = [8, 24, 8, 24];
        let mut size = (320, 240);
        for _ in 0..(EVERY as usize * WINDOW) {
            let mut v = frame(320, 240, bands, 200);
            size = crop.apply(&mut v, (320, 240));
        }
        assert_eq!(crop.cut(), bands);
        assert_eq!(size, (304, 192));
        assert!((crop.aspect_scale() - (304.0 / 320.0) / (192.0 / 240.0)).abs() < 1e-6);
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
}
