//! Boards of slot. original's label scenes, frame by frame, from the real
//! faces and the real geometry (slot_ui::label_scenes), drawn on the CPU:
//! a label put on in Cart Studio, a label downloaded, the title written by
//! hand with the marker. One PNG per scene and cart, frames left to right,
//! their times in ms below each. And the label put on over Cart Studio's
//! page, its rows drawn with the app's own faces, for where the new label
//! comes from: as now (a spot right of the cart, the rows over it), from
//! the Label row's value (A) or from above the screen (B), over the rows.
//! cargo run -p slot-ui --example label_scenes_preview -- OUT_DIR [DENSITY]
use std::path::{Path, PathBuf};

use slot_store::{Cart, Platform};
use slot_ui::label_scenes::{self, Marker, Origin, Quad, Stage, Tex};
use slot_ui::{density, hint_face, menu_style, quick_caret_face, quick_value_face, CartFace, Face, UndoFace, QUICK_PITCH};

const W: usize = 720;
const H: usize = 480;

struct Image { rgba: Vec<u8>, w: usize, h: usize }

impl Image {
    fn of(face: &CartFace) -> Image {
        let (w, h) = face.texels();
        Image { rgba: face.rgba.clone(), w: w as usize, h: h as usize }
    }
    /// A face of the app's menus, and its size on the page.
    fn text(face: &UndoFace) -> (Image, f32, f32) {
        let (w, h) = face.texels();
        (Image { rgba: face.rgba.clone(), w: w as usize, h: h as usize }, face.w as f32, face.h as f32)
    }
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let x = ((u * self.w as f32) as isize).clamp(0, self.w as isize - 1) as usize;
        let y = ((v * self.h as f32) as isize).clamp(0, self.h as isize - 1) as usize;
        let i = (y * self.w + x) * 4;
        [self.rgba[i] as f32, self.rgba[i + 1] as f32, self.rgba[i + 2] as f32, self.rgba[i + 3] as f32 / 255.0]
    }
}

struct Canvas { px: Vec<[f32; 3]> }

impl Canvas {
    fn new() -> Canvas {
        // Cart Studio's ground: a dark green desk with a faint grid.
        let mut px = vec![[31.0, 68.0, 55.0]; W * H];
        for y in 0..H {
            for x in 0..W {
                if x % 24 == 0 || y % 24 == 0 {
                    let a = if (x / 24) % 5 == 0 && x % 24 == 0 || (y / 24) % 5 == 0 && y % 24 == 0 { 0.34 } else { 0.13 };
                    let p = &mut px[y * W + x];
                    for (c, l) in p.iter_mut().zip([209.0, 235.0, 199.0]) { *c += (l - *c) * a; }
                }
            }
        }
        Canvas { px }
    }

    /// Cart Studio's page: the menus' dark ground.
    fn studio() -> Canvas { Canvas { px: vec![[32.0, 31.0, 36.0]; W * H] } }

    /// An image drawn flat into `rect`.
    fn image(&mut self, rect: [f32; 4], img: &Image, alpha: f32) {
        let [x, y, w, h] = rect;
        let q = Quad { corners: [[x, y], [x + w, y], [x + w, y + h], [x, y + h]], tex: Tex::New, uv: [0.0, 0.0, 1.0, 1.0], alpha };
        self.quad(&q, img);
    }

    fn scene(&mut self, quads: Vec<Quad>, faces: &Faces) {
        for q in quads { self.quad(&q, faces.of(q.tex)); }
    }

