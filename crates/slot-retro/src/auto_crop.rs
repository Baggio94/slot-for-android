//! Black bars cut off a core's picture (Crop Black Bars, the N64's then
//! every home console's): many N64 games draw a smaller picture than their
//! frame, with black bands around it, PAL games above and below, and a few
//! games of each console (Virtua Racing Deluxe) do the same. Every few frames the edges
//! are measured; a band is cut once it has stayed black for a few seconds,
//! and given back as soon as anything is drawn there, so a dark scene
//! never eats into the picture for long. The band across from it is given
//! back with it (the picture doesn't jump sideways), and each time that
//! happens the next cut waits longer: a game that draws in its bands now and
//! then (Donkey Kong 64) doesn't zoom in and out.
//!
//! An N64 picture that loses its bands above and below is longer than the
//! screen it was drawn for, wide (Widescreen) or 4:3: a little is taken off
//! its sides too, so it still fills it. The other way round, a picture that
//! loses thin bands beside it loses a few lines.
//!
//! A Nintendo 64 game Joey64 measured (slot-store's n64_borders) has the
//! same cut for the whole play, from its first picture on (`set_border`):
//! nothing is measured any more. A little more black was, inside it, and
//! given back when the game drew there: Donkey Kong 64's picture grew after
//! a few seconds and shrank at each pause menu (3.5.0-carts4). A European game
//! that shows its American picture squashed between two bands gets its shape
//! back once they are cut (`set_squashed`).
//!
//! The measures go on while the option is off, and the last frame is kept
//! whole: turning it on or off shows at once, on a paused game too.

use std::collections::VecDeque;

/// A frame measured every this many frames.
const EVERY: u32 = 10;
/// The measures a band must have held through to be cut: 3 s at 60 fps.
const WINDOW: usize = 18;
/// The longest wait for a cut after bands were given back, in measures
/// (12 s), and how long a cut must last to be trusted again (1 min).
const LONGEST: usize = WINDOW * 4;
const TRUSTED: usize = WINDOW * 20;
/// Darker than this on every channel is black (a TV's black, not quite 0).
const DARK: u8 = 24;
/// At most this share of the frame per edge: more is a dark scene, not a band.
const MOST: u32 = 4;
/// Beside the picture, more than this share is the game's own black, kept
/// whole: a rifle's scope. Less on the N64, for Pokemon Snap's viewfinder
/// (8 % on each side).
const BESIDE: u32 = 8;
const BESIDE_N64: u32 = 14;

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
    /// The game's known border: left, top, right, bottom, in shares of the
    /// frame.
    border: Option<[f32; 4]>,
    /// The share of the frame's lines that holds the game's whole picture,
    /// squashed (0: it isn't).
    squashed: f32,
    /// Beside the picture, then above and below: the measures a cut waits
    /// for since bands were given back, and those since they last moved.
    waits: [Wait; 2],
    /// The shape of the screen the picture fills (0: it doesn't), the
    /// middle of it that is never cut, whether to cut only what fills the
    /// screen, and the shape the core shows its frame at.
    fill: f32,
    safe: f32,
    whole_only: bool,
    aspect: f32,
}

#[derive(Clone, Copy, Default)]
struct Wait {
    length: usize,
    steady: usize,
}

/// At most this share of the lines goes to fill a screen's width.
const LINES: f32 = 0.04;
/// Where the scores take the picture's whole width, the share of it that
/// always stays: a TV hid up to 5 % on each side, where no game put any.
const SEEN: f32 = 0.91;
/// A picture that wants a little less than that is cut down to it all the
/// same: a line or two of black stay rather than all of it (a night sky
/// makes Perfect Dark's look taller).
const NEARLY: f32 = 0.96;
/// What the N64 draws in.
const TV: f32 = 4.0 / 3.0;

impl AutoCrop {
    pub fn new(on: bool) -> Self { Self { on, ..Self::default() } }

    /// The cut now: left, top, right, bottom.
    pub fn cut(&self) -> [u32; 4] { if self.on { self.filled(self.found()) } else { [0; 4] } }

