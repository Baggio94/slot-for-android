//! The arcade cart's label: the game's marquee behind its glass, lit from
//! behind (Siham's arcade kit). Every arcade face is drawn lit; the shelf
//! lays `veil` over the carts that are not the chosen one, so a marquee
//! comes on and goes out as the shelf moves, with no second face.

use crate::cart::CartFace;
use crate::density;
use crate::home::HomeMould;

/// What shows around a marquee narrower or taller than the glass.
const SURFACE: [f32; 3] = [20.0, 21.0, 25.0];
/// The light the marquee throws on the plastic: how wide it spreads (the
/// kit's texels, 3 per logical pixel) and how much of it there is.
const HALO: [(f32, f32); 3] = [(86.0, 0.14), (40.0, 0.29), (13.0, 0.52)];
/// How dark an unlit marquee is beside a lit one.
const UNLIT: f32 = 0.47;

/// The kit's measures are in texels at three per logical pixel.
fn kit() -> f32 { density::scale() / 3.0 }

/// A picture of any shape whole in the glass, its middle on the glass's,
/// lit: straight RGBA at the well's texels.
pub(crate) fn label(src: &[u8], sw: u32, sh: u32, w: u32, h: u32) -> Option<Vec<u8>> {
    if sw == 0 || sh == 0 || w == 0 || h == 0 || src.len() < (sw * sh * 4) as usize {
        return None;
    }
    let ratio = (w as f32 / sw as f32).min(h as f32 / sh as f32);
    let (tw, th) = (((sw as f32 * ratio).round() as u32).clamp(1, w), ((sh as f32 * ratio).round() as u32).clamp(1, h));
    let art = crate::native_assets::resample(src, sw, sh, tw, th);
    let (ox, oy) = ((w - tw) / 2, (h - th) / 2);
    let (fw, fh, k) = (w as f32, h as f32, kit());
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let mut c = SURFACE;
            if (ox..ox + tw).contains(&x) && (oy..oy + th).contains(&y) {
                let i = (((y - oy) * tw + x - ox) * 4) as usize;
                let a = art[i + 3] as f32 / 255.0;
                for (c, p) in c.iter_mut().zip(&art[i..i + 3]) { *c += (*p as f32 - *c) * a; }
            }
            let (px, py) = (x as f32, y as f32);
            // The tube is brighter in the middle, the frame shades the edge.
            let tube = 1.0 - (((px - fw * 0.5) / fw).powi(2) + ((py - fh * 0.5) / fh).powi(2)) * 0.24;
            let near = px.min(py).min(fw - 1.0 - px).min(fh - 1.0 - py) / k;
            let edge = 1.0 - 0.15 * (-near / 6.0).exp();
            let grey = c[0] * 0.22 + c[1] * 0.70 + c[2] * 0.08;
            let glass = reflection(px / fw, py / fh);
            for c in c {
                let lit = 2.0 + (grey + (c - grey) * 1.12).max(0.0).powf(0.948) * 1.632 * edge * tube;
                let lit = lit.min(255.0);
                out.push((lit + (242.0 - lit) * glass).round().clamp(0.0, 255.0) as u8);
            }
            out.push(255);
        }
    }
    Some(out)
}

/// The room on the glass: a thin light along its top and one slanted glint.
fn reflection(u: f32, v: f32) -> f32 {
    let along = |stops: &[(f32, f32)], t: f32| {
        stops.windows(2).find(|s| t <= s[1].0)
            .map(|s| s[0].1 + (s[1].1 - s[0].1) * ((t - s[0].0) / (s[1].0 - s[0].0).max(1e-6)).clamp(0.0, 1.0))
            .unwrap_or(0.0)
    };
    let top = along(&[(0.0, 0.18), (0.035, 0.035), (0.15, 0.011), (0.4, 0.0), (0.96, 0.0), (1.0, 0.048)], v);
    // The glint runs from the top left to 84% across, 75% down.
    let (dx, dy, wide) = (0.84, 0.75 * 82.0 / 290.0, 82.0 / 290.0);
    let t = ((u - 0.006) * dx + v * wide * dy) / (dx * dx + dy * dy);
    let glint = along(&[(0.0, 0.018), (0.22, 0.029), (0.221, 0.082), (0.35, 0.014), (0.4, 0.02), (0.402, 0.0),
        (0.55, 0.0), (0.79, 0.019), (1.0, 0.0)], t.clamp(0.0, 1.0));
    1.0 - (1.0 - top) * (1.0 - glint)
}

