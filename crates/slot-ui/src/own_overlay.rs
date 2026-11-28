//! slot.'s own overlays for the 3.0 systems, in Watomsk's style (Siham
//! 2026-11-21): black, the console's logo read top to bottom in the bar
//! on the right (centred in the band under a picture at the top of the
//! screen), a red power light on the left, Watomsk's inner shadow along
//! the window. Only the Sega ones keep his faint grid behind the logo.
//! Drawn for the real panel, so the window is always the picture's rect.

/// One of the overlays.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Design {
    MasterSystem, GameGear,
    NeoGeoPocket, NeoGeoPocketColor,
    WonderSwan, WonderSwanColor,
    Lynx, LynxGold,
    PokemonMini,
    /// PICO-8's (3.2, Siham 2026-11-28): the PICO Pocket pack's look
    /// (AnotherGlossy's), the colour logo, PICO-8's palette on black. Drawn
    /// from the logo's own pixels (PICO8_CELLS), no picture.
    Pico8Pocket, Pico8Colour, Pico8Palette,
}

/// The overlays drawn from a logo picture.
pub const ALL: [Design; 9] = [
    Design::MasterSystem, Design::GameGear,
    Design::NeoGeoPocket, Design::NeoGeoPocketColor,
    Design::WonderSwan, Design::WonderSwanColor,
    Design::Lynx, Design::LynxGold,
    Design::PokemonMini,
];

/// Where the logo goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// Bars left and right of the picture.
    Side,
    /// The picture at the top of the screen, a band under it.
    Band,
}

fn logo_png(design: Design) -> &'static [u8] {
    use Design::*;
    match design {
        // Drawn from PICO8_CELLS (pico8_draw): never asked for a picture.
        Pico8Pocket | Pico8Colour | Pico8Palette => POWER_PNG,
        MasterSystem => include_bytes!("../../../assets/overlays-3.0/master-system.png"),
        GameGear => include_bytes!("../../../assets/overlays-3.0/game-gear.png"),
        NeoGeoPocket => include_bytes!("../../../assets/overlays-3.0/neo-geo-pocket.png"),
        NeoGeoPocketColor => include_bytes!("../../../assets/overlays-3.0/neo-geo-pocket-color.png"),
        WonderSwan => include_bytes!("../../../assets/overlays-3.0/wonderswan.png"),
        WonderSwanColor => include_bytes!("../../../assets/overlays-3.0/wonderswan-color.png"),
        Lynx => include_bytes!("../../../assets/overlays-3.0/lynx.png"),
        LynxGold => include_bytes!("../../../assets/overlays-3.0/lynx-gold.png"),
        PokemonMini => include_bytes!("../../../assets/overlays-3.0/pokemon-mini.png"),
    }
}

const POWER_PNG: &[u8] = include_bytes!("../../../assets/overlays-3.0/power.png");

/// Sega's overlays keep the grid behind the logo (Siham 2026-11-21).
fn grid(design: Design) -> bool {
    matches!(design, Design::MasterSystem | Design::GameGear)
}

/// A side bar narrower than this share of the screen's height would only
/// cover the picture's edge (8 %: 86 px on 1080, the Master System's bars
/// on a 3:2 screen are 90, as the NES's).
pub const MIN_BAR: f32 = 0.08;

/// An RGBA picture and its size.
struct Image {
    rgba: Vec<u8>,
    w: u32,
    h: u32,
}

impl Image {
    fn decode(bytes: &[u8]) -> Option<Image> {
        let (rgba, w, h) = crate::art::decode_png_bytes(bytes)?;
        Some(Image { rgba, w, h })
    }

    /// Premultiplied texel, clamped to the edge.
    fn at(&self, x: i32, y: i32) -> [f32; 4] {
        let x = x.clamp(0, self.w as i32 - 1) as u32;
        let y = y.clamp(0, self.h as i32 - 1) as u32;
        let p = &self.rgba[((y * self.w + x) * 4) as usize..][..4];
        let a = p[3] as f32 / 255.0;
        [p[0] as f32 * a, p[1] as f32 * a, p[2] as f32 * a, p[3] as f32]
    }

    /// Bilinear, premultiplied, at source pixel coordinates.
    fn bilinear(&self, x: f32, y: f32) -> [f32; 4] {
        let (fx, fy) = (x - 0.5, y - 0.5);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let (x0, y0) = (x0 as i32, y0 as i32);
        let (a, b, c, d) = (self.at(x0, y0), self.at(x0 + 1, y0),
            self.at(x0, y0 + 1), self.at(x0 + 1, y0 + 1));
        let mut out = [0.0; 4];
        for i in 0..4 {
            out[i] = (a[i] * (1.0 - tx) + b[i] * tx) * (1.0 - ty)
                + (c[i] * (1.0 - tx) + d[i] * tx) * ty;
        }
        out
    }

