//! slot. original's label scenes as plain geometry (beta21), the same for
//! the app (drawn by the GPU) and for the previews (drawn on the CPU): a
//! label chosen in Cart Studio peeled off and put on (studio.rs' APPLY
//! stages), a label downloaded for a cart (fetch_art.rs' scene, without the
//! printer), and the title written by hand with a marker (studio.rs' WRITE).
//! Each frame is a list of quads: the cart (bare, or wearing the old or the
//! new label), the label's strips as it curls (sticker_curl), the ink, the
//! marker. Timings and poses are the original's.
use crate::sticker_curl::{strips, Pose};

/// What a quad shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tex {
    /// The cart's face with its old label; with the new one; bare plastic.
    Old,
    New,
    Bare,
    /// A label's back (paper), as a strip turns over.
    Back,
    /// The writing so far: step `n` of the hand's reveal (well texels).
    Ink(usize),
    /// The marker's barrel and its cap.
    Marker,
    Cap,
}

/// A textured quad: its corners (top left, top right, bottom right, bottom
/// left), the part of its texture (left, top, width, height in 0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    pub corners: [[f32; 2]; 4],
    pub tex: Tex,
    pub uv: [f32; 4],
    pub alpha: f32,
}

const WHOLE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

/// Where a scene plays: the cart on screen (its face `face` texels, the
/// label's well in them), turned `tilt` degrees about its centre, the
/// camera's centre for the curl, the screen's size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    pub cart: [f32; 4],
    pub face: (u32, u32),
    pub well: [u32; 4],
    pub tilt: f32,
    pub focus: [f32; 2],
    pub screen: (f32, f32),
}

impl Stage {
    /// The label on screen, before the cart's turn.
    fn label(&self) -> [f32; 4] {
        let [x, y, w, h] = self.cart;
        let (sx, sy) = (w / self.face.0.max(1) as f32, h / self.face.1.max(1) as f32);
        let [wx, wy, ww, wh] = self.well.map(|v| v as f32);
        [x + wx * sx, y + wy * sy, ww * sx, wh * sy]
    }

    fn centre(&self) -> [f32; 2] {
        let [x, y, w, h] = self.cart;
        [x + w / 2.0, y + h / 2.0]
    }

    /// The label's own pose on the cart: its corner where the turned cart
    /// puts it, turned with it.
    fn seated(&self) -> Pose {
        let rect = self.label();
        let seat = turned(rect, self.centre(), self.tilt)[0];
        Pose { x: seat[0] - rect[0], y: seat[1] - rect[1], z: 0.0, turn_deg: self.tilt, scale: 1.0 }
    }

    fn cart_quad(&self, tex: Tex, alpha: f32) -> Quad {
        Quad { corners: turned(self.cart, self.centre(), self.tilt), tex, uv: WHOLE, alpha }
    }

    /// The label `tex` wears as a sticker: `flat` of it still flat (0 to 1),
    /// the rest curled by `curl` degrees, at `pose`.
    fn sticker(&self, tex: Tex, flat: f32, curl: f32, pose: Pose, out: &mut Vec<Quad>) {
        let (fw, fh) = (self.face.0.max(1) as f32, self.face.1.max(1) as f32);
        let [wx, wy, ww, wh] = self.well.map(|v| v as f32);
        for strip in strips(self.label(), flat, curl, &pose, self.focus) {
            let (tex, uv) = if strip.back { (Tex::Back, WHOLE) } else {
                (tex, [(wx + strip.uv[0] * ww) / fw, wy / fh, strip.uv[2] * ww / fw, wh / fh])
            };
            out.push(Quad { corners: strip.corners, tex, uv, alpha: 1.0 });
        }
    }
}

/// `rect`'s corners turned `deg` degrees about `centre`.
pub fn turned(rect: [f32; 4], centre: [f32; 2], deg: f32) -> [[f32; 2]; 4] {
    let [x, y, w, h] = rect;
    let (sin, cos) = deg.to_radians().sin_cos();
    [[x, y], [x + w, y], [x + w, y + h], [x, y + h]].map(|[px, py]| {
        let (dx, dy) = (px - centre[0], py - centre[1]);
        [centre[0] + dx * cos - dy * sin, centre[1] + dx * sin + dy * cos]
    })
}

