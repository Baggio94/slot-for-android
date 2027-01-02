//! Upscale v1.7 Slot source PNGs to KONKR texture density without altering
//! original 720x480 geometry, animation curves, ROMs, or save files.
//! The KONKR framebuffer is already native 960x640; preprocessing transparent
//! source art avoids repeated fractional bilinear sampling on display.
pub const NATIVE_W: u32 = 960;
pub const NATIVE_H: u32 = 640;

/// Panel texels per Slot pixel: the panel density once the runtime sets it,
/// otherwise the KONKR's 4/3.
fn native_scale() -> f32 {
    let s = crate::density::scale();
    if s > 1.0 { s } else { 4.0 / 3.0 }
}

/// Full-canvas texture size at panel density (960x640 on the KONKR).
pub fn native_w() -> u32 {
    (slot_gfx::out_w() as f32 * native_scale()).round() as u32
}

pub fn native_h() -> u32 {
    (slot_gfx::OUT_H as f32 * native_scale()).round() as u32
}

#[derive(Clone, Copy)]
struct Tap { at: usize, weight: f32 }

fn mitchell(x: f32) -> f32 {
    // Mitchell-Netravali, B=C=1/3.
    const B: f32 = 1.0 / 3.0;
    const C: f32 = 1.0 / 3.0;
    let a=x.abs();
    if a<1.0 {
        ((12.0-9.0*B-6.0*C)*a*a*a+(-18.0+12.0*B+6.0*C)*a*a+6.0-2.0*B)/6.0
    } else if a<2.0 {
        ((-B-6.0*C)*a*a*a+(6.0*B+30.0*C)*a*a+(-12.0*B-48.0*C)*a+8.0*B+24.0*C)/6.0
    } else { 0.0 }
}

/// Each output pixel's source taps. Enlarging uses Mitchell's four taps;
/// reducing widens the kernel by the ratio, so a 3x master shrunk to the
/// KONKR's 4/3 averages every source pixel instead of skipping some.
fn taps(input:u32,output:u32)->Vec<Vec<Tap>> {
    let ratio=(input as f32/output as f32).max(1.0);
    (0..output).map(|n|{
        let pos=(n as f32+0.5)*input as f32/output as f32-0.5;
        let reach=2.0*ratio;
        let first=(pos-reach).ceil() as i32;
        let last=(pos+reach).floor() as i32;
        let mut out:Vec<Tap>=(first..=last).map(|p|Tap{
            at:p.clamp(0,input as i32-1) as usize,
            weight:mitchell((pos-p as f32)/ratio),
        }).filter(|t|t.weight!=0.0).collect();
        let sum:f32=out.iter().map(|t|t.weight).sum();
        if sum!=0.0 { for t in &mut out { t.weight/=sum; } }
        out
    }).collect()
}

/// Returns RGBA upload pixels and physical texture dimensions. Keep existing
/// Draw::Tex coordinates in logical units. This is filtering, NOT invented detail.
pub fn native_rgba(src:&[u8],w:u32,h:u32)->(Vec<u8>,u32,u32) {
    let Some(expected)=w.checked_mul(h).and_then(|n|n.checked_mul(4)) else {
        return (src.to_vec(),w,h);
    };
    let (nw,nh)=(native_w().max(NATIVE_W),native_h().max(NATIVE_H));
    if w==0||h==0||src.len()!=expected as usize||w>=nw||h>=nh {
        return (src.to_vec(),w,h);
    }
    let s=native_scale() as f64;
    let (tw,th)=((w as f64*s).round() as u32,(h as f64*s).round() as u32);
    if tw>nw||th>nh||(tw==w&&th==h) {
        return (src.to_vec(),w,h);
    }
    (resample(src,w,h,tw,th),tw,th)
}

/// A PNG master filtered straight to `tw` x `th`, whatever its own size: a
/// 3x master is reduced, a 1x one enlarged, in one Mitchell pass.
pub fn png_at(bytes: &[u8], tw: u32, th: u32) -> Vec<u8> {
    let (rgba, sw, sh) = crate::art::decode_png_bytes(bytes).expect("a bundled png decodes");
    resample(&rgba, sw, sh, tw, th)
}

/// A PNG master for a `w` x `h` (logical) layer at panel density, like
/// `native_rgba` but filtered from the master's own pixels.
pub fn native_png(bytes: &[u8], w: u32, h: u32) -> (Vec<u8>, u32, u32) {
    let s = native_scale() as f64;
    let (tw, th) = ((w as f64 * s).round() as u32, (h as f64 * s).round() as u32);
    (png_at(bytes, tw, th), tw, th)
}

