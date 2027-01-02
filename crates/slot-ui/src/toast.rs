use slot_gfx::out_w;
use slot_store::GbPalette;

use crate::hud::{HUD_MS, PLATE_H};
use crate::task_pill::{feedback_pill_face, FeedbackGlyph, FeedbackTone};
use crate::density::Canvas;
use crate::CartFace;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Toast {
    StateSaved,
    StateLoaded,
    NeedsGpsp,
    NoLink,
    LinkEnded,
    PeerEnded,
    /// The end of a link, once the cable is out. On a home console Join was
    /// playing Host's game, so the picture jumps back to their own.
    LinkLost,
    OwnGameBack,
    HostLeftOwnGameBack,
    LinkLostOwnGameBack,
    BiosMismatch,
    ColourOn,
    ColourOff,
    ShaderOff,
    ShaderLcd3x,
    ShaderGrid,
    ShaderDot,
    ShaderSimpletex,
    ShaderLcdGridV2,
    ShaderLcdGridV2Gba,
    ShaderZfastLcd,
    ShaderLcd1x,
    ShaderSimpletexGba,
    ShaderAgb001,
    ShaderAgs001,
    ShaderSharpBilinear,
    ShaderZfastCrt,
    ShaderCrtGdv,
    ShaderCrtGeomDeluxe,
    ShaderCrtPi,
    ShaderFakelottes,
    ShaderCrtAperture,
    ShaderDotMatrix,
    ShaderCrtEasymode,
    ShaderCrtHyllian,
    ShaderSabr,
    ShaderSuperEagle,
    ShaderXbrLv2,
    ShaderDotMatrixColor,
    ShaderCrtRoyale,
    /// One of the player's own shaders: its face is drawn with its name
    /// (shader_toast_face) into this toast's cell.
    ShaderCustom,
    ScreenInteger,
    ScreenRatio,
    ScreenStretch,
    /// PokeDaisy's views from SELECT + Up / Down: ZOOM's step (1..=5).
    ScreenZoom(u8),
    ScreenExpand,
    ScreenOriginal,
    Palette(GbPalette),
    /// Boktai's sun from L3 / R3, 0..=10.
    Sun(u8),
    SunSensor,
    SunAuto,
    /// A tilt or gyro game's sensitivity, 1..=10.
    Motion(u8),
    /// The WonderSwan's (0-3) and the Pokemon mini's (4-10) palettes from
    /// SELECT + L2 / R2, as the Game Boy's.
    OwnPalette(u8),
    RunAheadOff,
    RunAhead1,
    RunAhead2,
    /// slot.'s volume from Volume - / Volume + (#157), in 5 % steps: 0..=20.
    Volume(u8),
}

const VOLUME_TEXT: [&str; 21] = [
    "Volume: Muted", "Volume: 5%", "Volume: 10%", "Volume: 15%", "Volume: 20%",
    "Volume: 25%", "Volume: 30%", "Volume: 35%", "Volume: 40%", "Volume: 45%",
    "Volume: 50%", "Volume: 55%", "Volume: 60%", "Volume: 65%", "Volume: 70%",
    "Volume: 75%", "Volume: 80%", "Volume: 85%", "Volume: 90%", "Volume: 95%",
    "Volume: 100%",
];

const SUN_TEXT: [&str; 11] = [
    "Sun: 0", "Sun: 1", "Sun: 2", "Sun: 3", "Sun: 4", "Sun: 5",
    "Sun: 6", "Sun: 7", "Sun: 8", "Sun: 9", "Sun: 10",
];

const OWN_PALETTE_TEXT: [&str; 11] = [
    "Palette: Default", "Palette: WonderSwan", "Palette: WonderSwan Color", "Palette: SwanCrystal",
    "Palette: Default", "Palette: Old", "Palette: Monochrome", "Palette: Green",
    "Palette: Red", "Palette: Blue", "Palette: Sepia",
];

const ZOOM_TEXT: [&str; 5] = [
    "Screen: Zoom 1", "Screen: Zoom 2", "Screen: Zoom 3", "Screen: Zoom 4", "Screen: Zoom 5",
];

const MOTION_TEXT: [&str; 10] = [
    "Sensitivity: 1", "Sensitivity: 2", "Sensitivity: 3", "Sensitivity: 4",
    "Sensitivity: 5", "Sensitivity: 6", "Sensitivity: 7", "Sensitivity: 8",
    "Sensitivity: 9", "Sensitivity: 10",
];

