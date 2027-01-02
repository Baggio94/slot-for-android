use slot_gfx::{Draw, TexId};

use crate::art::render_svg;
use crate::barcode::{code39, CODE39_NARROW, CODE39_WIDE};
use crate::density;
use crate::handheld::{handheld, konkr_pocket_advance, Handheld, ModelName};
use crate::plate::UndoFace;
use crate::text;

const STICKER_SVG: &str = include_str!("../assets/sticker.svg");

const WORDMARK_SVG: &str = include_str!("../assets/wordmark.svg");
// slot.'s own wordmark, the boot logo's vector, for a handheld whose maker
// has no logo here.
const SLOT_WORDMARK_SVG: &str = include_str!("../assets/slot-wordmark.svg");

const WORDMARK_W: u32 = 250;

pub const STICKER_W: u32 = 660;
pub const STICKER_H: u32 = 228;

const BLACK: [u8; 3] = [0x23, 0x1f, 0x20];
const WHITE: [u8; 3] = [0xff, 0xff, 0xff];

const PANEL_FX: f32 = 62.133 / 205.762;
const PANEL_FY: f32 = 3.81 / 71.116;
const PANEL_FW: f32 = 140.315 / 205.762;
const PANEL_FH: f32 = 35.433 / 71.116;

pub const DC: char = '\u{2393}';

const MARGIN: f32 = 11.0;
const HEAD_PX: f32 = 11.0;
const BODY_PX: f32 = 8.5;
const SERIAL_PX: f32 = 26.0;
const SMALL_PX: f32 = 9.0;

pub struct StickerFields<'a> {
    pub battery: Option<u8>,
    pub serial: &'a str,
    pub dirty_digit: char,
}

pub const CREDITS: [&str; 10] = [
    "EMULATION POWERED BY MGBA",
    "AND GPSP. UNDERLYING OS IS",
    "BASEOS BY PVAIBHAV. TYPE IS",
    "OPEN SANS AND NERD FONTS",
    "SYMBOLS BY RYAN L MCINTYRE.",
    "THE PANEL MASK IS DERIVED",
    "FROM GIGAHERZ'S LCD3X. THE",
    "CART SOUNDS ARE MY CHILDHOOD",
    "GAMEBOY. MADE WITH CARE",
    "FOR RETRO HANDHELD FANS.",
];

pub const ORIGIN: [&str; 2] = ["S/LOT-USA", "MADE IN ITHACA"];

pub const COPYRIGHT: &str = "\u{a9} 2026 BRANDON T. KOWALSKI";

pub const HOME: &str = "SEE README.";

pub fn head_rows(f: &StickerFields) -> [String; 3] {
    [
        "MODEL NO. AGS-102".into(),
        format!("INPUT : 5V{DC}1.5A"),
        match f.battery {
            Some(p) => format!("BATTERY : LI-ION ({p}%)"),
            None => "BATTERY : LI-ION".to_string(),
        },
    ]
}

pub fn sticker_lines(f: &StickerFields) -> Vec<String> {
    let mut out: Vec<String> = head_rows(f).into();
    out.extend(CREDITS.iter().map(|s| s.to_string()));
    out.extend(ORIGIN.iter().map(|s| s.to_string()));
    out.push(format!("{} {}", f.serial, f.dirty_digit));
    out.push(COPYRIGHT.to_string());
    out.push(HOME.to_string());
    out
}

/// The sticker is laid out in Slot's logical pixels and printed at panel
/// density: `w`/`h` are texels, `s` maps one onto the other.
struct Canvas {
    px: Vec<u8>,
    w: u32,
    h: u32,
    s: f32,
}

impl Canvas {
    fn shape(source: &str, w: u32, h: u32) -> Canvas {
        let (w, h) = (density::px(w), density::px(h));
        let px = render_svg(source, w, h).unwrap_or_else(|| vec![0; (w * h * 4) as usize]);
        Canvas { px, w, h, s: density::scale() }
    }

