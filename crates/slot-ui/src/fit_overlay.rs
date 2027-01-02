//! Fit a screen bezel drawn for the KONKR's 3:2 panel to any panel.
//!
//! A bezel is a frame around a window cut for the picture, with side panels
//! carrying its art (LED, logo). The window column is scaled so the window
//! lands exactly on the picture; each side panel's art is centred in the
//! room left on its side (shrunk only when that room is narrower), over a
//! mirrored fill of the panel's plain texture. On the KONKR the result is
//! the original bezel, pixel for pixel in layout.

/// One bezel picture and where its parts are, in its own pixels.
pub struct OverlayArt<'a> {
    pub rgba: &'a [u8],
    pub size: (u32, u32),
    /// The picture the window is cut for: x0, y0, x1, y1.
    pub window: [f32; 4],
    /// The window's column, frame included: x0, x1.
    pub column: [f32; 2],
    /// Plain texture on the left and right panels, to fill wider sides.
    pub plain: [[f32; 2]; 2],
}

/// The slot. GB/GBC bezel (720x480): window cut for 3x integer.
pub fn slot_bezel(rgba: &[u8]) -> OverlayArt<'_> {
    slot_bezel_sized(rgba, (720, 480))
}

/// The same bezel from a larger master (its 3x one), its layout scaled.
pub fn slot_bezel_sized(rgba: &[u8], size: (u32, u32)) -> OverlayArt<'_> {
    let k = size.0 as f32 / 720.0;
    let s = |v: f32| v * k;
    OverlayArt {
        rgba, size,
        window: [s(120.0), s(24.0), s(600.0), s(456.0)],
        column: [s(111.0), s(609.0)],
        plain: [[s(97.0), s(109.0)], [s(612.0), s(716.0)]],
    }
}

/// Watomsk's GB/Pocket/Color overlays (960x640): window cut for the full
/// height at 10:9.
pub fn watomsk(rgba: &[u8]) -> OverlayArt<'_> {
    let x0 = (960.0 - 640.0 * 10.0 / 9.0) / 2.0;
    OverlayArt {
        rgba, size: (960, 640),
        window: [x0, 0.0, 960.0 - x0, 640.0],
        column: [x0, 960.0 - x0],
        plain: [[2.0, 12.0], [948.0, 958.0]],
    }
}

/// Render `art` for a panel of `out` pixels whose picture sits at `pic`
/// (x, y, w, h in panel pixels). Returns RGBA, `out.0 * out.1 * 4` bytes.
pub fn fit_overlay(art: &OverlayArt, out: (u32, u32), pic: [f32; 4]) -> Vec<u8> {
    let (ow, oh) = out;
    let [wx0, wy0, wx1, _] = art.window;
    let k = pic[3] / (art.window[3] - wy0);
    // Source y for an output row, aligned with the window.
    let src_y = |y: f32| wy0 + (y - pic[1]) / k;
    let col_left = pic[0] - (wx0 - art.column[0]) * k;
    let col_right = pic[0] + pic[2] + (art.column[1] - wx1) * k;
    let (sw, sh) = (art.size.0 as f32, art.size.1 as f32);
    // Each side's art: its panel strip, scaled to fit the room it has.
    let sides = [
        (0.0, col_left, 0.0, art.column[0], art.plain[0]),
        (col_right, ow as f32, art.column[1], sw, art.plain[1]),
    ].map(|(from, to, s0, s1, plain)| {
        let room = (to - from).max(0.0);
        let ks = k.min(room / (s1 - s0));
        let x = from + (room - (s1 - s0) * ks) / 2.0;
        // Vertically the strip stays centred on the picture.
        let y = pic[1] + pic[3] / 2.0 - (wy0 + art.window[3]) / 2.0 * ks;
        (from, to, s0, s1, ks, x, y, plain)
    });
    // No plain strip given (Watomsk's frames): past the art, the frame's
    // own colour, read just outside the window's column.
    let frame = sample(art, (art.column[0] - 1.0).max(0.0), (wy0 + art.window[3]) / 2.0);
    let mut rgba = vec![0u8; (ow * oh * 4) as usize];
    for oy in 0..oh {
        let y = oy as f32 + 0.5;
        for ox in 0..ow {
            let x = ox as f32 + 0.5;
            let (fx, fy) = if x >= col_left && x < col_right {
                // From the nearest edge: a picture wider than the window it was
                // cut for (black bands cut) keeps the frame at both sides.
                let wide = pic[2] - (wx1 - wx0) * k;
                let from_right = wide > 1.0 && x > pic[0] + pic[2] / 2.0;
                let fx = if from_right { wx1 - (pic[0] + pic[2] - x) / k }
                    else { wx0 + (x - pic[0]) / k };
                (fx, src_y(y))
            } else {
                let side = if x < col_left { &sides[0] } else { &sides[1] };
                let (from, _, s0, s1, ks, ax, ay, plain) = *side;
                let (u, v) = ((x - ax) / ks + s0, (y - ay) / ks);
                if u >= s0 && u < s1 && v >= 0.0 && v < sh {
                    (u, v)
                } else if plain[1] <= plain[0] {
                    rgba[((oy * ow + ox) * 4) as usize..][..4].copy_from_slice(&frame);
                    continue;
                } else {
                    // Mirrored plain texture, continuous from the column.
                    let span = plain[1] - plain[0];
                    let t = ((x - from) / k).rem_euclid(2.0 * span);
                    let u = plain[0] + if t < span { t } else { 2.0 * span - t };
                    (u, src_y(y))
                }
            };
            let px = sample(art, fx, mirror(fy, sh));
            rgba[((oy * ow + ox) * 4) as usize..][..4].copy_from_slice(&px);
        }
    }
    rgba
}