/// The light of `ink` (a box of straight RGB, `at` on a `w` x `h` face),
/// spread over `size` texels: premultiplied RGBA in 0..1, sampled anywhere.
struct Spread { cols: usize, rows: usize, cells: Vec<[f32; 4]> }

impl Spread {
    fn of(ink: impl Fn(u32, u32) -> [f32; 3], at: (u32, u32, u32, u32), w: u32, h: u32, size: f32) -> Spread {
        let cols = (w as f32 / size).round().max(1.0) as usize;
        let rows = (h as f32 / size).round().max(1.0) as usize;
        let mut cells = vec![[0.0f32; 4]; cols * rows];
        let share = (cols * rows) as f32 / (w * h) as f32;
        for y in 0..at.3 {
            for x in 0..at.2 {
                let cx = ((at.0 + x) as usize * cols / w as usize).min(cols - 1);
                let cy = ((at.1 + y) as usize * rows / h as usize).min(rows - 1);
                let c = ink(x, y);
                let cell = &mut cells[cy * cols + cx];
                for i in 0..3 { cell[i] += c[i] * share; }
                cell[3] += share;
            }
        }
        Spread { cols, rows, cells }
    }

    /// At (u, v) of the face, in 0..1.
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let fx = (u * self.cols as f32 - 0.5).clamp(0.0, (self.cols - 1) as f32);
        let fy = (v * self.rows as f32 - 0.5).clamp(0.0, (self.rows - 1) as f32);
        let (x, y) = (fx as usize, fy as usize);
        let (tx, ty) = (fx - x as f32, fy - y as f32);
        let (x1, y1) = ((x + 1).min(self.cols - 1), (y + 1).min(self.rows - 1));
        let cell = |x: usize, y: usize| self.cells[y * self.cols + x];
        let (a, b, c, d) = (cell(x, y), cell(x1, y), cell(x, y1), cell(x1, y1));
        [0, 1, 2, 3].map(|i| (a[i] * (1.0 - tx) + b[i] * tx) * (1.0 - ty) + (c[i] * (1.0 - tx) + d[i] * tx) * ty)
    }
}