    /// One triangle of a quad, its texture mapped affinely.
    fn triangle(&mut self, p: [[f32; 2]; 3], t: [[f32; 2]; 3], img: &Image, alpha: f32) {
        let min_x = p.iter().map(|q| q[0]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let max_x = p.iter().map(|q| q[0]).fold(f32::MIN, f32::max).ceil().min(W as f32 - 1.0) as usize;
        let min_y = p.iter().map(|q| q[1]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let max_y = p.iter().map(|q| q[1]).fold(f32::MIN, f32::max).ceil().min(H as f32 - 1.0) as usize;
        let d = (p[1][1] - p[2][1]) * (p[0][0] - p[2][0]) + (p[2][0] - p[1][0]) * (p[0][1] - p[2][1]);
        if d.abs() < 1e-6 || min_x > max_x || min_y > max_y { return; }
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let a = ((p[1][1] - p[2][1]) * (fx - p[2][0]) + (p[2][0] - p[1][0]) * (fy - p[2][1])) / d;
                let b = ((p[2][1] - p[0][1]) * (fx - p[2][0]) + (p[0][0] - p[2][0]) * (fy - p[2][1])) / d;
                let c = 1.0 - a - b;
                if a < -1e-4 || b < -1e-4 || c < -1e-4 { continue; }
                let u = a * t[0][0] + b * t[1][0] + c * t[2][0];
                let v = a * t[0][1] + b * t[1][1] + c * t[2][1];
                let s = img.sample(u, v);
                let k = s[3] * alpha;
                let dst = &mut self.px[y * W + x];
                for i in 0..3 { dst[i] += (s[i] - dst[i]) * k; }
            }
        }
    }

    fn quad(&mut self, q: &Quad, img: &Image) {
        let [u, v, du, dv] = q.uv;
        let c = q.corners;
        let t = [[u, v], [u + du, v], [u + du, v + dv], [u, v + dv]];
        self.triangle([c[0], c[1], c[2]], [t[0], t[1], t[2]], img, q.alpha);
        self.triangle([c[0], c[2], c[3]], [t[0], t[2], t[3]], img, q.alpha);
    }
}

struct Faces { old: Image, new: Image, bare: Image, back: Image, ink: Vec<Image>, marker: Image, cap: Image }

impl Faces {
    fn of(&self, t: Tex) -> &Image {
        match t {
            Tex::Old => &self.old, Tex::New => &self.new, Tex::Bare => &self.bare, Tex::Back => &self.back,
            Tex::Ink(n) => &self.ink[n.min(self.ink.len().saturating_sub(1))],
            Tex::Marker => &self.marker, Tex::Cap => &self.cap,
        }
    }
}

/// A picture label, for the new one: bands of colour and a disc.
fn picture_label(w: u32, h: u32) -> Vec<u8> {
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            let band = ((fx + fy * 0.6) * 5.0) as u32 % 3;
            let mut c = [[226u8, 64, 52], [250, 196, 46], [44, 120, 214]][band as usize];
            let (dx, dy) = (fx - 0.62, (fy - 0.48) * h as f32 / w as f32);
            if dx * dx + dy * dy < 0.045 { c = [250, 250, 244]; }
            if fy > 0.78 { c = [24, 24, 30]; }
            let i = ((y * w + x) * 4) as usize;
            out[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    out
}

fn save(path: &Path, rgba: &[u8], w: usize, h: usize) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut png = png::Encoder::new(file, w as u32, h as u32);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header().unwrap().write_image_data(rgba).unwrap();
}

/// Frames at `times`, drawn by `frame`, laid in a board `cols` wide (each
/// frame halved), the time under each as a row of ticks (one per 100 ms).
fn board(path: &Path, times: &[f64], cols: usize, paint: impl Fn(f64) -> Canvas) {
    let (tw, th, gap, foot) = (W / 2, H / 2, 6, 10);
    let rows = times.len().div_ceil(cols);
    let (bw, bh) = (cols * (tw + gap) + gap, rows * (th + foot + gap) + gap);
    let mut out = vec![255u8; bw * bh * 4];
    for (n, &ms) in times.iter().enumerate() {
        let canvas = paint(ms);
        let (ox, oy) = (gap + (n % cols) * (tw + gap), gap + (n / cols) * (th + foot + gap));
        for y in 0..th {
            for x in 0..tw {
                let mut acc = [0.0f32; 3];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let p = canvas.px[(y * 2 + dy) * W + x * 2 + dx];
                    for i in 0..3 { acc[i] += p[i] / 4.0; }
                }
                let o = ((oy + y) * bw + ox + x) * 4;
                out[o..o + 4].copy_from_slice(&[acc[0] as u8, acc[1] as u8, acc[2] as u8, 255]);
            }
        }
        // The time: a tick per 100 ms, a long one per second.
        let ticks = (ms / 100.0).round() as usize;
        for k in 0..ticks.min(60) {
            let long = (k + 1) % 10 == 0;
            for y in 0..if long { 8 } else { 5 } {
                for x in 0..2 {
                    let o = ((oy + th + 2 + y) * bw + ox + k * 4 + x) * 4;
                    if o + 4 <= out.len() { out[o..o + 4].copy_from_slice(&[40, 40, 40, 255]); }
                }
            }
        }
    }
    save(path, &out, bw, bh);
}