/// A logo for the band under a picture sitting at the top of the screen
/// (Watomsk's GBA and Mega Drive frames on screens narrower than the
/// picture). Opaque, on the frame's own colour, drawn at his 1080p scale.
pub struct BandArt<'a> {
    pub rgba: &'a [u8],
    pub size: (u32, u32),
}

/// Watomsk's inner shadow along the window's edge, in his 1080p pixels.
const SHADOW: [f32; 13] = [94.0, 94.0, 84.0, 67.0, 53.0, 39.0, 28.0, 19.0, 11.0, 6.0, 2.0, 0.0, 0.0];
const SHADOW_STEP: f32 = 3.0;

pub(crate) fn shadow(d: f32) -> f32 {
    let t = (d / SHADOW_STEP).max(0.0);
    let i = t.floor() as usize;
    if i >= SHADOW.len() - 1 { return 0.0; }
    SHADOW[i] + (SHADOW[i + 1] - SHADOW[i]) * (t - i as f32)
}

/// How far `(x, y)` (a pixel's middle) is from the nearest edge of the picture
/// `pic` that has some of a band overlay beside it. On an edge of the screen
/// there is no frame to cast a shadow: it only darkened the game's own border
/// (a Nintendo 64 picture as wide as the Retroid Pocket Classic).
pub(crate) fn from_the_frame(x: f32, y: f32, pic: [f32; 4], out: (u32, u32)) -> f32 {
    // Less than this between the picture and the screen's edge is no frame.
    const SEEN: f32 = 4.0;
    let (w, h) = (out.0 as f32, out.1 as f32);
    let (right, bottom) = (pic[0] + pic[2], pic[1] + pic[3]);
    let mut d = f32::INFINITY;
    for (room, away) in [(pic[0], x - pic[0]), (w - right, right - x), (pic[1], y - pic[1]), (h - bottom, bottom - y)] {
        if room >= SEEN { d = d.min(away); }
    }
    d - 0.5
}

/// What of a band's picture is its logo (x0, y0, x1, y1), without the plain
/// ground around it, nor the arcade's faint maze.
fn logo_box(art: &BandArt) -> [f32; 4] {
    let w = art.size.0 as usize;
    let mut seen = [f32::MAX, f32::MAX, 0.0f32, 0.0f32];
    for (i, px) in art.rgba.chunks_exact(4).enumerate() {
        if px[..3].iter().zip(&art.rgba[..3]).all(|(c, ground)| c.abs_diff(*ground) <= 80) { continue; }
        let (x, y) = ((i % w) as f32, (i / w) as f32);
        seen = [seen[0].min(x), seen[1].min(y), seen[2].max(x + 1.0), seen[3].max(y + 1.0)];
    }
    if seen[2] > seen[0] { seen } else { [0.0, 0.0, art.size.0 as f32, art.size.1 as f32] }
}

