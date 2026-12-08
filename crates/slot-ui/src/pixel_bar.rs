//! Interface > Info Bar > Pixel Bar: a bar that looks like an LED matrix
//! display (the Ulanzi TC001), set in a straight white frame.
//!
//! The bar is a grid of round LEDs, 11 rows high and as many columns as fill
//! the screen's width inside the frame. Text uses a 5x7 bitmap font and icons
//! are 7 rows high, so both sit centred with two spare rows above and below.
//! Everything is drawn into a small `Leds` grid and turned into one texture,
//! so the bar costs a few quads a frame and is rebuilt only when what it
//! shows changes. A title too long for its window is cut by `Draw::Span` and
//! slid by moving its quad, so scrolling uploads nothing.

/// The bar's height in canvas units, frame included: under twice the Status
/// Bar's 24.
pub const BAR_H: f32 = 40.0;
/// The frame around the LEDs, in canvas units.
pub const FRAME: f32 = 3.0;
/// LED rows: 7 for the text, 2 spare above and below.
const ROWS: u32 = 11;
/// Texels across one LED in the textures.
const TEXEL: usize = 5;
/// The most columns a bar has, however wide the screen.
const MAX_COLS: u32 = 512;

pub type Rgb = [u8; 3];
/// The lit colour of text, a pale cyan like an LED panel's.
pub const TEXT: Rgb = [150, 240, 250];
pub const AMBER: Rgb = [255, 176, 0];
const GREEN: Rgb = [60, 220, 90];
const RED: Rgb = [255, 60, 50];
/// The letter shown before a title after a letter jump, as `[H]`.
pub const LETTER: Rgb = RED;
const CYAN: Rgb = [70, 200, 255];
const BLUE: Rgb = [80, 130, 255];
const OUTLINE: Rgb = [205, 235, 240];
/// An unlit LED: dark grey on the black behind it.
const UNLIT: Rgb = [40, 40, 44];

/// The LED grid for a screen.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Matrix {
    pub cols: u32,
    pub rows: u32,
    /// Canvas units across one LED (a thousandth each): they fill the width
    /// inside the frame exactly.
    pub cell_w_milli: u32,
}

impl Matrix {
    pub fn new(canvas_w: u32) -> Matrix {
        let cell_h = Self::panel_h() / ROWS as f32;
        let panel_w = (canvas_w as f32 - 2.0 * FRAME).max(1.0);
        let cols = ((panel_w / cell_h).floor() as u32).clamp(16, MAX_COLS);
        Matrix { cols, rows: ROWS, cell_w_milli: (panel_w / cols as f32 * 1000.0).round() as u32 }
    }
    /// The LEDs' height in canvas units: the bar less its frame.
    pub fn panel_h() -> f32 {
        BAR_H - 2.0 * FRAME
    }
    pub fn cell_w(&self) -> f32 {
        self.cell_w_milli as f32 / 1000.0
    }
    /// The columns kept clear at each end.
    pub fn margin(&self) -> i32 {
        3
    }
}

/// A grid of LEDs: each is off (None) or lit in a colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Leds {
    pub cols: usize,
    pub rows: usize,
    px: Vec<Option<Rgb>>,
}

impl Leds {
    pub fn new(cols: usize, rows: usize) -> Leds {
        Leds { cols, rows, px: vec![None; cols * rows] }
    }
    /// The first row of something `height` rows tall, centred in the bar.
    fn centred(&self, height: i32) -> i32 {
        (self.rows as i32 - height) / 2
    }
    pub fn set(&mut self, x: i32, y: i32, colour: Rgb) {
        if x >= 0 && y >= 0 && (x as usize) < self.cols && (y as usize) < self.rows {
            self.px[y as usize * self.cols + x as usize] = Some(colour);
        }
    }
    pub fn at(&self, x: usize, y: usize) -> Option<Rgb> {
        self.px.get(y * self.cols + x).copied().flatten()
    }
    pub fn lit(&self) -> usize {
        self.px.iter().flatten().count()
    }
    /// A `k` x `k` block of LEDs: one pixel of a font or icon.
    fn block(&mut self, x: i32, y: i32, k: i32, colour: Rgb) {
        for dy in 0..k {
            for dx in 0..k {
                self.set(x + dx, y + dy, colour);
            }
        }
    }
}