    /// A logical edge on the texel grid; exact at 1x.
    fn at(&self, v: f32) -> u32 {
        (v * self.s).floor().max(0.0) as u32
    }

    fn set(&mut self, x: u32, y: u32, c: [u8; 3], a: u8) {
        if x >= self.w || y >= self.h {
            return;
        }
        let at = ((y * self.w + x) * 4) as usize;
        self.px[at..at + 3].copy_from_slice(&c);
        self.px[at + 3] = a;
    }

    fn rect(&mut self, x: u32, y: u32, w: u32, h: u32, c: [u8; 3]) {
        let (x0, y0) = (self.at(x as f32), self.at(y as f32));
        let (x1, y1) = (self.at((x + w) as f32), self.at((y + h) as f32));
        for yy in y0..y1.min(self.h) {
            for xx in x0..x1.min(self.w) {
                self.set(xx, yy, c, 255);
            }
        }
    }

    fn print_measure(&self, s: &str, px: f32) -> f32 {
        let Some(font) = text::label_font() else {
            return 0.0;
        };
        let layout = text::fit(font, s, f32::MAX, 1, px, px);
        layout
            .lines
            .first()
            .map(|l| text::line_width(font, l, px, layout.tracking))
            .unwrap_or(0.0)
    }

    /// `s` and its size, smaller until it fits `room`, then cut short.
    fn fitted(&self, s: &str, max_px: f32, room: f32) -> (String, f32) {
        let (mut s, mut px) = (s.to_string(), max_px);
        while px > 8.0 && self.print_measure(&s, px) > room { px -= 0.5; }
        while !s.is_empty() && self.print_measure(&s, px) > room { s.pop(); }
        (s.trim_end().to_string(), px)
    }

    fn dc(&mut self, x: f32, y: f32, px: f32, c: [u8; 3]) -> f32 {
        let bar_w = px * 0.78;
        let t = (px / 8.0).round().max(1.0);
        let gap = (t * 2.0).max(3.0);
        let bar_y = (y + px * 0.685 - (t * 2.0 + gap) / 2.0).round();
        self.rect(x as u32, bar_y as u32, bar_w as u32, t as u32, c);
        let dash = bar_w / 5.0;
        for n in 0..3 {
            let dx = x + n as f32 * dash * 2.0;
            self.rect(
                dx as u32,
                (bar_y + t + gap) as u32,
                dash.ceil() as u32,
                t as u32,
                c,
            );
        }
        bar_w
    }

    /// `src` is `sw` x `sh` texels, placed at logical `x`, `y`.
    fn blit(&mut self, x: u32, y: u32, src: &[u8], sw: u32, sh: u32) {
        let (x, y) = (self.at(x as f32), self.at(y as f32));
        for row in 0..sh {
            for col in 0..sw {
                let s = ((row * sw + col) * 4) as usize;
                let a = src[s + 3] as u32;
                if a == 0 {
                    continue;
                }
                let (dx, dy) = (x + col, y + row);
                if dx >= self.w || dy >= self.h {
                    continue;
                }
                let d = ((dy * self.w + dx) * 4) as usize;
                for k in 0..3 {
                    let under = self.px[d + k] as u32;
                    self.px[d + k] = ((src[s + k] as u32 * a + under * (255 - a)) / 255) as u8;
                }
                self.px[d + 3] = 255;
            }
        }
    }

    fn outline(&mut self, x: f32, y: f32, w: f32, h: f32, t: f32, c: [u8; 3]) {
        let (x, y, w, h, t) = (x as u32, y as u32, w as u32, h as u32, t as u32);
        self.rect(x, y, w, t, c);
        self.rect(x, y + h - t, w, t, c);
        self.rect(x, y, t, h, c);
        self.rect(x + w - t, y, t, h, c);
    }