/// Where the logo's picture goes under the game's, `(x, y, scale)`: the logo
/// itself in the middle of the band, over 70% of its height, no more than 13%
/// of the screen's nor than 48% of its width. The arcade's were off to the
/// left, and all of them small on a square screen (Siham 2027-01-01). None is
/// smaller than Watomsk's own scale made it, unless it filled the band.
fn logo_place(art: &BandArt, out: (u32, u32), pic: [f32; 4]) -> (f32, f32, f32) {
    let (ow, oh) = (out.0 as f32, out.1 as f32);
    let bottom = pic[1] + pic[3];
    let band = (oh - bottom).max(0.0);
    let [x0, y0, x1, y1] = logo_box(art);
    let base = pic[2] / 1440.0;
    let his = (band / 120.0).clamp(base, 1.5 * base).min(ow * 0.7 / art.size.0 as f32);
    let tall = band * 0.7 / (y1 - y0);
    let s = tall.min(oh * 0.13 / (y1 - y0)).min(ow * 0.48 / (x1 - x0)).max(his.min(tall)).max(1e-3);
    (pic[0] + pic[2] / 2.0 - (x0 + x1) / 2.0 * s, bottom + band / 2.0 - (y0 + y1) / 2.0 * s, s)
}

/// The frame's colour everywhere, the window cut over the picture `pic`
/// (x, y, w, h, panel pixels) with the inner shadow, and the logo centred
/// in the band below it (see [logo_place]).
pub fn fit_band(art: &BandArt, out: (u32, u32), pic: [f32; 4]) -> Vec<u8> {
    let (ow, oh) = out;
    let bg = [art.rgba[0], art.rgba[1], art.rgba[2], 255];
    let base = pic[2] / 1440.0;
    let bottom = pic[1] + pic[3];
    let (lw, lh) = (art.size.0 as f32, art.size.1 as f32);
    let (lx, ly, s) = logo_place(art, out, pic);
    let logo = OverlayArt {
        rgba: art.rgba, size: art.size,
        window: [0.0, 0.0, 0.0, 0.0], column: [0.0, 0.0], plain: [[0.0, 0.0], [0.0, 0.0]],
    };
    let mut rgba = vec![0u8; (ow * oh * 4) as usize];
    for oy in 0..oh {
        let y = oy as f32 + 0.5;
        for ox in 0..ow {
            let x = ox as f32 + 0.5;
            let px = if x >= pic[0] && x < pic[0] + pic[2] && y >= pic[1] && y < bottom {
                [0, 0, 0, shadow(from_the_frame(x, y, pic, out) / base).round() as u8]
            } else if y >= bottom {
                let (u, v) = ((x - lx) / s, (y - ly) / s);
                if u >= 0.0 && u < lw && v >= 0.0 && v < lh {
                    sample(&logo, u, v)
                } else { bg }
            } else { bg };
            rgba[((oy * ow + ox) * 4) as usize..][..4].copy_from_slice(&px);
        }
    }
    rgba
}

fn mirror(v: f32, len: f32) -> f32 {
    let t = v.rem_euclid(2.0 * len);
    if t < len { t } else { 2.0 * len - t - 0.001 }
}

