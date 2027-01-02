use crate::density::{self, Canvas};
use crate::draw::{Draw, TexId, OUT_H, out_w};
use crate::plate::{arrows_hint_face, centred_hints, hint_face, UndoFace, HINT_H, LEGEND_GAP};
use crate::power_menu::{MENU_H, MENU_INK, MENU_PAD, MENU_PX};
use crate::slot_chrome::{edge, opening};
use crate::text;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum QuickRow {
    FastForward,
    FastForwardSound,
    Screen,
    Rumble,
    DateTime,
    About,
    GbaShader,
    GbShader,
    ColourCorrection,
    Game,
    EjectSave,
    Turbo,
    Rewind,
    GbPalettes,
}

impl QuickRow {
    pub const ALL: [QuickRow; 14] = [
        QuickRow::FastForward,
        QuickRow::FastForwardSound,
        QuickRow::Screen,
        QuickRow::Rumble,
        QuickRow::DateTime,
        QuickRow::About,
        QuickRow::GbaShader,
        QuickRow::GbShader,
        QuickRow::ColourCorrection,
        QuickRow::Game,
        QuickRow::EjectSave,
        QuickRow::Turbo,
        QuickRow::Rewind,
        QuickRow::GbPalettes,
    ];

    pub const MAIN: [QuickRow; 4] = [
        QuickRow::Screen,
        QuickRow::Game,
        QuickRow::DateTime,
        QuickRow::About,
    ];

    pub const SCREEN: [QuickRow; 4] = [
        QuickRow::GbaShader,
        QuickRow::GbShader,
        QuickRow::ColourCorrection,
        QuickRow::GbPalettes,
    ];

    pub const GAME: [QuickRow; 6] = [
        QuickRow::FastForward,
        QuickRow::FastForwardSound,
        QuickRow::Rewind,
        QuickRow::Turbo,
        QuickRow::Rumble,
        QuickRow::EjectSave,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn page(self) -> &'static [QuickRow] {
        match self {
            QuickRow::GbaShader
            | QuickRow::GbShader
            | QuickRow::ColourCorrection
            | QuickRow::GbPalettes => &QuickRow::SCREEN,
            QuickRow::FastForward
            | QuickRow::FastForwardSound
            | QuickRow::Rewind
            | QuickRow::Turbo
            | QuickRow::Rumble
            | QuickRow::EjectSave => &QuickRow::GAME,
            _ => &QuickRow::MAIN,
        }
    }

    pub fn parent(self) -> Option<QuickRow> {
        match self.page()[0] {
            QuickRow::GbaShader => Some(QuickRow::Screen),
            QuickRow::FastForward => Some(QuickRow::Game),
            _ => None,
        }
    }

    pub fn position(self) -> usize {
        self.page().iter().position(|r| *r == self).unwrap_or(0)
    }

