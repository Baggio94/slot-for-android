//! Cart share, its scenes first (beta22): one cart at a time between two
//! handhelds on the same network, drawn in slot.'s own moves.
//!
//! Sending: the cart is lifted as when it is held, a ghost of it leaves
//! through the top, getting smaller, while a bar fills under the cart, then
//! the cart comes back down to its place (it was a copy).
//!
//! Receiving: a small ghost of the cart comes down from the top and floats
//! above the middle of the carousel, which steps back, with who sends it,
//! A to take it, B to leave it (Siham's choice b). A: the carousel goes to
//! the cart's system; the ghost grows to its real size on its way to its
//! place, then fills from the bottom as it comes in (a game already there:
//! it lands on the same cart and melts into it once whole). B, or no answer:
//! it goes back up, smaller still.
//!
//! Nothing here touches the network: the transfer drives `progress` and
//! the end of each scene.
use super::*;

/// The cart lifted, the copy leaving, the cart back down (seconds).
const LIFT_S: f32 = 0.22;
const LEAVE_S: f32 = 0.42;
const BACK_S: f32 = 0.30;
/// The cart received coming down, put in its place, sent back up.
const DESCEND_S: f32 = 0.50;
const SETTLE_S: f32 = 0.40;
const AWAY_S: f32 = 0.36;
/// Once whole, a cart received on the same game melts into it.
const MERGE_S: f32 = 0.32;
/// A cart offered with no answer goes back up on its own.
const WAIT_S: f32 = 20.0;
/// Away from its place a shared cart is a ghost, smaller: it goes and comes
/// at this size and opacity (a little more than a hidden game's, to read
/// over the carousel).
const AWAY_SIZE: f32 = 0.6;
const GHOST: f32 = 0.55;
/// Under a cart waiting for A or B the carousel steps back: the middle cart
/// makes way (it fades out), the side carts part a little and dim.
const RECEDE: f32 = 0.25;
const DIM: f32 = 0.5;

fn ease_out(t: f32) -> f32 { 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3) }
fn ease_in(t: f32) -> f32 { t.clamp(0.0, 1.0).powi(3) }
fn smooth(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
/// Eased past its end a little and back (the cart settling as it stops).
fn ease_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.2 * t * t * t + 1.2 * t * t
}
fn since(at: Instant) -> f32 { at.elapsed().as_secs_f32() }

/// A cart being sent.
pub(super) struct ShareOut {
    pub(super) rack: usize,
    pub(super) rom: PathBuf,
    pub(super) to: String,
    pub(super) started: Instant,
    pub(super) done: Option<Instant>,
    pub(super) progress: f32,
}

/// A cart coming in.
pub(super) struct ShareIn {
    pub(super) cart: slot_store::Cart,
    face: slot_gfx::TexId,
    /// The face's size (texels), for its proportions.
    size: (u32, u32),
    pub(super) from: String,
    pub(super) started: Instant,
    pub(super) phase: InPhase,
    pub(super) progress: f32,
    /// When it was whole (all of it received, in its place).
    full: Option<Instant>,
    /// The same game already on a shelf (its rack and ROM): only what comes
    /// with it is taken.
    pub(super) existing: Option<(usize, PathBuf)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum InPhase {
    Invite,
    /// A: from where it waited to its place.
    Accepted { at: Instant, from: [f32; 4] },
    /// B (or the other end gone): back up from where it was.
    Declined { at: Instant, from: [f32; 4] },
}

impl Engine {
    /// X held (or the two-finger swipe up, or SELECT's Share): the middle
    /// cart is sent to `to`.
    pub(super) fn start_share_out(&mut self, to: String) {
        let shelf = &self.shelves[self.active];
        let Some(cart) = shelf.carts.get(shelf.index) else { return };
        self.share_out = Some(ShareOut { rack: self.active, rom: cart.rom.clone(), to,
            started: Instant::now(), done: None, progress: 0.0 });
    }