/// Mitchell-filter `src` (`w` x `h`) to `tw` x `th`, alpha-correctly.
pub(crate) fn resample(src:&[u8],w:u32,h:u32,tw:u32,th:u32)->Vec<u8> {
    if (tw,th)==(w,h) || src.len()!=(w*h*4) as usize {
        return src.to_vec();
    }
    let (xs,ys)=(taps(w,tw),taps(h,th));
    let (w,tw,th)=(w as usize,tw as usize,th as usize);
    // Premultiplied RGB + alpha, filtered across then down.
    let pre:Vec<[f32;4]>=src.chunks_exact(4).map(|p|{
        let a=p[3] as f32/255.0;
        [a*p[0] as f32/255.0,a*p[1] as f32/255.0,a*p[2] as f32/255.0,a]
    }).collect();
    let mut across=vec![[0.0f32;4];tw*h as usize];
    for y in 0..h as usize {
        let row=&pre[y*w..(y+1)*w];
        for (x,x_taps) in xs.iter().enumerate() {
            let mut acc=[0.0f32;4];
            for t in x_taps {
                let p=row[t.at];
                for c in 0..4 {acc[c]+=t.weight*p[c];}
            }
            across[y*tw+x]=acc;
        }
    }
    let mut dst=vec![0u8;tw*th*4];
    for (y,y_taps) in ys.iter().enumerate() {
        for x in 0..tw {
            let mut accum=[0.0f32;4];
            for t in y_taps {
                let p=across[t.at*tw+x];
                for c in 0..4 {accum[c]+=t.weight*p[c];}
            }
            let k=(y*tw+x)*4;
            let alpha=accum[3].clamp(0.0,1.0);
            dst[k+3]=(alpha*255.0).round() as u8;
            // Even alpha=1/255 still needs its premultiplied hue.
            // The old threshold produced a dark fringe on clear GBC shells.
            if dst[k+3]>0 && accum[3]>0.0 {
                for ch in 0..3 {
                    dst[k+ch]=((accum[ch]/accum[3]).clamp(0.0,1.0)*255.0).round() as u8;
                }
            }
        }
    }
    dst
}

/// Refit a full-width slot band (`tw` x `th` texels, mouth centred) to `out`
/// texels wide: the ends and the mouth stay as drawn, the plain housing
/// between them is repeated or shortened, each join faded over so that none
/// shows. The curve beside a mouth (N64, PC Engine) is never repeated: it
/// left a notch each side on 16:9. Identity when `out == tw`.
pub fn refit_band(src: &[u8], tw: u32, th: u32, out: u32) -> Vec<u8> {
    let s = tw as f32 / slot_gfx::BASE_W as f32;
    let texels = |logical: f32| (logical * s).round() as usize;
    // From the centre: the mouth and its surround end at `plain`, the end
    // cap is the last 40.
    let (cap, core, plain, fade) = (texels(40.0), texels(160.0), texels(225.0), texels(20.0));
    let (tw, th, out) = (tw as usize, th as usize, out as usize);
    if out == tw || src.len() != tw * th * 4 || out < 2 * (cap + core + fade) || tw / 2 < plain + cap + 2 * fade {
        return src.to_vec();
    }
    let (c, oc) = (tw / 2, out / 2);
    let mut dst = vec![0u8; out * th * 4];
    for left in [true, false] {
        // One side, from the centre out: `have` columns drawn, `want` wanted.
        let (have, want) = if left { (c, oc) } else { (tw - c, out - oc) };
        let to = |at: usize| if left { oc - 1 - at } else { oc + at };
        let from = |at: usize| if left { c - 1 - at } else { c + at };
        let edge = have - cap;
        // Each piece starts `shift` columns further out than drawn.
        let pieces = want.saturating_sub(have).div_ceil(edge - fade - plain).max(1);
        let shift = |k: usize| (want as i64 - have as i64) * k as i64 / pieces as i64;
        for at in 0..want {
            // The last piece whose first column is reached, faded in over the one before it.
            let start = |k: usize| (edge - fade) as i64 + if want > have { shift(k - 1) } else { shift(k) };
            let k = (1..=pieces).rev().find(|&k| at as i64 >= start(k)).unwrap_or(0);
            let here = from((at as i64 - shift(k)) as usize);
            let into = if k == 0 { fade } else { (at as i64 - start(k)) as usize };
            let before = if into < fade { from((at as i64 - shift(k - 1)) as usize) } else { here };
            let part = (into as f32 + 0.5) / fade.max(1) as f32;
            for y in 0..th {
                let (d, a, b) = ((y * out + to(at)) * 4, (y * tw + before) * 4, (y * tw + here) * 4);
                if into >= fade {
                    dst[d..d + 4].copy_from_slice(&src[b..b + 4]);
                } else {
                    for ch in 0..4 {
                        dst[d + ch] = (src[a + ch] as f32 * (1.0 - part) + src[b + ch] as f32 * part).round() as u8;
                    }
                }
            }
        }
    }
    dst
}