fn ease(t: f32) -> f32 { 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3) }

/// The stages of a label put on in Cart Studio (studio.rs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Apply { Peel, Toss, Lift, ToCart, Roll }

const APPLY_STAGES: [(Apply, f64); 5] = [
    (Apply::Peel, 240.0), (Apply::Toss, 200.0), (Apply::Lift, 130.0), (Apply::ToCart, 220.0), (Apply::Roll, 220.0),
];
pub const APPLY_MS: f64 = 240.0 + 200.0 + 130.0 + 220.0 + 220.0;

pub fn apply_stage(ms: f64) -> (Apply, f32) {
    let mut t = ms.max(0.0);
    for (stage, len) in APPLY_STAGES {
        if t < len { return (stage, (t / len) as f32); }
        t -= len;
    }
    (Apply::Roll, 1.0)
}

/// The old label tossed off to the left in an arc (both scenes' Toss).
fn tossed(seated: Pose, p: f32, far: f32, rise: f32, arc_h: f32, z: f32, turn: f32) -> Pose {
    let (q, arc) = (p * p, (p * std::f32::consts::PI).sin());
    Pose { x: seated.x - far * q, y: seated.y - rise * q - arc_h * arc, z: z * arc,
        turn_deg: seated.turn_deg - turn * q, scale: 1.0 }
}

/// A label chosen in Cart Studio, `ms` in: the old one curls off and is
/// tossed away, the new one is lifted from `spot` (its top left where it
/// waits, `spot_w` wide), brought over and rolled down flat. `inked`: the
/// old one is the cart's own writing, nothing to peel.
pub fn apply(stage: &Stage, spot: [f32; 2], spot_w: f32, inked: bool, ms: f64) -> Vec<Quad> {
    let mut out = vec![stage.cart_quad(if inked { Tex::Old } else { Tex::Bare }, 1.0)];
    let seated = stage.seated();
    let rect = stage.label();
    let seat = turned(rect, stage.centre(), stage.tilt)[0];
    let pose_at = |p: f32| {
        let arc = (p * std::f32::consts::PI).sin();
        Pose {
            x: seated.x + (spot[0] - seat[0]) * p,
            y: seated.y + (spot[1] - seat[1]) * p - 30.0 * arc,
            z: 90.0 * arc,
            turn_deg: stage.tilt * (1.0 - p),
            scale: 1.0 + (spot_w / rect[2].max(1.0) - 1.0) * p,
        }
    };
    let (step, p) = apply_stage(ms);
    match step {
        Apply::Peel | Apply::Toss if inked => {}
        Apply::Peel => { let q = p * p; stage.sticker(Tex::Old, 1.0 - q, 150.0 + 270.0 * q, seated, &mut out); }
        Apply::Toss => stage.sticker(Tex::Old, 0.0, 420.0, tossed(seated, p, 520.0, 60.0, 50.0, 90.0, 24.0), &mut out),
        Apply::Lift => stage.sticker(Tex::New, 1.0 - p, 150.0, pose_at(1.0), &mut out),
        Apply::ToCart => stage.sticker(Tex::New, 0.0, 150.0, pose_at(1.0 - p), &mut out),
        Apply::Roll => stage.sticker(Tex::New, p, 150.0, seated, &mut out),
    }
    if ms >= APPLY_MS { out = vec![stage.cart_quad(Tex::New, 1.0)]; }
    out
}

/// The stages of a downloaded label (fetch_art.rs), the printer left out:
/// the cart waits, the old label curls off and is tossed, the new one
/// flies in from the right, rolls down, and the cart rests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fetch { Hold, Peel, Toss, Fly, Roll, Rest }