/// 5x7 glyphs for ASCII 0x20..=0x5F, one byte a column, bit 0 the top row.
/// Lowercase is drawn as capitals, as LED displays do.
const FONT: [[u8; 5]; 64] = [
    [0x00, 0x00, 0x00, 0x00, 0x00], // ' '
    [0x00, 0x00, 0x5F, 0x00, 0x00], // !
    [0x00, 0x07, 0x00, 0x07, 0x00], // "
    [0x14, 0x7F, 0x14, 0x7F, 0x14], // #
    [0x24, 0x2A, 0x7F, 0x2A, 0x12], // $
    [0x23, 0x13, 0x08, 0x64, 0x62], // %
    [0x36, 0x49, 0x56, 0x20, 0x50], // &
    [0x00, 0x05, 0x03, 0x00, 0x00], // '
    [0x00, 0x1C, 0x22, 0x41, 0x00], // (
    [0x00, 0x41, 0x22, 0x1C, 0x00], // )
    [0x14, 0x08, 0x3E, 0x08, 0x14], // *
    [0x08, 0x08, 0x3E, 0x08, 0x08], // +
    [0x00, 0x50, 0x30, 0x00, 0x00], // ,
    [0x08, 0x08, 0x08, 0x08, 0x08], // -
    [0x00, 0x60, 0x60, 0x00, 0x00], // .
    [0x20, 0x10, 0x08, 0x04, 0x02], // /
    [0x3E, 0x51, 0x49, 0x45, 0x3E], // 0
    [0x00, 0x42, 0x7F, 0x40, 0x00], // 1
    [0x42, 0x61, 0x51, 0x49, 0x46], // 2
    [0x21, 0x41, 0x45, 0x4B, 0x31], // 3
    [0x18, 0x14, 0x12, 0x7F, 0x10], // 4
    [0x27, 0x45, 0x45, 0x45, 0x39], // 5
    [0x3C, 0x4A, 0x49, 0x49, 0x30], // 6
    [0x01, 0x71, 0x09, 0x05, 0x03], // 7
    [0x36, 0x49, 0x49, 0x49, 0x36], // 8
    [0x06, 0x49, 0x49, 0x29, 0x1E], // 9
    [0x00, 0x36, 0x36, 0x00, 0x00], // :
    [0x00, 0x56, 0x36, 0x00, 0x00], // ;
    [0x08, 0x14, 0x22, 0x41, 0x00], // <
    [0x14, 0x14, 0x14, 0x14, 0x14], // =
    [0x00, 0x41, 0x22, 0x14, 0x08], // >
    [0x02, 0x01, 0x51, 0x09, 0x06], // ?
    [0x32, 0x49, 0x79, 0x41, 0x3E], // @
    [0x7E, 0x11, 0x11, 0x11, 0x7E], // A
    [0x7F, 0x49, 0x49, 0x49, 0x36], // B
    [0x3E, 0x41, 0x41, 0x41, 0x22], // C
    [0x7F, 0x41, 0x41, 0x22, 0x1C], // D
    [0x7F, 0x49, 0x49, 0x49, 0x41], // E
    [0x7F, 0x09, 0x09, 0x09, 0x01], // F
    [0x3E, 0x41, 0x49, 0x49, 0x7A], // G
    [0x7F, 0x08, 0x08, 0x08, 0x7F], // H
    [0x00, 0x41, 0x7F, 0x41, 0x00], // I
    [0x20, 0x40, 0x41, 0x3F, 0x01], // J
    [0x7F, 0x08, 0x14, 0x22, 0x41], // K
    [0x7F, 0x40, 0x40, 0x40, 0x40], // L
    [0x7F, 0x02, 0x0C, 0x02, 0x7F], // M
    [0x7F, 0x04, 0x08, 0x10, 0x7F], // N
    [0x3E, 0x41, 0x41, 0x41, 0x3E], // O
    [0x7F, 0x09, 0x09, 0x09, 0x06], // P
    [0x3E, 0x41, 0x51, 0x21, 0x5E], // Q
    [0x7F, 0x09, 0x19, 0x29, 0x46], // R
    [0x46, 0x49, 0x49, 0x49, 0x31], // S
    [0x01, 0x01, 0x7F, 0x01, 0x01], // T
    [0x3F, 0x40, 0x40, 0x40, 0x3F], // U
    [0x1F, 0x20, 0x40, 0x20, 0x1F], // V
    [0x3F, 0x40, 0x38, 0x40, 0x3F], // W
    [0x63, 0x14, 0x08, 0x14, 0x63], // X
    [0x07, 0x08, 0x70, 0x08, 0x07], // Y
    [0x61, 0x51, 0x49, 0x45, 0x43], // Z
    [0x00, 0x7F, 0x41, 0x41, 0x00], // [
    [0x02, 0x04, 0x08, 0x10, 0x20], // \
    [0x00, 0x41, 0x41, 0x7F, 0x00], // ]
    [0x04, 0x02, 0x01, 0x02, 0x04], // ^
    [0x40, 0x40, 0x40, 0x40, 0x40], // _
];