/// Design clearance around the seated cart: the usual bars have 8 logical
/// pixels per side. The slim HuCard receives a tighter 4 per side.
/// Keep the original three themes and all outer housing details.
pub fn slot_mouth_width(family: usize) -> f32 {
    let seated = if matches!(family,2|3) {288.0} else {240.0};
    seated + if family==16 {8.0} else {16.0}
}

/// The existing HuCard master was already brought to 256 by refit_hole.py.
/// Refit just its central receiving area, before the screen-width refit.
/// Nothing outside the 320-wide protected centre is changed.
pub fn refit_console_mouth(src:&[u8],w:u32,h:u32,family:usize)->Vec<u8> {
    if family!=16 || src.len()!=(w*h*4) as usize || w==0 || h==0 {return src.to_vec();}
    let old=256.0f32;
    let new=slot_mouth_width(family);
    let scale=w as f32/720.0;
    let mut dst=src.to_vec();
    for x in 0..w {
        let q=(x as f32+0.5-w as f32/2.0)/scale;
        let a=q.abs();
        if a>=160.0 {continue;}
        let from=if a<=new/2.0 {a*old/new}
            else {old/2.0+(a-new/2.0)*(160.0-old/2.0)/(160.0-new/2.0)};
        let sx=(w as f32/2.0+q.signum()*from*scale-0.5).clamp(0.0,(w-1) as f32);
        let x0=sx.floor() as u32; let x1=(x0+1).min(w-1); let f=sx-x0 as f32;
        for y in 0..h {
            let at=((y*w+x)*4) as usize;
            let l=((y*w+x0)*4) as usize; let r=((y*w+x1)*4) as usize;
            let al=src[l+3] as f32; let ar=src[r+3] as f32;
            let alpha=al*(1.0-f)+ar*f;
            dst[at+3]=alpha.round() as u8;
            for k in 0..3 {
                dst[at+k]=if alpha>0.0 {
                    ((src[l+k] as f32*al*(1.0-f)+src[r+k] as f32*ar*f)/alpha).round().clamp(0.0,255.0) as u8
                } else {0};
            }
        }
    }
    dst
}

/// The Neo Geo and PC Engine bars' housing made solid: their art has clear
/// rows along its top and bottom, and the Neo Geo's a clear column where each
/// end was joined on. A cart going in, or the game itself, showed through.
/// Each takes the nearest solid texel; the opening stays as it is.
pub fn solid_slot_housing(src: &[u8], w: u32, h: u32, family: usize) -> Vec<u8> {
    let mut dst = src.to_vec();
    if !matches!(family, 15 | 16) || w == 0 || h == 0 || src.len() != (w * h * 4) as usize {
        return dst;
    }
    let s = w as f32 / slot_gfx::BASE_W as f32;
    let (w, h) = (w as i64, h as i64);
    let solid = |x: i64, y: i64| (0..w).contains(&x) && (0..h).contains(&y)
        && src[((y * w + x) * 4 + 3) as usize] >= 250;
    let reach = (6.0 * s).ceil() as i64;
    for y in 0..h {
        let foot = y as f32 >= h as f32 - 3.0 * s;
        for x in 0..w {
            let opening = (x as f32 + 0.5 - w as f32 / 2.0).abs() < 132.0 * s;
            if src[((y * w + x) * 4 + 3) as usize] == 255 || (opening && !foot) {
                continue;
            }
            // The diagonals for the round corners, clear along both their sides.
            let near = (0..=reach).find_map(|d| [(x - d, y), (x + d, y), (x, y - d), (x, y + d),
                (x - d, y - d), (x + d, y - d), (x - d, y + d), (x + d, y + d)]
                .into_iter().find(|&(x, y)| solid(x, y)));
            if let Some((nx, ny)) = near {
                let (to, from) = (((y * w + x) * 4) as usize, ((ny * w + nx) * 4) as usize);
                dst[to..to + 3].copy_from_slice(&src[from..from + 3]);
                dst[to + 3] = 255;
            }
        }
    }
    dst
}