const FETCH_STAGES: [(Fetch, f64); 6] = [
    (Fetch::Hold, 80.0), (Fetch::Peel, 420.0), (Fetch::Toss, 260.0), (Fetch::Fly, 420.0), (Fetch::Roll, 380.0), (Fetch::Rest, 450.0),
];
pub const FETCH_MS: f64 = 80.0 + 420.0 + 260.0 + 420.0 + 380.0 + 450.0;

pub fn fetch_stage(ms: f64) -> (Fetch, f32) {
    let mut t = ms.max(0.0);
    for (stage, len) in FETCH_STAGES {
        if t < len { return (stage, (t / len) as f32); }
        t -= len;
    }
    (Fetch::Rest, 1.0)
}

/// A label downloaded for the cart, `ms` in (fetch_art.rs' poses).
pub fn fetch(stage: &Stage, inked: bool, ms: f64) -> Vec<Quad> {
    let mut out = Vec::new();
    let rest = stage.seated();
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let base = if inked { Tex::Old } else { Tex::Bare };
    match fetch_stage(ms) {
        (Fetch::Hold, _) => out.push(stage.cart_quad(Tex::Old, 1.0)),
        (Fetch::Peel | Fetch::Toss, _) if inked => out.push(stage.cart_quad(Tex::Old, 1.0)),
        (Fetch::Peel, p) => {
            out.push(stage.cart_quad(Tex::Bare, 1.0));
            let q = p * p;
            stage.sticker(Tex::Old, 1.0 - q, lerp(150.0, 420.0, q), rest, &mut out);
        }
        (Fetch::Toss, p) => {
            out.push(stage.cart_quad(Tex::Bare, 1.0));
            stage.sticker(Tex::Old, 0.0, 420.0, tossed(rest, p, 600.0, 70.0, 60.0, 140.0, 28.0), &mut out);
        }
        (Fetch::Fly, p) => {
            out.push(stage.cart_quad(base, 1.0));
            let e = ease(p);
            let pose = Pose { x: rest.x + lerp(680.0, 0.0, e), y: rest.y + lerp(-120.0, 0.0, e), z: lerp(160.0, 0.0, e),
                turn_deg: rest.turn_deg + lerp(12.0, 0.0, e), scale: 1.0 };
            stage.sticker(Tex::New, 0.0, 150.0, pose, &mut out);
        }
        (Fetch::Roll, p) => {
            out.push(stage.cart_quad(base, 1.0));
            stage.sticker(Tex::New, p, 150.0, rest, &mut out);
        }
        (Fetch::Rest, _) => out.push(stage.cart_quad(Tex::New, 1.0)),
    }
    out
}

/// The writing's timings (studio.rs): the old label peels off, then the
/// marker writes the title, coming in for the first tenth and going away
/// for the last.
pub const PEEL_MS: f64 = 440.0;
pub const WRITE_MS: f64 = 2600.0;
pub const MARKER_SLIDE_MS: f32 = 420.0;
pub const UNCAP_MS: f32 = 320.0;
const WRITE_LEAD: f32 = 0.10;
const WRITE_SPAN: f32 = 0.80;
pub const HAND_FRAMES: u32 = 64;

/// The marker, `len` tall (its width the sprite's), lying at `at` turned
/// `deg` degrees, its cap beside it at `cap`, `cap_deg`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    pub len: f32,
    pub at: [f32; 2],
    pub deg: f32,
    pub cap: [f32; 2],
    pub cap_deg: f32,
}

impl Marker {
    /// Where the marker waits beside the cart, on the screen's right.
    pub fn beside(stage: &Stage) -> Marker {
        let [x, y, w, h] = stage.cart;
        let len = h * 0.92;
        let right = (x + w + len * 0.22).min(stage.screen.0 - len * 0.12);
        Marker { len, at: [right, y + h * 0.55], deg: 18.0, cap: [right + len * 0.14, y + h * 0.2], cap_deg: 32.0 }
    }

    fn sprite(&self, centre: [f32; 2], deg: f32, k: f32, tex: Tex) -> Quad {
        let h = self.len * k;
        let w = h * crate::hand::MARKER_W as f32 / crate::hand::MARKER_H as f32;
        Quad { corners: turned([centre[0] - w / 2.0, centre[1] - h / 2.0, w, h], centre, deg), tex, uv: WHOLE, alpha: 1.0 }
    }
}