    /// The average over a screen pixel's footprint (`step` source pixels),
    /// so a logo shrunk a lot keeps its thin strokes smooth.
    fn area(&self, x: f32, y: f32, step: f32) -> [f32; 4] {
        let n = step.ceil().clamp(1.0, 8.0) as i32;
        let mut sum = [0.0; 4];
        for j in 0..n {
            for i in 0..n {
                let sx = x + step * ((i as f32 + 0.5) / n as f32 - 0.5);
                let sy = y + step * ((j as f32 + 0.5) / n as f32 - 0.5);
                let p = self.bilinear(sx, sy);
                for c in 0..4 { sum[c] += p[c]; }
            }
        }
        sum.map(|v| v / (n * n) as f32)
    }
}

/// The panel being drawn, opaque black to start with.
struct Canvas {
    rgba: Vec<u8>,
    w: u32,
    h: u32,
}

impl Canvas {
    fn new(w: u32, h: u32) -> Canvas {
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for p in rgba.chunks_exact_mut(4) { p[3] = 255; }
        Canvas { rgba, w, h }
    }

    /// Lay `rgb` over the pixel at `alpha` (0..1).
    fn over(&mut self, x: i32, y: i32, rgb: [f32; 3], alpha: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || alpha <= 0.0 { return; }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        let a = alpha.min(1.0);
        for c in 0..3 {
            let v = self.rgba[i + c] as f32 * (1.0 - a) + rgb[c] * a;
            self.rgba[i + c] = v.round().clamp(0.0, 255.0) as u8;
        }
    }

    /// Lay a premultiplied texel over the pixel.
    fn over_pre(&mut self, x: i32, y: i32, p: [f32; 4]) {
        let a = p[3] / 255.0;
        if a <= 0.0 { return; }
        self.over(x, y, [p[0] / a, p[1] / a, p[2] / a], a);
    }

    /// Draw `img` scaled into the box x, y, w, h; `turned`: a quarter turn
    /// clockwise first, so a logo reads top to bottom.
    fn image(&mut self, img: &Image, [x, y, w, h]: [f32; 4], turned: bool) {
        let (sw, sh) = if turned { (img.h as f32, img.w as f32) } else { (img.w as f32, img.h as f32) };
        let step = sw / w.max(1e-3);
        for oy in y.floor() as i32..(y + h).ceil() as i32 {
            for ox in x.floor() as i32..(x + w).ceil() as i32 {
                let u = (ox as f32 + 0.5 - x) / w * sw;
                let v = (oy as f32 + 0.5 - y) / h * sh;
                if u < 0.0 || v < 0.0 || u >= sw || v >= sh { continue; }
                // Turned: the picture's left edge is the logo's top.
                let (su, sv) = if turned { (v, img.h as f32 - u) } else { (u, v) };
                let p = if step > 1.0 { img.area(su, sv, step) } else { img.bilinear(su, sv) };
                self.over_pre(ox, oy, p);
            }
        }
    }

    /// Watomsk's faint grid, fading from its middle, in the box.
    fn grid(&mut self, [x, y, w, h]: [f32; 4]) {
        let step = (self.h as f32 / 36.0).max(10.0);
        let line = (self.h as f32 / 540.0).max(1.0);
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let gx0 = x + (w % step) / 2.0;
        let gy0 = y + (h % step) / 2.0;
        for oy in y.max(0.0) as i32..(y + h).min(self.h as f32) as i32 {
            for ox in x.max(0.0) as i32..(x + w).min(self.w as f32) as i32 {
                let (px, py) = (ox as f32 - gx0, oy as f32 - gy0);
                let on = px.rem_euclid(step) < line || py.rem_euclid(step) < line;
                if !on { continue; }
                let d = (((ox as f32 + 0.5 - cx) / (w / 2.0)).powi(2)
                    + ((oy as f32 + 0.5 - cy) / (h / 2.0)).powi(2)).sqrt();
                let f = (1.0 - d).clamp(0.0, 1.0).powf(0.7);
                self.over(ox, oy, [255.0; 3], 0.42 * f);
            }
        }
    }

    /// A disc of `rgb`, its edge smoothed over a pixel.
    fn disc(&mut self, cx: f32, cy: f32, r: f32, rgb: [f32; 3], alpha: f32) {
        for oy in (cy - r - 1.0) as i32..=(cy + r + 1.0) as i32 {
            for ox in (cx - r - 1.0) as i32..=(cx + r + 1.0) as i32 {
                let d = ((ox as f32 + 0.5 - cx).powi(2) + (oy as f32 + 0.5 - cy).powi(2)).sqrt();
                self.over(ox, oy, rgb, alpha * (r + 0.5 - d).clamp(0.0, 1.0));
            }
        }
    }