    fn print(&mut self, x: f32, y: f32, s: &str, px: f32, c: [u8; 3]) -> f32 {
        let Some(font) = text::label_font() else {
            return y;
        };
        let layout = text::fit(font, s, f32::MAX, 1, px, px);
        let measured = layout
            .lines
            .first()
            .map(|l| text::line_width(font, l, px, layout.tracking))
            .unwrap_or(0.0);
        let s = self.s;
        let (bw, bh) = ((measured.ceil() as u32).max(1), (px * 1.6).ceil() as u32);
        let (bw, bh) = (((bw as f32 * s).ceil() as u32), ((bh as f32 * s).ceil() as u32));
        let cov = text::coverage(bw, bh, &density::scaled(&layout));
        let (ox, oy) = (self.at((x as u32) as f32), self.at((y as u32) as f32));
        for row in 0..bh {
            for col in 0..bw {
                let a = cov[(row * bw + col) as usize];
                if a == 0 {
                    continue;
                }
                let (dx, dy) = (ox + col, oy + row);
                if dx < self.w && dy < self.h {
                    let at = ((dy * self.w + dx) * 4) as usize;
                    let inv = 255 - a as u32;
                    for (k, ink) in c.iter().enumerate() {
                        let under = self.px[at + k] as u32;
                        self.px[at + k] = ((*ink as u32 * a as u32 + under * inv) / 255) as u8;
                    }
                    self.px[at + 3] = 255;
                }
            }
        }
        y + px * 1.35
    }
}

pub fn sticker_face(f: &StickerFields) -> UndoFace {
    sticker_face_custom(f, &CREDITS, &ORIGIN, COPYRIGHT, HOME, "MODEL NO. AGS-102", Lower::Original, STICKER_W)
}

/// Credits shared by the KONKR and every other Android handheld, after the
/// two lines that name the device.
const PORT_CREDITS_TAIL: [&str; 8] = [
    "BY BRANDON T. KOWALSKI.",
    "ANDROID PORT BY BAGGIO94.",
    "EMULATION: LIBRETRO CORES",
    "(MGBA, GPSP, GAMBATTE ETC.)",
    "ORIGINAL UI & CART ART BY",
    "BRANDON T. KOWALSKI. HOME",
    "CART ART: SCREENSCRAPER.FR",
    "TYPE: OPEN SANS, NERD FONTS",
];