/// The title written by hand, `ms` in: the old label (if any) curls off
/// while the marker slides in and is uncapped; the writing then grows
/// stroke by stroke under the nib (`pens`: each reveal step's nib, well
/// texels) and the marker goes back. `old`: there is a label to peel.
pub fn write(stage: &Stage, marker: &Marker, pens: &[[f32; 2]], old: bool, ms: f64) -> Vec<Quad> {
    let mut out = vec![stage.cart_quad(Tex::Bare, 1.0)];
    let t = ms as f32;
    // The marker comes out while the label peels (capped, then uncapped).
    let part = |from: f32, len: f32| ease((t - from) / len);
    let (slide, uncap) = (part(0.0, MARKER_SLIDE_MS), part(MARKER_SLIDE_MS, UNCAP_MS));
    if ms < PEEL_MS && old {
        let seated = stage.seated();
        match apply_stage(ms) {
            (Apply::Peel, p) => { let q = p * p; stage.sticker(Tex::Old, 1.0 - q, 150.0 + 270.0 * q, seated, &mut out); }
            (Apply::Toss, p) => stage.sticker(Tex::Old, 0.0, 420.0, tossed(seated, p, 520.0, 60.0, 50.0, 90.0, 24.0), &mut out),
            _ => {}
        }
    }
    let lead = MARKER_SLIDE_MS + UNCAP_MS;
    let p = ((t - lead.max(PEEL_MS as f32)) / WRITE_MS as f32).clamp(0.0, 1.0);
    // Written: the cap goes back on and the marker slides away.
    let after = t - lead.max(PEEL_MS as f32) - WRITE_MS as f32;
    let (slide, uncap) = if after > 0.0 {
        (1.0 - ease((after - UNCAP_MS) / MARKER_SLIDE_MS), 1.0 - ease(after / UNCAP_MS))
    } else { (slide, uncap) };
    if p <= 0.0 || after > 0.0 {
        if after > 0.0 && !pens.is_empty() {
            out.push(Quad { corners: turned(stage.label(), stage.centre(), stage.tilt), tex: Tex::Ink(pens.len() - 1), uv: WHOLE, alpha: 1.0 });
        }
        // Sliding in from below the screen, then the cap pulled off (or
        // put back on, and away).
        let drop = (1.0 - slide) * (stage.screen.1 - marker.at[1] + marker.len);
        let body = [marker.at[0], marker.at[1] + drop];
        let r = marker.deg.to_radians();
        let pull = (uncap * std::f32::consts::PI).sin() * marker.len * 0.12;
        let off = [body[0] - r.sin() * pull + (marker.cap[0] - body[0]) * uncap,
            body[1] + r.cos() * pull + (marker.cap[1] - body[1]) * uncap];
        let deg = marker.deg + (marker.cap_deg - marker.deg) * uncap;
        out.push(marker.sprite(body, marker.deg, 1.0, Tex::Marker));
        out.push(marker.sprite(off, deg, 1.0, Tex::Cap));
        return out;
    }
    let frames = pens.len();
    let ink_p = ((p - WRITE_LEAD) / WRITE_SPAN).clamp(0.0, 1.0);
    let label = stage.label();
    let (ww, wh) = (stage.well[2].max(1) as f32, stage.well[3].max(1) as f32);
    if frames > 0 && ink_p > 0.0 {
        let f = ((ink_p * frames as f32).ceil() as usize).clamp(1, frames) - 1;
        out.push(Quad { corners: turned(label, stage.centre(), stage.tilt), tex: Tex::Ink(f), uv: WHOLE, alpha: 1.0 });
    }
    // The nib over the writing; coming from and going back to its rest.
    let pen = if frames == 0 { [ww / 2.0, wh / 2.0] } else {
        let at = ink_p * (frames - 1) as f32;
        let (lo, fr) = (at.floor() as usize, at - at.floor());
        let hi = (lo + 1).min(frames - 1);
        [pens[lo][0] + (pens[hi][0] - pens[lo][0]) * fr, pens[lo][1] + (pens[hi][1] - pens[lo][1]) * fr]
    };
    let flat = [label[0] + pen[0] * label[2] / ww, label[1] + pen[1] * label[3] / wh];
    let tip = turned([flat[0], flat[1], 0.0, 0.0], stage.centre(), stage.tilt)[0];
    let away = if p < WRITE_LEAD { 1.0 - p / WRITE_LEAD }
        else if p > WRITE_LEAD + WRITE_SPAN { (p - WRITE_LEAD - WRITE_SPAN) / (1.0 - WRITE_LEAD - WRITE_SPAN) }
        else { 0.0 };
    let e = away * away * (3.0 - 2.0 * away);
    let r = marker.deg.to_radians();
    let half = marker.len / 2.0;
    let end = [marker.at[0] - r.sin() * half, marker.at[1] + r.cos() * half];
    let nib = [tip[0] + (end[0] - tip[0]) * e, tip[1] + (end[1] - tip[1]) * e];
    let deg = 24.0 + (marker.deg - 24.0) * e;
    let r = deg.to_radians();
    let centre = [nib[0] + r.sin() * half, nib[1] - r.cos() * half];
    out.push(marker.sprite(marker.cap, marker.cap_deg, 1.0, Tex::Cap));
    out.push(marker.sprite(centre, deg, 1.0, Tex::Marker));
    out
}