    pub fn label(self) -> &'static str {
        match self {
            QuickRow::FastForward => "Fast Forward",
            QuickRow::FastForwardSound => "Fast Forward Sound",
            QuickRow::Screen => "Screen",
            QuickRow::Rumble => "Rumble",
            QuickRow::DateTime => "Date & Time",
            QuickRow::About => "About",
            QuickRow::GbaShader => "GBA Shader",
            QuickRow::GbShader => "GB / GBC Shader",
            QuickRow::ColourCorrection => "Color Correction",
            QuickRow::Game => "Gameplay",
            QuickRow::EjectSave => "Auto Save on Eject",
            QuickRow::Turbo => "Turbo Buttons",
            QuickRow::Rewind => "Rewind",
            QuickRow::GbPalettes => "GB Palettes",
        }
    }

    pub fn opens(self) -> bool {
        matches!(
            self,
            QuickRow::DateTime | QuickRow::About | QuickRow::Screen | QuickRow::Game
        )
    }

    pub fn up(self) -> QuickRow {
        let page = self.page();
        page[(self.position() + page.len() - 1) % page.len()]
    }

    pub fn down(self) -> QuickRow {
        let page = self.page();
        page[(self.position() + 1) % page.len()]
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum QuickValue {
    Speed2,
    Speed3,
    Speed4,
    Speed6,
    On,
    Off,
    Lcd3x,
    Grid,
    Dot,
    Simpletex,
}

impl QuickValue {
    pub const ALL: [QuickValue; 10] = [
        QuickValue::Speed2,
        QuickValue::Speed3,
        QuickValue::Speed4,
        QuickValue::Speed6,
        QuickValue::On,
        QuickValue::Off,
        QuickValue::Lcd3x,
        QuickValue::Grid,
        QuickValue::Dot,
        QuickValue::Simpletex,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn text(self) -> &'static str {
        match self {
            QuickValue::Speed2 => "2×",
            QuickValue::Speed3 => "3×",
            QuickValue::Speed4 => "4×",
            QuickValue::Speed6 => "6×",
            QuickValue::On => "On",
            QuickValue::Off => "Off",
            QuickValue::Lcd3x => "LCD3x",
            QuickValue::Grid => "Grid",
            QuickValue::Dot => "Dot",
            QuickValue::Simpletex => "Simpletex",
        }
    }

    pub fn speed(frames: u8) -> Option<QuickValue> {
        match frames {
            2 => Some(QuickValue::Speed2),
            3 => Some(QuickValue::Speed3),
            4 => Some(QuickValue::Speed4),
            6 => Some(QuickValue::Speed6),
            _ => None,
        }
    }

    pub fn flag(on: bool) -> QuickValue {
        if on {
            QuickValue::On
        } else {
            QuickValue::Off
        }
    }
}

pub const QUICK_PITCH: f32 = 52.0;
pub const QUICK_TOP: f32 = (OUT_H as f32 - QUICK_PITCH * QuickRow::MAIN.len() as f32) / 2.0;
pub const QUICK_EDGE: f32 = 32.0;
const BAR_INSET: f32 = 4.0;
const TYPE_DROP: f32 = 4.0;
const CARET_GAP: f32 = 14.0;
const CARET_PX: f32 = 24.0;
const LEGEND_Y: f32 = 427.0;
pub const QUICK_SPLIT: f32 = LEGEND_Y - 2.0;
const DIM_INK: [u8; 3] = [0x9a, 0x9a, 0xa4];

pub fn quick_label_face(row: QuickRow) -> UndoFace {
    quick_text_face(row.label(), MENU_INK)
}

/// The width quick_value_face gives `text`, without drawing it (to wrap
/// long lines, such as a file name, by words).
pub fn quick_value_width(label: &str) -> u32 {
    quick_value_width_within(label, out_w())
}

/// The width quick_value_face really gives `text` (its faces go up to
/// face_max_w, wider than quick_value_width measures on a narrow
/// screen: names under carts wrapped wrong on the Rotate).
pub fn quick_face_width(label: &str) -> u32 {
    quick_value_width_within(label, face_max_w())
}

/// quick_value_width for a face up to `max_w` pixels wide.
pub fn quick_value_width_within(label: &str, max_w: u32) -> u32 {
    let Some(font) = text::label_font() else { return 0 };
    let layout = one_quick_line(font, label, max_w);
    let set = layout.lines.iter()
        .map(|l| text::line_width(font, l, layout.px, layout.tracking))
        .fold(0.0, f32::max);
    set.ceil() as u32 + 2 * MENU_PAD
}

pub fn quick_value_face(text: &str, lit: bool) -> UndoFace {
    quick_text_face(text, if lit { MENU_INK } else { DIM_INK })
}

/// quick_value_face up to `max_w` pixels wide, for a line drawn smaller
/// than the menu's (RomM's INFO card, Siham 2026-11-10).
pub fn quick_value_face_within(text: &str, lit: bool, max_w: u32) -> UndoFace {
    quick_text_face_within(text, if lit { MENU_INK } else { DIM_INK }, max_w)
}

fn quick_text_face(label: &str, colour: [u8; 3]) -> UndoFace {
    // Wider than the screen: a long name scrolls through its row whole
    // rather than ending mid-word (a cheat's, Siham 2026-11-15).
    quick_text_face_within(label, colour, face_max_w())
}

/// The widest quick face, in pixels: a long cheat name whole (all but a
/// handful, up to 200 letters), within the 8192 texels every GPU takes.
fn face_max_w() -> u32 {
    let texels = (8000.0 / density::scale()) as u32;
    out_w().max(QUICK_FACE_MAX_W.min(texels))
}
const QUICK_FACE_MAX_W: u32 = 3600;

/// `label` on one line of at most `max_w` pixels, cut with "…" past them.
fn one_quick_line(font: &fontdue::Font, label: &str, max_w: u32) -> text::Layout {
    let whole = text::one_line(label, MENU_PX);
    let wide = |line: &str| text::line_width(font, line, whole.px, whole.tracking);
    if wide(&whole.lines[0]) <= max_w as f32 {
        return whole;
    }
    let letters: Vec<char> = whole.lines[0].chars().collect();
    let cut = |n: usize| format!("{}…", letters[..n].iter().collect::<String>().trim_end());
    let (mut fits, mut over) = (0, letters.len());
    while over - fits > 1 {
        let n = (fits + over) / 2;
        if wide(&cut(n)) <= max_w as f32 { fits = n } else { over = n }
    }
    text::Layout { lines: vec![cut(fits)], ..whole }
}

fn quick_text_face_within(label: &str, colour: [u8; 3], max_w: u32) -> UndoFace {
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let layout = one_quick_line(font, label, max_w);
    let set = layout
        .lines
        .iter()
        .map(|l| text::line_width(font, l, layout.px, layout.tracking))
        .fold(0.0, f32::max);
    let mut face = Canvas::new(set.ceil() as u32 + 2 * MENU_PAD, MENU_H);
    face.text(&layout, colour);
    face.into_undo()
}

pub fn quick_caret_face(right: bool) -> UndoFace {
    let glyph = if right { '\u{f0da}' } else { '\u{f0d9}' };
    let (Some(symbols), Some(label)) = (crate::icon::symbols_font(), text::label_font()) else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    // Logical width from Slot's 24px caret; the pixels at panel density.
    let w = symbols.metrics(glyph, CARET_PX).width as u32;
    let mut face = Canvas::new(w, MENU_H);
    let s = density::scale();
    let (m, cov) = symbols.rasterize(glyph, CARET_PX * s);
    let h = face.th;
    let centre = match label.horizontal_line_metrics(MENU_PX * s) {
        Some(v) => {
            (h as f32 - v.new_line_size) / 2.0 + v.ascent
                - label.metrics('H', MENU_PX * s).height as f32 / 2.0
        }
        None => h as f32 / 2.0,
    };
    let top = (centre - m.height as f32 / 2.0).round() as i32;
    let left = (face.tw as i32 - m.width as i32) / 2;
    for gy in 0..m.height {
        let y = top + gy as i32;
        if y < 0 || y >= h as i32 {
            continue;
        }
        for gx in 0..m.width {
            let x = left + gx as i32;
            if x < 0 || x >= face.tw as i32 {
                continue;
            }
            let at = ((y as u32 * face.tw + x as u32) * 4) as usize;
            let a = cov[gy * m.width + gx];
            face.rgba[at..at + 4].copy_from_slice(&[MENU_INK[0], MENU_INK[1], MENU_INK[2], a]);
        }
    }
    face.into_undo()
}

/// Where the caret's ink is centred, in logical pixels from its face's top:
/// the capitals' middle on a label drawn at full size. A label drawn smaller
/// from the same top has its middle higher, and the caret must follow it.
pub fn quick_caret_mid() -> f32 {
    let face = quick_caret_face(true);
    let th = density::px(face.h).max(1);
    let tw = (face.rgba.len() as u32 / 4 / th).max(1);
    let inked: Vec<u32> = (0..th)
        .filter(|y| (0..tw).any(|x| face.rgba[((y * tw + x) * 4 + 3) as usize] > 32))
        .collect();
    match (inked.first(), inked.last()) {
        (Some(&a), Some(&b)) => (a + b + 1) as f32 / 2.0 * face.h as f32 / th as f32,
        _ => face.h as f32 / 2.0,
    }
}

pub fn quick_legend_faces() -> [UndoFace; 3] {
    [
        hint_face("B", "Back"),
        arrows_hint_face("Change"),
        hint_face("A", "Open"),
    ]
}

pub struct QuickMenuFaces {
    pub labels: Vec<(TexId, u32, u32)>,
    pub values: Vec<[(TexId, u32, u32); 2]>,
    pub carets: [(TexId, u32, u32); 2],
    pub legend: [(TexId, u32); 3],
}

pub struct QuickMenu<'a> {
    pub row: QuickRow,
    pub values: [Option<QuickValue>; QuickRow::ALL.len()],
    pub clock: Option<[(TexId, u32, u32); 2]>,
    pub faces: Option<&'a QuickMenuFaces>,
}