/// The glyph a character is drawn as: capitals, accents dropped, the few
/// typographic marks made plain, anything else a question mark.
fn glyph_of(c: char) -> &'static [u8; 5] {
    let plain = match c {
        'À'..='Å' | 'à'..='å' | 'Ā' | 'ā' | 'Ă' | 'ă' | 'Ą' | 'ą' => 'A',
        'Ç' | 'ç' | 'Ć' | 'ć' | 'Č' | 'č' => 'C',
        'Ď' | 'ď' | 'Đ' | 'đ' => 'D',
        'È'..='Ë' | 'è'..='ë' | 'Ē' | 'ē' | 'Ę' | 'ę' | 'Ě' | 'ě' => 'E',
        'Ì'..='Ï' | 'ì'..='ï' | 'Ī' | 'ī' | 'İ' | 'ı' => 'I',
        'Ł' | 'ł' => 'L',
        'Ñ' | 'ñ' | 'Ń' | 'ń' | 'Ň' | 'ň' => 'N',
        'Ò'..='Ö' | 'ò'..='ö' | 'Ø' | 'ø' | 'Ō' | 'ō' | 'Ő' | 'ő' => 'O',
        'Ŕ' | 'ŕ' | 'Ř' | 'ř' => 'R',
        'Ś' | 'ś' | 'Š' | 'š' | 'Ş' | 'ş' => 'S',
        'Ť' | 'ť' | 'Ţ' | 'ţ' => 'T',
        'Ù'..='Ü' | 'ù'..='ü' | 'Ū' | 'ū' | 'Ů' | 'ů' | 'Ű' | 'ű' => 'U',
        'Ý' | 'ý' | 'ÿ' | 'Ÿ' => 'Y',
        'Ź' | 'ź' | 'Ż' | 'ż' | 'Ž' | 'ž' => 'Z',
        '\u{2018}' | '\u{2019}' | '\u{00B4}' | '`' => '\'',
        '\u{201C}' | '\u{201D}' => '"',
        '\u{2013}' | '\u{2014}' | '\u{2212}' | '\u{2010}' => '-',
        '\u{00D7}' => 'x',
        '\u{00B7}' | '\u{2022}' => '.',
        '\u{2026}' => '.',
        '\u{00A0}' | '\t' => ' ',
        other => other,
    };
    const BRACE_OPEN: [u8; 5] = [0x00, 0x08, 0x36, 0x41, 0x00];
    const BAR: [u8; 5] = [0x00, 0x00, 0x7F, 0x00, 0x00];
    const BRACE_CLOSE: [u8; 5] = [0x00, 0x41, 0x36, 0x08, 0x00];
    const TILDE: [u8; 5] = [0x08, 0x04, 0x08, 0x10, 0x08];
    match plain {
        '{' => return &BRACE_OPEN,
        '|' => return &BAR,
        '}' => return &BRACE_CLOSE,
        '~' => return &TILDE,
        _ => {}
    }
    let upper = plain.to_ascii_uppercase();
    let at = (upper as u32).wrapping_sub(0x20) as usize;
    FONT.get(at).unwrap_or(&FONT[(b'?' - 0x20) as usize])
}

/// Columns a character takes: 6 (5 and a gap). The colon's dots sit in the
/// first columns of its cell, so it takes one fewer: the time then has the
/// same space on each side of its colon.
fn advance(c: char) -> i32 {
    if c == ':' { 5 } else { 6 }
}

/// Columns a text takes: each character's, less the gap after the last.
pub fn text_width(text: &str) -> i32 {
    if text.is_empty() { 0 } else { text.chars().map(advance).sum::<i32>() - 1 }
}

fn draw_text(leds: &mut Leds, x: i32, text: &str, colour: Rgb) -> i32 {
    let top = leds.centred(7);
    let mut at = x;
    for c in text.chars() {
        let glyph = glyph_of(c);
        for (col, bits) in glyph.iter().enumerate() {
            for row in 0..7 {
                if bits >> row & 1 == 1 {
                    leds.set(at + col as i32, top + row, colour);
                }
            }
        }
        at += advance(c);
    }
    x + text_width(text)
}

/// What the bar can show at its right.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Icon {
    /// Signal 0..=3.
    Wifi(u8),
    Bluetooth,
    /// SleepManager: `true` while it is working.
    Moon(bool),
    /// BasicSync, Syncthing and RetroAchievements: `true` while it is up
    /// (an installed one that is stopped shows dim).
    Sync(bool),
    Syncthing(bool),
    Trophy,
}

/// Icons are 7 rows high, like the text.
const WIFI: [&str; 7] = [
    ".XXXXX.", "X.....X", "..XXX..", ".X...X.", "...X...", ".......", "...X...",
];
/// The rows of each signal ring, inner to outer.
const WIFI_RINGS: [(usize, usize); 3] = [(4, 4), (2, 3), (0, 1)];
const BLUETOOTH: [&str; 7] = ["..X..", "..XX.", "X.X.X", ".XXX.", "X.X.X", "..XX.", "..X.."];
const MOON: [&str; 7] = [".XXX..", "XX....", "XX....", "XX....", "XX....", "XX....", ".XXX.."];
const MOON_FILLED: [&str; 7] = [".XXXX.", "XXXXX.", "XXXXX.", "XXXXX.", "XXXXX.", "XXXXX.", ".XXXX."];
const SYNC: [&str; 7] = [".XXXX..", "X....X.", "X..XXXX", "....XX.", "X....X.", "X..XXX.", ".XXXX.."];
const SYNCTHING: [&str; 7] = ["..XXX..", ".X.X.X.", "X..X..X", "XXXXXXX", "X..X..X", ".X.X.X.", "..XXX.."];
const TROPHY: [&str; 7] = ["XXXXXXX", "X.XXX.X", "X.XXX.X", ".XXXXX.", "..XXX..", "...X...", "..XXX.."];