/// Seal only narrow enclosed alpha gaps in the Neo Geo/HuCard foreground
/// housing, not the actual opening. A transparent run must be bracketed
/// vertically by opaque housing and span no more than two logical pixels.
/// All other console art remains byte-for-byte unchanged.
pub fn seal_slot_front(src:&[u8],w:u32,h:u32,family:usize)->Vec<u8> {
    if !matches!(family,15|16) || w==0 || h==0 || src.len()!=(w*h*4) as usize {
        return src.to_vec();
    }
    let mut dst=src.to_vec();
    let max_gap=((w as f32/720.0)*2.0).ceil() as u32;
    // The slot front's mouth is centred; keep the outer housing/end caps.
    let start=(w as f32*200.0/720.0).round() as u32;
    let end=w-start;
    let at=|x:u32,y:u32| ((y*w+x)*4) as usize;
    for x in start..end {
        let mut y=1;
        while y+1<h {
            let from=y;
            if src[at(x,y-1)+3]<250 || src[at(x,y)+3]==255 {y+=1;continue;}
            while y<h && src[at(x,y)+3]<250 {y+=1;}
            if y==from { // near-opaque scan texel, not a cutout
                if src[at(x,y+1)+3]>=250 {dst[at(x,y)+3]=255;}
                y+=1;continue;
            }
            if y>=h || y-from>max_gap {continue;}
            // A real slot opening extends more than this vertically. Preserve
            // isolated corner antialiasing by requiring a broad horizontal seam.
            let side=(w as f32/720.0*3.0).ceil() as u32;
            if x<side || x+side>=w {continue;}
            if ![x-side,x+side].into_iter().all(|xx|
                src[at(xx,from-1)+3]>=250 && src[at(xx,y)+3]>=250
                    && src[at(xx,from)+3]<250) {continue;}
            let a=at(x,from-1);let b=at(x,y);
            for row in from..y {
                let p=at(x,row);
                let f=(row-from+1) as f32/(y-from+1) as f32;
                if src[p+3]<16 {
                    for k in 0..3 {dst[p+k]=(src[a+k] as f32*(1.0-f)+src[b+k] as f32*f).round() as u8;}
                }
                dst[p+3]=255;
            }
        }
    }
    dst
}

#[cfg(test)]
mod seal_tests {
    use super::*;
    #[test]
    fn only_a_thin_enclosed_seam_is_sealed_not_the_receiving_mouth() {
        let (w,h)=(720u32,58u32);
        let src:Vec<u8>=(0..w*h).flat_map(|i| {
            let (x,y)=(i%w,i/w);
            [30,40,50,if (240..480).contains(&x)&&((2..20).contains(&y)||y==35) {0} else {255}]
        }).collect();
        for family in [15,16] {
            let fixed=seal_slot_front(&src,w,h,family);
            assert_eq!(fixed[((35*w+360)*4+3) as usize],255);
            assert_eq!(fixed[((10*w+360)*4+3) as usize],0);
            assert_eq!(&fixed[..200*4],&src[..200*4]);
        }
        assert_eq!(seal_slot_front(&src,w,h,6),src);
    }
}

#[cfg(test)]
mod mouth_tests {
    use super::*;
    #[test]
    fn hu_card_opening_is_tighter_and_outer_artwork_unchanged() {
        let (w,h)=(720u32,2u32);
        let src:Vec<u8>=(0..w*h).flat_map(|i| {
            let x=i%w;
            [19,37,59,if (232..488).contains(&x) {0} else {255}]
        }).collect();
        let pce=refit_console_mouth(&src,w,h,16);
        let row=&pce[..w as usize*4];
        let open:Vec<_>=row.chunks_exact(4).enumerate().filter(|(_,p)|p[3]<128).map(|(x,_)|x).collect();
        assert_eq!((open[0],open[open.len()-1]+1),(236,484));
        assert_eq!(&src[..200*4],&pce[..200*4]);
        assert_eq!(&src[520*4..720*4],&pce[520*4..720*4]);
        assert_eq!(slot_mouth_width(16),248.0);
        for family in 0..16 {assert_eq!(refit_console_mouth(&src,w,h,family),src);}
    }
}

#[cfg(test)]
mod band_tests {
    use super::refit_band;