impl QuickMenu<'_> {
    pub fn draw(&self, out: &mut Vec<Draw>) {
        out.push(Draw::Rect {
            x: 0.0,
            y: 0.0,
            w: out_w() as f32,
            h: OUT_H as f32,
            colour: opening(),
        });
        out.push(Draw::Rect {
            x: 0.0,
            y: row_top(self.row) + BAR_INSET,
            w: out_w() as f32,
            h: QUICK_PITCH - 2.0 * BAR_INSET,
            colour: edge(),
        });
        let Some(faces) = self.faces else {
            return;
        };
        let (right, pad) = (out_w() as f32 - QUICK_EDGE, MENU_PAD as f32);
        for &row in self.row.page() {
            let y = row_top(row) + TYPE_DROP;
            let lit = row == self.row;
            if let Some(&(tex, w, h)) = faces.labels.get(row.index()) {
                push(out, tex, QUICK_EDGE - pad, y, w, h);
            }
            let value = match row {
                QuickRow::DateTime => self.clock.map(|c| c[lit as usize]),
                _ => self.values[row.index()]
                    .and_then(|v| faces.values.get(v.index()))
                    .map(|v| v[lit as usize]),
            };
            let Some((tex, w, h)) = value else {
                continue;
            };
            if !lit || row.opens() {
                push(out, tex, right + pad - w as f32, y, w, h);
                continue;
            }
            let [(left_tex, lw, lh), (right_tex, rw, rh)] = faces.carets;
            let rx = right - rw as f32;
            push(out, right_tex, rx, y, rw, rh);
            let vx = rx - CARET_GAP + pad - w as f32;
            push(out, tex, vx, y, w, h);
            push(out, left_tex, vx + pad - CARET_GAP - lw as f32, y, lw, lh);
        }
        let [back, change, open] = faces.legend;
        let other = if self.row.opens() { open } else { change };
        for (tex, w, x) in centred_hints(&[back, other], LEGEND_GAP) {
            push(out, tex, x, LEGEND_Y, w, HINT_H);
        }
    }
}

