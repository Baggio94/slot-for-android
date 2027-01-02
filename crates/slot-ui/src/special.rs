//! The Game Boy family's carts that were bigger than the others: the ones
//! with a motor and its battery, a gyroscope, a tilt or a light sensor, and
//! the Game Boy Camera. Each keeps its system's foot, so it goes in the slot
//! as any cart of that system does, and what is bigger sticks out above it.
//!
//! The art (`assets/special/`) is a neutral grey front the game's colour is
//! blended onto, as the GB/GBA shells, and the back shell and the board it
//! opens on, drawn as the usual ones by tools/pak-board/special.py.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use slot_store::gb::Header;
use slot_store::{Cart, Outline, Platform};

use crate::art::fit_label_squeezed;
use crate::cart::Body;
use crate::density::{self, px};
use crate::silhouette::GbShell;

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Special {
    /// Pokémon Pinball's cart: the motor and its AAA battery at the top.
    GbRumble,
    GbCamera,
    /// Drill Dozer.
    GbaRumble,
    GbaRumbleJp,
    /// WarioWare: Twisted!
    GbaGyro,
    GbaGyroJp,
    /// Boktai's light sensor.
    GbaSolar,
    /// Yoshi Topsy-Turvy and Happy Panecchu!
    GbaTilt,
}

pub(crate) struct SpecialArt {
    pub w: u32,
    pub h: u32,
    /// The label well: x, y, w, h.
    pub label: (u32, u32, u32, u32),
    pub neutral: &'static [u8],
    pub shell_svg: &'static str,
    pub board_svg: &'static str,
    silhouette: &'static [u8],
    opacity: &'static [u8],
    label_mask: &'static [u8],
    /// The part in a second colour (the Japanese Pinball's battery door).
    accent: Option<&'static [u8]>,
    /// What keeps its own colours over the plastic: screws, the lens.
    fixed: Option<&'static [u8]>,
}

macro_rules! art {
    ($name:literal, $w:expr, $h:expr, $label:expr, $accent:expr, $fixed:expr) => {
        SpecialArt {
            w: $w,
            h: $h,
            label: $label,
            neutral: include_bytes!(concat!("../../../assets/special/", $name, "_neutral.png")),
            shell_svg: include_str!(concat!("../../../assets/special/", $name, "_open_shell.svg")),
            board_svg: include_str!(concat!("../../../assets/special/", $name, "_open_board.svg")),
            silhouette: include_bytes!(concat!("../../../assets/special/", $name, "_silhouette.png")),
            opacity: include_bytes!(concat!("../../../assets/special/", $name, "_opacity.png")),
            label_mask: include_bytes!(concat!("../../../assets/special/", $name, "_label_mask.png")),
            accent: $accent,
            fixed: $fixed,
        }
    };
}

static ARTS: [SpecialArt; 8] = [
    art!("gb_rumble", 312, 402, (28, 13, 256, 94),
        Some(include_bytes!("../../../assets/special/gb_rumble_accent.png")),
        Some(include_bytes!("../../../assets/special/gb_rumble_fixed.png"))),
    art!("gb_camera", 312, 574, (74, 173, 164, 43), None,
        Some(include_bytes!("../../../assets/special/gb_camera_fixed.png"))),
    art!("gba_rumble", 360, 280, (30, 120, 300, 132), None, None),
    art!("gba_rumble_jp", 360, 280, (30, 120, 300, 132), None, None),
    art!("gba_gyro", 360, 356, (30, 198, 300, 130), None, None),
    art!("gba_gyro_jp", 360, 330, (30, 172, 300, 134), None, None),
    art!("gba_solar", 360, 272, (30, 132, 300, 122), None, None),
    art!("gba_tilt", 360, 272, (30, 132, 300, 122), None, None),
];

type Rect = (u32, u32, u32, u32);

/// Where an opened cart's core chips sit on its own board, in its pixels:
/// one size of chip, two seats, and three for a Pokemon game PokeDaisy
/// plays given that shape (PokeDaisy's first).
pub(crate) struct Seats {
    pub two: [(u32, u32); 2],
    pub three: [(u32, u32); 3],
    pub chip: (u32, u32),
    /// The chip the game's title is printed on, on each of the two boards.
    pub title: Rect,
    pub title_three: Rect,
}