    /// A soft red glow around a point.
    fn glow(&mut self, cx: f32, cy: f32, r: f32, alpha: f32) {
        for oy in (cy - 2.0 * r) as i32..=(cy + 2.0 * r) as i32 {
            for ox in (cx - 2.0 * r) as i32..=(cx + 2.0 * r) as i32 {
                let d = ((ox as f32 + 0.5 - cx).powi(2) + (oy as f32 + 0.5 - cy).powi(2)).sqrt() / r;
                self.over(ox, oy, [220.0, 30.0, 30.0], alpha * (-2.5 * d * d).exp());
            }
        }
    }

    /// The handhelds' power light with POWER under it, in the bar at
    /// x0..x1.
    fn power_light(&mut self, x0: f32, x1: f32, power: &Image) {
        let h = self.h as f32;
        let r = (h / 110.0).max(5.0);
        let (cx, cy) = ((x0 + x1) / 2.0, h * 0.70);
        self.glow(cx, cy, r * 3.0, 0.45);
        self.disc(cx, cy, r, [255.0, 80.0, 70.0], 1.0);
        self.disc(cx - r * 0.25, cy - r * 0.25, r * 0.4, [255.0, 190.0, 180.0], 1.0);
        let th = ((x1 - x0) * 0.17).min(h / 45.0).max(12.0) * 0.78;
        let tw = th * power.w as f32 / power.h as f32;
        self.image(power, [cx - tw / 2.0, cy + r * 3.0, tw, th], false);
    }

    /// The Master System's: a red light bar along the screen's left edge,
    /// as on Watomsk's Genesis overlay.
    fn power_bar(&mut self, width: f32) {
        let h = self.h as f32;
        let bh = (h / 40.0).max(6.0);
        let cy = h * 0.88;
        let bw = width * 0.95;
        for oy in (cy - 3.0 * bh) as i32..=(cy + 3.0 * bh) as i32 {
            for ox in 0..(bw + 2.0 * bh) as i32 {
                let dx = (ox as f32 + 0.5 - bw).max(0.0);
                let dy = ((oy as f32 + 0.5 - cy).abs() - bh / 2.0).max(0.0);
                let d = (dx * dx + dy * dy).sqrt() / bh;
                self.over(ox, oy, [230.0, 20.0, 20.0], 0.47 * (-1.5 * d * d).exp());
            }
        }
        for oy in (cy - bh / 2.0) as i32..(cy + bh / 2.0) as i32 {
            for ox in 0..bw as i32 { self.over(ox, oy, [200.0, 10.0, 10.0], 1.0); }
        }
        self.disc(width / 2.0, cy, 3.0, [255.0, 110.0, 100.0], 1.0);
    }

    /// Cut the window over the picture, Watomsk's inner shadow along it.
    fn window(&mut self, [x, y, w, h]: [f32; 4], base: f32) {
        for oy in y.max(0.0) as i32..(y + h).min(self.h as f32).ceil() as i32 {
            for ox in x.max(0.0) as i32..(x + w).min(self.w as f32).ceil() as i32 {
                let (px, py) = (ox as f32 + 0.5, oy as f32 + 0.5);
                if px < x || py < y || px >= x + w || py >= y + h { continue; }
                let d = (px - x).min(x + w - px).min(py - y).min(y + h - py) - 0.5;
                let i = ((oy as u32 * self.w + ox as u32) * 4) as usize;
                self.rgba[i..i + 4].copy_from_slice(
                    &[0, 0, 0, crate::fit_overlay::shadow(d / base).round() as u8]);
            }
        }
    }
}

/// A box of `aspect` (w / h) as big as fits in `max_w` x `max_h`.
fn fit(aspect: f32, max_w: f32, max_h: f32) -> (f32, f32) {
    if max_w / max_h > aspect { (max_h * aspect, max_h) } else { (max_w, max_w / aspect) }
}