impl Toast {
    const FIXED: [Toast; 51] = [
        Toast::StateSaved,
        Toast::StateLoaded,
        Toast::NeedsGpsp,
        Toast::NoLink,
        Toast::LinkEnded,
        Toast::PeerEnded,
        Toast::BiosMismatch,
        Toast::ColourOn,
        Toast::ColourOff,
        Toast::ShaderOff,
        Toast::ShaderLcd3x,
        Toast::ShaderGrid,
        Toast::ShaderDot,
        Toast::ShaderSimpletex,
        Toast::ShaderLcdGridV2,
        Toast::ShaderLcdGridV2Gba,
        Toast::ShaderZfastLcd,
        Toast::ShaderLcd1x,
        Toast::ShaderSimpletexGba,
        Toast::ShaderAgb001,
        Toast::ShaderAgs001,
        Toast::ShaderSharpBilinear,
        Toast::ShaderZfastCrt,
        Toast::ShaderCrtGdv,
        Toast::ShaderCrtGeomDeluxe,
        Toast::ShaderCrtPi,
        Toast::ShaderFakelottes,
        Toast::ShaderCrtAperture,
        Toast::ShaderDotMatrix,
        Toast::ShaderCrtEasymode,
        Toast::ShaderCrtHyllian,
        Toast::ShaderSabr,
        Toast::ShaderSuperEagle,
        Toast::ShaderXbrLv2,
        Toast::ShaderDotMatrixColor,
        Toast::ShaderCrtRoyale,
        Toast::ShaderCustom,
        Toast::ScreenInteger,
        Toast::ScreenRatio,
        Toast::ScreenStretch,
        Toast::ScreenExpand,
        Toast::ScreenOriginal,
        Toast::SunSensor,
        Toast::SunAuto,
        Toast::RunAheadOff,
        Toast::RunAhead1,
        Toast::RunAhead2,
        Toast::LinkLost,
        Toast::OwnGameBack,
        Toast::HostLeftOwnGameBack,
        Toast::LinkLostOwnGameBack,
    ];

    pub fn all() -> Vec<Toast> {
        Self::FIXED
            .into_iter()
            .chain(GbPalette::all().map(Toast::Palette))
            .chain((0..SUN_TEXT.len() as u8).map(Toast::Sun))
            .chain((1..=MOTION_TEXT.len() as u8).map(Toast::Motion))
            .chain((0..OWN_PALETTE_TEXT.len() as u8).map(Toast::OwnPalette))
            .chain((1..=ZOOM_TEXT.len() as u8).map(Toast::ScreenZoom))
            .chain((0..VOLUME_TEXT.len() as u8).map(Toast::Volume))
            .collect()
    }