/// Bilinear sample at source pixel coordinates (pixel centres at +0.5).
fn sample(art: &OverlayArt, x: f32, y: f32) -> [u8; 4] {
    let (w, h) = (art.size.0 as i32, art.size.1 as i32);
    let (fx, fy) = (x - 0.5, y - 0.5);
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - x0, fy - y0);
    let at = |xi: i32, yi: i32| {
        let (xi, yi) = (xi.clamp(0, w - 1), yi.clamp(0, h - 1));
        let i = ((yi * w + xi) * 4) as usize;
        let p = &art.rgba[i..i + 4];
        // Premultiplied, so transparent texels never darken the edge.
        let a = p[3] as f32 / 255.0;
        [p[0] as f32 * a, p[1] as f32 * a, p[2] as f32 * a, p[3] as f32]
    };
    let (x0, y0) = (x0 as i32, y0 as i32);
    let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
    let mut out = [0u8; 4];
    let alpha = (a[3] * (1.0 - tx) + b[3] * tx) * (1.0 - ty) + (c[3] * (1.0 - tx) + d[3] * tx) * ty;
    for ch in 0..3 {
        let v = (a[ch] * (1.0 - tx) + b[ch] * tx) * (1.0 - ty)
            + (c[ch] * (1.0 - tx) + d[ch] * tx) * ty;
        out[ch] = if alpha > 0.0 { (v * 255.0 / alpha).round().clamp(0.0, 255.0) as u8 } else { 0 };
    }
    out[3] = alpha.round().clamp(0.0, 255.0) as u8;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn art(rgba: &[u8]) -> OverlayArt<'_> {
        OverlayArt {
            rgba, size: (12, 4),
            window: [4.0, 0.0, 8.0, 4.0],
            column: [3.0, 9.0],
            plain: [[0.0, 1.0], [11.0, 12.0]],
        }
    }

    #[test]
    fn at_its_own_size_the_bezel_is_unchanged() {
        let rgba: Vec<u8> = (0..12 * 4).flat_map(|i| [i as u8 * 5, 7, 9, 255]).collect();
        let out = fit_overlay(&art(&rgba), (12, 4), [4.0, 0.0, 4.0, 4.0]);
        assert_eq!(out, rgba);
    }

    /// The Retroid Pocket Classic's 4:3 picture, its band and logo under it.
    #[test]
    fn a_picture_as_wide_as_the_screen_is_shaded_along_its_band_only() {
        let (out, pic) = ((1240u32, 1080u32), [0.0, 1.0, 1240.0, 889.0]);
        let art = BandArt { rgba: &[0, 0, 0, 255], size: (1, 1) };
        let own = crate::own_overlay::draw(crate::own_overlay::Design::MasterSystem,
            crate::own_overlay::Place::Band, out, pic).unwrap();
        for rgba in [fit_band(&art, out, pic), own] {
            let shade = |x: u32, y: u32| rgba[((y * out.0 + x) * 4 + 3) as usize];
            for (x, y) in [(0, 400), (1239, 400), (600, 1), (0, 1), (1239, 1)] {
                assert_eq!(shade(x, y), 0, "the game's border at {x},{y}");
            }
            assert!(shade(600, 889) > 80, "against the band");
            assert_eq!(shade(600, 895), 255, "the band itself");
        }
        // A picture with frame all round keeps its shadow all round.
        let rgba = fit_band(&art, out, [100.0, 60.0, 1040.0, 780.0]);
        for (x, y) in [(100u32, 400u32), (1139, 400), (600, 60), (600, 839)] {
            assert!(rgba[((y * out.0 + x) * 4 + 3) as usize] > 80, "{x},{y}");
        }
    }

    /// The arcade's logos were 20 pixels to the left under a game on the
    /// Retroid Pocket Classic, and a third of the room on the RG Rotate.
    #[test]
    fn every_logo_under_a_game_is_in_the_middle_and_fills_its_room() {
        use crate::watomsk::Design::*;
        for design in [Gb, Pocket, Color, GbaClassic, Gba, GbaSp, GbaAlt, Nes, NesGrayLogo, Snes, SnesAlt,
            SnesGrayLogo, SnesGrayLogoAlt, GenesisClassic, Genesis, MegaDrive, NeoGeo, MasterSystem, PcEngine,
            TurboGrafx, N64, Sega32x, ArcadeClassics, Cps1, Cps2, Cps3] {
            let band = crate::watomsk::band(design).unwrap();
            for out in [(720, 720), (1240, 1080)] {
                let (w, h) = (out.0 as f32, out.1 as f32);
                let pic = [0.0, 0.0, w, w * 0.75];
                let (x, y, s) = logo_place(&band.art(), out, pic);
                let [x0, y0, x1, y1] = logo_box(&band.art());
                let (left, right) = (x + x0 * s, w - (x + x1 * s));
                let (above, below) = (y + y0 * s - pic[3], h - (y + y1 * s));
                assert!((left - right).abs() < 0.5 && (above - below).abs() < 0.5, "{design:?} {out:?}");
                let room = h - pic[3];
                assert!(above >= room * 0.149 && left > w * 0.2, "{design:?} {out:?}: {left} {above}");
                assert!((x1 - x0) * s > w * 0.17, "{design:?} {out:?}: {}", (x1 - x0) * s);
            }
        }
    }

    /// The Genesis's grid went a fifth further on the right of its logo, the
    /// Mega Drive's on the left, the arcade's maze on the right.
    #[test]
    fn the_pattern_behind_a_logo_goes_as_far_on_both_sides() {
        use crate::watomsk::Design::*;
        for design in [Gb, Color, GbaClassic, Gba, GbaSp, GbaAlt, Nes, Snes, GenesisClassic, Genesis, MegaDrive,
            NeoGeo, MasterSystem, PcEngine, TurboGrafx, N64, Sega32x, ArcadeClassics, Cps1, Cps2, Cps3] {
            let band = crate::watomsk::band(design).unwrap();
            let art = band.art();
            let w = art.size.0 as usize;
            // How much of the pattern there is at this distance or further.
            let [x0, _, x1, _] = logo_box(&art);
            let (middle, half) = ((x0 + x1 - 1.0) / 2.0, (x1 - x0) / 2.0);
            let mut ends = [0.0f32; 2];
            for (i, px) in art.rgba.chunks_exact(4).enumerate() {
                let away = (i % w) as f32 - middle;
                if away.abs() <= half || px[..3].iter().zip(&art.rgba[..3]).all(|(c, g)| c.abs_diff(*g) <= 10) { continue; }
                let end = &mut ends[(away > 0.0) as usize];
                *end = end.max(away.abs());
            }
            let [left, right] = ends;
            assert!((left - right).abs() <= w as f32 * 0.035, "{design:?}: {left} left, {right} right, of {w}");
        }
    }

    #[test]
    fn a_wider_panel_keeps_the_window_on_the_picture() {
        let mut rgba = vec![255u8; 12 * 4 * 4];
        for y in 0..4 {
            for x in 4..8 {
                rgba[(y * 12 + x) * 4 + 3] = 0;
            }
        }
        let out = fit_overlay(&art(&rgba), (24, 8), [8.0, 0.0, 8.0, 8.0]);
        for y in 0..8 {
            for x in (0..7).chain(9..15).chain(17..24) {
                let inside = (8..16).contains(&x);
                assert_eq!(out[(y * 24 + x) * 4 + 3] == 0, inside, "{x},{y}");
            }
        }
    }
}