fn cart(platform: Platform, title: &str) -> Cart {
    Cart { platform, stem: title.to_string(), title: title.to_string(), code: String::new(),
        rom: PathBuf::from(format!("{title}.rom")), label: None, shell: None, battery: false }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("OUT_DIR"));
    density::set_scale(args.next().map_or(1.0, |v| v.parse().unwrap()));
    std::fs::create_dir_all(&dir).unwrap();
    for (key, c) in [("gba", cart(Platform::Gba, "Golden Sun")), ("gb", cart(Platform::Gb, "Link's Awakening"))] {
        let [_, _, lw, lh] = slot_ui::label_well(&c);
        let (old_art, _, _) = slot_ui::generated_label_art(&c);
        let old = slot_ui::cart_face_with(&c, Some(old_art));
        let new = slot_ui::cart_face_with(&c, Some(picture_label(lw, lh)));
        let bare = slot_ui::bare_face(&c);
        let hand = slot_ui::hand_reveal(&c, label_scenes::HAND_FRAMES).expect("the hand");
        let art = slot_ui::hand::marker_art(hand.ink);
        let (mw, mh) = slot_ui::hand::marker_size();
        let img = |rgba: &[u8], w: u32, h: u32| Image { rgba: rgba.to_vec(), w: w as usize, h: h as usize };
        let faces = Faces {
            old: Image::of(&old), new: Image::of(&new), bare: Image::of(&bare),
            back: Image { rgba: vec![236, 232, 222, 255], w: 1, h: 1 },
            ink: hand.frames.iter().map(|(rgba, _)| img(rgba, hand.w, hand.h)).collect(),
            marker: img(&art.body, mw, mh), cap: img(&art.cap, mw, mh),
        };
        let (fw, fh) = old.texels();
        // The cart as Cart Studio shows it: large, left of centre.
        let ch = 300.0;
        let cw = ch * fw as f32 / fh as f32;
        let stage = Stage { cart: [(W as f32 - cw) / 2.0 - 60.0, 70.0, cw, ch], face: (fw, fh),
            well: slot_ui::label_well(&c), tilt: 0.0, focus: [W as f32 / 2.0, 240.0], screen: (W as f32, H as f32) };
        let label_w = stage.cart[2] * lw as f32 / fw as f32;
        let spot = [W as f32 - label_w - 40.0, 90.0];
        let apply: Vec<f64> = (0..=24).map(|i| i as f64 * 40.0).collect();
        let on_desk = |quads: Vec<Quad>| { let mut c = Canvas::new(); c.scene(quads, &faces); c };
        board(&dir.join(format!("{key}_studio_apply.png")), &apply, 5,
            |ms| on_desk(label_scenes::apply(&stage, Origin::Spot { at: spot, w: label_w }, false, ms)));
        let fetch: Vec<f64> = (0..=20).map(|i| i as f64 * 100.0).collect();
        board(&dir.join(format!("{key}_downloaded.png")), &fetch, 5,
            |ms| on_desk(label_scenes::fetch(&stage, false, ms)));
        let pens: Vec<[f32; 2]> = hand.frames.iter().map(|(_, p)| *p).collect();
        let right = stage.cart[0] + stage.cart[2];
        let marker = Marker::upright(&stage, right, right + 40.0, 60.0, 414.0);
        let write: Vec<f64> = (0..=24).map(|i| i as f64 * label_scenes::write_ms() / 24.0).collect();
        board(&dir.join(format!("{key}_handwriting.png")), &write, 5,
            |ms| on_desk(label_scenes::write(&stage, &marker, &pens, true, ms)));
        if key == "gba" { studio_boards(&dir, &c, &faces, &pens); }
    }
}