/// The overlay for a `out` panel whose picture sits at `pic` (x, y, w, h,
/// panel pixels). The logo grows with the room it has (Siham 2026-11-21):
/// Watomsk's Genesis bar, 115 px on a 1080 screen, carries a logo about a
/// third of the height long.
pub fn draw(design: Design, place: Place, out: (u32, u32), pic: [f32; 4]) -> Option<Vec<u8>> {
    if matches!(design, Design::Pico8Pocket | Design::Pico8Colour | Design::Pico8Palette) {
        return pico8_draw(design, place, out, pic);
    }
    let (pw, ph) = (out.0 as f32, out.1 as f32);
    let logo = Image::decode(logo_png(design))?;
    let mut canvas = Canvas::new(out.0, out.1);
    let la = logo.w as f32 / logo.h as f32;
    match place {
        Place::Side => {
            let left = pic[0].max(0.0);
            let right0 = (pic[0] + pic[2]).min(pw);
            let right = pw - right0;
            let g = (right / (0.106 * ph)).max(1.0).sqrt().min(1.9);
            // Turned, the logo is 1 / la wide for 1 tall.
            let (w, h) = fit(1.0 / la, (ph * 0.075 * g).min(right * 0.45), (ph * 0.36 * g).min(ph * 0.6));
            let (x, y) = (right0 + (right - w) / 2.0, (ph - h) / 2.0);
            if grid(design) {
                let (gw, gh) = (right * 0.96, (ph * 0.92).min(h * 1.6));
                canvas.grid([right0 + (right - gw) / 2.0, (ph - gh) / 2.0, gw, gh]);
            }
            canvas.image(&logo, [x, y, w, h], true);
            if design == Design::MasterSystem {
                canvas.power_bar(left);
            } else {
                let power = Image::decode(POWER_PNG)?;
                canvas.power_light(0.0, left, &power);
            }
        }
        Place::Band => {
            let top = pic[1] + pic[3];
            let band = (ph - top).max(0.0);
            let g = (band / (0.15 * ph)).max(1.0).sqrt().min(1.6);
            let (w, h) = fit(la, pw * 0.36 * g, (band * 0.45).min(ph * 0.06 * g));
            let (x, y) = ((pw - w) / 2.0, top + (band - h) / 2.0);
            if grid(design) {
                let (gw, gh) = ((pw * 0.8).min(w * 2.2), band * 0.9);
                canvas.grid([(pw - gw) / 2.0, top + (band - gh) / 2.0, gw, gh]);
            }
            canvas.image(&logo, [x, y, w, h], false);
        }
    }
    canvas.window(pic, ph / 1080.0);
    Some(canvas.rgba)
}

// ---------------------------------------------------------------------
// PICO-8's overlays (3.2, Siham 2026-11-28), drawn from the logo's own
// pixels as slot.'s previews were: A the PICO Pocket pack's look (near
// black, the sparkle and POWER on the left, the logo in grey on the
// right), B the colour logo and the sparkle as the power light, C the
// cream logo and PICO-8's sixteen colours on black. Every logo reads
// bottom to top, as the pack's.

/// PICO-8's logo, one character a pixel: '.' none, 'a' its black outline,
/// 'd' its cream letters, the others the sparkle's colours.
const PICO8_CELLS: [&str; 11] = [
    ".................................a...",
    "................................aba..",
    "...............................acdea.",
    "..............................afdddga",
    "..aaaaaaaaa..aaa..aaaa.....aaaaahdia.",
    ".addddaddddaadddaadddda...addddaaja..",
    "addaddaaddaaddaaaddaddaaaaadaada.a...",
    "adddddaaddaadda.addaddaddaddddda.....",
    "addaaa.addaaddaaaddaddaaaaddaada.....",
    "adda..addddaddddadddda...addddda.....",
    ".aa....aaaaaaaaaaaaaa.....aaaaa......",
];

fn pico8_colour(c: u8) -> Option<[f32; 3]> {
    Some(match c {
        b'a' => [0.0, 0.0, 0.0],
        b'b' => [255.0, 0.0, 77.0],
        b'c' => [255.0, 163.0, 0.0],
        b'd' => P8_CREAM,
        b'e' => [255.0, 204.0, 170.0],
        b'f' => [255.0, 255.0, 39.0],
        b'g' => [255.0, 119.0, 168.0],
        b'h' => [0.0, 231.0, 86.0],
        b'i' => [131.0, 118.0, 156.0],
        b'j' => [41.0, 173.0, 255.0],
        _ => return None,
    })
}

const P8_CREAM: [f32; 3] = [255.0, 241.0, 232.0];
const P8_GREY: [f32; 3] = [83.0, 78.0, 76.0];
/// PICO-8's sixteen colours.
const P8_PALETTE: [[f32; 3]; 16] = [
    [0.0, 0.0, 0.0], [29.0, 43.0, 83.0], [126.0, 37.0, 83.0], [0.0, 135.0, 81.0],
    [171.0, 82.0, 54.0], [95.0, 87.0, 79.0], [194.0, 195.0, 199.0], [255.0, 241.0, 232.0],
    [255.0, 0.0, 77.0], [255.0, 163.0, 0.0], [255.0, 236.0, 39.0], [0.0, 228.0, 54.0],
    [41.0, 173.0, 255.0], [131.0, 118.0, 156.0], [255.0, 119.0, 168.0], [255.0, 204.0, 170.0],
];