fn draw_art(leds: &mut Leds, x: i32, art: &[&str; 7], colour: Rgb) {
    let top = leds.centred(7);
    for (row, line) in art.iter().enumerate() {
        for (col, c) in line.bytes().enumerate() {
            if c == b'X' {
                leds.set(x + col as i32, top + row as i32, colour);
            }
        }
    }
}

fn dimmed(c: Rgb) -> Rgb {
    [c[0] / 3, c[1] / 3, c[2] / 3]
}

impl Icon {
    /// The columns the icon takes.
    fn width(self) -> i32 {
        match self {
            Icon::Bluetooth => 5,
            Icon::Moon(_) => 6,
            _ => 7,
        }
    }

    fn draw(self, leds: &mut Leds, x: i32) {
        match self {
            Icon::Wifi(level) => {
                // Lit rings for the signal, the rest dim; the dot is always lit.
                let top = leds.centred(7);
                for (ring, (a, b)) in WIFI_RINGS.iter().enumerate() {
                    let colour = if ring < level as usize { CYAN } else { dimmed(CYAN) };
                    for row in *a..=*b {
                        for (col, c) in WIFI[row].bytes().enumerate() {
                            if c == b'X' {
                                leds.set(x + col as i32, top + row as i32, colour);
                            }
                        }
                    }
                }
                leds.set(x + 3, top + 6, CYAN);
            }
            Icon::Bluetooth => draw_art(leds, x, &BLUETOOTH, BLUE),
            Icon::Moon(true) => draw_art(leds, x, &MOON_FILLED, AMBER),
            Icon::Moon(false) => draw_art(leds, x, &MOON, dimmed(AMBER)),
            Icon::Sync(up) => draw_art(leds, x, &SYNC, if up { GREEN } else { dimmed(GREEN) }),
            Icon::Syncthing(up) => draw_art(leds, x, &SYNCTHING, if up { CYAN } else { dimmed(CYAN) }),
            Icon::Trophy => draw_art(leds, x, &TROPHY, AMBER),
        }
    }
}

/// The battery: a 9 x 7 outline with a nub, filled by the charge.
fn draw_battery(leds: &mut Leds, x: i32, percent: u8, charging: bool) {
    let top = leds.centred(7);
    let colour = if charging { CYAN } else if percent < 15 { RED } else if percent < 30 { AMBER } else { GREEN };
    for col in 0..9 {
        leds.set(x + col, top, OUTLINE);
        leds.set(x + col, top + 6, OUTLINE);
    }
    for row in 1..6 {
        leds.set(x, top + row, OUTLINE);
        leds.set(x + 8, top + row, OUTLINE);
    }
    // The nub.
    for row in 2..5 {
        leds.set(x + 9, top + row, OUTLINE);
    }
    // Seven columns of fill inside.
    let filled = ((percent.min(100) as i32 * 7 + 50) / 100).max(if percent > 0 { 1 } else { 0 });
    for col in 0..filled {
        for row in 1..6 {
            leds.set(x + 1 + col, top + row, colour);
        }
    }
}

const BATTERY_W: i32 = 10;
/// The gap between things at the right.
const GAP: i32 = 3;

/// What the bar shows at its right: the icons, the battery, and the time (when
/// the names are in the bar, not the clock's own place).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Right {
    pub clock: Option<String>,
    pub icons: Vec<Icon>,
    /// (percent, charging).
    pub battery: Option<(u8, bool)>,
}

/// The bar's right side drawn from the end backwards, and the first column it
/// uses. From the right: the time (when it is here), the battery, then the
/// icons, so the time is at the very edge, right of everything.
pub fn draw_right(m: Matrix, right: &Right) -> (Leds, i32) {
    let mut leds = Leds::new(m.cols as usize, m.rows as usize);
    let mut x = m.cols as i32 - m.margin();
    if let Some(clock) = &right.clock {
        x -= text_width(clock);
        draw_text(&mut leds, x, clock, TEXT);
        x -= GAP;
    }
    if let Some((percent, charging)) = right.battery {
        x -= BATTERY_W;
        draw_battery(&mut leds, x, percent, charging);
        x -= GAP;
    }
    for icon in right.icons.iter().rev() {
        x -= icon.width();
        icon.draw(&mut leds, x);
        x -= GAP;
    }
    (leds, x)
}