/// Cart Studio's page as the app lays it out on a 720 x 480 screen (the
/// KPA's, measured from its screen): the rows on the right, Label chosen,
/// the cart on the left, the legend at the foot.
struct Page {
    texts: Vec<(Image, [f32; 4], f32)>,
    pill: [(Image, f32, f32); 3],
    pill_at: [f32; 3],
    /// The Label row's value on the page.
    value: [f32; 4],
}

impl Page {
    fn new(title: &str, cart: [f32; 4]) -> Page {
        const TEXT: f32 = 0.72;
        const VALUE: f32 = 0.9;
        let mut texts = Vec::new();
        fn put(texts: &mut Vec<(Image, [f32; 4], f32)>, face: UndoFace, x: f32, y: f32, scale: f32, alpha: f32) -> f32 {
            let (img, w, h) = Image::text(&face);
            texts.push((img, [x, y, w * scale, h * scale], alpha));
            w * scale
        }
        put(&mut texts, quick_value_face("CART STUDIO", true), 36.0, 40.0, TEXT, 1.0);
        let (pill_x0, pill_x1, pill_y) = (337.0, 686.0, 123.0);
        let (x0, x1) = (pill_x0 + 8.0, pill_x1 - 8.0);
        let rows_top = pill_y - 4.0;
        let mut value = [0.0; 4];
        let carets = [false, true].map(|right| Image::text(&quick_caret_face(right)));
        for (slot, (label, val, lit)) in [("LABEL", "REAL LABEL", true), ("BACKGROUND", "—", false),
            ("COLOUR", "ORIGINAL", true), ("FINISH", "ORIGINAL", true)].into_iter().enumerate() {
            let y = rows_top + slot as f32 * QUICK_PITCH + 8.0;
            let chosen = slot == 0;
            put(&mut texts, quick_value_face(label, lit || slot != 1), x0, y, TEXT, if lit || slot != 1 { 1.0 } else { 0.45 });
            let face = quick_value_face(val, lit);
            let s = TEXT * VALUE;
            let (vw, vh) = (face.w as f32 * s, face.h as f32 * s);
            let end = x1 - if chosen { 22.0 } else { 0.0 };
            let vy = y + face.h as f32 * (TEXT - s) / 2.0;
            put(&mut texts, face, end - vw, vy, s, if chosen { 1.0 } else { 0.62 });
            if chosen {
                value = [end - vw, vy, vw, vh];
                let cy = vy + (vh - carets[0].2) / 2.0;
                texts.push((Image { rgba: carets[0].0.rgba.clone(), w: carets[0].0.w, h: carets[0].0.h },
                    [end - vw - carets[0].1 - 8.0, cy, carets[0].1, carets[0].2], 1.0));
                texts.push((Image { rgba: carets[1].0.rgba.clone(), w: carets[1].0.w, h: carets[1].0.h },
                    [x1 - carets[1].1, cy, carets[1].1, carets[1].2], 1.0));
            }
        }
        // The cart's name under it, the legend at the foot.
        let name = quick_value_face(&title.to_uppercase(), true);
        let nw = name.w as f32 * 0.6;
        put(&mut texts, name, cart[0] + cart[2] / 2.0 - nw / 2.0, cart[1] + cart[3] + 10.0, 0.6, 1.0);
        let mut x = 110.0;
        for (k, l) in [("B", "BACK"), ("Y", "RESET"), ("SWAP", "CHANGE"), ("A", "SAVE")] {
            let face = hint_face(k, l);
            let w = put(&mut texts, face, x, 428.0, 1.0, 1.0);
            x += w + 26.0;
        }
        let pill = menu_style::pill_faces().map(|f| Image::text(&f));
        Page { texts, pill, pill_at: [pill_x0, pill_x1, pill_y], value }
    }

    fn rows(&self, c: &mut Canvas) {
        let [x0, x1, y] = self.pill_at;
        let [(l, lw, h), (m, _, _), (r, rw, _)] = &self.pill;
        c.image([x0, y, *lw, *h], l, 1.0);
        c.image([x0 + lw, y, x1 - x0 - lw - rw, *h], m, 1.0);
        c.image([x1 - rw, y, *rw, *h], r, 1.0);
        for (img, rect, alpha) in &self.texts { c.image(*rect, img, *alpha); }
    }
}