    /// The core draws for a screen of this shape. The scores and menus of
    /// a wide picture stay in the 4:3 of the middle, or take its whole
    /// width (`stretched`, and any 4:3 one): then only what a TV's edges
    /// hid may go, and only when that fills the screen, or nearly.
    pub fn set_fill(&mut self, shape: f32, stretched: bool) {
        self.fill = shape;
        self.safe = if stretched { shape * SEEN } else { TV };
        self.whole_only = stretched;
    }

    /// The core shows its frame at this aspect from now on.
    pub fn set_aspect(&mut self, aspect: f32) { self.aspect = aspect; }

    /// The game's border, the same for the whole play: left, top, right,
    /// bottom, in shares of the frame.
    pub fn set_border(&mut self, border: Option<[f32; 4]>) { self.border = border; }

    /// The game shows its picture squashed in this share of the lines.
    pub fn set_squashed(&mut self, share: Option<f32>) { self.squashed = share.unwrap_or(0.0); }

    /// The share of the lines the game's whole picture takes.
    fn lines(&self) -> f32 { if self.squashed > 0.0 { self.squashed } else { 1.0 } }

    /// What the frame's shape is multiplied by to give a squashed picture
    /// its own back: 1 while its bands are shown.
    pub fn stretch(&self) -> f32 {
        let [_, t, _, b] = self.cut();
        if t + b > 0 { self.lines() } else { 1.0 }
    }

    /// The game's border in this frame, in whole pairs of pixels, the last
    /// line of black gone too.
    fn known(&self) -> [u32; 4] {
        let (w, h) = self.size;
        let of = |i: usize| if i % 2 == 0 { w } else { h } as f32;
        self.border.map_or([0; 4], |b| std::array::from_fn(|i| ((b[i] * of(i) / 2.0).round() * 2.0) as u32))
    }

    /// The bands: the game's border, else the black measured.
    fn found(&self) -> [u32; 4] {
        if self.border.is_some() { self.known() } else { self.cut }
    }

    /// Not black the game draws for effect, which stays.
    fn is_a_band(&self, found: [u32; 4]) -> bool {
        let most = self.size.0 / if self.fill > 0.0 { BESIDE_N64 } else { BESIDE };
        found[0].max(found[2]) <= most
    }

    /// The bands, and as much of the sides, or a few lines, as makes what is
    /// left the screen's shape; never of what holds the scores and menus, nor of a
    /// flat 4:3 picture in the middle of a wider screen.
    fn filled(&self, bands: [u32; 4]) -> [u32; 4] {
        let ([l, t, r, b], (w, h)) = (bands, self.size);
        let flat = self.fill > TV + 0.05 && self.aspect <= TV + 0.01;
        if self.fill <= 0.0 || self.aspect <= 0.0 || flat || bands == [0; 4] || w == 0 || h == 0 { return bands; }
        // The rows the game's whole picture takes (all, unless squashed), and
        // how many of the frame's columns a shape takes over so many rows.
        let whole = h as f32 * self.lines();
        let columns = |shape: f32, rows: f32| shape / self.aspect * rows * w as f32 / whole;
        let (enough, safe) = (columns(self.fill, (h - t - b) as f32), columns(self.safe, whole));
        if self.whole_only && enough < safe * NEARLY { return bands; }
        let kept = enough.max(safe);
        let side = ((w as f32 - kept) / 2.0).max(0.0) as u32 & !1;
        let (l, r) = (l.max(side), r.max(side));
        // Narrower than the screen now: how many lines too many for it?
        let lines = self.aspect / self.fill * (w - l - r) as f32 * whole / w as f32;
        let over = (h - t - b) as f32 - lines;
        if over < 1.0 || over > whole * LINES { return [l, t, r, b]; }
        let each = (over / 2.0).round() as u32;
        [l, t + each, r, b + each]
    }

    /// Turns the cut on or off for the frame in `video` too: returns its
    /// new size, or None when it stays as it is.
    pub fn set_on(&mut self, on: bool, video: &mut Vec<u8>) -> Option<(u32, u32)> {
        if on == self.on { return None; }
        self.on = on;
        if self.found() == [0; 4] { return None; }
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
    pub fn bands(&self) -> [u32; 4] { self.found() }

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
        if self.due(size) { self.measure(video, size); }
        if self.cut() == [0; 4] { size } else { self.keep(video) }
    }