/// A line of text on its own, for the left of the bar, with a column of
/// margin either side: spans of text, each in its own colour.
pub fn draw_strip(m: Matrix, spans: &[(&str, Rgb)]) -> Leds {
    let width: i32 = spans.iter().map(|(t, _)| text_width(t) + if t.is_empty() { 0 } else { 1 }).sum::<i32>() - 1;
    let cols = (width.max(0) + 2) as usize;
    let mut leds = Leds::new(cols, m.rows as usize);
    let mut x = 1;
    for (text, colour) in spans.iter().filter(|(t, _)| !t.is_empty()) {
        // Each span ends where its text does; the next starts one column on,
        // so a trailing space in a span is the gap between them.
        x = draw_text(&mut leds, x, text, *colour) + 1;
    }
    leds
}

/// The columns spans take together (for tests and layout).
pub fn spans_width(spans: &[(&str, Rgb)]) -> i32 {
    spans.iter().map(|(t, _)| text_width(t) + if t.is_empty() { 0 } else { 1 }).sum::<i32>().max(1) - 1
}

/// The wait before a long title slides, in milliseconds.
pub const START_HOLD_MS: u64 = 1500;
const STEP_MS: u64 = 80;
const END_HOLD_MS: u64 = 1500;
/// The fade out at the end of a slide, and the fade in at the next start.
const FADE_MS: u64 = 300;

/// How far a letter and the title after it have slid to the left, in columns,
/// `elapsed_ms` after the letter jump: the letter waits a moment, then goes
/// with the title until it is out of the window (`prefix_cols` along). `None`
/// once it has gone, and the title alone carries on.
pub fn letter_slide(elapsed_ms: u64, prefix_cols: i32) -> Option<i32> {
    if elapsed_ms < START_HOLD_MS {
        return Some(0);
    }
    let slid = ((elapsed_ms - START_HOLD_MS) / STEP_MS) as i32;
    (slid < prefix_cols).then_some(slid)
}

/// The columns from the start of a strip with a letter before its title to
/// where the title would start without it: how far to slide for the letter to go.
pub fn letter_cols(letter: &str) -> i32 {
    text_width(letter) + 1
}

/// How far a strip has slid, in columns, how bright it is (0.0..=1.0), and
/// whether it is still moving, `elapsed_ms` after it began. A strip that
/// fits does not move. One that does not waits, slides until its end shows,
/// waits again, fades out, and fades back in at its start to go round again
/// (the first time it just starts).
pub fn marquee(elapsed_ms: u64, strip_cols: i32, window_cols: i32) -> (i32, f32, bool) {
    if strip_cols <= window_cols || window_cols <= 0 {
        return (0, 1.0, false);
    }
    let steps = (strip_cols - window_cols).max(1) as u64;
    let slide_ms = steps * STEP_MS;
    let cycle = START_HOLD_MS + slide_ms + END_HOLD_MS + FADE_MS;
    let (round, t) = (elapsed_ms / cycle, elapsed_ms % cycle);
    let end = steps as i32;
    let (offset, alpha) = if t < START_HOLD_MS {
        // The start: faded in on the rounds after the first.
        (0, if round > 0 && t < FADE_MS { t as f32 / FADE_MS as f32 } else { 1.0 })
    } else if t < START_HOLD_MS + slide_ms {
        (((t - START_HOLD_MS) / STEP_MS) as i32, 1.0)
    } else if t < START_HOLD_MS + slide_ms + END_HOLD_MS {
        (end, 1.0)
    } else {
        (end, 1.0 - (t - START_HOLD_MS - slide_ms - END_HOLD_MS) as f32 / FADE_MS as f32)
    };
    (offset.min(strip_cols - window_cols), alpha.clamp(0.0, 1.0), true)
}

