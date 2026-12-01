//! Interface > Cart Shadow: a soft shadow that follows a cart's outline.
//!
//! The shadow is made from the outline every body already defines (`spec`),
//! so a new cart shape gets its shadow with no extra work. It is kept small
//! on purpose: the outline is averaged down to `SHADOW_W` texels across and
//! blurred, and the GPU's linear filter smooths it back up when it is drawn
//! at the cart's size, so one body costs about 14 KB and one quad per cart.
use crate::cart::{body_outline, Body};
use crate::density::Face;
use slot_gfx::{Draw, TexId};

/// Texels across the cart, whatever its size or the screen's density.
const SHADOW_W: u32 = 64;
/// Box-blur radii in texels, applied in turn: 3 texels of reach.
const BLUR: [usize; 2] = [2, 1];
/// Texels of margin on every side: the blur's reach and two more, so the
/// texture's outer rows are exactly transparent and the shadow ends in the
/// background with no visible edge.
const SHADOW_PAD: usize = 3 + 2;

/// A body's shadow, ready to upload: black, with the blurred outline as alpha.
pub struct SoftShadow {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
    /// The margin around the cart as a share of the cart's width / height.
    pub pad_x: f32,
    pub pad_y: f32,
}

impl Face for SoftShadow {
    fn rgba(&self) -> &[u8] {
        &self.rgba
    }
    fn texels(&self) -> (u32, u32) {
        (self.w, self.h)
    }
}

/// A body's shadow once uploaded: what `Shelf` needs to draw it.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct DropShadow {
    pub tex: TexId,
    pub pad_x: f32,
    pub pad_y: f32,
}

impl DropShadow {
    pub fn new(tex: TexId, shadow: &SoftShadow) -> DropShadow {
        DropShadow { tex, pad_x: shadow.pad_x, pad_y: shadow.pad_y }
    }

    /// The shadow of a cart (or lid) at (x, y, w, h): wider than it by the
    /// blur's margin and `drop` (a share of its height) lower.
    pub fn draw(&self, x: f32, y: f32, w: f32, h: f32, drop: f32, alpha: f32) -> Draw {
        let (x, y, w, h) = self.rect(x, y, w, h, drop);
        Draw::Tex { x, y, w, h, tex: self.tex, alpha }
    }

    /// As `draw`, turned by `turn` radians about its own centre: for the
    /// shadow of something that turns, like the core picker's lid.
    pub fn draw_turned(&self, x: f32, y: f32, w: f32, h: f32, drop: f32, alpha: f32, turn: f32) -> Draw {
        let (x, y, w, h) = self.rect(x, y, w, h, drop);
        Draw::Turned { x, y, w, h, tex: self.tex, alpha, turn }
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32, drop: f32) -> (f32, f32, f32, f32) {
        (
            x - w * self.pad_x,
            y - h * self.pad_y + h * drop,
            w * (1.0 + 2.0 * self.pad_x),
            h * (1.0 + 2.0 * self.pad_y),
        )
    }
}

/// The soft shadow of `body`'s outline.
pub fn soft_shadow(body: Body) -> SoftShadow {
    let (mask, tw, th) = body_outline(body);
    soft_shadow_of(&mask, tw, th)
}

/// The soft shadow of an outline: `mask` is `tw` x `th` coverage, 0..=255.
pub fn soft_shadow_of(mask: &[u8], tw: u32, th: u32) -> SoftShadow {
    let (tw, th) = (tw.max(1) as usize, th.max(1) as usize);
    assert_eq!(mask.len(), tw * th, "an outline is one coverage byte per texel");
    let cw = tw.min(SHADOW_W as usize);
    let ch = ((th * cw + tw / 2) / tw).max(1);
    let (w, h) = (cw + 2 * SHADOW_PAD, ch + 2 * SHADOW_PAD);

    // Average the outline down into the middle of a zeroed grid.
    let mut grid = vec![0.0f32; w * h];
    for oy in 0..ch {
        let (y0, y1) = (oy * th / ch, ((oy + 1) * th / ch).max(oy * th / ch + 1));
        for ox in 0..cw {
            let (x0, x1) = (ox * tw / cw, ((ox + 1) * tw / cw).max(ox * tw / cw + 1));
            let mut sum = 0u32;
            for y in y0..y1 {
                sum += mask[y * tw + x0..y * tw + x1].iter().map(|&c| c as u32).sum::<u32>();
            }
            let n = ((y1 - y0) * (x1 - x0)) as f32;
            grid[(oy + SHADOW_PAD) * w + ox + SHADOW_PAD] = sum as f32 / (255.0 * n);
        }
    }

    let mut line = vec![0.0f32; w.max(h) + 1];
    for r in BLUR {
        for y in 0..h {
            box_blur(&mut grid[y * w..(y + 1) * w], r, &mut line);
        }
        let mut column = vec![0.0f32; h];
        for x in 0..w {
            for y in 0..h {
                column[y] = grid[y * w + x];
            }
            box_blur(&mut column, r, &mut line);
            for y in 0..h {
                grid[y * w + x] = column[y];
            }
        }
    }

    let mut rgba = Vec::with_capacity(w * h * 4);
    for v in grid {
        rgba.extend_from_slice(&[0, 0, 0, (v.clamp(0.0, 1.0) * 255.0).round() as u8]);
    }
    SoftShadow {
        rgba,
        w: w as u32,
        h: h as u32,
        pad_x: SHADOW_PAD as f32 / cw as f32,
        pad_y: SHADOW_PAD as f32 / ch as f32,
    }
}