    #[test]
    fn a_band_keeps_its_mouth_and_ends_at_any_width() {
        let (tw, th) = (960u32, 2u32);
        let src: Vec<u8> = (0..tw * th).flat_map(|i| {
            let x = (i % tw) as u16;
            [(x & 0xff) as u8, (x >> 8) as u8, 0, 255]
        }).collect();
        assert_eq!(refit_band(&src, tw, th, tw), src);
        let col = |px: &[u8], _w: u32, x: u32| u16::from_le_bytes([px[(x * 4) as usize], px[(x * 4 + 1) as usize]]);
        for out in [1138u32, 853 * 4 / 3, 640, 736] {
            let o = refit_band(&src, tw, th, out);
            assert_eq!(o.len(), (out * th * 4) as usize);
            assert_eq!(col(&o, out, 0), 0);
            assert_eq!(col(&o, out, out - 1), 959);
            assert_eq!(col(&o, out, out / 2), 480, "mouth centred at {out}");
            assert_eq!(col(&o, out, out / 2 - 213), 480 - 213);
        }
    }

    /// A console's bar as slot. draws it, before it takes the screen's width.
    fn bar(family: usize, theme: usize, front: bool) -> (Vec<u8>, u32, u32) {
        use crate::bitmaps::{home_slot_png, SLOT_H, SLOT_W};
        let (back_png, front_png) = home_slot_png(family, theme);
        let (px, w, h) = super::native_png(if front { front_png } else { back_png }, SLOT_W, SLOT_H);
        let px = super::solid_slot_housing(&px, w, h, family);
        let px = super::refit_console_mouth(&px, w, h, family);
        (if front { super::seal_slot_front(&px, w, h, family) } else { px }, w, h)
    }

    /// 3.5.0-textures29: on 16:9 the N64's bar had a notch each side, the
    /// curve beside its opening drawn a second time.
    #[test]
    fn no_join_shows_on_a_console_bar_at_any_screen_shape() {
        // The sharpest change of light from one column to the next, beside the opening.
        let step = |px: &[u8], w: u32, h: u32| {
            let light = |x: u32, y: u32| {
                let k = ((y * w + x) * 4) as usize;
                px[k] as f32 * 0.3 + px[k + 1] as f32 * 0.59 + px[k + 2] as f32 * 0.11
            };
            (3..w / 2 - 150).flat_map(|x| [x, w - 1 - x]).map(|x|
                (0..h).map(|y| (light(x, y) - light(x - 1, y)).abs()).sum::<f32>() / h as f32)
                .fold(0.0, f32::max)
        };
        let look = |theme: usize| for family in 0..crate::bitmaps::CONSOLE_SLOTS {
            let (px, w, h) = bar(family, theme, false);
            let drawn = step(&px, w, h);
            for out in [480, 551, 640, 768, 854, 1066, 1120] {
                let wide = (w as f32 * out as f32 / 720.0).round() as u32;
                let seen = step(&refit_band(&px, w, h, wide), wide, h);
                assert!(seen <= drawn * 1.05 + 0.2,
                    "{} theme {theme} on {out}: a step of {seen}, {drawn} as drawn", crate::themes::CONSOLES[family]);
            }
        };
        std::thread::scope(|all| for theme in 0..3 {
            all.spawn(move || look(theme));
        });
    }

    /// The arcade's bar was cut at its four corners and seven others were
    /// rounded: the wallpaper showed there (3.5.0-arcade35).
    #[test]
    fn no_console_bar_has_an_empty_corner() {
        for theme in 0..3 {
            for family in 0..crate::bitmaps::CONSOLE_SLOTS {
                let (px, w, h) = bar(family, theme, true);
                let end = w / 40;
                for y in 0..h {
                    for x in (0..end).chain(w - end..w) {
                        assert_eq!(px[((y * w + x) * 4 + 3) as usize], 255,
                            "{} theme {theme} at {x},{y}", crate::themes::CONSOLES[family]);
                    }
                }
            }
        }
    }

    /// The game showed through the Neo Geo's and PC Engine's bars, along
    /// their edges and in two fine lines near the Neo Geo's ends.
    #[test]
    fn nothing_shows_through_the_neo_geo_and_pc_engine_bars_but_their_opening() {
        for theme in 0..3 {
            for family in [15, 16] {
                for front in [false, true] {
                    let (px, w, h) = bar(family, theme, front);
                    let s = w as f32 / 720.0;
                    for (i, texel) in px.chunks_exact(4).enumerate() {
                        let (x, y) = (i as u32 % w, i as u32 / w);
                        let opening = (x as f32 + 0.5 - w as f32 / 2.0).abs() < 134.0 * s;
                        let foot = y as f32 >= h as f32 - 3.0 * s;
                        assert!((opening && !foot) || texel[3] == 255,
                            "family {family} theme {theme} front {front}: {} at {x},{y}", texel[3]);
                    }
                    let middle = (((h / 4) * w + w / 2) * 4 + 3) as usize;
                    assert_eq!(px[middle], if front { 0 } else { 255 }, "the opening stays");
                }
            }
        }
    }
}