    /// One more frame of this size: whether its edges are to be measured.
    pub fn due(&mut self, size: (u32, u32)) -> bool {
        if size != self.size {
            self.samples.clear();
            self.cut = self.cut_at(size);
            if self.cut == [0; 4] { self.waits = Default::default(); }
            self.size = size;
            self.frame = 0;
        }
        let due = self.frame % EVERY == 0;
        self.frame = self.frame.wrapping_add(1);
        due
    }

    /// The bands cut now, in a frame of `size`: the same picture drawn finer
    /// or coarser (the N64's Resolution, a game's own high resolution) keeps
    /// them, or they would show for the seconds it takes to measure them
    /// again. None in a frame of another shape.
    fn cut_at(&self, size: (u32, u32)) -> [u32; 4] {
        let ((w, h), (was_w, was_h)) = (size, self.size);
        if was_w == 0 || was_h == 0 || w * was_h != h * was_w { return [0; 4]; }
        self.cut.map(|side| side * w / was_w & !1)
    }

    /// Measures a whole frame's edges; one of another size than the last
    /// (it came back from the GPU late) tells nothing.
    pub fn measure(&mut self, video: &[u8], size: (u32, u32)) {
        let (w, h) = size;
        if self.border.is_some() || size != self.size || w == 0 || h == 0 || video.len() < (w * h * 4) as usize { return; }
        let Some(found) = borders(video, w, h).filter(|found| self.is_a_band(*found)) else { return };
        if self.samples.len() == LONGEST {
            self.samples.pop_front();
        }
        self.samples.push_back(found);
        for side in 0..2 { self.follow(side, found); }
    }

    /// The last whole frame, read back from the GPU into `video`, cut as it
    /// is shown: returns the size left.
    pub fn trim(&mut self, video: &mut Vec<u8>) -> (u32, u32) {
        self.whole.clear();
        if self.cut() == [0; 4] { self.size } else { self.keep(video) }
    }

    /// The size a frame is shown at, its bands cut.
    pub fn left(&self) -> (u32, u32) {
        let ([l, t, r, b], (w, h)) = (self.cut(), self.size);
        (w - l - r, h - t - b)
    }

    /// The bands across from each other on this side follow the measures,
    /// the last one `found`: given back at once and together, cut only once
    /// both held through the wait.
    fn follow(&mut self, side: usize, found: [u32; 4]) {
        let (a, b) = (side, side + 2);
        let wait = &mut self.waits[side];
        let (drawn_a, drawn_b) = (found[a] < self.cut[a], found[b] < self.cut[b]);
        if drawn_a || drawn_b {
            let (left_a, left_b) = (found[a].min(self.cut[a]), found[b].min(self.cut[b]));
            self.cut[a] = if drawn_a { left_a } else { left_a.min(left_b) };
            self.cut[b] = if drawn_b { left_b } else { left_b.min(left_a) };
            *wait = Wait { length: (wait.length * 2).clamp(WINDOW, LONGEST), steady: 0 };
            return;
        }
        wait.steady += 1;
        if wait.steady >= TRUSTED { wait.length = 0; }
        let length = wait.length.max(WINDOW);
        if self.samples.len() < length { return; }
        // What held, and whether the band is mostly wider: something crossed it.
        let held = |i: usize| {
            let mut seen: Vec<u32> = self.samples.iter().rev().take(length).map(|s| s[i]).collect();
            seen.sort_unstable();
            (seen[0], seen[length / 2] > seen[0])
        };
        let ((held_a, crossed_a), (held_b, crossed_b)) = (held(a), held(b));
        self.cut[a] = if crossed_b { held_a.min(held_b) } else { held_a };
        self.cut[b] = if crossed_a { held_b.min(held_a) } else { held_b };
    }