/// POWER in PICO-8's own 3x5 letters.
const P8_POWER: [[&str; 5]; 5] = [
    ["111", "101", "111", "100", "100"],
    ["111", "101", "101", "101", "111"],
    ["101", "101", "101", "111", "111"],
    ["111", "100", "110", "100", "111"],
    ["111", "101", "110", "101", "101"],
];

/// Some of the logo's pixels, `w` x `h` of them.
struct Cells {
    px: Vec<(i32, i32, [f32; 3])>,
    w: i32,
    h: i32,
}

impl Cells {
    fn pick(keep: impl Fn(i32, i32, u8) -> bool) -> Cells {
        let mut px = Vec::new();
        for (y, row) in PICO8_CELLS.iter().enumerate() {
            for (x, c) in row.bytes().enumerate() {
                let (x, y) = (x as i32, y as i32);
                if let Some(rgb) = pico8_colour(c) {
                    if keep(x, y, c) { px.push((x, y, rgb)); }
                }
            }
        }
        let (x0, y0) = (px.iter().map(|p| p.0).min().unwrap_or(0), px.iter().map(|p| p.1).min().unwrap_or(0));
        for p in &mut px { p.0 -= x0; p.1 -= y0; }
        let w = px.iter().map(|p| p.0 + 1).max().unwrap_or(0);
        let h = px.iter().map(|p| p.1 + 1).max().unwrap_or(0);
        Cells { px, w, h }
    }

    /// The cream letters PICO-8 (the logo's lower rows, left of the sparkle).
    fn letters() -> Cells { Cells::pick(|x, y, c| y >= 5 && x < 32 && c == b'd') }

    /// The sparkle, without its outline.
    fn sparkle() -> Cells { Cells::pick(|x, y, c| y < 6 && x >= 31 && c != b'a') }

    /// The whole logo with its outline, untrimmed.
    fn whole() -> Cells {
        let mut px = Vec::new();
        for (y, row) in PICO8_CELLS.iter().enumerate() {
            for (x, c) in row.bytes().enumerate() {
                if let Some(rgb) = pico8_colour(c) { px.push((x as i32, y as i32, rgb)); }
            }
        }
        Cells { px, w: PICO8_CELLS[0].len() as i32, h: PICO8_CELLS.len() as i32 }
    }

    /// These cells grown by one all round (the letters' dark outline).
    fn grown(&self) -> Cells {
        let mut on = vec![false; ((self.w + 2) * (self.h + 2)) as usize];
        for &(x, y, _) in &self.px {
            for dy in 0..3 {
                for dx in 0..3 { on[((y + dy) * (self.w + 2) + x + dx) as usize] = true; }
            }
        }
        let px = (0..self.h + 2).flat_map(|y| (0..self.w + 2).map(move |x| (x, y)))
            .filter(|&(x, y)| on[(y * (self.w + 2) + x) as usize])
            .map(|(x, y)| (x, y, [0.0; 3])).collect();
        Cells { px, w: self.w + 2, h: self.h + 2 }
    }

    /// Width and height on screen at `cell` pixels a cell; `turned`: a
    /// quarter turn, reading bottom to top.
    fn size(&self, cell: f32, turned: bool) -> (f32, f32) {
        if turned { (self.h as f32 * cell, self.w as f32 * cell) } else { (self.w as f32 * cell, self.h as f32 * cell) }
    }
}