impl Seats {
    pub fn at(&self, three: bool) -> &[(u32, u32)] {
        if three { &self.three } else { &self.two }
    }
}

/// The Game Boy Advance ones' row of three sockets, the first one the title
/// chip's when there are two cores. `small`: the small chip's corner.
const fn gba_seats(y: u32, small: (u32, u32)) -> Seats {
    Seats {
        two: [(137, y), (235, y)],
        three: [(39, y), (137, y), (235, y)],
        chip: (86, 60),
        title: (44, y, 76, 60),
        title_three: (small.0, small.1, 43, 21),
    }
}

/// As tools/pak-board/special.py lays the boards out.
static SEATS: [Seats; 8] = [
    Seats {
        two: [(118, 229), (197, 229)],
        three: [(39, 229), (118, 229), (197, 229)],
        chip: (70, 82),
        title: (188, 80, 38, 38),
        title_three: (188, 80, 38, 38),
    },
    Seats {
        two: [(62, 391), (180, 391)],
        three: [(40, 391), (121, 391), (202, 391)],
        chip: (70, 84),
        title: (200, 304, 42, 42),
        title_three: (200, 304, 42, 42),
    },
    gba_seats(153, (236, 55)),
    gba_seats(153, (236, 55)),
    gba_seats(230, (220, 148)),
    gba_seats(204, (220, 122)),
    gba_seats(159, (108, 40)),
    gba_seats(159, (108, 40)),
];

/// The games that came in one of these carts, by the ROM's own code: the
/// whole code before its first three letters.
const GBA_CODES: &[(&str, Special)] = &[
    ("V49J", Special::GbaRumbleJp),
    ("V49", Special::GbaRumble),
    ("RZWJ", Special::GbaGyroJp),
    ("RZW", Special::GbaGyro),
    ("U3I", Special::GbaSolar),
    ("U32", Special::GbaSolar),
    ("U33", Special::GbaSolar),
    ("KYG", Special::GbaTilt),
    ("KHPJ", Special::GbaTilt),
];

impl Special {
    pub const ALL: [Special; 8] = [
        Special::GbRumble,
        Special::GbCamera,
        Special::GbaRumble,
        Special::GbaRumbleJp,
        Special::GbaGyro,
        Special::GbaGyroJp,
        Special::GbaSolar,
        Special::GbaTilt,
    ];

    pub(crate) fn art(self) -> &'static SpecialArt {
        &ARTS[self as usize]
    }

    pub(crate) fn seats(self) -> &'static Seats {
        &SEATS[self as usize]
    }

    pub fn size(self) -> (u32, u32) {
        (self.art().w, self.art().h)
    }

    /// The usual cart of its system: its board, its foot and its slot.
    pub fn base(self) -> Body {
        match self {
            Special::GbRumble | Special::GbCamera => Body::Gb(GbShell::Notched),
            _ => Body::Gba,
        }
    }

    pub fn outline(self) -> Outline {
        match self {
            Special::GbRumble => Outline::GbRumble,
            Special::GbCamera => Outline::GbCamera,
            Special::GbaRumble => Outline::GbaRumble,
            Special::GbaRumbleJp => Outline::GbaRumbleJp,
            Special::GbaGyro => Outline::GbaGyro,
            Special::GbaGyroJp => Outline::GbaGyroJp,
            Special::GbaSolar => Outline::GbaSolar,
            Special::GbaTilt => Outline::GbaTilt,
        }
    }

    pub fn of_outline(outline: Outline) -> Option<Special> {
        Special::ALL.into_iter().find(|m| m.outline() == outline)
    }

    pub fn of_gba_code(code: &str) -> Option<Special> {
        [code.get(..4), code.get(..3)].into_iter().flatten()
            .find_map(|key| GBA_CODES.iter().find(|(k, _)| *k == key).map(|(_, m)| *m))
    }

    /// Seated scale over the art's own size. The foot of every one is as wide
    /// as its system's usual cart's: Pinball's battery bay is wider than its
    /// foot, so its foot is drawn a little larger than a pak's.
    pub(crate) fn seated_scale(self) -> f32 {
        match self {
            Special::GbRumble => 0.826,
            Special::GbCamera => 240.0 / 312.0,
            _ => 240.0 / 360.0,
        }
    }
}