/// Average each value with its `r` neighbours either side (zero beyond the
/// ends), in place; `sums` is scratch at least one longer than `values`.
fn box_blur(values: &mut [f32], r: usize, sums: &mut [f32]) {
    let n = values.len();
    sums[0] = 0.0;
    for i in 0..n {
        sums[i + 1] = sums[i] + values[i];
    }
    let width = (2 * r + 1) as f32;
    for i in 0..n {
        let (lo, hi) = (i.saturating_sub(r), (i + r + 1).min(n));
        values[i] = (sums[hi] - sums[lo]) / width;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(s: &SoftShadow, x: usize, y: usize) -> u8 {
        s.rgba[(y * s.w as usize + x) * 4 + 3]
    }

    #[test]
    fn a_solid_block_is_solid_inside_and_fades_past_its_edge() {
        let s = soft_shadow_of(&vec![255; 200 * 100], 200, 100);
        assert_eq!((s.w, s.h), (64 + 10, 32 + 10));
        assert_eq!(alpha(&s, 35, 19), 255, "the middle is the full shadow");
        let edge = alpha(&s, SHADOW_PAD, 19);
        assert!(edge > 60 && edge < 200, "half-way at the outline: {edge}");
        assert_eq!(alpha(&s, 0, 19), 0, "and gone at the margin");
    }

    #[test]
    fn it_follows_the_outline_and_stays_symmetric() {
        // A block with its top-right corner cut away, like a notched cart.
        let (w, h) = (128usize, 128usize);
        let mut mask = vec![255u8; w * h];
        for y in 0..48 { for x in 80..w { mask[y * w + x] = 0; } }
        let s = soft_shadow_of(&mask, 128, 128);
        let (cut, kept) = (alpha(&s, 64, 14), alpha(&s, 14, 14));
        assert!(cut < kept / 3, "the cut corner casts little: {cut} vs {kept}");
        let flat = soft_shadow_of(&vec![255; w * h], 128, 128);
        for i in 0..flat.w as usize {
            assert_eq!(alpha(&flat, i, 30), alpha(&flat, flat.w as usize - 1 - i, 30));
        }
    }

    #[test]
    fn the_outer_rows_are_transparent_so_no_edge_shows_against_the_background() {
        for (mask, w, h) in [(vec![255u8; 360 * 212], 360, 212), (vec![255; 17 * 90], 17, 90)] {
            let s = soft_shadow_of(&mask, w, h);
            let (sw, sh) = (s.w as usize, s.h as usize);
            for ring in 0..2 {
                for x in 0..sw { assert_eq!((alpha(&s, x, ring), alpha(&s, x, sh - 1 - ring)), (0, 0), "row {ring}"); }
                for y in 0..sh { assert_eq!((alpha(&s, ring, y), alpha(&s, sw - 1 - ring, y)), (0, 0), "column {ring}"); }
            }
        }
    }

    #[test]
    fn size_and_margin_do_not_depend_on_the_outline_resolution() {
        let a = soft_shadow_of(&vec![255; 360 * 212], 360, 212);
        let b = soft_shadow_of(&vec![255; 1080 * 636], 1080, 636);
        assert_eq!((a.w, a.h), (b.w, b.h));
        assert!((a.pad_x - b.pad_x).abs() < 1e-6 && (a.pad_y - b.pad_y).abs() < 1e-3);
        assert!(a.rgba.len() <= 16 * 1024, "a small texture: {} bytes", a.rgba.len());
    }

    #[test]
    fn a_turned_shadow_is_the_same_quad_turned_about_its_centre() {
        let d = DropShadow { tex: TexId::from_raw(3), pad_x: 0.05, pad_y: 0.08 };
        let (flat, turned) = (d.draw(10.0, 20.0, 100.0, 60.0, 0.03, 0.4), d.draw_turned(10.0, 20.0, 100.0, 60.0, 0.03, 0.4, -0.04));
        match (flat, turned) {
            (Draw::Tex { x, y, w, h, tex, alpha }, Draw::Turned { x: tx, y: ty, w: tw, h: th, tex: tt, alpha: ta, turn }) =>
                assert_eq!((x, y, w, h, tex, alpha, -0.04), (tx, ty, tw, th, tt, ta, turn)),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn tiny_and_empty_outlines_do_not_panic() {
        let s = soft_shadow_of(&[255], 1, 1);
        assert_eq!((s.w, s.h), (1 + 10, 1 + 10));
        assert!(soft_shadow_of(&vec![0; 40], 8, 5).rgba.iter().all(|&b| b == 0));
    }
}