fn row_top(row: QuickRow) -> f32 {
    let top = (OUT_H as f32 - QUICK_PITCH * row.page().len() as f32) / 2.0;
    top + QUICK_PITCH * row.position() as f32
}

fn push(out: &mut Vec<Draw>, tex: TexId, x: f32, y: f32, w: u32, h: u32) {
    out.push(Draw::Tex {
        x: x.round(),
        y: y.round(),
        w: w as f32,
        h: h as f32,
        tex,
        alpha: 1.0,
    });
}

/// How much smaller a value is drawn, the same chosen or not (Siham
/// 2026-11-19: 10 % at most): so that it fits beside its carets (`room`),
/// else at least at rest, where their place (`carets`) is free.
pub fn value_shrink(w: f32, room: f32, carets: f32) -> f32 {
    [room, room + carets].into_iter().find(|&room| w * 0.9 <= room).map_or(1.0, |room| (room / w).min(1.0))
}

/// Where a chosen value may start on its row: past its label's face
/// (`label_w`), a gap and the left caret. Faces carry clear margins
/// (MENU_PAD): the label's right one needs no room of its own.
pub fn value_from(label_w: f32, caret: f32) -> f32 {
    37.0 + label_w + 18.0 + caret - MENU_PAD as f32 * 0.79
}