    /// The send's end: the cart comes back down.
    pub(super) fn share_out_done(&mut self) {
        if let Some(out) = self.share_out.as_mut() {
            out.progress = 1.0;
            out.done.get_or_insert_with(Instant::now);
        }
    }

    /// A cart offered by `from`: it comes down and waits for A or B.
    pub(super) fn start_share_in(&mut self, cart: slot_store::Cart, from: String) {
        self.end_share_in();
        let existing = self.shelves.iter().enumerate()
            .find_map(|(rack, shelf)| shelf.carts.iter().find(|c| c.platform == cart.platform && c.stem == cart.stem)
                .map(|c| (rack, c.rom.clone())));
        let face = slot_ui::cart_face_with_material(&cart, None);
        let size = (face.w, face.h);
        // One texture for every cart that comes in, one at a time.
        let tex = match self.share_tex {
            Some(tex) => { self.gpu.update_face(tex, &face); tex }
            None => { let tex = self.gpu.create_face(&face); self.share_tex = Some(tex); tex }
        };
        self.share_in = Some(ShareIn { cart, face: tex, size, from, started: Instant::now(),
            phase: InPhase::Invite, progress: 0.0, full: None, existing });
    }

    /// A on a cart waiting: the carousel goes to its system and place; a new
    /// game joins the shelf there (its neighbours part), a game already
    /// there is chosen and the cart comes down on it.
    pub(super) fn accept_share_in(&mut self) {
        let Some(from) = self.share_in.as_ref().filter(|s| s.phase == InPhase::Invite).map(|s| self.share_invite_rect(s))
            else { return };
        let Some(share) = self.share_in.as_ref() else { return };
        let cart = share.cart.clone();
        let existing = share.existing.clone();
        let rack = match &existing {
            Some((rack, _)) => *rack,
            None => if cart.platform == Platform::Gba && carousel_delete::is_gba_video(&cart) { VIDEO_RACK }
                else { cart.platform as usize },
        };
        // As L1 or R1 would: its system's name shows.
        if rack != self.active && self.shelves.get(rack).is_some() {
            self.shelves[self.active].release_hold();
            self.active = rack;
            self.remember_shelf_group();
            self.progress = 0.0;
            self.letter_shown_at = None;
            self.platform_shown_at = Some(Instant::now());
        }
        let Some(shelf) = self.shelves.get_mut(rack) else { return };
        match existing {
            Some((_, rom)) => {
                if let Some(i) = shelf.carts.iter().position(|c| c.rom == rom) { shelf.select(i); }
            }
            None => {
                // In title order, where the library will put it.
                let key = cart.navigation_title().to_lowercase();
                let at = shelf.carts.iter().position(|c| c.navigation_title().to_lowercase() > key)
                    .unwrap_or(shelf.carts.len());
                let mut carts = shelf.carts.clone();
                carts.insert(at, cart.clone());
                let moves = shelf.update_carts_animated(carts);
                if let Some(i) = shelf.carts.iter().position(|c| c.rom == cart.rom) { shelf.select(i); }
                self.rekey_rack_visuals(rack, &moves);
            }
        }
        if let Some(share) = self.share_in.as_mut() {
            share.phase = InPhase::Accepted { at: Instant::now(), from };
        }
    }

    /// B on a cart waiting, or the transfer failed: it goes back up (a new
    /// game put in leaves the shelf again).
    pub(super) fn decline_share_in(&mut self) {
        let Some(share) = self.share_in.as_ref() else { return };
        let from = match share.phase {
            InPhase::Invite => self.share_invite_rect(share),
            InPhase::Accepted { .. } => self.share_landing(share, self.share_waiting_rect(share)),
            InPhase::Declined { .. } => return,
        };
        if matches!(share.phase, InPhase::Accepted { .. }) && share.existing.is_none() {
            let rom = share.cart.rom.clone();
            let rack = self.active;
            if let Some(shelf) = self.shelves.get_mut(rack) {
                let carts: Vec<slot_store::Cart> = shelf.carts.iter().filter(|c| c.rom != rom).cloned().collect();
                let moves = shelf.update_carts_animated(carts);
                self.rekey_rack_visuals(rack, &moves);
            }
        }
        if let Some(share) = self.share_in.as_mut() {
            share.phase = InPhase::Declined { at: Instant::now(), from };
        }
    }