    pub fn index(self) -> usize {
        match self {
            Toast::Palette(p) => Self::FIXED.len() + p.index(),
            Toast::Sun(level) => Self::FIXED.len() + GbPalette::COUNT
                + usize::from(level.min(10)),
            Toast::Motion(level) => Self::FIXED.len() + GbPalette::COUNT + SUN_TEXT.len()
                + usize::from(level.clamp(1, 10) - 1),
            Toast::OwnPalette(at) => Self::FIXED.len() + GbPalette::COUNT + SUN_TEXT.len()
                + MOTION_TEXT.len() + usize::from(at).min(OWN_PALETTE_TEXT.len() - 1),
            Toast::ScreenZoom(step) => Self::FIXED.len() + GbPalette::COUNT + SUN_TEXT.len()
                + MOTION_TEXT.len() + OWN_PALETTE_TEXT.len() + usize::from(step.clamp(1, 5) - 1),
            Toast::Volume(step) => Self::FIXED.len() + GbPalette::COUNT + SUN_TEXT.len()
                + MOTION_TEXT.len() + OWN_PALETTE_TEXT.len() + ZOOM_TEXT.len()
                + usize::from(step.min(20)),
            fixed => Self::FIXED.iter().position(|t| *t == fixed).unwrap_or(0),
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Toast::StateSaved => "State Saved",
            Toast::StateLoaded => "State Loaded",
            Toast::NeedsGpsp => "Use gpSP to link",
            Toast::NoLink => "Can't link this game",
            Toast::LinkEnded => "Link ended",
            Toast::PeerEnded => "The other player left",
            Toast::LinkLost => "Connection lost",
            Toast::OwnGameBack => "Back to your own game",
            Toast::HostLeftOwnGameBack => "Host left. Back to your own game",
            Toast::LinkLostOwnGameBack => "Connection lost. Back to your game",
            Toast::BiosMismatch => "BIOS doesn't match",
            Toast::ColourOn => "Color Correction On",
            Toast::ColourOff => "Color Correction Off",
            Toast::ShaderOff => "Shader: Off",
            Toast::ShaderLcd3x => "Shader: LCD3x",
            Toast::ShaderGrid => "Shader: Grid",
            Toast::ShaderDot => "Shader: Dot",
            Toast::ShaderSimpletex => "Shader: Simpletex",
            Toast::ShaderLcdGridV2 => "Shader: LCD Grid V2",
            Toast::ShaderLcdGridV2Gba => "Shader: Grid V2 + GBA",
            Toast::ShaderZfastLcd => "Shader: zfast LCD",
            Toast::ShaderLcd1x => "Shader: LCD1x",
            Toast::ShaderSimpletexGba => "Shader: Simpletex",
            Toast::ShaderAgb001 => "Shader: AGB-001",
            Toast::ShaderAgs001 => "Shader: AGS-001",
            Toast::ShaderSharpBilinear => "Shader: Sharp Bilinear",
            Toast::ShaderZfastCrt => "Shader: zfast-crt",
            Toast::ShaderCrtGdv => "Shader: GDV Trinitron",
            Toast::ShaderCrtGeomDeluxe => "Shader: CRT Geom Deluxe",
            Toast::ShaderCrtPi => "Shader: crt-pi",
            Toast::ShaderFakelottes => "Shader: fakelottes",
            Toast::ShaderCrtAperture => "Shader: crt-aperture",
            Toast::ShaderDotMatrix => "Shader: Dot Matrix",
            Toast::ShaderCrtEasymode => "Shader: crt-easymode",
            Toast::ShaderCrtHyllian => "Shader: crt-hyllian",
            Toast::ShaderSabr => "Shader: SABR",
            Toast::ShaderSuperEagle => "Shader: Super Eagle",
            Toast::ShaderXbrLv2 => "Shader: xBR-lv2",
            Toast::ShaderDotMatrixColor => "Shader: Dot Matrix Color",
            Toast::ShaderCrtRoyale => "Shader: crt-royale",
            Toast::ShaderCustom => "Shader: Custom",
            Toast::ScreenInteger => "Screen: Integer",
            Toast::ScreenRatio => "Screen: Original Ratio",
            Toast::ScreenStretch => "Screen: Stretch",
            Toast::ScreenZoom(step) => ZOOM_TEXT[usize::from(step.clamp(1, 5) - 1)],
            Toast::ScreenExpand => "Screen: Expand",
            Toast::ScreenOriginal => "Screen: Original",
            Toast::Palette(p) => p.label(),
            Toast::Sun(level) => SUN_TEXT[usize::from(level.min(10))],
            Toast::SunSensor => "Sun: Sensor",
            Toast::SunAuto => "Sun: Auto",
            Toast::Motion(level) => MOTION_TEXT[usize::from(level.clamp(1, 10) - 1)],
            Toast::OwnPalette(at) => OWN_PALETTE_TEXT[usize::from(at).min(OWN_PALETTE_TEXT.len() - 1)],
            Toast::RunAheadOff => "Run-Ahead: Off",
            Toast::RunAhead1 => "Run-Ahead: 1 Frame",
            Toast::RunAhead2 => "Run-Ahead: 2 Frames",
            Toast::Volume(step) => VOLUME_TEXT[usize::from(step.min(20))],
        }
    }

    /// How long it stays: two sentences take longer to read than a setting.
    pub fn hold_ms(self) -> u64 {
        match self {
            Toast::HostLeftOwnGameBack | Toast::LinkLostOwnGameBack => 3000,
            _ => HUD_MS,
        }
    }
}

// Common atlas cell: the visible pill itself has a content-sized width.
// Keeping a common cell avoids layout work and texture allocations in game.
// 320 (was 400): the longest toast still fits at full size, and in a small
// game picture the cell, so its text, shrinks less (beta14).
const TOAST_W: u32 = 320;
const TOAST_H: u32 = crate::FEEDBACK_PILL_H;

pub fn toast_rect() -> (f32, f32, f32, f32) {
    let (w, h) = toast_box();
    let (w, h) = (w as f32, h as f32);
    ((out_w() as f32 - w) / 2.0, (PLATE_H - h) / 2.0, w, h)
}

/// Put the atlas inside the visible game image, including a cropped or
/// letterboxed image. The transparent cell may be wider than its pill.
/// Never move or resize the emulator's picture to accommodate feedback.
pub fn toast_rect_in(game: Option<[f32; 4]>) -> (f32, f32, f32, f32) {
    let Some([x, y, w, h]) = game else { return toast_rect() };
    let left = x.max(0.0);
    let top = y.max(0.0);
    let right = (x + w).min(out_w() as f32);
    let bottom = (y + h).min(slot_gfx::OUT_H as f32);
    let width = right - left;
    let height = bottom - top;
    if width <= 0.0 || height <= 0.0 { return toast_rect(); }
    let margin = 12.0f32.min(width * 0.04).min(height * 0.04);
    let scale = ((width - 2.0 * margin) / TOAST_W as f32)
        .min((height - 2.0 * margin) / TOAST_H as f32).min(1.0);
    let w = TOAST_W as f32 * scale;
    let h = TOAST_H as f32 * scale;
    (left + (width-w)/2.0, top + margin, w, h)
}