/// A texture: straight RGBA, `w` x `h` texels.
pub struct LedFace {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

/// How much of each texel of an LED its round dot covers.
fn dot() -> [[u8; TEXEL]; TEXEL] {
    const RADIUS: f32 = 2.05;
    let mid = (TEXEL as f32 - 1.0) / 2.0;
    let mut cover = [[0u8; TEXEL]; TEXEL];
    for (y, row) in cover.iter_mut().enumerate() {
        for (x, texel) in row.iter_mut().enumerate() {
            let dist = ((x as f32 - mid).powi(2) + (y as f32 - mid).powi(2)).sqrt();
            *texel = ((RADIUS - dist + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    cover
}

/// The LEDs as a texture, each a round dot with black around it. With
/// `unlit`, LEDs that are off show as dark grey dots on an opaque black bar
/// (the bar itself); without, they are transparent (a strip over the bar).
pub fn led_face(leds: &Leds, unlit: bool) -> LedFace {
    let cover = dot();
    let (w, h) = (leds.cols * TEXEL, leds.rows * TEXEL);
    // A strip's clear texels carry its colour, so filtering at a dot's edge
    // fades to transparent without a dark fringe.
    let tint = (0..leds.rows).flat_map(|y| (0..leds.cols).map(move |x| (x, y)))
        .find_map(|(x, y)| leds.at(x, y)).unwrap_or(TEXT);
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..leds.rows {
        for x in 0..leds.cols {
            let lit = leds.at(x, y);
            for (ty, row) in cover.iter().enumerate() {
                for (tx, &cov) in row.iter().enumerate() {
                    let at = ((y * TEXEL + ty) * w + x * TEXEL + tx) * 4;
                    let c = cov as u32;
                    match lit {
                        Some(colour) if unlit => {
                            for i in 0..3 {
                                rgba[at + i] = (colour[i] as u32 * c / 255) as u8;
                            }
                            rgba[at + 3] = 255;
                        }
                        Some(colour) => rgba[at..at + 4].copy_from_slice(&[colour[0], colour[1], colour[2], cov]),
                        None if unlit => {
                            for i in 0..3 {
                                rgba[at + i] = (UNLIT[i] as u32 * c / 255) as u8;
                            }
                            rgba[at + 3] = 255;
                        }
                        None => rgba[at..at + 4].copy_from_slice(&[tint[0], tint[1], tint[2], 0]),
                    }
                }
            }
        }
    }
    LedFace { rgba, w: w as u32, h: h as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_matrix_fills_the_frame_and_the_bar_stays_under_twice_the_status_bar() {
        for width in [480u32, 640, 720, 800, 1120] {
            let m = Matrix::new(width);
            assert_eq!(m.rows, 11);
            let inside = width as f32 - 2.0 * FRAME;
            assert!((m.cols as f32 * m.cell_w() - inside).abs() < 0.5, "{width} {m:?}");
            let cell_h = Matrix::panel_h() / m.rows as f32;
            assert!(m.cell_w() >= cell_h && m.cell_w() < cell_h * 1.06, "square LEDs: {m:?}");
        }
        assert!(BAR_H <= 2.0 * 24.0, "at most twice the Status Bar");
        assert!((Matrix::panel_h() + 2.0 * FRAME - BAR_H).abs() < 1e-6, "LEDs and frame make up the bar");
        assert!(Matrix::new(10_000).cols <= MAX_COLS && Matrix::new(10).cols >= 16);
    }

    #[test]
    fn every_printable_ascii_and_the_usual_accents_have_a_glyph() {
        for c in (0x20u8..0x7f).map(|b| b as char).filter(|&c| c != '?') {
            assert_ne!(glyph_of(c), glyph_of('\u{3042}'), "{c:?} would show as ?");
        }
        assert_eq!(glyph_of('a'), glyph_of('A'));
        assert_eq!(glyph_of('é'), glyph_of('E'));
        assert_eq!(glyph_of('Ñ'), glyph_of('N'));
        assert_eq!(glyph_of('’'), glyph_of('\''));
        assert_eq!(glyph_of('ß'), glyph_of('?'), "unknown is a question mark");
        assert_eq!(glyph_of('\u{3042}'), glyph_of('?'));
    }

    /// The rows with any LED lit.
    fn used_rows(leds: &Leds) -> Vec<usize> {
        (0..leds.rows).filter(|&y| (0..leds.cols).any(|x| leds.at(x, y).is_some())).collect()
    }

    #[test]
    fn text_is_seven_rows_centred_with_two_spare_above_and_below() {
        let m = Matrix::new(720);
        let strip = draw_strip(m, &[("Eg1", TEXT)]);
        assert_eq!(strip.rows, 11);
        assert_eq!(used_rows(&strip), (2..9).collect::<Vec<_>>(), "rows 2 to 8 of 0 to 10");
        assert_eq!(text_width(""), 0);
        assert_eq!(text_width("AB"), 11);
        assert_eq!(strip.cols as i32, text_width("EG1") + 2);
    }

    #[test]
    fn icons_and_the_battery_sit_on_the_same_seven_rows_as_the_text() {
        let mut leds = Leds::new(60, 11);
        let icons = [Icon::Wifi(3), Icon::Bluetooth, Icon::Moon(true), Icon::Moon(false), Icon::Sync(true),
                     Icon::Syncthing(true), Icon::Trophy];
        for (i, icon) in icons.iter().enumerate() {
            icon.draw(&mut leds, 2 + 8 * i as i32);
        }
        draw_battery(&mut leds, 2, 60, false);
        assert_eq!(used_rows(&leds), (2..9).collect::<Vec<_>>());
    }

    #[test]
    fn the_right_side_packs_from_the_edge_and_never_runs_off_the_bar() {
        let right = Right {
            clock: Some("12:34".into()),
            icons: vec![Icon::Moon(true), Icon::Sync(false), Icon::Wifi(2), Icon::Bluetooth],
            battery: Some((72, false)),
        };
        for width in [480u32, 640, 720] {
            let m = Matrix::new(width);
            let (leds, first) = draw_right(m, &right);
            assert!(first > 0 && first < m.cols as i32 - 40, "{width}: {first}");
            assert!(leds.lit() > 60);
            for y in 0..leds.rows {
                for x in 0..(first.max(0) as usize) {
                    assert!(leds.at(x, y).is_none(), "lit left of the zone at {x},{y}");
                }
                for x in (m.cols as usize - m.margin() as usize)..m.cols as usize {
                    assert!(leds.at(x, y).is_none(), "the margin stays dark");
                }
            }
        }
        // Less on the right leaves more room.
        let m = Matrix::new(720);
        assert!(draw_right(m, &Right::default()).1 > draw_right(m, &right).1);
    }

    #[test]
    fn from_the_left_the_icons_then_the_battery_then_the_time_at_the_edge() {
        let right = Right {
            clock: Some("12:34".into()),
            icons: vec![Icon::Wifi(3), Icon::Bluetooth],
            battery: Some((72, false)),
        };
        let m = Matrix::new(720);
        let (leds, _) = draw_right(m, &right);
        let cols_of = |colours: &[Rgb]| -> Vec<usize> {
            (0..leds.cols).filter(|&x| (0..leds.rows).any(|y| leds.at(x, y).is_some_and(|c| colours.contains(&c)))).collect()
        };
        let icons = cols_of(&[CYAN, BLUE, dimmed(CYAN)]);
        let battery = cols_of(&[OUTLINE, GREEN]);
        let clock = cols_of(&[TEXT]);
        assert!(!icons.is_empty() && !battery.is_empty() && !clock.is_empty());
        assert!(icons[icons.len() - 1] < battery[0], "the icons are left of the battery");
        assert!(battery[battery.len() - 1] < clock[0], "the battery is left of the time");
        assert_eq!(*clock.last().unwrap(), m.cols as usize - m.margin() as usize - 1, "the time ends at the right edge");
    }

    #[test]
    fn the_battery_fills_with_the_charge_and_changes_colour() {
        let lit_in = |percent, charging| {
            let mut leds = Leds::new(14, 11);
            draw_battery(&mut leds, 1, percent, charging);
            (leds.lit(), (2..9).filter_map(|x| leds.at(x, 5)).next())
        };
        let (full, full_colour) = lit_in(100, false);
        let (half, _) = lit_in(50, false);
        let (empty, _) = lit_in(0, false);
        assert!(full > half && half > empty);
        assert_eq!(full_colour, Some(GREEN));
        assert_eq!(lit_in(10, false).1, Some(RED));
        assert_eq!(lit_in(20, false).1, Some(AMBER));
        assert_eq!(lit_in(60, true).1, Some(CYAN));
    }

    #[test]
    fn a_long_title_waits_slides_to_its_end_waits_fades_and_starts_over() {
        let off = |ms, strip, window| marquee(ms, strip, window);
        assert_eq!(off(5_000, 50, 60), (0, 1.0, false), "fits: still");
        let (strip, window) = (200, 80);
        let (steps, slide) = (120u64, 80 * 120);
        assert_eq!(off(0, strip, window), (0, 1.0, true));
        assert_eq!(off(1_400, strip, window).0, 0, "waits first");
        assert_eq!(off(START_HOLD_MS + 80 * 40, strip, window).0, 40, "a column every 80 ms");
        let at_end = START_HOLD_MS + slide + 100;
        assert_eq!((off(at_end, strip, window).0, off(at_end, strip, window).1), (strip - window, 1.0), "it stops when the end shows");
        // Then it fades out ...
        let fading = START_HOLD_MS + slide + END_HOLD_MS + FADE_MS / 2;
        let (o, a, _) = off(fading, strip, window);
        assert_eq!(o, steps as i32);
        assert!((a - 0.5).abs() < 0.01, "half way out: {a}");
        // ... and comes back at its start, fading in, to go round again.
        let cycle = START_HOLD_MS + slide + END_HOLD_MS + FADE_MS;
        let (o, a, _) = off(cycle + FADE_MS / 2, strip, window);
        assert_eq!(o, 0);
        assert!((a - 0.5).abs() < 0.01, "fading in on the second round: {a}");
        assert_eq!(off(cycle + FADE_MS + 10, strip, window).1, 1.0);
        assert_eq!(off(10, strip, window).1, 1.0, "the first round just starts");
        let all: Vec<(i32, f32, bool)> = (0..900).map(|i| off(i * 37, strip, window)).collect();
        assert!(all.iter().all(|&(o, a, _)| (0..=strip - window).contains(&o) && (0.0..=1.0).contains(&a)));
    }

    #[test]
    fn the_colon_is_as_far_from_the_minutes_as_from_the_hour() {
        let m = Matrix::new(720);
        let strip = draw_strip(m, &[("2:2", TEXT)]);
        let lit: Vec<usize> = (0..strip.cols).filter(|&x| (0..strip.rows).any(|y| strip.at(x, y).is_some())).collect();
        // Runs of lit columns: the 2, the colon, the 2.
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for x in lit {
            match runs.last_mut() {
                Some(r) if x == r.1 + 1 => r.1 = x,
                _ => runs.push((x, x)),
            }
        }
        assert_eq!(runs.len(), 3, "{runs:?}");
        let (before, after) = (runs[1].0 - runs[0].1 - 1, runs[2].0 - runs[1].1 - 1);
        assert_eq!(before, after, "the same blank columns on each side of the colon");
        assert_eq!(text_width("12:34"), 4 * 6 + 5 - 1);
        assert_eq!(text_width("AB"), 11, "other characters are as before");
    }

    #[test]
    fn a_letter_waits_then_slides_out_with_the_title_and_the_title_carries_on() {
        let cols = letter_cols("[H] ");
        assert_eq!(cols, 24, "four characters and the gap before the title");
        assert_eq!(letter_slide(0, cols), Some(0));
        assert_eq!(letter_slide(START_HOLD_MS - 1, cols), Some(0), "it waits first");
        assert_eq!(letter_slide(START_HOLD_MS + 80 * 10, cols), Some(10), "a column every 80 ms");
        assert_eq!(letter_slide(START_HOLD_MS + 80 * 23, cols), Some(23));
        assert_eq!(letter_slide(START_HOLD_MS + 80 * 24, cols), None, "gone: the title is on its own");
        assert_eq!(letter_slide(60_000, cols), None);
        // With the letter gone, the title is where the title alone starts.
        let m = Matrix::new(720);
        let with = draw_strip(m, &[("[H] ", LETTER), ("Zelda", TEXT)]);
        let alone = draw_strip(m, &[("Zelda", TEXT)]);
        let first_title_col = |leds: &Leds, colour: Rgb| (0..leds.cols).find(|&x| (0..leds.rows).any(|y| leds.at(x, y) == Some(colour))).unwrap();
        assert_eq!(first_title_col(&with, TEXT) as i32 - cols, first_title_col(&alone, TEXT) as i32,
            "slid by the letter's columns, the title is exactly where it is alone");
    }

    #[test]
    fn a_strip_can_have_a_coloured_letter_before_the_title() {
        let m = Matrix::new(720);
        let plain = draw_strip(m, &[("Zelda", TEXT)]);
        let with = draw_strip(m, &[("[H]", LETTER), ("Zelda", TEXT)]);
        assert_eq!(plain.cols as i32, text_width("Zelda") + 2);
        assert_eq!(with.cols as i32, plain.cols as i32 + text_width("[H]") + 1, "the letter, a column, the title");
        assert_eq!(spans_width(&[("[H]", LETTER), ("Zelda", TEXT)]), text_width("[H]") + 1 + text_width("Zelda"));
        // The letter's LEDs are red, the title's the text colour.
        let mut colours = std::collections::HashSet::new();
        for x in 0..with.cols {
            for y in 0..with.rows {
                if let Some(c) = with.at(x, y) { colours.insert(c); }
            }
        }
        assert_eq!(colours.len(), 2);
        assert!(colours.contains(&LETTER) && colours.contains(&TEXT));
        assert_eq!(with.at(with.cols - 1, 5), None, "the margin stays dark");
        // An empty span adds nothing.
        assert_eq!(draw_strip(m, &[("", LETTER), ("Zelda", TEXT)]), plain);
    }

    #[test]
    fn each_led_is_a_round_dot_with_a_gap_and_a_strip_is_transparent_where_off() {
        let mut leds = Leds::new(2, 2);
        leds.set(0, 0, [200, 100, 50]);
        let bar = led_face(&leds, true);
        assert_eq!((bar.w as usize, bar.h as usize), (2 * TEXEL, 2 * TEXEL));
        let px = |face: &LedFace, x: usize, y: usize| {
            let at = (y * face.w as usize + x) * 4;
            [face.rgba[at], face.rgba[at + 1], face.rgba[at + 2], face.rgba[at + 3]]
        };
        assert_eq!(px(&bar, 2, 2), [200, 100, 50, 255], "the dot's centre is the colour");
        assert_eq!(px(&bar, 0, 0), [0, 0, 0, 255], "its corner is the black gap");
        assert_eq!(px(&bar, TEXEL + 2, TEXEL + 2)[0], UNLIT[0], "an unlit LED is a dark grey dot");
        assert_eq!(px(&bar, TEXEL + 2, TEXEL + 2)[3], 255, "on an opaque bar");
        let strip = led_face(&leds, false);
        assert_eq!(px(&strip, 2, 2)[3], 255);
        assert_eq!(px(&strip, 0, 0)[3], 0, "a lit LED's corner is clear");
        assert_eq!(px(&strip, TEXEL + 2, TEXEL + 2)[3], 0, "transparent where off");
        assert_eq!(&px(&strip, TEXEL + 2, TEXEL + 2)[..3], &[200, 100, 50], "tinted, so no dark fringe");
    }
}