    fn end_share_in(&mut self) {
        self.share_in = None;
    }

    /// Per frame: scenes over are let go.
    pub(super) fn tick_cart_share(&mut self) {
        if self.share_out.as_ref().and_then(|o| o.done).is_some_and(|at| since(at) >= BACK_S) {
            self.share_out = None;
        }
        if self.share_in.as_ref().is_some_and(|s| s.phase == InPhase::Invite && since(s.started) >= WAIT_S) {
            self.decline_share_in();
        }
        if let Some(share) = self.share_in.as_mut() {
            if let InPhase::Accepted { at, .. } = share.phase {
                if share.full.is_none() && share.progress >= 1.0 && since(at) >= SETTLE_S {
                    share.full = Some(Instant::now());
                }
            }
        }
        let over = self.share_in.as_ref().is_some_and(|s| match s.phase {
            InPhase::Declined { at, .. } => since(at) >= AWAY_S,
            InPhase::Accepted { .. } => s.full.is_some_and(|at| since(at) >= MERGE_S),
            InPhase::Invite => false,
        });
        if over { self.end_share_in(); }
    }

    /// How far the middle cart is lifted by a send (0 to 1), if one plays.
    pub(super) fn share_lift(&self) -> Option<f32> {
        let out = self.share_out.as_ref().filter(|o| o.rack == self.active)?;
        Some(match out.done {
            Some(at) => 1.0 - smooth(since(at) / BACK_S),
            None => smooth(since(out.started) / LIFT_S),
        })
    }

    /// Whether the middle cart is drawn by a scene rather than by the row.
    pub(super) fn share_hides_cart(&self) -> bool {
        self.share_in.is_some()
    }

    /// How far the carousel has stepped back (0 to 1).
    fn share_back(&self, share: &ShareIn) -> f32 {
        match share.phase {
            InPhase::Invite => smooth(since(share.started) / DESCEND_S),
            InPhase::Accepted { at, .. } => 1.0 - smooth(since(at) / SETTLE_S),
            InPhase::Declined { at, .. } => 1.0 - smooth(since(at) / AWAY_S),
        }
    }

    /// A key while a cart waits: A takes it, B leaves it; nothing else.
    pub(super) fn share_key(&mut self, code: i32, pressed: bool) -> bool {
        if !self.share_in.as_ref().is_some_and(|s| s.phase == InPhase::Invite) { return false; }
        if pressed {
            match crate::controls::menu_action(code, self.controls.menu_swap_ab) {
                96 => self.accept_share_in(),
                97 => self.decline_share_in(),
                _ => {}
            }
        }
        true
    }

    /// The middle cart's place on the carousel.
    fn share_place(&self) -> Option<[f32; 4]> {
        self.shelves.get(self.active)?.selected_rect().map(|(x, y, w, h)| [x, y, w, h])
    }

    /// Where a cart offered waits: above the middle of the carousel, at the
    /// middle cart's height.
    fn share_waiting_rect(&self, share: &ShareIn) -> [f32; 4] {
        let (fw, fh) = (share.size.0.max(1) as f32, share.size.1.max(1) as f32);
        let place = self.share_place().unwrap_or([0.0, OUT_H as f32 * 0.35, 0.0, OUT_H as f32 * 0.4]);
        let h = place[3];
        let w = h * fw / fh;
        // Smaller, centred where a held cart would be.
        let [x, y, lw, lh] = touch::lifted_fully([out_w() as f32 / 2.0 - w / 2.0, place[1], w, h]);
        let (sw, sh) = (lw * AWAY_SIZE, lh * AWAY_SIZE);
        [x + (lw - sw) / 2.0, y + (lh - sh) / 2.0, sw, sh]
    }