/// What sits under the barcode panel, above the copyright and version.
#[derive(Clone, Copy)]
enum Lower<'a> {
    /// Original Slot: its wordmark.
    Original,
    /// A handheld whose maker is known: its logo, then the model's name as
    /// the maker writes it.
    Maker(&'a Handheld),
    /// Any other Android handheld: slot.'s wordmark and the device's name.
    Handheld(&'a str),
}

/// Where a maker's logo and the model's name go under the barcode panel:
/// each one's optical size and box (see mark_in), the gap between them side
/// by side, the logo's row, and what follows it.
#[derive(Clone, Copy)]
struct Place { logo: (f32, f32, f32), name: (f32, f32), gap: f32, top: f32, row: f32, after: f32 }

/// The KONKR port uses the *same* SVG backing, Code39 barcode, typography,
/// dimensions and logo as original Slot, with truthful port credits.
pub fn sticker_face_konkr(f: &StickerFields) -> UndoFace {
    let mut all = [""; 10];
    all[..2].copy_from_slice(&["SLOT. FOR ANDROID", "HANDHELDS. ORIGINAL SLOT."]);
    all[2..].copy_from_slice(&PORT_CREDITS_TAIL);
    sticker_face_custom(
        f, &all, &["S/LOT-KONKR", ""],
        "2026 SLOT. COMMUNITY",
        option_env!("SLOT_VERSION").unwrap_or("DEV BUILD"),
        "MODEL NO. KONKR ADV", Lower::Maker(&konkr_pocket_advance()), STICKER_W,
    )
}

/// The narrowest label: the credits column and a barcode panel still wide
/// enough for the serial.
pub const STICKER_MIN_W: u32 = 440;

/// Any Android handheld other than the KONKR Pocket Advance. `maker` and
/// `model` are Android's (Moorechip, Retroid Pocket Classic): they choose
/// the logo and the name's lettering, always in the label's own ink. `name`
/// is what the device is called when its maker isn't known.
///
/// `w` wide (STICKER_MIN_W..=STICKER_W), for a screen narrower than the
/// KONKR's: printed at full size rather than shrunk, the barcode panel
/// narrower, the logo beside the name (the RG Rotate, Siham 2026-11-15).
pub fn sticker_face_handheld(f: &StickerFields, maker: &str, name: &str, model: &str, w: u32) -> UndoFace {
    let mut all = [""; 10];
    all[..2].copy_from_slice(&["SLOT. FOR ANDROID", "HANDHELDS. ORIGINAL SLOT."]);
    all[2..].copy_from_slice(&PORT_CREDITS_TAIL);
    let known = handheld(maker, model);
    let name = name.trim().to_uppercase();
    let lower = match &known {
        Some(handheld) => Lower::Maker(handheld),
        None => Lower::Handheld(if name.is_empty() { "ANDROID HANDHELD" } else { name.as_str() }),
    };
    let model = model_row(&model.trim().to_uppercase());
    sticker_face_custom(
        f, &all, &["S/LOT-ANDROID", ""],
        "2026 SLOT. COMMUNITY",
        option_env!("SLOT_VERSION").unwrap_or("DEV BUILD"),
        &model, lower, w.clamp(STICKER_MIN_W, STICKER_W),
    )
}

/// "MODEL NO. " and as much of the model as fits the left column: the whole
/// model, else without its first word (the brand), else cut short.
fn model_row(model: &str) -> String {
    const ROOM: f32 = 186.0;
    if model.is_empty() { return "MODEL NO. ANDROID".into(); }
    let fits = |s: &str| measure(s, HEAD_PX) <= ROOM;
    let full = format!("MODEL NO. {model}");
    if fits(&full) { return full; }
    if let Some((_, rest)) = model.split_once(' ') {
        let short = format!("MODEL NO. {rest}");
        if fits(&short) { return short; }
    }
    let mut out = full;
    while out.chars().count() > 10 && !fits(&out) { out.pop(); }
    out.trim_end().to_string()
}

fn measure(s: &str, px: f32) -> f32 {
    let Some(font) = text::label_font() else { return 0.0 };
    let layout = text::fit(font, s, f32::MAX, 1, px, px);
    layout.lines.first().map(|l| text::line_width(font, l, px, layout.tracking)).unwrap_or(0.0)
}

fn sticker_face_custom(f: &StickerFields, credits: &[&str; 10],
                       origin: &[&str; 2], copyright: &str,
                       home: &str, model: &str, mark: Lower, width: u32) -> UndoFace {
    let panel_x = (PANEL_FX * STICKER_W as f32).round() as u32;
    let panel_y = (PANEL_FY * STICKER_H as f32).round() as u32;
    // The panel's right margin stays; a narrower label narrows the panel.
    let right_margin = STICKER_W - panel_x - (PANEL_FW * STICKER_W as f32).round() as u32;
    let panel_w = width - panel_x - right_margin;
    let panel_h = (PANEL_FH * STICKER_H as f32).round() as u32;
    let mut c = if matches!(mark, Lower::Original) {
        Canvas::shape(STICKER_SVG, STICKER_W, STICKER_H)
    } else {
        // A plain rounded rectangle: the original's socket notch showed
        // the ground through it (Siham 2026-11-15).
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {h}"><rect x="0.4" y="0.4" width="{bw}" height="{bh}" rx="11.8" fill="#231f20"/><rect x="{px}" y="{py}" width="{panel_w}" height="{panel_h}" rx="8.5" fill="#ffffff"/></svg>"##,
            h = STICKER_H, bw = width as f32 - 0.8, bh = STICKER_H as f32 - 0.8,
            px = panel_x, py = panel_y,
        );
        Canvas::shape(&svg, width, STICKER_H)
    };

    let left = MARGIN;
    let mut y = MARGIN;
    let mut headers = head_rows(f);
    headers[0] = model.into();
    for (n, line) in headers.iter().enumerate() {
        if n == 1 {
            if let Some((before, after)) = line.split_once(DC) {
                let bw = c.print_measure(before, HEAD_PX);
                c.print(left, y, before, HEAD_PX, WHITE);
                let dw = c.dc(left + bw + 4.0, y, HEAD_PX, WHITE);
                y = c.print(left + bw + dw + 8.0, y, after, HEAD_PX, WHITE);
                continue;
            }
        }
        y = c.print(left, y, line, HEAD_PX, WHITE);
    }
    y += 3.0;
    for line in credits {
        y = c.print(left, y, line, BODY_PX, WHITE);
    }
    y += 3.0;
    let col_right = panel_x as f32 - MARGIN;
    c.print(left, y, origin[0], BODY_PX, WHITE);
    if !origin[1].is_empty() {
        let maker_w = c.print_measure(origin[1], BODY_PX);
        c.print(col_right - maker_w, y, origin[1], BODY_PX, WHITE);
    }

    let bars_y = panel_y + 14;
    let bars_h = 62;
    let payload = format!("SLOT-{}-{}", f.serial, f.dirty_digit);
    if let Some(run) = code39(&format!("*{payload}*")) {
        let syms = run.len() as f32 / 9.0;
        let per_sym = 3.0 * CODE39_WIDE + 7.0 * CODE39_NARROW;
        let scale = ((panel_w as f32 - 12.0) / (syms * per_sym + 20.0 * CODE39_NARROW)).min(2.0);
        let narrow = ((CODE39_NARROW * scale).round() as u32).max(1);
        let wide = ((CODE39_WIDE * scale).round() as u32).max(narrow * 2);
        let total: u32 = run
            .iter()
            .map(|w| if *w { wide } else { narrow })
            .sum::<u32>()
            + (run.len() as u32 / 9) * narrow;
        let mut x = panel_x + panel_w.saturating_sub(total) / 2;
        for chunk in run.chunks_exact(9) {
            for (n, is_wide) in chunk.iter().enumerate() {
                let ew = if *is_wide { wide } else { narrow };
                if n.is_multiple_of(2) {
                    c.rect(x, bars_y, ew, bars_h, BLACK);
                }
                x += ew;
            }
            x += narrow;
        }
    }

    let sy = (bars_y + bars_h + 4) as f32;
    let hash_w = c.print_measure(f.serial, SERIAL_PX);
    let box_w = SERIAL_PX * 0.9;
    let total = hash_w + 10.0 + box_w;
    let sx = panel_x as f32 + (panel_w as f32 - total) / 2.0;
    c.print(sx, sy, f.serial, SERIAL_PX, BLACK);
    let bx = sx + hash_w + 10.0;
    c.outline(bx, sy + 1.0, box_w, SERIAL_PX * 1.25, 2.0, BLACK);
    c.print(
        bx + box_w * 0.28,
        sy + 2.0,
        &f.dirty_digit.to_string(),
        SERIAL_PX * 0.85,
        BLACK,
    );

    let mut ry = panel_y as f32 + panel_h as f32 + 10.0;
    let right_edge = (panel_x + panel_w) as f32;
    if let Lower::Maker(handheld) = mark {
        // The name beside the logo, as the maker says it, or under it when
        // it is too long to be read there (Siham 2026-12-31). The KONKR
        // Pocket Advance keeps original Slot's layout. Each logo has the
        // same optical size whatever its shape, right-aligned.
        let edge = right_edge - 14.0;
        let narrow = width < 600;
        let under = Place { logo: (5200.0, 190.0, 37.0), name: (3300.0, 23.0), gap: 0.0, top: 6.0, row: 38.0, after: 71.0 };
        let beside = if narrow {
            Place { logo: (2600.0, 128.0, 34.0), name: (1500.0, 19.0), gap: 13.0, top: 7.0, row: 34.0, after: 39.0 }
        } else {
            Place { logo: (7600.0, 200.0, 46.0), name: (5200.0, 28.0), gap: 18.0, top: 14.0, row: 50.0, after: 63.0 }
        };
        let draw = |place: &Place| {
            let (area, w, h) = place.logo;
            mark_in(handheld.brand.logo(), area, w, h)
        };
        let room_beside = |lw: f32| panel_w as f32 - 14.0 - lw - beside.gap;
        let mut logo = draw(&beside);
        // Whole, or up to a fifth smaller: a narrow label has no other place.
        let fits = narrow || *handheld != konkr_pocket_advance() && {
            let room = room_beside(mark_size(&logo).0);
            match &handheld.name {
                ModelName::Svg(svg) => mark_size(&mark_in(svg, beside.name.0, f32::MAX, beside.name.1)).0 * 0.8 <= room,
                ModelName::Text(name) => c.print_measure(name, beside.name.1 * 0.8) <= room,
            }
        };
        let place = if fits { beside } else { logo = draw(&under); under };
        let (lw, lh) = mark_size(&logo);
        let room = if fits { room_beside(lw) } else { (panel_w as f32 - 14.0).min(300.0) };
        ry = panel_y as f32 + panel_h as f32 + place.top;
        // The row the name is centred in: the logo's own, or the next.
        let (top, row) = if fits { (ry, place.row) } else { (ry + 44.0, 23.0) };
        let nw = match &handheld.name {
            ModelName::Svg(svg) => {
                let name = mark_in(svg, place.name.0, room, place.name.1);
                let (nw, nh) = mark_size(&name);
                if let Some((px, _, (tw, th))) = name {
                    c.blit((edge - nw) as u32, (top + (row - nh) / 2.0) as u32, &px, tw, th);
                }
                nw
            }
            ModelName::Text(name) => {
                let (name, px) = c.fitted(name, if narrow { 21.0 } else { place.name.1 }, room);
                let nw = c.print_measure(&name, px);
                c.print(edge - nw, top + row / 2.0 - px * 0.82, &name, px, WHITE);
                nw
            }
        };
        let x = edge - lw - if fits && nw > 0.0 { nw + place.gap } else { 0.0 };
        if let Some((px, _, (tw, th))) = logo {
            c.blit(x as u32, (ry + (place.row - lh) / 2.0) as u32, &px, tw, th);
        }
        ry += place.after;
        for line in [copyright, home] {
            let px = SMALL_PX * 0.88;
            let lw = c.print_measure(line, px);
            ry = c.print(edge - lw, ry, line, px, WHITE);
        }
    } else if let (Lower::Handheld(name), true) = (mark, width < 600) {
        // A narrow label: slot.'s wordmark left of the name on one line,
        // then the copyright and version.
        ry = panel_y as f32 + panel_h as f32 + 5.0;
        let room = panel_w as f32 - 14.0;
        let mark = vector_mark(SLOT_WORDMARK_SVG, 86);
        let (mw, mh) = mark.as_ref().map_or((0.0, 0.0), |m| (m.1 .0 as f32, m.1 .1 as f32));
        let gap = if mark.is_some() { 12.0 } else { 0.0 };
        let (name, px) = c.fitted(name, 22.0, room - mw - gap);
        let nw = c.print_measure(&name, px);
        let line_h = mh.max(px * 1.6);
        if let Some((logo, _, (tw, th))) = mark {
            c.blit((right_edge - 14.0 - nw - gap - mw) as u32, (ry + (line_h - mh) / 2.0) as u32, &logo, tw, th);
        }
        // The name's capitals centred on the wordmark's height.
        c.print(right_edge - nw - 14.0, ry + line_h / 2.0 - px * 0.82, &name, px, WHITE);
        ry += line_h + 4.0;
        for line in [copyright, home] {
            let px = SMALL_PX * 0.88;
            let lw = c.print_measure(line, px);
            ry = c.print(right_edge - lw - 14.0, ry, line, px, WHITE);
        }
    } else if let Lower::Handheld(name) = mark {
        // The KONKR layout's four rows: slot.'s wordmark where the KONKR
        // logo is, the device's name where POCKET ADVANCE is, sized to its
        // width, then the copyright and version.
        ry = panel_y as f32 + panel_h as f32 + 3.0;
        if let Some((logo, (w, h), (tw, th))) = vector_mark(SLOT_WORDMARK_SVG, 120) {
            c.blit((right_edge - w as f32 - 14.0) as u32, ry as u32, &logo, tw, th);
            ry += h as f32 + 2.0;
        }
        let (name, px) = c.fitted(name, 20.0, 290.0);
        let nw = c.print_measure(&name, px);
        ry = c.print(right_edge - nw - 14.0, ry, &name, px, WHITE) + 1.0;
        for line in [copyright, home] {
            let px = SMALL_PX * 0.88;
            let lw = c.print_measure(line, px);
            ry = c.print(right_edge - lw - 14.0, ry, line, px, WHITE);
        }
    } else {
        // Upstream ANBERNIC original is unaffected by KONKR layout fixes.
        if let Some(mark) = wordmark(WORDMARK_W) {
            let (mw, mh) = mark.1;
            c.blit(
                (right_edge - mw as f32 - 10.0) as u32,
                ry as u32,
                &mark.0,
                mark.2 .0,
                mark.2 .1,
            );
            ry += mh as f32 + 4.0;
        }
        for line in [copyright, home] {
            let lw = c.print_measure(line, SMALL_PX);
            ry = c.print(right_edge - lw - 10.0, ry, line, SMALL_PX, WHITE);
        }
    }

    UndoFace {
        rgba: c.px,
        w: width,
        h: STICKER_H,
    }
}