impl Canvas {
    /// A filled box, its edges on whole pixels.
    fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, rgb: [f32; 3]) {
        let (x0, y0) = (x.round().max(0.0) as i32, y.round().max(0.0) as i32);
        let x1 = ((x + w).round() as i32).min(self.w as i32);
        let y1 = ((y + h).round() as i32).min(self.h as i32);
        for oy in y0..y1 {
            for ox in x0..x1 { self.over(ox, oy, rgb, 1.0); }
        }
    }

    /// Lay `cells` with its top-left at x, y; `turned`: a quarter turn
    /// anticlockwise, so the logo reads bottom to top. `ink`: one colour
    /// for all, else each cell's own.
    fn cells(&mut self, cells: &Cells, x: f32, y: f32, cell: f32, turned: bool, ink: Option<[f32; 3]>) {
        for &(cx, cy, rgb) in &cells.px {
            let (tx, ty) = if turned { (cy, cells.w - 1 - cx) } else { (cx, cy) };
            self.fill(x + tx as f32 * cell, y + ty as f32 * cell, cell, cell, ink.unwrap_or(rgb));
        }
    }

    /// POWER in PICO-8's letters, `cell` pixels a dot, 19 dots wide.
    fn p8_power(&mut self, x: f32, y: f32, cell: f32, rgb: [f32; 3]) {
        for (i, glyph) in P8_POWER.iter().enumerate() {
            for (r, row) in glyph.iter().enumerate() {
                for (c, dot) in row.bytes().enumerate() {
                    if dot == b'1' {
                        self.fill(x + (i * 4 + c) as f32 * cell, y + r as f32 * cell, cell, cell, rgb);
                    }
                }
            }
        }
    }

    /// A soft glow of `rgb` around a point.
    fn glow_of(&mut self, cx: f32, cy: f32, r: f32, rgb: [f32; 3], alpha: f32) {
        for oy in (cy - 3.0 * r) as i32..=(cy + 3.0 * r) as i32 {
            for ox in (cx - 3.0 * r) as i32..=(cx + 3.0 * r) as i32 {
                let d = ((ox as f32 + 0.5 - cx).powi(2) + (oy as f32 + 0.5 - cy).powi(2)).sqrt() / r;
                self.over(ox, oy, rgb, alpha * (-2.5 * d * d).exp());
            }
        }
    }

    /// The window over the picture, see-through to its edge (the pack's
    /// look: no shadow, its thin frame round it).
    fn window_plain(&mut self, [x, y, w, h]: [f32; 4]) {
        for oy in y.max(0.0) as i32..(y + h).min(self.h as f32).ceil() as i32 {
            for ox in x.max(0.0) as i32..(x + w).min(self.w as f32).ceil() as i32 {
                let (px, py) = (ox as f32 + 0.5, oy as f32 + 0.5);
                if px < x || py < y || px >= x + w || py >= y + h { continue; }
                let i = ((oy as u32 * self.w + ox as u32) * 4) as usize;
                self.rgba[i..i + 4].copy_from_slice(&[0, 0, 0, 0]);
            }
        }
    }

    /// The pack's thin dark frame round the window.
    fn p8_frame(&mut self, [x, y, w, h]: [f32; 4], base: f32) {
        for (k, grey) in [23.0, 13.0, 0.0].into_iter().enumerate() {
            let o = (3 - k) as f32 * 2.0 * base;
            self.fill(x - o, y - o, w + 2.0 * o, h + 2.0 * o, [grey; 3]);
        }
    }

    fn background(&mut self, rgb: [u8; 3]) {
        for p in self.rgba.chunks_exact_mut(4) { p.copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]); }
    }
}

/// Whole pixels a cell, at least 2.
fn p8_cell(size: f32, cells: i32) -> f32 { ((size / cells as f32).floor()).max(2.0) }