/// How long the writing lasts, the marker back to its rest.
pub fn write_ms() -> f64 { 2.0 * (MARKER_SLIDE_MS + UNCAP_MS) as f64 + WRITE_MS }

#[cfg(test)]
mod tests {
    use super::*;

    fn stage() -> Stage {
        Stage { cart: [300.0, 140.0, 120.0, 136.0], face: (240, 272), well: [24, 30, 192, 150], tilt: 0.0,
            focus: [360.0, 240.0], screen: (720.0, 480.0) }
    }

    #[test]
    fn a_label_put_on_ends_on_the_new_face_alone() {
        let s = stage();
        assert_eq!(apply(&s, [40.0, 60.0], 80.0, false, APPLY_MS), vec![s.cart_quad(Tex::New, 1.0)]);
        let peeling = apply(&s, [40.0, 60.0], 80.0, false, 120.0);
        assert_eq!(peeling[0].tex, Tex::Bare, "the bare cart under the label peeling off");
        assert!(peeling.iter().skip(1).all(|q| matches!(q.tex, Tex::Old | Tex::Back)));
        assert_eq!(apply_stage(240.0 + 200.0 + 1.0).0, Apply::Lift);
    }

    #[test]
    fn a_downloaded_label_lasts_as_the_original_without_the_printer() {
        assert!((FETCH_MS - (2300.0 - 160.0 - 130.0)).abs() < 1e-6);
        let s = stage();
        assert_eq!(fetch(&s, false, 0.0), vec![s.cart_quad(Tex::Old, 1.0)]);
        assert_eq!(fetch(&s, false, FETCH_MS + 10.0), vec![s.cart_quad(Tex::New, 1.0)]);
    }

    #[test]
    fn the_marker_writes_then_goes_back() {
        let s = stage();
        let m = Marker::beside(&s);
        let pens: Vec<[f32; 2]> = (0..8).map(|i| [20.0 * i as f32, 70.0]).collect();
        let mid = write(&s, &m, &pens, true, 740.0 + WRITE_MS * 0.5);
        assert!(mid.iter().any(|q| matches!(q.tex, Tex::Ink(_))));
        let start = write(&s, &m, &pens, true, 0.0);
        assert!(start.iter().any(|q| q.tex == Tex::Old), "the old label still on as the marker comes");
        let gone = write(&s, &m, &pens, true, write_ms());
        let below = gone.iter().filter(|q| q.tex == Tex::Marker).all(|q| q.corners.iter().all(|c| c[1] >= s.screen.1 - 1.0));
        assert!(below, "the marker is gone below the screen at the end");
    }
}