type Mark = (Vec<u8>, (u32, u32), (u32, u32));

fn wordmark(w: u32) -> Option<Mark> {
    vector_mark(WORDMARK_SVG, w)
}

/// Pixels at panel density, logical size, texel size.
fn vector_mark(source: &str, w: u32) -> Option<Mark> {
    let tree = usvg::Tree::from_str(source, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let h = (w as f32 * size.height() / size.width()).round() as u32;
    let (tw, th) = (density::px(w), density::px(h));
    Some((render_svg(source, tw, th)?, (w, h), (tw, th)))
}

/// `source` at the optical size `area`, in a box of `bw` x `bh`: a flat
/// drawing comes out wider, a square one taller. Always the label's ink,
/// never a maker's colour (Siham 2026-12-28).
fn mark_in(source: &str, area: f32, bw: f32, bh: f32) -> Option<Mark> {
    let size = usvg::Tree::from_str(source, &usvg::Options::default()).ok()?.size();
    let ratio = size.width() / size.height();
    let w = (area * ratio).sqrt().min(bw).min(bh * ratio);
    let mut mark = vector_mark(source, (w.round() as u32).max(1))?;
    for p in mark.0.chunks_exact_mut(4) {
        p[..3].copy_from_slice(&WHITE);
    }
    Some(mark)
}

fn mark_size(mark: &Option<Mark>) -> (f32, f32) {
    mark.as_ref().map_or((0.0, 0.0), |m| (m.1 .0 as f32, m.1 .1 as f32))
}

pub fn draw_sticker(face: Option<TexId>, out: &mut Vec<Draw>) {
    let Some(tex) = face else {
        return;
    };
    out.push(Draw::Tex {
        x: (slot_gfx::out_w() as f32 - STICKER_W as f32) / 2.0,
        y: (slot_gfx::OUT_H as f32 - STICKER_H as f32) / 2.0,
        w: STICKER_W as f32,
        h: STICKER_H as f32,
        tex,
        alpha: 1.0,
    });
}