fn pico8_draw(design: Design, place: Place, out: (u32, u32), pic: [f32; 4]) -> Option<Vec<u8>> {
    let (pw, ph) = (out.0 as f32, out.1 as f32);
    let base = ph / 1080.0;
    let mut c = Canvas::new(out.0, out.1);
    let letters = Cells::letters();
    let sparkle = Cells::sparkle();
    if design == Design::Pico8Pocket { c.background([8, 8, 8]); }
    if place == Place::Band {
        // A screen narrower than the square picture: the logo under it.
        let top = pic[1] + pic[3];
        let band = (ph - top).max(0.0);
        let logo = if design == Design::Pico8Colour { Cells::whole() } else { Cells::letters() };
        let cell = p8_cell((band * 0.45).min(ph * 0.06), logo.h).min(p8_cell(pw * 0.36, logo.w));
        let (w, h) = logo.size(cell, false);
        let (x, y) = ((pw - w) / 2.0, top + (band - h) / 2.0);
        match design {
            Design::Pico8Pocket => c.cells(&logo, x, y, cell, false, Some(P8_GREY)),
            Design::Pico8Colour => c.cells(&logo, x, y, cell, false, None),
            _ => {
                c.cells(&logo.grown(), x - cell, y - cell, cell, false, Some([0.0; 3]));
                c.cells(&logo, x, y, cell, false, Some(P8_CREAM));
            }
        }
        if design == Design::Pico8Pocket { c.window_plain(pic) } else { c.window(pic, base) }
        return Some(c.rgba);
    }
    let left = pic[0].max(0.0);
    let right0 = (pic[0] + pic[2]).min(pw);
    let right = pw - right0;
    let g = (right / (0.106 * ph)).max(1.0).sqrt().min(1.9);
    match design {
        Design::Pico8Pocket => {
            let cell = p8_cell((right * 0.30).min(ph * 0.09), letters.h);
            let (lw, lh) = letters.size(cell, true);
            c.cells(&letters, right0 + (right - lw) / 2.0, (ph - lh) / 2.0, cell, true, Some(P8_GREY));
            let sc = p8_cell((left * 0.34).min(ph * 0.075), sparkle.w);
            let (cx, sy) = (left / 2.0, ph * 0.37);
            let n = sparkle.w as f32;
            c.cells(&sparkle, cx - n * sc / 2.0, sy - n * sc / 2.0, sc, false, None);
            let tc = p8_cell((left * 0.60).min(ph * 0.13), 19);
            c.p8_power(cx - 19.0 * tc / 2.0, sy + n * sc / 2.0 + tc * 3.0, tc, P8_GREY);
            c.p8_frame(pic, base);
            c.window_plain(pic);
        }
        Design::Pico8Colour => {
            let logo = Cells::whole();
            let cell = p8_cell((ph * 0.075 * g).min(right * 0.45), logo.h);
            let (lw, lh) = logo.size(cell, true);
            c.cells(&logo, right0 + (right - lw) / 2.0, (ph - lh) / 2.0, cell, true, None);
            let (cx, cy) = (left / 2.0, ph * 0.70);
            let sc = p8_cell((left * 0.26).min(ph * 0.06), sparkle.w);
            for (rgb, dx, dy) in [([255.0, 0.0, 77.0], 0.0, -1.0), ([41.0, 173.0, 255.0], 0.0, 1.0),
                ([255.0, 236.0, 39.0], -1.0, 0.0), ([255.0, 119.0, 168.0], 1.0, 0.0)]
            {
                c.glow_of(cx + dx * sc * 1.5, cy + dy * sc * 1.5, sc * 3.2, rgb, 0.22);
            }
            let n = sparkle.w as f32;
            c.cells(&sparkle, cx - n * sc / 2.0, cy - n * sc / 2.0, sc, false, None);
            let power = Image::decode(POWER_PNG)?;
            let th = (left * 0.17).max(12.0).min(ph / 45.0) * 0.78;
            let tw = th * power.w as f32 / power.h as f32;
            c.image(&power, [cx - tw / 2.0, cy + n * sc / 2.0 + sc * 1.6, tw, th], false);
            c.window(pic, base);
        }
        _ => {
            let cell = p8_cell((ph * 0.075 * g).min(right * 0.45) * 0.8, letters.h);
            let (lw, lh) = letters.size(cell, true);
            let (lx, ly) = (right0 + (right - lw) / 2.0, (ph - lh) / 2.0);
            c.cells(&letters.grown(), lx - cell, ly - cell, cell, true, Some([0.0; 3]));
            c.cells(&letters, lx, ly, cell, true, Some(P8_CREAM));
            let sq = (left * 0.10).min(ph * 0.022).floor().max(4.0);
            let gap = (sq / 4.0).floor().max(2.0);
            let col_h = 16.0 * sq + 15.0 * gap;
            let (x0, y0) = (left / 2.0 - sq / 2.0, (ph - col_h) / 2.0 - ph * 0.04);
            for (i, rgb) in P8_PALETTE.iter().enumerate() {
                let y = y0 + i as f32 * (sq + gap);
                c.fill(x0 - gap / 2.0, y - gap / 2.0, sq + gap, sq + gap, [40.0; 3]);
                c.fill(x0, y, sq, sq, *rgb);
            }
            let tc = p8_cell((left * 0.50).min(ph * 0.11), 19);
            c.p8_power(left / 2.0 - 19.0 * tc / 2.0, y0 + col_h + sq * 1.2, tc, P8_CREAM);
            c.window(pic, base);
        }
    }
    Some(c.rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(rgba: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * w + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    }

    #[test]
    fn every_logo_decodes() {
        for design in ALL {
            assert!(Image::decode(logo_png(design)).is_some(), "{design:?}");
        }
        assert!(Image::decode(POWER_PNG).is_some());
    }

    #[test]
    fn the_window_shows_the_picture_and_the_bars_are_black() {
        // Neo Geo Pocket on the KONKR's 3:2 at 1620x1080.
        let pic = [241.0, 0.0, 1137.0, 1080.0];
        let rgba = draw(Design::NeoGeoPocket, Place::Side, (1620, 1080), pic).unwrap();
        assert_eq!(px(&rgba, 1620, 810, 540)[3], 0, "window see-through");
        assert_eq!(px(&rgba, 1620, 20, 20), [0, 0, 0, 255], "plain black bar");
        // The logo is in the right bar, around its middle.
        let lit = (300..780).any(|y| (1378..1620).any(|x| px(&rgba, 1620, x, y)[0] > 128));
        assert!(lit, "logo drawn");
        // The power light is on the left bar.
        assert!(px(&rgba, 1620, 120, 756)[0] > 200, "power light");
    }

    #[test]
    fn the_band_carries_the_logo_under_the_picture() {
        // WonderSwan Color on a 4:3 screen: picture at the top, 155 px band.
        let pic = [0.0, 0.0, 1440.0, 925.0];
        let rgba = draw(Design::WonderSwanColor, Place::Band, (1440, 1080), pic).unwrap();
        assert_eq!(px(&rgba, 1440, 720, 400)[3], 0);
        let lit = (930..1080).any(|y| (400..1040).any(|x| px(&rgba, 1440, x, y)[0] > 128));
        assert!(lit);
        assert_eq!(px(&rgba, 1440, 10, 1075), [0, 0, 0, 255]);
    }

    #[test]
    fn pico8_overlays_frame_the_integer_picture() {
        // The KONKR at 1620x1080: 128 x 9 = 1152, 36 lines cropped top and bottom.
        let pic = [234.0, -36.0, 1152.0, 1152.0];
        for design in [Design::Pico8Pocket, Design::Pico8Colour, Design::Pico8Palette] {
            let rgba = draw(design, Place::Side, (1620, 1080), pic).unwrap();
            assert_eq!(rgba.len(), 1620 * 1080 * 4);
            assert_eq!(px(&rgba, 1620, 810, 540)[3], 0, "{design:?}: window see-through");
            assert_eq!(px(&rgba, 1620, 5, 5)[3], 255, "{design:?}: opaque bar");
            // The logo in the right bar, the power on the left.
            let right = (200..880).any(|y| (1390..1615).any(|x| px(&rgba, 1620, x, y)[0] > 60));
            let left = (200..1000).any(|y| (0..230).any(|x| px(&rgba, 1620, x, y)[0] > 60));
            assert!(right && left, "{design:?}");
        }
        // A: the pack's near black and its grey logo.
        let a = draw(Design::Pico8Pocket, Place::Side, (1620, 1080), pic).unwrap();
        assert_eq!(px(&a, 1620, 5, 5), [8, 8, 8, 255]);
        assert!((200..880).any(|y| (1390..1615).any(|x| px(&a, 1620, x, y) == [83, 78, 76, 255])));
        // C: PICO-8's sixteen colours, its red among them.
        let c = draw(Design::Pico8Palette, Place::Side, (1620, 1080), pic).unwrap();
        assert!((0..1080).any(|y| (0..230).any(|x| px(&c, 1620, x, y) == [255, 0, 77, 255])));
        // A screen narrower than the picture: the logo under it.
        let band = draw(Design::Pico8Colour, Place::Band, (720, 900), [0.0, 0.0, 720.0, 720.0]).unwrap();
        assert!((730..900).any(|y| (0..720).any(|x| px(&band, 720, x, y)[0] > 200)));
    }

    #[test]
    fn the_logo_reads_bottom_to_top() {
        // Turned, the logo's first letter (P) is at the bottom of the bar.
        let pic = [234.0, -36.0, 1152.0, 1152.0];
        let rgba = draw(Design::Pico8Palette, Place::Side, (1620, 1080), pic).unwrap();
        let cream = |y0: u32, y1: u32| (y0..y1).flat_map(|y| (1390..1615).map(move |x| (x, y)))
            .filter(|&(x, y)| px(&rgba, 1620, x, y)[..3] == [255, 241, 232]).count();
        let (top, bottom) = (cream(0, 540), cream(540, 1080));
        assert!(top > 0 && bottom > 0);
        // The previews' cells: PICO-8 30 x 5, the sparkle 5 x 5.
        let letters = Cells::letters();
        assert_eq!((letters.w, letters.h), (30, 5));
        assert_eq!((Cells::sparkle().w, Cells::sparkle().h), (5, 5));
        // Turned anticlockwise, the P's left stroke (x 0) is the bottom row.
        let mut c = Canvas::new(10, 40);
        c.cells(&letters, 0.0, 0.0, 1.0, true, Some([255.0; 3]));
        let lit = |y: u32| (0..10).any(|x| c.rgba[((y * 10 + x) * 4) as usize] == 255);
        assert!(lit(29) && !lit(30));
    }

    #[test]
    fn only_sega_keeps_the_grid() {
        let pic = [210.0, 0.0, 1200.0, 1080.0];
        let grey = |d| {
            let rgba = draw(d, Place::Side, (1620, 1080), pic).unwrap();
            // Grid lines near the logo, above and below it.
            (60..200).chain(880..1020).flat_map(|y| (1420..1600).map(move |x| (x, y)))
                .any(|(x, y)| { let p = px(&rgba, 1620, x, y); p[0] > 8 && p[0] == p[1] && p[1] == p[2] })
        };
        assert!(grey(Design::GameGear));
        assert!(!grey(Design::PokemonMini));
    }
}