pub fn toast_box() -> (u32, u32) { (TOAST_W, TOAST_H) }

fn glyph(toast: Toast) -> FeedbackGlyph {
    let name = toast.text();
    match toast {
        Toast::StateSaved => FeedbackGlyph::Save,
        Toast::StateLoaded => FeedbackGlyph::Load,
        Toast::NeedsGpsp | Toast::NoLink | Toast::BiosMismatch => FeedbackGlyph::Warning,
        Toast::LinkEnded | Toast::PeerEnded | Toast::LinkLost | Toast::OwnGameBack
        | Toast::HostLeftOwnGameBack | Toast::LinkLostOwnGameBack => FeedbackGlyph::Link,
        Toast::Palette(_) | Toast::OwnPalette(_) | Toast::ColourOn | Toast::ColourOff => FeedbackGlyph::Palette,
        Toast::Sun(_) | Toast::SunSensor | Toast::SunAuto => FeedbackGlyph::Sun,
        Toast::Motion(_) | Toast::RunAheadOff | Toast::RunAhead1 | Toast::RunAhead2 => FeedbackGlyph::Speed,
        Toast::Volume(0) => FeedbackGlyph::Muted,
        Toast::Volume(_) => FeedbackGlyph::Volume,
        _ if name.starts_with("Shader:") => FeedbackGlyph::Grid,
        _ if name.starts_with("Screen:") => FeedbackGlyph::Screen,
        _ => FeedbackGlyph::Info,
    }
}

pub fn toast_face(toast: Toast) -> CartFace {
    let words = if matches!(toast, Toast::Palette(_)) {
        format!("Palette: {}", toast.text())
    } else { toast.text().to_owned() };
    face_of(&words, glyph(toast))
}

/// The pill of one of the player's own shaders, as ours: "Shader: name".
pub fn shader_toast_face(name: &str) -> CartFace {
    face_of(&format!("Shader: {name}"), FeedbackGlyph::Grid)
}

fn face_of(words: &str, glyph: FeedbackGlyph) -> CartFace {
    let pill = feedback_pill_face(words, TOAST_W, TOAST_H, FeedbackTone::Game, glyph);
    let mut face = Canvas::new(TOAST_W, TOAST_H);
    face.blit_face(&pill, (TOAST_W - pill.w) / 2, 0);
    face.into_cart()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toast_stays_inside_letterboxed_or_cropped_game() {
        for [x,y,w,h] in [[100.0,40.0,240.0,300.0],[-100.0,-50.0,800.0,600.0],[40.0,80.0,300.0,200.0]] {
            let (tx,ty,tw,th) = toast_rect_in(Some([x,y,w,h]));
            assert!(tx >= x.max(0.0) && ty >= y.max(0.0));
            assert!(tx+tw <= (x+w).min(out_w() as f32)+0.01);
            assert!(ty+th <= (y+h).min(slot_gfx::OUT_H as f32)+0.01);
            assert!(tw > 0.0 && th > 0.0);
        }
    }

    #[test]
    fn every_toast_keeps_its_atlas_cell_but_only_its_pill_is_visible() {
        for (i, t) in Toast::all().into_iter().enumerate() {
            assert_eq!(i, t.index());
            let f = toast_face(t);
            assert_eq!((f.w, f.h), toast_box());
            assert!(f.rgba.chunks_exact(4).any(|p| p[3] > 200 && p[0] > 180));
            assert_eq!(f.rgba[3], 0);
        }
        let visible = |t| toast_face(t).rgba.chunks_exact(4).filter(|p| p[3] != 0).count();
        assert!(visible(Toast::ShaderCrtGeomDeluxe) > visible(Toast::StateSaved));
    }

    #[test]
    fn no_toast_loses_a_word_to_its_pill() {
        let font = crate::text::label_font().unwrap();
        for toast in Toast::all() {
            let layout = crate::text::fit(font, toast.text(), (TOAST_W - 32) as f32, 1,
                crate::FEEDBACK_TEXT_PX, 11.0);
            assert_eq!(layout.lines, [toast.text().to_uppercase()], "{toast:?}");
        }
    }

    #[test]
    fn a_players_shader_has_the_same_pill_as_ours() {
        let theirs = shader_toast_face("crt/crt-pi");
        assert_eq!((theirs.w, theirs.h), toast_box());
        let ours = toast_face(Toast::ShaderCrtPi);
        let visible = |f: &CartFace| f.rgba.chunks_exact(4).filter(|p| p[3] != 0).count();
        // Same glyph and ground; the name is a few letters longer.
        assert!(visible(&theirs) >= visible(&ours));
        let long = shader_toast_face("handheld/a-very-long-preset-name-that-goes-on-and-on");
        assert_eq!((long.w, long.h), toast_box());
    }
}