/// Where it may start at rest: its caret's place is free, and its own left
/// margin lies over the gap.
pub fn value_from_at_rest(from: f32, caret: f32) -> f32 {
    from - caret - MENU_PAD as f32 * 0.79
}

/// How far a menu face `w` wide scrolls at `scale` in `room` px, its clear
/// margins left out: 0 when its words fit.
pub fn words_travel(w: f32, scale: f32, room: f32) -> f32 {
    ((w - 2.0 * MENU_PAD as f32) * scale - room).max(0.0)
}

/// The size of a name at the right of a page's title, a clear gap from it.
pub fn beside_title_scale(title_w: u32, w: u32, screen_w: u32) -> f32 {
    let pad = MENU_PAD as f32 * 0.79;
    let from = 32.0 + title_w as f32 * 0.79 - pad + 24.0;
    let ink = (w as f32 * 0.79 - 2.0 * pad).max(1.0);
    0.79 * ((screen_w as f32 - 32.0 - pad - from) / ink).clamp(0.4, 1.0)
}

#[cfg(test)]
mod narrow_tests {
    use super::*;

    #[test]
    fn a_value_is_shown_whole_at_rest_on_a_square_screen() {
        // It fits, or nearly: as before.
        assert_eq!(value_shrink(100.0, 120.0, 42.0), 1.0);
        assert_eq!(value_shrink(130.0, 120.0, 42.0), 120.0 / 130.0);
        // Responsive: whole at rest, where its carets' place is free.
        assert_eq!(value_shrink(150.0, 120.0, 42.0), 1.0);
        assert_eq!(value_shrink(173.0, 139.0, 20.0), 159.0 / 173.0);
        // Far too long: its usual size, and it scrolls.
        assert_eq!(value_shrink(400.0, 120.0, 42.0), 1.0);
    }

    #[test]
    fn responsive_is_whole_beside_frame_pacing_on_a_square_screen() {
        let (label, w) = (quick_value_face("Frame Pacing", true).w as f32 * 0.79,
            quick_value_face("Responsive", true).w as f32 * 0.79);
        let (right, caret) = (480.0 - 34.0, quick_caret_face(false).w as f32 + 8.0);
        let from = value_from(label, caret);
        let rest = value_from_at_rest(from, caret);
        let room = right - 22.0 - from;
        let drawn = w * value_shrink(w, room, right - rest - room);
        assert!(right - drawn >= rest - 0.01, "cut: {drawn} px in {}", right - rest);
        assert!(drawn >= w * 0.9);
        // Clear of its label all the same.
        let pad = MENU_PAD as f32 * 0.79;
        assert!(right - drawn + pad - (37.0 + label - pad) >= 17.0);
    }

    #[test]
    fn a_title_that_fits_the_closed_rotate_stays_still() {
        // Its "1" faded in and out, for the empty edges of its picture.
        let w = quick_value_face_within("1943: The Battle of Midway", true, 1400).w as f32;
        assert!(w * 0.78 > 432.0, "wider than the screen with its margins");
        assert_eq!(words_travel(w, 0.78, 432.0), 0.0);
        let long = quick_value_face_within("1943 Kai: Midway Kaisen, the Battle of Midway", true, 1400).w as f32;
        assert!(words_travel(long, 0.78, 432.0) > 20.0);
    }

    #[test]
    fn the_emulator_name_never_touches_the_page_title() {
        let ink = |w: u32, scale: f32| (w as f32 - 2.0 * MENU_PAD as f32) * scale;
        let (title, name) = (quick_value_face("Emulation", true).w, quick_value_face("FinalBurn Neo", true).w);
        assert_eq!(beside_title_scale(title, name, 720), 0.79, "a wide screen changes nothing");
        for core in slot_store::Core::ALL {
            let name = quick_value_face(core.text(), true).w;
            let scale = beside_title_scale(title, name, 480);
            let free = 480.0 - 64.0 - MENU_PAD as f32 * 0.79 * 2.0 - ink(title, 0.79) - ink(name, scale);
            assert!(free >= 23.0, "{core:?}: {free} between them");
            assert!(scale >= 0.4, "{core:?} at {scale}");
        }
    }
}