/// The shape a Game Boy cart came in, from its header: the Camera's and the
/// Rumble mappers', and Pinball by its code when the mapper isn't known.
pub fn gb_outline_from_header(h: &Header) -> Outline {
    match h.mapper {
        Some(0xfc) => Outline::GbCamera,
        Some(0x1c..=0x1e) => Outline::GbRumble,
        _ if h.code.starts_with("VPH") => Outline::GbRumble,
        _ if h.class() == slot_store::gb::Class::ColourOnly => Outline::Rounded,
        _ => Outline::Notched,
    }
}

/// The special shape a cart wears: the one Cart Studio gave it, else for a
/// Game Boy Advance game the one its code came in. (A Game Boy cart's
/// automatic shape is already in its shell, from its header.)
pub fn special_of(cart: &Cart) -> Option<Special> {
    let outline = cart.shell.map_or(Outline::Auto, |s| s.outline);
    match cart.platform {
        Platform::Gba if outline == Outline::Auto => Special::of_gba_code(&cart.code),
        Platform::Gba => Special::of_outline(outline).filter(|m| m.base() == Body::Gba),
        Platform::Gb | Platform::Gbc => Special::of_outline(outline).filter(|m| m.base() != Body::Gba),
        _ => None,
    }
}

/// A one-channel layer at panel density, one byte a texel.
fn dense_grey(png: &'static [u8], m: Special) -> Arc<Vec<u8>> {
    type Cache = Mutex<HashMap<(usize, u32), Arc<Vec<u8>>>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let key = (png.as_ptr() as usize, density::scale().to_bits());
    let mut cache = CACHE.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner());
    cache.entry(key).or_insert_with(|| {
        let (w, h) = m.size();
        let rgba = crate::native_assets::png_at(png, px(w), px(h));
        Arc::new(rgba.iter().step_by(4).copied().collect())
    }).clone()
}

pub(crate) fn dense_mask(m: Special) -> Arc<Vec<u8>> {
    dense_grey(m.art().silhouette, m)
}

pub(crate) fn dense_opacity(m: Special) -> Arc<Vec<u8>> {
    dense_grey(m.art().opacity, m)
}

pub(crate) fn dense_label_mask(m: Special) -> Arc<Vec<u8>> {
    dense_grey(m.art().label_mask, m)
}

pub(crate) fn dense_accent(m: Special) -> Option<Arc<Vec<u8>>> {
    m.art().accent.map(|png| dense_grey(png, m))
}

pub(crate) fn dense_fixed(m: Special) -> Option<Arc<Vec<u8>>> {
    let (w, h) = m.size();
    m.art().fixed.map(|png| crate::bitmaps::dense_png(png, w, h))
}

/// The outline at 1x.
pub(crate) fn mask(m: Special) -> &'static [u8] {
    static CACHE: [OnceLock<Vec<u8>>; Special::ALL.len()] = [const { OnceLock::new() }; Special::ALL.len()];
    CACHE[m as usize].get_or_init(|| {
        let (w, h) = m.size();
        crate::native_assets::png_at(m.art().silhouette, w, h).iter().step_by(4).copied().collect()
    })
}