#[cfg(test)]
mod preview {
    use super::*;

    /// SLOT_OVERLAY_PREVIEW=<dir> cargo test -p slot-ui preview -- --ignored
    #[test]
    #[ignore]
    fn write_previews() {
        let Ok(dir) = std::env::var("SLOT_OVERLAY_PREVIEW") else { return };
        let panels = [("kpa", 960, 640), ("rpc", 1240, 1080), ("4x3", 1440, 1080),
            ("16x9", 1920, 1080), ("16x10", 1920, 1200)];
        for (name, w, h) in panels {
            let gb = crate::bitmaps::bezel_gb();
            let fit = (w as f32 / 160.0).min(h as f32 / 144.0);
            let k = fit.floor();
            let pic = [((w as f32 - 160.0 * k) / 2.0).floor(), ((h as f32 - 144.0 * k) / 2.0).floor(),
                160.0 * k, 144.0 * k];
            let out = fit_overlay(&slot_bezel(gb), (w, h), pic);
            std::fs::write(format!("{dir}/slot-{name}-{w}x{h}.rgba"), out).unwrap();
            let pic = [((w as f32 - 160.0 * fit) / 2.0).floor(), ((h as f32 - 144.0 * fit) / 2.0).floor(),
                160.0 * fit, 144.0 * fit];
            let out = fit_overlay(&watomsk(crate::bitmaps::overlay_color()), (w, h), pic);
            std::fs::write(format!("{dir}/watomsk-{name}-{w}x{h}.rgba"), out).unwrap();
        }
    }

    /// Every logo under a 4:3 game, on the square screens.
    #[test]
    #[ignore]
    fn write_bands() {
        use crate::{own_overlay::{draw, Design as Own, Place}, watomsk::Design::*};
        let Ok(dir) = std::env::var("SLOT_OVERLAY_PREVIEW") else { return };
        for out in [(720u32, 720u32), (1240, 1080)] {
            let pic = [0.0, 0.0, out.0 as f32, out.0 as f32 * 0.75];
            let write = |name: String, rgba| std::fs::write(format!("{dir}/{name}-{}x{}.rgba", out.0, out.1), rgba).unwrap();
            for design in [Gb, Color, GbaClassic, Gba, GbaSp, GbaAlt, Nes, Snes, GenesisClassic, Genesis, MegaDrive,
                NeoGeo, MasterSystem, PcEngine, TurboGrafx, N64, Sega32x, ArcadeClassics, Cps1, Cps2, Cps3] {
                write(format!("{design:?}"), fit_band(&crate::watomsk::band(design).unwrap().art(), out, pic));
            }
            for own in [Own::MasterSystem, Own::GameGear, Own::NeoGeoPocket, Own::WonderSwanColor, Own::Lynx,
                Own::PokemonMini, Own::Pico8Colour] {
                if let Some(rgba) = draw(own, Place::Band, out, pic) { write(format!("own{own:?}"), rgba); }
            }
        }
    }
}