    /// Leaves what the cut keeps in `video`, and the whole frame aside.
    fn keep(&mut self, video: &mut Vec<u8>) -> (u32, u32) {
        let [l, t, r, b] = self.cut();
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
    fn changing_the_resolution_shows_no_black_bands_again() {
        // A 4:3 frame with black above and below, at any resolution.
        let frame = |times: u32, band: u32| -> Vec<u8> {
            (0..240 * times).flat_map(|y| {
                let v = if y < band * times || y >= (240 - band) * times { 0 } else { 200 };
                vec![v; (320 * times * 4) as usize]
            }).collect()
        };
        let mut crop = AutoCrop::new(true);
        for _ in 0..EVERY as usize * (WINDOW + 1) { crop.apply(&mut frame(1, 8), (320, 240)); }
        assert_eq!(crop.apply(&mut frame(1, 8), (320, 240)), (320, 224));
        for times in [2, 4, 3, 1] {
            let size = (320 * times, 240 * times);
            assert_eq!(crop.apply(&mut frame(times, 8), size), (320 * times, 224 * times), "{times}x, at once");
        }
        // Drawn to its edges at the new resolution: nothing of it is lost.
        assert_eq!(crop.apply(&mut frame(2, 0), (640, 480)), (640, 480));
    }

    #[test]
    fn bands_are_measured_and_dark_frames_tell_nothing() {
        assert_eq!(borders(&frame(320, 240, [16, 12, 16, 12], 200), 320, 240), Some([16, 12, 16, 12]));
        assert_eq!(borders(&frame(320, 240, [0, 0, 0, 0], 200), 320, 240), Some([0; 4]));
        assert_eq!(borders(&frame(320, 240, [0, 0, 0, 0], 10), 320, 240), None);
    }

    #[test]
    fn a_picture_left_on_the_gpu_is_cut_as_one_read_back() {
        let bands = [8, 24, 8, 24];
        let whole = frame(320, 240, bands, 200);
        let (mut read, mut left) = (AutoCrop::new(true), AutoCrop::new(true));
        // Its edges come back three frames late.
        let mut asked = None;
        for at in 0..EVERY as usize * (WINDOW + 1) {
            read.apply(&mut whole.clone(), (320, 240));
            let due = left.due((320, 240));
            if asked == Some(at) { left.measure(&whole, (320, 240)); }
            if due { asked = Some(at + 3); }
        }
        assert_eq!((left.cut(), left.left()), (bands, (304, 192)));
        assert_eq!(read.cut(), left.cut());
        // Paused: the pixels read then are cut the same, and whole again.
        let (mut a, mut b) = (whole.clone(), whole.clone());
        assert_eq!(read.apply(&mut a, (320, 240)), left.trim(&mut b));
        assert_eq!(a, b);
        assert_eq!(left.set_on(false, &mut b), Some((320, 240)));
        assert_eq!(b, whole);
        // A late one from before the picture changed size tells nothing.
        left.due((640, 480));
        left.measure(&whole, (320, 240));
        assert_eq!(left.cut(), [0; 4]);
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
        // Something drawn in the band: it comes back on the next measure,
        // with the one below, so the picture stays in the middle.
        for _ in 0..EVERY {
            let mut v = frame(320, 240, [8, 0, 8, 24], 200);
            size = crop.apply(&mut v, (320, 240));
        }
        assert_eq!(crop.cut()[1], 0);
        assert_eq!(size, (304, 240));
    }

    #[test]
    fn a_game_that_draws_in_its_bands_now_and_then_does_not_zoom_in_and_out() {
        let mut crop = AutoCrop::new(true);
        let bands = [16, 12, 16, 12];
        // A flash in the left band for a frame, every 5 s, for a minute.
        let mut widths = vec![320];
        for i in 0..60 * 60u32 {
            let shown = if i % 300 == 299 / EVERY * EVERY { [0, 12, 16, 12] } else { bands };
            let (w, h) = crop.apply(&mut frame(320, 240, shown, 200), (320, 240));
            if *widths.last().unwrap() != w { widths.push(w); }
            if i >= 200 { assert_eq!(h, 216, "above and below nothing moved"); }
        }
        assert!(widths.len() <= 5, "the picture moved {} times: {widths:?}", widths.len() - 1);
        // Left alone, the bands go again.
        for _ in 0..12 * 60 + 60 { crop.apply(&mut frame(320, 240, bands, 200), (320, 240)); }
        assert_eq!(crop.cut(), bands);
    }

    #[test]
    fn a_known_border_is_cut_from_the_first_picture_and_never_moves() {
        let mut crop = AutoCrop::new(true);
        crop.set_border(Some([0.0555, 0.0455, 0.0417, 0.0625]));
        let bands = [40, 22, 30, 30];
        let show = |crop: &mut AutoCrop, bands| {
            crop.apply(&mut frame(720, 480, bands, 200), (720, 480));
            crop.cut()
        };
        assert_eq!(show(&mut crop, bands), bands);
        // A viewfinder, a film scene, a larger picture for a while.
        for other in [[100, 56, 100, 64], [40, 70, 30, 78], [0; 4], bands] {
            for _ in 0..600 { assert_eq!(show(&mut crop, other), bands); }
        }
        // A little more black for a while, then a pause menu drawn there
        // (Donkey Kong 64): the picture grows for neither.
        for _ in 0..300 { assert_eq!(show(&mut crop, [40, 40, 30, 48]), bands); }
        assert_eq!(show(&mut crop, bands), bands);
        // The same shares at another resolution.
        let mut crop = AutoCrop::new(true);
        crop.set_border(Some([0.0555, 0.0455, 0.0417, 0.0625]));
        crop.apply(&mut frame(1440, 960, [80, 44, 60, 60], 200), (1440, 960));
        assert_eq!(crop.cut(), [80, 44, 60, 60]);
    }

    #[test]
    fn the_black_around_a_viewfinder_is_never_cut() {
        let mut crop = AutoCrop::new(true);
        let play = |crop: &mut AutoCrop, bands, seconds| {
            for _ in 0..seconds * 60 { crop.apply(&mut frame(720, 480, bands, 200), (720, 480)); }
            crop.bands()
        };
        crop.set_fill(1.5, false);
        crop.set_aspect(1.5);
        let bands = [8, 14, 6, 18];
        assert_eq!(play(&mut crop, bands, 5), bands);
        // The camera held up for 20 s (Pokemon Snap's, its film counter on
        // the right), then down.
        assert_eq!(play(&mut crop, [66, 34, 8, 36], 20), bands, "the picture stays as it was");
        assert_eq!(play(&mut crop, bands, 1), bands);
    }

    #[test]
    fn the_bands_a_dark_scene_hid_are_right_at_the_first_lit_one() {
        let mut crop = AutoCrop::new(true);
        for _ in 0..(EVERY as usize * WINDOW) { crop.apply(&mut frame(720, 480, [90, 60, 90, 60], 200), (720, 480)); }
        for _ in 0..EVERY { crop.apply(&mut frame(720, 480, [40, 22, 30, 30], 200), (720, 480)); }
        assert_eq!(crop.cut(), [40, 22, 30, 30]);
    }

    /// A 720x480 picture drawn for the KONKR's 3:2, its bands held.
    fn wide(bands: [u32; 4], aspect: f32, stretched: bool) -> (AutoCrop, (u32, u32)) {
        let mut crop = AutoCrop::new(true);
        crop.set_fill(1.5, stretched);
        crop.set_aspect(aspect);
        let mut size = (0, 0);
        for _ in 0..(EVERY as usize * WINDOW) {
            size = crop.apply(&mut frame(720, 480, bands, 200), (720, 480));
        }
        (crop, size)
    }

    #[test]
    fn a_wide_picture_still_fills_the_screen_without_its_bands() {
        // Super Mario 64 (USA): 14 lines above, 18 below.
        let (_, size) = wide([8, 14, 6, 18], 1.5, false);
        assert_eq!(size, (672, 448));
        assert!((shown_aspect(1.5, (720, 480), size) - 1.5).abs() < 0.005);
        // Wave Race 64: the 4:3 in the middle keeps its scores.
        assert_eq!(wide([18, 58, 20, 58], 1.5, false).1, (640, 364));
        // Mario Golf's scores are stretched with it: a hair off each side.
        assert_eq!(wide([16, 12, 16, 20], 1.5, true).1, (672, 448));
        assert_eq!(wide([18, 58, 20, 58], 1.5, true).1, (682, 364));
        // Mario Kart 64 (USA): thin bands beside it, two lines go too.
        assert_eq!(wide([8, 0, 6, 6], 1.5, false).1, (706, 470));
        assert_eq!(wide([8, 0, 6, 0], 1.5, false).1, (706, 470));
        // Wide bands beside it only: they go, its lines stay.
        assert_eq!(wide([40, 0, 40, 0], 1.5, false).1, (640, 480));
    }

    #[test]
    fn a_4_3_picture_without_its_bands_fills_a_4_3_screen() {
        let on_tv = |bands: [u32; 4]| {
            let mut crop = AutoCrop::new(true);
            crop.set_fill(TV, true);
            crop.set_aspect(TV);
            let mut size = (0, 0);
            for _ in 0..(EVERY as usize * WINDOW) {
                size = crop.apply(&mut frame(640, 480, bands, 200), (640, 480));
            }
            size
        };
        // Super Mario 64: 2 % off each side, as a TV hid.
        let size = on_tv([8, 14, 6, 18]);
        assert_eq!(size, (600, 448));
        assert!((shown_aspect(TV, (640, 480), size) - TV).abs() < 0.01);
        // Wave Race 64's large bands stay rather than half its picture going.
        assert_eq!(on_tv([18, 58, 20, 58]), (602, 364));
    }

    #[test]
    fn a_games_own_16_9_fills_a_16_9_screen() {
        // Donkey Kong 64, then Perfect Dark, whose black is above and below,
        // and there under a night sky.
        for (bands, left) in [([22, 12, 22, 18], (588, 330)), ([8, 16, 6, 16], (584, 328)), ([8, 18, 6, 16], (584, 326))] {
            let mut crop = AutoCrop::new(true);
            crop.set_fill(16.0 / 9.0, true);
            crop.set_aspect(16.0 / 9.0);
            let [l, t, r, b] = bands.map(|band| band as f32);
            crop.set_border(Some([l / 640.0, t / 360.0, r / 640.0, b / 360.0]));
            let size = crop.apply(&mut frame(640, 360, bands, 200), (640, 360));
            assert_eq!(size, left);
            assert!((shown_aspect(16.0 / 9.0, (640, 360), size) - 16.0 / 9.0).abs() < 0.02);
        }
    }

    #[test]
    fn a_squashed_european_picture_gets_its_shape_back() {
        // Mario Kart 64 (Europe) on the KONKR: its race, wide, fills the
        // screen; its menus and a 4:3 race have the screen's height.
        let border = Some([0.0125, 0.0868, 0.0109, 0.0902]);
        let of = |on: bool, aspect: f32, size: (u32, u32), fill: Option<f32>| {
            let mut crop = AutoCrop::new(on);
            if let Some(shape) = fill { crop.set_fill(shape, true); }
            crop.set_aspect(aspect);
            crop.set_border(border);
            crop.set_squashed(Some(240.0 / 288.0));
            let shown = crop.apply(&mut frame(size.0, size.1, [0; 4], 200), size);
            shown_aspect(aspect * crop.stretch(), size, shown)
        };
        for (shape, width) in [(1.5, 720), (1.6, 768), (16.0 / 9.0, 854), (TV, 640)] {
            let race = of(true, shape, (width, 480), Some(shape));
            assert!((race / shape - 1.0).abs() < 0.01, "{shape}: {race}");
        }
        assert!((of(true, TV, (640, 480), Some(1.5)) - TV).abs() < 0.03);
        assert!((of(true, TV, (640, 480), None) - TV).abs() < 0.03);
        assert_eq!(of(false, 1.5, (720, 480), Some(1.5)), 1.5, "its bands shown, all as the console has it");
    }

    #[test]
    fn a_flat_screen_of_a_wide_game_keeps_its_sides() {
        let (mut crop, size) = wide([8, 14, 6, 18], TV, false);
        assert_eq!(size, (706, 448));
        // The game goes on to its 3D: the sides follow on that very frame.
        crop.set_aspect(1.5);
        assert_eq!(crop.apply(&mut frame(720, 480, [8, 14, 6, 18], 200), (720, 480)), (672, 448));
        assert_eq!(crop.bands(), [8, 14, 6, 18], "what the game leaves, for the menu's row");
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