/// A label on a special cart's well. One near enough to the well's shape is
/// printed over all of it; any other (a square label on Pinball's strip)
/// gives its colours to the ground, and what is `beside` it goes on top: the
/// game's own strip whole, else its logo, else the label itself, small.
pub(crate) fn well_label(src: &[u8], sw: u32, sh: u32, beside: Option<&(Vec<u8>, u32, u32)>, w: u32, h: u32) -> Option<Vec<u8>> {
    if w == 0 || h == 0 {
        return None;
    }
    if near(sw, sh, w, h) {
        return fit_label_squeezed(src, sw, sh, w, h, SQUEEZE);
    }
    let beside = beside.filter(|(rgba, bw, bh)| *bw > 0 && *bh > 0 && rgba.len() >= (bw * bh * 4) as usize);
    if let Some((rgba, bw, bh)) = beside {
        if near(*bw, *bh, w, h) && rgba.chunks_exact(4).filter(|p| p[3] < 128).count() < rgba.len() / 4 / 50 {
            return fit_label_squeezed(rgba, *bw, *bh, w, h, SQUEEZE);
        }
    }
    let mut out = ground(src, sw, sh, w, h)?;
    let logo = beside.and_then(|(rgba, bw, bh)| {
        let (x0, y0, x1, y1) = crate::logo_label::trim(rgba, *bw, *bh)?;
        Some((cut(rgba, *bw, x0, y0, x1, y1), x1 - x0, y1 - y0))
    });
    let (art, aw, ah, room) = match &logo {
        Some((art, aw, ah)) => (art.as_slice(), *aw, *ah, (0.84, 0.80)),
        None => (src, sw, sh, (1.0, 0.94)),
    };
    let k = (w as f32 * room.0 / aw as f32).min(h as f32 * room.1 / ah as f32);
    let (tw, th) = (((aw as f32 * k).round() as u32).clamp(1, w), ((ah as f32 * k).round() as u32).clamp(1, h));
    let small = crate::native_assets::resample(art, aw, ah, tw, th);
    let (x, y) = ((w - tw) / 2, (h - th) / 2);
    let drop = px(2);
    for (dx, dy, shadow) in [(0, drop, true), (0, 0, false)] {
        for row in 0..th {
            for col in 0..tw {
                let (tx, ty) = (x + col + dx, y + row + dy);
                if tx >= w || ty >= h {
                    continue;
                }
                let s = &small[((row * tw + col) * 4) as usize..][..4];
                let (ink, a) = if shadow { ([0; 3], u32::from(s[3]) * 2 / 5) } else { ([s[0], s[1], s[2]], u32::from(s[3])) };
                let d = &mut out[((ty * w + tx) * 4) as usize..][..4];
                for c in 0..3 {
                    d[c] = ((u32::from(ink[c]) * a + u32::from(d[c]) * (255 - a) + 127) / 255) as u8;
                }
            }
        }
    }
    Some(out)
}

/// The label's own colours, out of focus and darker: its middle at the
/// well's shape, down to a few pixels and up again.
fn ground(src: &[u8], sw: u32, sh: u32, w: u32, h: u32) -> Option<Vec<u8>> {
    let small = crate::art::cover_rgba(src, sw, sh, 12, (12 * h / w).max(3))?;
    let mut out = crate::native_assets::resample(&small, 12, (12 * h / w).max(3), w, h);
    for px in out.chunks_exact_mut(4) {
        for c in &mut px[..3] {
            *c = (u32::from(*c) * 3 / 5) as u8;
        }
        px[3] = 255;
    }
    Some(out)
}

fn cut(src: &[u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> Vec<u8> {
    (y0..y1).flat_map(|y| src[((y * w + x0) * 4) as usize..((y * w + x1) * 4) as usize].iter().copied()).collect()
}

fn near(sw: u32, sh: u32, w: u32, h: u32) -> bool {
    let ratio = (sw as f32 / sh.max(1) as f32) / (w as f32 / h as f32);
    (1.0 / NEAR..=NEAR).contains(&ratio)
}

/// A Game Boy Advance label is 1.94 wide for 1, the solar cart's well 2.46.
const NEAR: f32 = 1.35;
/// Its seal still looks round; the little that is left is cut.
const SQUEEZE: f32 = 1.18;

/// Where Android keeps what goes with a cart's label on another mould: the
/// game's strip label or its logo (StripLabels.kt). Named after the label's
/// size too, so a label the player chose since has none.
pub fn beside_label(label: &Path) -> Option<PathBuf> {
    let size = std::fs::metadata(label).ok()?.len();
    let stem = label.file_stem()?.to_str()?;
    let file = label.parent()?.parent()?.join("Strips").join(format!("{stem}-{size}.png"));
    file.is_file().then_some(file)
}
