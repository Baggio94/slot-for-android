//! The edge of a slot bar's picture: the colour of its housing and how tall
//! the dark bevel along its bottom is, so a Pixel Bar set under the slot can
//! take the housing's colour and cover the bevel for a seamless join.

/// A slot bar's housing colour, and its bottom bevel in canvas units.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SlotEdge {
    pub tint: [f32; 4],
    pub bevel: f32,
}

/// The slot bar's height in canvas units (its picture's height).
const BAR_UNITS: f32 = 58.0;

/// Reads the housing from a slot bar's picture: the colour at its left edge
/// just above the bottom, and how many rows from the bottom differ from it.
pub fn slot_edge(rgba: &[u8], w: u32, h: u32) -> SlotEdge {
    let (w, h) = (w as usize, h as usize);
    if w == 0 || h < 8 || rgba.len() < w * h * 4 {
        return SlotEdge { tint: [0.0, 0.0, 0.0, 1.0], bevel: 0.0 };
    }
    // Each row's average over the left 6%, where the housing is plain.
    let across = (w * 6 / 100).max(1);
    let row = |y: usize| -> [f32; 3] {
        let mut sum = [0.0f32; 3];
        for x in 0..across {
            let at = (y * w + x) * 4;
            for i in 0..3 {
                sum[i] += rgba[at + i] as f32;
            }
        }
        [sum[0] / across as f32, sum[1] / across as f32, sum[2] / across as f32]
    };
    let (from, to) = (h * 90 / 100, (h * 94 / 100).max(h * 90 / 100 + 1));
    let mut tint = [0.0f32; 3];
    for y in from..to {
        let r = row(y);
        for i in 0..3 {
            tint[i] += r[i] / (to - from) as f32;
        }
    }
    let luma = |c: [f32; 3]| c[0] + c[1] + c[2];
    let flat = luma(tint).max(3.0);
    let mut rows = 0;
    for y in (h * 70 / 100..h).rev() {
        if (luma(row(y)) - flat).abs() / flat > 0.06 { rows += 1 } else { break }
    }
    SlotEdge {
        tint: [tint[0] / 255.0, tint[1] / 255.0, tint[2] / 255.0, 1.0],
        bevel: rows as f32 * BAR_UNITS / h as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bar picture `w` x `h`: housing grey with the bottom `bevel` rows dark.
    fn bar(w: usize, h: usize, housing: u8, bevel: usize) -> Vec<u8> {
        let mut rgba = vec![0u8; w * h * 4];
        for y in 0..h {
            let v = if y >= h - bevel { housing / 3 } else { housing };
            for x in 0..w {
                rgba[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        rgba
    }

    #[test]
    fn it_reads_the_housing_colour_and_the_bevel_height() {
        let edge = slot_edge(&bar(2160, 174, 210, 6), 2160, 174);
        assert!((edge.tint[0] - 210.0 / 255.0).abs() < 0.01, "{edge:?}");
        assert_eq!(edge.tint[3], 1.0);
        assert!((edge.bevel - 2.0).abs() < 0.01, "6 rows of 174 are 2 of 58 units: {}", edge.bevel);
        assert_eq!(slot_edge(&bar(2160, 174, 210, 0), 2160, 174).bevel, 0.0, "no bevel");
        let tall = slot_edge(&bar(720, 58, 100, 4), 720, 58);
        assert!((tall.bevel - 4.0).abs() < 0.01, "at 1 texel a unit: {}", tall.bevel);
    }

    #[test]
    fn a_picture_too_small_gives_a_plain_edge() {
        assert_eq!(slot_edge(&[], 0, 0).bevel, 0.0);
        assert_eq!(slot_edge(&[0; 16], 2, 2).bevel, 0.0);
    }
}