    /// How far the carousel steps back and how bright it stays (0 and 1
    /// with no cart offered).
    pub(super) fn share_row(&self) -> (f32, f32) {
        let Some(share) = self.share_in.as_ref() else { return (0.0, 1.0) };
        let back = self.share_back(share);
        (RECEDE * back, 1.0 - DIM * back)
    }

    /// The faces the scenes write (who sends, A and B).
    pub(super) fn prepare_cart_share(&mut self) {
        let Some(from) = self.share_in.as_ref().filter(|s| s.phase == InPhase::Invite).map(|s| s.from.clone())
            else { return };
        self.controls_face(&format!("FROM {}", from.to_uppercase()), true);
        self.controls_hint("A", "ACCEPT");
        self.controls_hint("B", "DECLINE");
    }

    /// Over the carousel: the copy leaving and the bar of a send; a cart
    /// coming down, waiting, put in or sent back.
    pub(super) fn draw_cart_share(&self, out: &mut Vec<Draw>) {
        if let Some(send) = self.share_out.as_ref().filter(|o| o.rack == self.active) {
            self.draw_share_out(send, out);
        }
        if let Some(share) = self.share_in.as_ref() { self.draw_share_in(share, out); }
    }

    fn draw_share_out(&self, send: &ShareOut, out: &mut Vec<Draw>) {
        let Some(place) = self.share_place() else { return };
        let shelf = &self.shelves[self.active];
        let lifted = self.lifted(place);
        // A ghost of it leaves the lifted cart, getting smaller as it goes
        // up through the top of the screen.
        let t = (since(send.started) - LIFT_S) / LEAVE_S;
        if send.done.is_none() && (0.0..1.0).contains(&t) {
            let [x, y, w, h] = lifted;
            let e = ease_in(t);
            let size = 1.0 + (AWAY_SIZE - 1.0) * smooth(t);
            let (gw, gh) = (w * size, h * size);
            let to = -gh - 12.0;
            // It turns to a ghost as it lets go of the cart.
            let alpha = 1.0 + (GHOST - 1.0) * smooth(t / 0.3);
            shelf.draw_selected_at(x + (w - gw) / 2.0, y + (to - y) * e, gw, gh, alpha, out);
        }
        // The bar under the lifted cart while it goes.
        let shown = match send.done { Some(at) => 1.0 - smooth(since(at) / (BACK_S * 0.6)), None => smooth(t) };
        if shown > 0.0 { share_bar(lifted, send.progress, shown, out); }
    }

    /// Where a cart received ends: its place, with its own proportions.
    fn share_landing(&self, share: &ShareIn, or: [f32; 4]) -> [f32; 4] {
        self.share_place().map(|p| {
            let w = p[3] * share.size.0.max(1) as f32 / share.size.1.max(1) as f32;
            [p[0] + p[2] / 2.0 - w / 2.0, p[1], w, p[3]]
        }).unwrap_or(or)
    }

    /// Where a cart offered is drawn: coming down, then floating.
    fn share_invite_rect(&self, share: &ShareIn) -> [f32; 4] {
        let [x, y, w, h] = self.share_waiting_rect(share);
        let t = since(share.started) / DESCEND_S;
        let top = -h - 12.0;
        let float = if t > 1.0 { (since(share.started) - DESCEND_S) * std::f32::consts::TAU / 1.8 } else { 0.0 };
        [x, top + (y - top) * ease_back(t) - 4.0 * float.sin(), w, h]
    }