/// The light a marquee throws on the plastic around it. `at`: the well on
/// the face, in texels; the face's own outline and clearness stay.
pub(crate) fn halo(face: &mut CartFace, label: &[u8], at: (u32, u32, u32, u32)) {
    let (w, h) = density::texels(face.w, face.h, face.rgba.len());
    if label.len() < (at.2 * at.3 * 4) as usize || at.0 + at.2 > w || at.1 + at.3 > h { return; }
    let ink = |x: u32, y: u32| {
        let i = ((y * at.2 + x) * 4) as usize;
        [label[i] as f32, label[i + 1] as f32, label[i + 2] as f32]
    };
    for (size, strength) in HALO {
        let light = Spread::of(ink, at, w, h, size * kit());
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                if face.rgba[i + 3] == 0 { continue; }
                let l = light.sample((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
                for c in 0..3 {
                    let under = face.rgba[i + c] as f32;
                    face.rgba[i + c] = (under * (1.0 - l[3] * strength) + l[c] * strength).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

/// What the shelf lays over an arcade cart whose marquee is off: the glass
/// goes dark and the light on the plastic goes away. The size of the face.
pub fn veil() -> CartFace {
    let mould = HomeMould::Arcade;
    let ((lw, lh), (lx, ly, ww, wh)) = (mould.size(), mould.art().label);
    let px = density::px;
    let (w, h) = (px(lw), px(lh));
    let at = (px(lx), px(ly), px(ww), px(wh));
    let spreads = HALO.map(|(size, strength)| (Spread::of(|_, _| [0.0; 3], at, w, h, size * kit()), strength));
    let outline = crate::home::dense_mask(mould);
    let k = kit();
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let inside = (at.0..at.0 + at.2).contains(&x) && (at.1..at.1 + at.3).contains(&y);
            let dark = if inside {
                let near = (x - at.0).min(y - at.1).min(at.0 + at.2 - 1 - x).min(at.1 + at.3 - 1 - y) as f32 / k;
                1.0 - (1.0 - UNLIT) * (1.0 - 0.33 * (-near / 6.0).exp())
            } else {
                let (u, v) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
                let light = spreads.iter().fold(1.0, |left, (s, strength)| left * (1.0 - s.sample(u, v)[3] * strength));
                (1.0 - light) * 0.75
            };
            let cover = outline.get((y * w + x) as usize).copied().unwrap_or(0) as f32;
            rgba.extend_from_slice(&[0, 0, 0, (dark * cover).round() as u8]);
        }
    }
    CartFace { rgba, w: lw, h: lh }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(rgba: &[u8], i: usize) -> f32 {
        rgba[i * 4..i * 4 + 3].iter().map(|c| *c as f32).sum::<f32>() / 3.0
    }

    #[test]
    fn a_marquee_of_any_shape_shows_whole_in_its_glass() {
        density::with_scale(3.0, || {
            // Wide, square, upright: red all over, the glass dark around it.
            for (sw, sh) in [(1200, 339), (600, 100), (300, 300), (200, 400)] {
                let red = [200u8, 0, 0, 255].repeat((sw * sh) as usize);
                let out = label(&red, sw, sh, 870, 246).unwrap();
                assert_eq!(out.len(), 870 * 246 * 4);
                let red_at = |x: u32, y: u32| { let i = ((y * 870 + x) * 4) as usize; out[i] > 150 && out[i + 1] < 80 };
                assert!(red_at(435, 123), "{sw}x{sh}: its middle");
                let fit = (870.0 / sw as f32).min(246.0 / sh as f32);
                let (tw, th) = (sw as f32 * fit, sh as f32 * fit);
                assert!(red_at((435.0 - tw / 2.0 + 4.0) as u32, 123) && red_at(435, (123.0 + th / 2.0 - 4.0) as u32), "{sw}x{sh}: its edges");
                if tw < 800.0 { assert!(!red_at(10, 123), "{sw}x{sh}: the glass beside it"); }
            }
            assert!(label(&[], 0, 0, 870, 246).is_none());
        });
    }

    #[test]
    fn a_marquee_that_is_not_the_chosen_one_is_dark_and_its_light_gone() {
        density::with_scale(3.0, || {
            let veil = veil();
            assert_eq!((veil.w, veil.h), HomeMould::Arcade.size());
            let w = density::px(veil.w);
            let at = |x: u32, y: u32| veil.rgba[((y * w + x) * 4 + 3) as usize];
            let (glass, beside, far) = (at(468, 279), at(468, 150), at(468, 520));
            assert!((110..=130).contains(&glass), "the glass: {glass}");
            assert!(beside > 30 && beside < glass, "just above it: {beside}");
            assert!(far < 25, "the foot of the cart: {far}");
            assert_eq!(at(2, 2), 0, "off the cart");
        });
    }

    #[test]
    fn a_lit_marquee_lights_the_plastic_around_it() {
        density::with_scale(3.0, || {
            let at = (33, 156, 870, 246);
            let label = [250u8, 40, 40, 255].repeat(870 * 246);
            let mut face = CartFace { rgba: [48u8, 49, 54, 255].repeat(936 * 540), w: 312, h: 180 };
            halo(&mut face, &label, at);
            let (near, far) = (151 * 936 + 468, 20 * 936 + 468);
            assert!(light(&face.rgba, near) > 60.0 && face.rgba[near * 4] > face.rgba[near * 4 + 1] + 25);
            assert!(light(&face.rgba, far) < light(&face.rgba, near));
            assert!(face.rgba.chunks_exact(4).all(|p| p[3] == 255));
        });
    }
}
