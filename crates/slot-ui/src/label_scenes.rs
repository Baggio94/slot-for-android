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
    (Apply::Peel, 240.0), (Apply::Toss, 200.0), (Apply::Lift, LIFT_MS), (Apply::ToCart, 220.0), (Apply::Roll, 220.0),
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

/// Where the new label of Cart Studio comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Origin {
    /// Lifted from a spot on the page (its top left where it waits, `w`
    /// wide): the Label row's value, as if peeled off it.
    Spot { at: [f32; 2], w: f32 },
    /// Dropped from above the screen, over the cart: nothing to lift.
    Above,
}

/// How long a label put on from `from` takes.
pub fn apply_ms(from: Origin) -> f64 {
    match from { Origin::Spot { .. } => APPLY_MS, Origin::Above => APPLY_MS - LIFT_MS }
}

const LIFT_MS: f64 = 130.0;
/// The old label's peel and toss, before the new one comes.
const PEEL_TOSS_MS: f64 = 240.0 + 200.0;

/// A label chosen in Cart Studio, `ms` in: the old one curls off and is
/// tossed away, the new one is lifted from its spot (or dropped from above),
/// brought over and rolled down flat. `inked`: the old one is the cart's
/// own writing, nothing to peel.
pub fn apply(stage: &Stage, from: Origin, inked: bool, ms: f64) -> Vec<Quad> {
    let mut out = vec![stage.cart_quad(if inked { Tex::Old } else { Tex::Bare }, 1.0)];
    let seated = stage.seated();
    let rect = stage.label();
    let seat = turned(rect, stage.centre(), stage.tilt)[0];
    let (spot, spot_w, ms) = match from {
        Origin::Spot { at, w } => (at, w, ms),
        // Above the screen over its seat, full size; the lift skipped.
        Origin::Above => ([seat[0], -rect[3] * 1.4], rect[2], if ms >= PEEL_TOSS_MS { ms + LIFT_MS } else { ms }),
    };
    let above = matches!(from, Origin::Above);
    let pose_at = |p: f32| {
        let arc = (p * std::f32::consts::PI).sin();
        Pose {
            x: seated.x + (spot[0] - seat[0]) * p,
            y: seated.y + (spot[1] - seat[1]) * p - if above { 0.0 } else { 30.0 * arc },
            z: 90.0 * arc,
            // Dropped, it sways a little as it falls.
            turn_deg: stage.tilt * (1.0 - p) + if above { 9.0 * arc } else { 0.0 },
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

/// The marker at rest, `len` tall (its width the sprite's), at `at` turned
/// `deg` degrees, its cap off beside it at `cap`, `cap_deg`; `full`: how
/// tall it grows as it is lifted to write (slot. original's marker_len).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    pub len: f32,
    pub full: f32,
    pub at: [f32; 2],
    pub deg: f32,
    pub cap: [f32; 2],
    pub cap_deg: f32,
}

/// slot. original's marker_rest: the gap between the marker's end and its
/// cap laid past it, the cap's tilt, the room kept around it.
const MARKER_CAP_GAP: f32 = 8.0;
const MARKER_CAP_TILT: f32 = 6.0;
const MARKER_PAD: f32 = 6.0;
/// At rest, at most this many times the cart's height; lifted to write, a
/// little taller, as nearer the eye (Siham 2026-12-04: at 1.5 and with
/// the original's 2.5 carts it went off the top of the screen; our Cart
/// Studio's cart is much bigger than the original's). Lifted to write,
/// 1.4 times as tall (1.2 looked small, 1.5 a little big: Siham
/// 2026-12-05), well under the 2.5 carts that went off the screen.
const MARKER_REST_CARTS: f32 = 1.1;
const MARKER_LIFT: f32 = 1.4;

impl Marker {
    /// Standing upright in the gap from `left` to `right` (beside the cart),
    /// between `top` and `bottom`, its cap pulled off downwards along it
    /// and laid in line past its tip, a little askew (slot. original's
    /// marker_rest, upright).
    pub fn upright(stage: &Stage, left: f32, right: f32, top: f32, bottom: f32) -> Marker {
        let units = crate::hand::MARKER_H as f32;
        let thin = crate::hand::MARKER_W as f32 / units;
        let [cap_top, cap_end] = crate::hand::MARKER_CAP;
        let cap_len = cap_end - cap_top;
        let reach = (units + MARKER_CAP_GAP + cap_len) / units;
        let h = stage.cart[3];
        let (top, bottom) = (top + MARKER_PAD, bottom - MARKER_PAD);
        let len = ((bottom - top) / reach).min((right - left - 2.0 * MARKER_PAD).max(0.0) / thin)
            .min(h * MARKER_REST_CARTS).max(1.0);
        let full = len * MARKER_LIFT;
        let centre = [(left + right) / 2.0, (top + bottom) / 2.0];
        let unit = len / units;
        let along = |deg: f32, d: f32, from: [f32; 2]| {
            let r = deg.to_radians();
            [from[0] - r.sin() * d * unit, from[1] + r.cos() * d * unit]
        };
        let whole = reach * units;
        let at = along(0.0, units / 2.0 - whole / 2.0, centre);
        let cap_mid = along(0.0, whole / 2.0 - cap_len / 2.0, centre);
        let cap_deg = -MARKER_CAP_TILT;
        let cap = along(cap_deg, units / 2.0 - (cap_top + cap_end) / 2.0, cap_mid);
        Marker { len, full, at, deg: 0.0, cap, cap_deg }
    }

    fn sprite(&self, centre: [f32; 2], deg: f32, len: f32, tex: Tex) -> Quad {
        let w = len * crate::hand::MARKER_W as f32 / crate::hand::MARKER_H as f32;
        Quad { corners: turned([centre[0] - w / 2.0, centre[1] - len / 2.0, w, len], centre, deg), tex, uv: WHOLE, alpha: 1.0 }
    }
}

/// The writing's step shown `ms` into the scene, of `frames` (None: none
/// yet): the same step write() draws.
pub fn ink_step(frames: usize, ms: f64) -> Option<usize> {
    if frames == 0 { return None; }
    let start = (MARKER_SLIDE_MS + UNCAP_MS).max(PEEL_MS as f32);
    let p = (ms as f32 - start) / WRITE_MS as f32;
    if p > 1.0 { return Some(frames - 1); }
    let ink_p = ((p - WRITE_LEAD) / WRITE_SPAN).clamp(0.0, 1.0);
    (ink_p > 0.0).then(|| ((ink_p * frames as f32).ceil() as usize).clamp(1, frames) - 1)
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
        out.push(marker.sprite(body, marker.deg, marker.len, Tex::Marker));
        out.push(marker.sprite(off, deg, marker.len, Tex::Cap));
        return out;
    }
    let frames = pens.len();
    let ink_p = ((p - WRITE_LEAD) / WRITE_SPAN).clamp(0.0, 1.0);
    let label = stage.label();
    let (ww, wh) = (stage.well[2].max(1) as f32, stage.well[3].max(1) as f32);
    if let Some(f) = ink_step(frames, ms) {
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
    // Lifted to write, it grows to its full size (nearer the eye).
    let len = marker.full + (marker.len - marker.full) * e;
    let r = deg.to_radians();
    let half = len / 2.0;
    let centre = [nib[0] + r.sin() * half, nib[1] - r.cos() * half];
    out.push(marker.sprite(marker.cap, marker.cap_deg, marker.len, Tex::Cap));
    out.push(marker.sprite(centre, deg, len, Tex::Marker));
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
        assert_eq!(apply(&s, Origin::Spot { at: [40.0, 60.0], w: 80.0 }, false, APPLY_MS), vec![s.cart_quad(Tex::New, 1.0)]);
        let peeling = apply(&s, Origin::Spot { at: [40.0, 60.0], w: 80.0 }, false, 120.0);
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
        let m = Marker::upright(&s, 420.0, 460.0, 60.0, 414.0);
        let pens: Vec<[f32; 2]> = (0..8).map(|i| [20.0 * i as f32, 70.0]).collect();
        let mid = write(&s, &m, &pens, true, 740.0 + WRITE_MS * 0.5);
        assert!(mid.iter().any(|q| matches!(q.tex, Tex::Ink(_))));
        let start = write(&s, &m, &pens, true, 0.0);
        assert!(start.iter().any(|q| q.tex == Tex::Old), "the old label still on as the marker comes");
        let gone = write(&s, &m, &pens, true, write_ms());
        let below = gone.iter().filter(|q| q.tex == Tex::Marker).all(|q| q.corners.iter().all(|c| c[1] >= s.screen.1 - 1.0));
        assert!(below, "the marker is gone below the screen at the end");
        assert_eq!(ink_step(pens.len(), 0.0), None);
        assert_eq!(ink_step(pens.len(), write_ms()), Some(pens.len() - 1));
    }

    #[test]
    fn the_cap_lies_in_line_past_the_tip_and_the_marker_stands_taller_than_the_cart() {
        let s = stage();
        let m = Marker::upright(&s, 420.0, 460.0, 60.0, 414.0);
        assert_eq!(m.deg, 0.0);
        assert!(m.len > s.cart[3], "taller than the cart");
        assert!(m.cap[1] > m.at[1] + m.len * 0.3, "the cap below the marker, past its tip");
        assert!((m.cap[0] - m.at[0]).abs() < m.len * 0.1, "in line with it");
        assert!(m.full >= m.len);
    }

    #[test]
    fn a_label_dropped_from_above_skips_the_lift() {
        let s = stage();
        assert!((apply_ms(Origin::Above) - (APPLY_MS - LIFT_MS)).abs() < 1e-6);
        assert_eq!(apply(&s, Origin::Above, false, apply_ms(Origin::Above)), vec![s.cart_quad(Tex::New, 1.0)]);
        let falling = apply(&s, Origin::Above, false, PEEL_TOSS_MS + 1.0);
        assert!(falling.iter().skip(1).all(|q| q.corners.iter().all(|c| c[1] < s.cart[1])), "still above the cart, falling");
    }
}