    fn draw_share_in(&self, share: &ShareIn, out: &mut Vec<Draw>) {
        // The middle cart makes way for it, and comes back (a new game put
        // in is the cart coming in: drawn below).
        let new_in_place = matches!(share.phase, InPhase::Accepted { .. }) && share.existing.is_none();
        if let (false, Some([x, y, w, h])) = (new_in_place, self.share_place()) {
            let alpha = 1.0 - self.share_back(share);
            if alpha > 0.0 { self.shelves[self.active].draw_selected_at(x, y, w, h, alpha, out); }
        }
        match share.phase {
            InPhase::Invite => {
                // A small ghost comes down from the top and floats there.
                let [x, y, w, h] = self.share_invite_rect(share);
                let t = since(share.started) / DESCEND_S;
                out.push(Draw::Tex { x, y, w, h, tex: share.face, alpha: GHOST * smooth(t / 0.4) });
                self.draw_share_invite(share, out);
            }
            InPhase::Accepted { at, from } => {
                // It grows to its real size on its way to its place, then
                // fills from the bottom, ghost to whole, as it comes in.
                let t = since(at) / SETTLE_S;
                let to = self.share_landing(share, from);
                let e = smooth(t);
                let rect: [f32; 4] = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * e);
                let merge = share.full.map_or(0.0, |f| smooth(since(f) / MERGE_S));
                if share.existing.is_some() && merge > 0.0 {
                    // Whole, on the same game: a little swell as it melts in.
                    let [x, y, w, h] = rect;
                    let s = 1.0 + 0.05 * (merge * std::f32::consts::PI).sin();
                    let (sw, sh) = (w * s, h * s);
                    out.push(Draw::Tex { x: x - (sw - w) / 2.0, y: y - (sh - h) / 2.0, w: sw, h: sh,
                        tex: share.face, alpha: 1.0 - merge });
                } else {
                    let filled = if t < 1.0 { 0.0 } else { share.progress.clamp(0.0, 1.0) };
                    share_fill(rect, share.face, filled, out);
                }
            }
            InPhase::Declined { at, from } => {
                // Smaller still, back up and gone.
                let t = since(at) / AWAY_S;
                let [x, y, w, h] = from;
                let s = 1.0 - 0.3 * smooth(t);
                let (sw, sh) = (w * s, h * s);
                let top = -sh - 12.0;
                out.push(Draw::Tex { x: x + (w - sw) / 2.0, y: y + (top - y) * ease_in(t), w: sw, h: sh,
                    tex: share.face, alpha: GHOST * (1.0 - smooth((t - 0.4) / 0.6)) });
            }
        }
    }

    /// Who sends it, A and B, below the carousel (where a system's name
    /// shows), once it waits.
    fn draw_share_invite(&self, share: &ShareIn, out: &mut Vec<Draw>) {
        let shown = smooth((since(share.started) - DESCEND_S * 0.6) / 0.25);
        let Some(place) = self.share_place() else { return };
        let below = place[1] + place[3] * 1.16;
        if let Some(&(tex, w, h)) = self.controls_faces.get(&Self::face_key(&format!("FROM {}", share.from.to_uppercase()), true)) {
            let s = 0.7;
            let (dw, dh) = (w as f32 * s, h as f32 * s);
            out.push(Draw::Tex { x: out_w() as f32 / 2.0 - dw / 2.0, y: below, w: dw, h: dh, tex, alpha: shown });
        }
        let hints: Vec<(slot_gfx::TexId, u32)> = [("A", "ACCEPT"), ("B", "DECLINE")].iter()
            .filter_map(|key| self.controls_hint_faces.get(key).copied()).collect();
        let gap = 28.0;
        let total = hints.iter().map(|(_, w)| *w as f32).sum::<f32>() + gap * hints.len().saturating_sub(1) as f32;
        let mut x = out_w() as f32 / 2.0 - total / 2.0;
        for (tex, w) in hints {
            out.push(Draw::Tex { x, y: below + 34.0, w: w as f32, h: slot_ui::HINT_H as f32, tex, alpha: shown });
            x += w as f32 + gap;
        }
    }
}