/// The label put on over Cart Studio's page: as now, from the Label row's
/// value (A), from above (B).
fn studio_boards(dir: &Path, c: &Cart, faces: &Faces, pens: &[[f32; 2]]) {
    let (fw, fh) = (faces.old.w as f32, faces.old.h as f32);
    let well = slot_ui::label_well(c);
    // The cart as the KPA shows it: 159 high, centred on x 164, top 144.
    let ch = 159.0;
    let cw = ch * fw / fh;
    let cart = [164.0 - cw / 2.0, 144.0, cw, ch];
    let stage = Stage { cart, face: (fw as u32, fh as u32), well, tilt: 0.0,
        focus: [W as f32 / 2.0, 240.0], screen: (W as f32, H as f32) };
    let page = Page::new("Golden Sun", cart);
    let label_w = cw * well[2] as f32 / fw;
    let label_h = ch * well[3] as f32 / fh;
    // Now: right of the cart, above the rows, which are drawn over it.
    let now = Origin::Spot { at: [W as f32 * 0.5 + 40.0, 74.0], w: label_w };
    // A: out of the Label row's value, the bar's height, centred on it.
    let [vx, vy, vw, vh] = page.value;
    let small_h = 40.0;
    let small_w = small_h * label_w / label_h;
    let a = Origin::Spot { at: [vx + vw / 2.0 - small_w / 2.0, vy + vh / 2.0 - small_h / 2.0], w: small_w };
    for (name, origin, over) in [("now", now, false), ("a_from_label_row", a, true), ("b_from_above", Origin::Above, true)] {
        let end = label_scenes::apply_ms(origin);
        let times: Vec<f64> = (0..=20).map(|i| i as f64 * (end + 60.0) / 20.0).collect();
        let paint = |ms: f64| {
            let mut canvas = Canvas::studio();
            let quads = label_scenes::apply(&stage, origin, false, ms);
            if over { page.rows(&mut canvas); canvas.scene(quads, faces); }
            else { canvas.scene(quads, faces); page.rows(&mut canvas); }
            canvas
        };
        board(&dir.join(format!("studio_label_{name}.png")), &times, 4, paint);
        // Every frame at 60 fps, full size, one under the other, for a film.
        let frames: Vec<f64> = (0..).map(|i| i as f64 * 1000.0 / 60.0).take_while(|&ms| ms <= end + 300.0).collect();
        let mut strip = Vec::with_capacity(W * H * 4 * frames.len());
        for &ms in &frames {
            for p in paint(ms).px { strip.extend_from_slice(&[p[0] as u8, p[1] as u8, p[2] as u8, 255]); }
        }
        save(&dir.join(format!("studio_label_{name}_frames.png")), &strip, W, H * frames.len());
    }
    // The title written by hand on the page: the marker standing in the gap
    // between the cart and the rows, its cap pulled off down along it.
    let marker = Marker::upright(&stage, cart[0] + cart[2], page.pill_at[0], 64.0, 414.0);
    let paint = |ms: f64| {
        let mut canvas = Canvas::studio();
        page.rows(&mut canvas);
        canvas.scene(label_scenes::write(&stage, &marker, pens, true, ms), faces);
        canvas
    };
    let end = label_scenes::write_ms();
    let times: Vec<f64> = (0..=24).map(|i| i as f64 * end / 24.0).collect();
    board(&dir.join("studio_label_write.png"), &times, 5, paint);
    let frames: Vec<f64> = (0..).map(|i| i as f64 * 1000.0 / 30.0).take_while(|&ms| ms <= end + 300.0).collect();
    let mut strip = Vec::with_capacity(W * H * 4 * frames.len());
    for &ms in &frames {
        for p in paint(ms).px { strip.extend_from_slice(&[p[0] as u8, p[1] as u8, p[2] as u8, 255]); }
    }
    save(&dir.join("studio_label_write_frames.png"), &strip, W, H * frames.len());
}
