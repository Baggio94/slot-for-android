//! Cached cartridge cast shadows. The compact PR #151 generator drives all
//! runtime strengths; V5/V6.5 remain available as visual references.
//! Keep the silhouette fallback separate from these padded cast textures.
use slot_gfx::{Compositor, Draw, TexId};
use crate::{Body, CartFace, Face, GbShell};
use slot_store::{Cart, Outline, Platform, ShellChoice, ShellFinish};

fn smooth(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

// V5: the paired screenshots in #142 suggest ~63% opacity, a 15 px downward
// offset and an 8 px Gaussian sigma on the 720 px panel. Convert that to the
// 480-high logical canvas. These are visual estimates, not the mockup's source
// settings. Keep V4 and V5 unchanged as visual references.
const CAST_OFFSET: f32 = 10.3;
const CAST_SIGMA: f32 = 5.4;
// GB/GBC: keep the side background unchanged until the lower corner region.
// Fade into the existing shadow over 24 logical pixels, instead of clipping
// its quad at the base (V6.3) or darkening the entire side edge (V6.4).
pub const SIDE_FADE_ABOVE: f32 = 20.0;
pub const SIDE_FADE_BELOW: f32 = 4.0;

#[derive(Clone, Copy)]
enum EdgeMode { Legacy, Opaque, Clear }

#[derive(Clone, Copy)]
pub struct CastStyle {
    opacity: f32,
    side_sigma: f32,
    solid_knockout: bool,
    edge: EdgeMode,
}

pub const V5: CastStyle = CastStyle { opacity: 0.63, side_sigma: CAST_SIGMA, solid_knockout: false, edge: EdgeMode::Legacy };
// V6: 15% less opacity overall, with a narrower horizontal falloff to quiet
// the side halo. Preserve the silhouette, downward offset and vertical blur.
const V6: CastStyle = CastStyle { opacity: 0.63 * 0.85, side_sigma: 4.2, solid_knockout: true, edge: EdgeMode::Legacy };

pub fn v65_style(body: Body, clear: bool) -> CastStyle {
    // V6.5 keeps V6.4 contour blending and smoothly suppresses the upper side
    // halo on GB/GBC. Other moulds retain their approved render.
    let edge = if !matches!(body, Body::Gb(_)) { EdgeMode::Legacy }
        else if clear { EdgeMode::Clear } else { EdgeMode::Opaque };
    CastStyle { edge, ..V6 }
}

#[derive(Clone, Copy, Debug)]
pub struct CastShadow {
    tex: TexId,
    pad_x: f32,
    pad_y: f32,
    width: f32,
    height: f32,
    drop: f32,
    opacity: f32,
    contour_locked: bool,
}

impl CastShadow {
    /// Convert the contributor's compact blurred silhouette into the shared
    /// drawing geometry, including its original displacement and strength.
    pub fn from_drop(shadow: crate::DropShadow, strength: f32) -> Self {
        Self { tex: shadow.tex, pad_x: shadow.pad_x, pad_y: shadow.pad_y,
            width: 1.0 + 2.0 * shadow.pad_x, height: 1.0 + 2.0 * shadow.pad_y,
            drop: crate::DROP_DY, opacity: strength, contour_locked: false }
    }

    pub fn scaled_alpha(mut self, strength: f32) -> Self {
        self.opacity *= strength;
        self
    }

    pub fn shifted(mut self, extra: f32) -> Self {
        // A transparent shell's knockout must move exactly with its face.
        if !self.contour_locked { self.drop += extra; }
        self
    }

    /// True for a clear-shell shadow whose cutout must rotate with the face.
    pub fn contour_locked(self) -> bool { self.contour_locked }

    pub fn draw(self, x: f32, y: f32, w: f32, h: f32, alpha: f32) -> Draw {
        Draw::Tex {
            x: x - w * self.pad_x,
            y: y - h * self.pad_y + h * self.drop,
            w: w * self.width,
            h: h * self.height,
            tex: self.tex,
            alpha: alpha * self.opacity,
        }
    }

    pub fn draw_turned(self, x: f32, y: f32, w: f32, h: f32, alpha: f32, turn: f32) -> Draw {
        Draw::Turned { x: x - w * self.pad_x, y: y - h * self.pad_y + h * self.drop,
            w: w * self.width, h: h * self.height, tex: self.tex,
            alpha: alpha * self.opacity, turn }
    }
}

/// The CPU result is prepared by the cartridge raster workers, not GLES.
pub struct CastPixels {
    rgba: Vec<u8>,
    w: u32,
    h: u32,
    pad: usize,
    mask_w: u32,
    mask_h: u32,
    contour_locked: bool,
}

impl CastPixels {
    pub fn upload(&self, gpu: &mut Compositor) -> CastShadow {
        CastShadow {
            tex: gpu.create_shadow_texture(self.w, self.h, &self.rgba),
            pad_x: self.pad as f32 / self.mask_w as f32,
            pad_y: self.pad as f32 / self.mask_h as f32,
            width: self.w as f32 / self.mask_w as f32,
            height: self.h as f32 / self.mask_h as f32,
            drop: 0.0,
            opacity: 1.0,
            contour_locked: self.contour_locked,
        }
    }
}

/// One shared shadow per mould; clear GB/GBC need their own contour blend.
pub type CastKey = (Body, bool);

pub fn key(cart: &Cart) -> CastKey {
    let body = crate::body_of(cart);
    (body, matches!(body, Body::Gb(_)) && crate::is_clear(cart))
}

/// Shadow strengths use the contributor's compact blurred silhouette.
/// Keep separate handles for the soft and medium/strong drawing strength.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShadowKind { Soft, Drop }

impl ShadowKind {
    pub fn from_level(level: u8) -> Option<Self> {
        match level { 0 => None, 1 => Some(Self::Soft), _ => Some(Self::Drop) }
    }
    pub fn index(self) -> usize {
        match self { Self::Soft => 0, Self::Drop => 1 }
    }
}

pub type RenderShadowKey = (Body, bool, ShadowKind);

pub fn render_key(cart: &Cart, kind: ShadowKind) -> RenderShadowKey {
    let (body, clear) = (crate::body_of(cart), crate::is_clear(cart));
    (body, clear, kind)
}

pub enum RenderShadowPixels {
    Drop(crate::SoftShadow, f32),
    // Clear plastics need the original blurred outline with its interior
    // removed at native contour resolution; opaque carts keep PR #151 verbatim.
    ProtectedDrop(CastPixels, f32),
}

impl RenderShadowPixels {
    pub fn upload(&self, gpu: &mut Compositor) -> CastShadow {
        match self {
            Self::ProtectedDrop(pixels, strength) => pixels.upload(gpu).scaled_alpha(*strength),
            Self::Drop(pixels, strength) => {
                let tex = gpu.create_shadow_texture(pixels.w, pixels.h, &pixels.rgba);
                CastShadow::from_drop(crate::DropShadow::new(tex, pixels), *strength)
            }
        }
    }
}

/// Both algorithms run in the existing cartridge workers, never in the
/// carousel draw loop. The original PR's compact mask stays unchanged for
/// solid carts; clear shells cannot darken themselves through their plastic.
pub fn render_pixels(_cart: &Cart, _face: &CartFace, key: RenderShadowKey) -> Option<RenderShadowPixels> {
    let (body, clear, kind) = key;
    // The original PR SOFT strength is the conservative test baseline:
    // no hard contour knockout on solid carts, no Gaussian at full density.
    let strength = if kind == ShadowKind::Soft { 0.5 } else { 1.0 };
    if clear {
        Some(RenderShadowPixels::ProtectedDrop(protected_drop(body), strength))
    } else {
        Some(RenderShadowPixels::Drop(cartridge_drop(body), strength))
    }
}

/// Preserve the contributor's blur and offset, but remove the unshifted
/// shell silhouette from the shadow. This only applies to clear material,
/// for which the opaque original PR's full interior would show through.
/// Use the actual opaque bitmap contour for GB/GBC, rather than a second
/// approximate silhouette. The contributor's blur itself stays unchanged.
pub fn cartridge_drop(body: Body) -> crate::SoftShadow {
    if matches!(body, Body::Gb(_)) {
        let mask = cast_mask(body);
        let (w,h) = mask.texels();
        let coverage: Vec<u8> = mask.rgba.chunks_exact(4).map(|p| p[3]).collect();
        crate::soft_shadow_of(&coverage,w,h)
    } else { crate::soft_shadow(body) }
}

pub fn protected_drop(body: Body) -> CastPixels {
    protect_drop_contour(&cast_mask(body), &cartridge_drop(body), crate::DROP_DY)
}

/// A lifted transparent front needs a more distant projection, but the
/// unshifted knockout must still rotate with the plastic. Bake the extra
/// offset into the mask, rather than translating the entire knockout.
pub fn protected_lid_drop(body: Body) -> CastPixels {
    protect_drop_contour(&cast_mask(body), &cartridge_drop(body), crate::DROP_DY + 0.10)
}

fn protect_drop_contour(mask: &CartFace, drop: &crate::SoftShadow, offset: f32) -> CastPixels {
    let (mw, mh) = mask.texels();
    let pad = ((drop.pad_x * mw as f32).max((drop.pad_y + offset) * mh as f32)).ceil() as usize + 2;
    let (w,h) = (mw as usize + 2*pad, mh as usize + 2*pad);
    let mut rgba = vec![0u8; w*h*4];
    // Bake the original normalized downward offset into the pixels so
    // the knockout remains aligned with the actual cart at every size.
    let sample = |u: f32, v: f32| {
        let sx = (u + drop.pad_x) / (1.0 + 2.0 * drop.pad_x) * drop.w as f32 - 0.5;
        let sy = (v - offset + drop.pad_y) / (1.0 + 2.0 * drop.pad_y) * drop.h as f32 - 0.5;
        let (x0,y0) = (sx.floor() as i32,sy.floor() as i32);
        let (fx,fy) = (sx-x0 as f32,sy-y0 as f32);
        let at = |x: i32,y: i32| {
            if x < 0 || y < 0 || x >= drop.w as i32 || y >= drop.h as i32 { 0.0 }
            else { drop.rgba[(y as usize*drop.w as usize+x as usize)*4+3] as f32 }
        };
        (at(x0,y0)*(1.0-fx)+at(x0+1,y0)*fx)*(1.0-fy)
            +(at(x0,y0+1)*(1.0-fx)+at(x0+1,y0+1)*fx)*fy
    };
    for y in 1..h-1 {
        for x in 1..w-1 {
            let inside = (pad..pad+mw as usize).contains(&x) && (pad..pad+mh as usize).contains(&y);
            let cover = if inside { mask.rgba[((y-pad)*mw as usize+x-pad)*4+3] } else { 0 };
            let outside = if cover >= 250 { 0.0 } else { 1.0-cover as f32/255.0 };
            let (u,v) = ((x as f32+0.5-pad as f32)/mw as f32,
                         (y as f32+0.5-pad as f32)/mh as f32);
            rgba[(y*w+x)*4+3] = (sample(u,v)*outside).round().clamp(0.0,255.0) as u8;
        }
    }
    CastPixels { rgba, w:w as u32,h:h as u32,pad,mask_w:mw,mask_h:mh,contour_locked:true }
}

#[cfg(test)]
mod protected_drop_tests {
    use super::*;
    #[test]
    fn original_drop_keeps_its_outer_shadow_without_darkening_clear_plastic() {
        let (w,h) = (128u32,96u32);
        let mask = CartFace { rgba: vec![255; (w*h*4) as usize],w,h };
        let original = crate::soft_shadow_of(&vec![255;(w*h) as usize],w,h);
        let protected = protect_drop_contour(&mask,&original,crate::DROP_DY);
        let p = protected.pad;
        let at = |x:usize,y:usize| protected.rgba[(y*protected.w as usize+x)*4+3];
        for y in p..p+h as usize {
            for x in p..p+w as usize { assert_eq!(at(x,y),0,"clear plastic interior"); }
        }
        assert!(at(p+w as usize/2,p+h as usize+2)>0,"the bottom still casts a shadow");
        let lifted=protect_drop_contour(&mask,&original,crate::DROP_DY+0.10);
        let p2=lifted.pad;
        let a2=|x:usize,y:usize| lifted.rgba[(y*lifted.w as usize+x)*4+3];
        assert_eq!(a2(p2+w as usize/2,p2+h as usize/2),0,"the lifted lid stays clear");
        assert!(a2(p2+w as usize/2,p2+h as usize+9)>at(p+w as usize/2,p+h as usize+9),
            "a lifted lid casts a more visible shadow below its foot");
        assert!((0..protected.w as usize).all(|x| at(x,0)==0 && at(x,protected.h as usize-1)==0));
        assert!((0..protected.h as usize).all(|y| at(0,y)==0 && at(protected.w as usize-1,y)==0));
    }
}

/// The exact opaque GB/GBC bitmap contour used in the approved V6.5 test.
pub fn cast_mask(body: Body) -> CartFace {
    match body {
        Body::Gba => crate::cart_shadow(),
        Body::Home(mould) => crate::home_cart_shadow(mould),
        Body::Special(mould) => crate::special_cart_shadow(mould),
        Body::Gb(shell) => {
            let cart = Cart {
                platform: if shell == GbShell::Notched { Platform::Gb } else { Platform::Gbc },
                stem: "gb-outline".into(), title: "GB".into(), code: String::new(),
                rom: format!("{}gb-outline", crate::TEST_CART_SCHEME).into(),
                label: None, battery: false,
                shell: Some(ShellChoice {
                    outline: if shell == GbShell::Notched { Outline::Notched } else { Outline::Rounded },
                    colour: [91, 162, 191], finish: ShellFinish::Solid,
                }),
            };
            let mut mask = crate::cart_face_with(&cart, None);
            for p in mask.rgba.chunks_exact_mut(4) { p[..3].fill(0); }
            mask
        }
    }
}

/// Draw at the same resting size the carousel uses, then transform the
/// padded quad with the face for every animation. Do not blur per frame.
pub fn for_cart(cart: &Cart, face: &CartFace, key: CastKey) -> Option<CastPixels> {
    let (body, clear) = key;
    let mut mask = cast_mask(body);
    if mask.texels() != face.texels() {
        // At the renderer's 1x fallback the worker may already have
        // filtered a face to native texture density. Match its coverage.
        let (w, h) = mask.texels();
        let (fw, fh) = face.texels();
        let rgba = crate::native_assets::resample(&mask.rgba, w, h, fw, fh);
        mask = CartFace { rgba, w: fw, h: fh };
    }
    if mask.texels() != face.texels() { return None; }
    let scale = crate::shelf::fit() * crate::shelf_box_for(cart).0 / mask.texels().0 as f32;
    if !scale.is_finite() || scale <= 0.0 { return None; }
    Some(cast_pixels(&mask, scale, v65_style(body, clear), Some(face)))
}

/// Historical preview entry point: preserve the approved V6.5 reference.
pub fn cast_shadow(gpu: &mut Compositor, mask: &CartFace, scale: f32, style: CastStyle, face: Option<&CartFace>) -> CastShadow {
    cast_pixels(mask, scale, style, face).upload(gpu)
}

pub fn cast_pixels(mask: &CartFace, scale: f32, style: CastStyle, face: Option<&CartFace>) -> CastPixels {
    let (mw, mh) = mask.texels();
    if matches!(style.edge, EdgeMode::Clear) {
        assert_eq!(face.expect("clear shadow needs the rendered face alpha").texels(), (mw, mh));
    }
    let sigma = CAST_SIGMA / scale;
    let side_sigma = style.side_sigma / scale;
    let offset = CAST_OFFSET / scale;
    let radius = (3.0 * sigma).ceil() as i32;
    let pad = radius as usize + offset.ceil() as usize + 1;
    let (w, h) = (mw as usize + 2 * pad, mh as usize + 2 * pad);
    let mut shape = vec![0.0f32; w * h];
    for y in 0..mh as usize {
        for x in 0..mw as usize {
            shape[(y + pad) * w + x + pad] =
                mask.rgba[(y * mw as usize + x) * 4 + 3] as f32 / 255.0;
        }
    }
    let kernel = |sigma: f32| {
        let mut taps: Vec<f32> = (-radius..=radius)
            .map(|i| (-0.5 * (i as f32 / sigma).powi(2)).exp()).collect();
        let sum: f32 = taps.iter().sum();
        for weight in &mut taps { *weight /= sum; }
        taps
    };
    let horizontal = kernel(side_sigma);
    let vertical = kernel(sigma);
    let mut across = vec![0.0f32; w * h];
    let mut blurred = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            for (tap, &weight) in horizontal.iter().enumerate() {
                let sx = x as i32 + tap as i32 - radius;
                if (0..w as i32).contains(&sx) {
                    across[y * w + x] += shape[y * w + sx as usize] * weight;
                }
            }
        }
    }
    for y in 0..h {
        for x in 0..w {
            for (tap, &weight) in vertical.iter().enumerate() {
                let sy = y as i32 + tap as i32 - radius;
                if (0..h as i32).contains(&sy) {
                    blurred[y * w + x] += across[sy as usize * w + x] * weight;
                }
            }
        }
    }
    let mut rgba = vec![0u8; w * h * 4];
    let bottom = (0..mh as usize).rfind(|&y| {
        (0..mw as usize).any(|x| mask.rgba[(y * mw as usize + x) * 4 + 3] > 127)
    }).expect("shadow mask must have a body") + 1;
    for y in 0..h {
        let sy = y as f32 - offset;
        let y0 = sy.floor() as i32;
        let f = sy - y0 as f32;
        // A continuous zero-slope fade retains the soft lower shadow without
        // the side contrast that made the bitmap's light rim stand out. The
        // padded quad stays intact, including its rounded lower-corner falloff.
        let side_fade = if matches!(style.edge, EdgeMode::Legacy) { 1.0 } else {
            let from_base = (y as f32 + 0.5 - (pad + bottom) as f32) * scale;
            smooth((from_base + SIDE_FADE_ABOVE) / (SIDE_FADE_ABOVE + SIDE_FADE_BELOW))
        };
        for x in 0..w {
            let sample = |row: i32| {
                if (0..h as i32).contains(&row) { blurred[row as usize * w + x] }
                else { 0.0 }
            };
            let shifted = sample(y0) * (1.0 - f) + sample(y0 + 1) * f;
            // Knock out the unshifted silhouette: clear Cart Studio plastics
            // and their labels must not be darkened by their own cast shadow.
            // Some imported masks (Neo Geo) have 252-254 alpha throughout
            // their solid interior. Treat near-opaque coverage as solid for
            // the knockout, so it cannot leak a faint shadow through a shell.
            // Keep the V5 reference's original calculation unchanged.
            let cover = shape[y * w + x];
            let outside = match style.edge {
                EdgeMode::Legacy => {
                    if style.solid_knockout && cover >= 250.0 / 255.0 { 0.0 }
                    else { 1.0 - cover }
                }
                // Opaque plastic already hides the shadow. Knocking it out
                // again applies its antialiasing twice, leaving a light rim.
                EdgeMode::Opaque => 1.0,
                EdgeMode::Clear => {
                    // The face quad stops at its texture bounds; the padded
                    // shadow quad does not. Leave a one-texel guard at those
                    // bounds so linear filtering cannot carry the knockout
                    // beyond the face and create a bright line below its base.
                    let at_quad_edge = x <= pad || x >= pad + mw as usize - 1
                        || y <= pad || y >= pad + mh as usize - 1;
                    let a = if (pad..pad + mw as usize).contains(&x)
                        && (pad..pad + mh as usize).contains(&y) {
                        face.unwrap().rgba[((y - pad) * mw as usize + x - pad) * 4 + 3] as f32 / 255.0
                    } else { 0.0 };
                    // The final face blend contributes another (1-a). Account
                    // for it once, while keeping the clear shell's interior
                    // free of its own shadow. Labels stay protected as well.
                    let coverage = cover.max(a);
                    if at_quad_edge { 1.0 }
                    else if coverage >= 250.0 / 255.0 { 0.0 }
                    else { ((1.0 - coverage) / (1.0 - a)).clamp(0.0, 1.0) }
                }
            };
            rgba[(y * w + x) * 4 + 3] =
                (255.0 * style.opacity * shifted * outside * side_fade).round() as u8;
        }
    }
    // Leave a transparent perimeter so GL's clamped texture edge cannot streak.
    assert!((0..w).all(|x| rgba[x * 4 + 3] == 0 && rgba[((h - 1) * w + x) * 4 + 3] == 0));
    assert!((0..h).all(|y| rgba[(y * w) * 4 + 3] == 0 && rgba[(y * w + w - 1) * 4 + 3] == 0));
    CastPixels { rgba, w: w as u32, h: h as u32, pad, mask_w: mw, mask_h: mh, contour_locked:false }
}