/// A cart coming in: a ghost, whole from the bottom up to `filled`.
fn share_fill(rect: [f32; 4], tex: slot_gfx::TexId, filled: f32, out: &mut Vec<Draw>) {
    let [x, y, w, h] = rect;
    if filled < 1.0 { out.push(Draw::Tex { x, y, w, h, tex, alpha: GHOST }); }
    if filled > 0.0 {
        let top = y + h * (1.0 - filled);
        let v = 1.0 - filled;
        out.push(Draw::Quad { corners: [[x, top], [x + w, top], [x + w, y + h], [x, y + h]],
            tex, uv: [0.0, v, 1.0, filled], alpha: 1.0 });
    }
}

/// The bar under a cart, `progress` of it filled.
fn share_bar(cart: [f32; 4], progress: f32, alpha: f32, out: &mut Vec<Draw>) {
    let [x, y, w, h] = cart;
    let (bw, bh) = ((w * 0.62).max(40.0), 4.0);
    let (bx, by) = (x + w / 2.0 - bw / 2.0, y + h + 10.0);
    out.push(Draw::Rect { x: bx, y: by, w: bw, h: bh, colour: [1.0, 1.0, 1.0, 0.22 * alpha] });
    out.push(Draw::Rect { x: bx, y: by, w: bw * progress.clamp(0.0, 1.0), h: bh, colour: [1.0, 1.0, 1.0, 0.92 * alpha] });
}

#[cfg(all(test, target_os = "linux"))]
mod preview {
    use super::*;

    fn entries() -> Vec<RomEntry> {
        let json: Vec<String> = [("Advance Wars", "GBA"), ("Golden Sun", "GBA"), ("Kirby Nightmare in Dream Land", "GBA"),
            ("Metroid Fusion", "GBA"), ("Pokemon Emerald", "GBA"), ("Wario Ware", "GBA"),
            ("Chrono Trigger", "SNES"), ("Super Metroid", "SNES")].iter().map(|(n, p)| format!(
            r#"{{"title":"{n}","platform":"{p}","uri":"content://roms/{n}.{e}","code":""}}"#,
            e = if *p == "GBA" { "gba" } else { "sfc" })).collect();
        serde_json::from_str(&format!("[{}]", json.join(","))).unwrap()
    }

    /// Half the panel's size: the films stay light.
    fn halved(rgba: &[u8], (w, h): (u32, u32)) -> Vec<u8> {
        let (hw, hh) = (w / 2, h / 2);
        let mut out = Vec::with_capacity((hw * hh * 4) as usize);
        for y in 0..hh {
            for x in 0..hw {
                for c in 0..4 {
                    let at = |dx: u32, dy: u32| rgba[(((y * 2 + dy) * w + x * 2 + dx) * 4 + c) as usize] as u32;
                    out.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) / 4) as u8);
                }
            }
        }
        out
    }

    /// Frames as the scene plays, each with its time (ms): the carousel's
    /// own motion runs in real time with it.
    fn film(engine: &mut Engine, ms: u64, mut step: impl FnMut(&mut Engine, u64)) -> Vec<(u64, Vec<u8>)> {
        let size = panel_size();
        let start = Instant::now();
        let mut frames = Vec::new();
        let mut next = 0u64;
        while next <= ms {
            while (start.elapsed().as_millis() as u64) < next { std::thread::sleep(std::time::Duration::from_millis(1)); }
            let at = start.elapsed().as_millis() as u64;
            step(engine, at);
            engine.draw(0, || {});
            let mut rgba = halved(&engine.gpu.read_frame(), size);
            // As the screen shows it: the panel has no transparency.
            for px in rgba.chunks_exact_mut(4) { px[3] = 255; }
            frames.push((at, rgba));
            next = (at / 33 + 1) * 33;
        }
        frames
    }

    fn save_film(dir: &std::path::Path, name: &str, frames: &[(u64, Vec<u8>)], (w, h): (u32, u32)) {
        let dir = dir.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (w / 2, h / 2);
        for (at, rgba) in frames {
            let file = std::io::BufWriter::new(std::fs::File::create(dir.join(format!("{at:05}.png"))).unwrap());
            let mut enc = png::Encoder::new(file, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(rgba).unwrap();
        }
    }

    fn settle(engine: &mut Engine) {
        for _ in 0..60 {
            engine.draw(0, || {});
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
    }

    /// $SCRATCH_SHARE: the cart share scenes on the real carousel, filmed.
    #[test]
    fn film_cart_share() {
        let Ok(dir) = std::env::var("SCRATCH_SHARE") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, Some(&entries())).unwrap();
        let gba = Platform::Gba as usize;
        engine.active = gba;
        engine.shelves[gba].select(1);
        settle(&mut engine);
        let size = panel_size();
        // Sending Golden Sun: lifted, the copy leaves, the bar, back down.
        engine.start_share_out("Rotate".into());
        let frames = film(&mut engine, 2600, |e, at| {
            if let Some(out) = e.share_out.as_mut() { out.progress = ((at as f32 - 600.0) / 1400.0).clamp(0.0, 1.0); }
            if at >= 2000 && e.share_out.as_ref().is_some_and(|o| o.done.is_none()) { e.share_out_done(); }
            e.tick_cart_share();
        });
        save_film(&dir, "1_send", &frames, size);
        settle(&mut engine);
        // A new game offered on the Super Nintendo's shelf: it waits, A, the
        // carousel goes to the GBA, it is put in, the bar ends.
        engine.active = Platform::Snes as usize;
        settle(&mut engine);
        let incoming = slot_store::Cart { platform: Platform::Gba, stem: "Mother 3".into(), title: "Mother 3".into(),
            code: String::new(), rom: PathBuf::from("content://roms/Mother 3.gba"), label: None, shell: None, battery: false };
        engine.start_share_in(incoming.clone(), "Siham's KPA".into());
        let frames = film(&mut engine, 4100, |e, at| {
            if at >= 1500 && e.share_in.as_ref().is_some_and(|s| s.phase == InPhase::Invite) { e.accept_share_in(); }
            if let Some(s) = e.share_in.as_mut() { s.progress = ((at as f32 - 1900.0) / 1800.0).clamp(0.0, 1.0); }
            e.tick_cart_share();
        });
        save_film(&dir, "2_receive_new", &frames, size);
        settle(&mut engine);
        // Golden Sun offered while it is on the shelf: it comes down on it.
        engine.shelves[gba].select(4);
        settle(&mut engine);
        let same = engine.shelves[gba].carts.iter().find(|c| c.stem == "Golden Sun").cloned().unwrap();
        engine.start_share_in(same, "Siham's KPA".into());
        let frames = film(&mut engine, 3300, |e, at| {
            if at >= 1500 && e.share_in.as_ref().is_some_and(|s| s.phase == InPhase::Invite) { e.accept_share_in(); }
            if let Some(s) = e.share_in.as_mut() { s.progress = ((at as f32 - 1900.0) / 900.0).clamp(0.0, 1.0); }
            e.tick_cart_share();
        });
        save_film(&dir, "3_receive_existing", &frames, size);
        settle(&mut engine);
        // Declined: it goes back up.
        let other = slot_store::Cart { stem: "Castlevania".into(), title: "Castlevania".into(),
            rom: PathBuf::from("content://roms/Castlevania.gba"), ..incoming };
        engine.start_share_in(other, "Siham's KPA".into());
        let frames = film(&mut engine, 2100, |e, at| {
            if at >= 1500 && e.share_in.as_ref().is_some_and(|s| s.phase == InPhase::Invite) { e.decline_share_in(); }
            e.tick_cart_share();
        });
        save_film(&dir, "4_decline", &frames, size);
    }
}
