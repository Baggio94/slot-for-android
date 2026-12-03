//! A label put on a cart (beta20), as slot. original does it: the old label
//! peels off and is tossed away, the new one comes and is pressed flat.
//! Two scenes share it: a label downloaded for the cart in the middle of the
//! carousel (fetch_art.rs, 2.3 s, the label arriving from the top), and a
//! label chosen in Cart Studio (studio.rs, under a second, the label lifted
//! beside the cart). The faces are the carts' own: the labels are parts of
//! them (Draw::Part), the plastic under the old one its own colour.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SceneKind { Downloaded, Studio }

/// Arrive, hold, peel, toss, lift, fly, roll, rest, leave: seconds each.
const DOWNLOADED: [f32; 9] = [0.16, 0.08, 0.42, 0.26, 0.0, 0.42, 0.38, 0.45, 0.13];
const STUDIO: [f32; 9] = [0.0, 0.0, 0.24, 0.20, 0.13, 0.22, 0.22, 0.0, 0.0];
const ARRIVE: usize = 0;
const PEEL: usize = 2;
const TOSS: usize = 3;
const LIFT: usize = 4;
const FLY: usize = 5;
const ROLL: usize = 6;
const REST: usize = 7;

pub(super) struct LabelScene {
    pub(super) kind: SceneKind,
    /// The cart on the carousel (Downloaded).
    pub(super) rom: PathBuf,
    /// The face with the old label, and the one with the new.
    pub(super) old: slot_gfx::TexId,
    pub(super) new: slot_gfx::TexId,
    uv: [f32; 4],
    body: [f32; 4],
    started: Instant,
    /// Downloaded: the new face, put on the cart's own texture at the end.
    pub(super) face: Option<slot_ui::CartFace>,
}

fn stages(kind: SceneKind) -> &'static [f32; 9] {
    match kind { SceneKind::Downloaded => &DOWNLOADED, SceneKind::Studio => &STUDIO }
}

fn start_of(kind: SceneKind, stage: usize) -> f32 { stages(kind)[..stage].iter().sum() }

fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

/// The plastic's colour just left of the label on `face`, under it once
/// the old label is off.
fn body_colour(face: &slot_ui::CartFace, uv: [f32; 4]) -> [f32; 4] {
    let (w, h) = (face.w.max(1) as f32, face.h.max(1) as f32);
    let x = ((uv[0] - 0.02).max(0.0) * w) as u32;
    let y = ((uv[1] + uv[3] / 2.0) * h) as u32;
    let i = ((y.min(face.h.saturating_sub(1)) * face.w + x.min(face.w.saturating_sub(1))) * 4) as usize;
    face.rgba.get(i..i + 3).map_or([0.3, 0.3, 0.32, 1.0], |p| [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, 1.0])
}

impl LabelScene {
    pub(super) fn new(kind: SceneKind, rom: PathBuf, cart: &slot_store::Cart, old: slot_gfx::TexId,
        new: slot_gfx::TexId, face: &slot_ui::CartFace) -> Self {
        let uv = slot_ui::label_uv(cart);
        LabelScene { kind, rom, old, new, uv, body: body_colour(face, uv), started: Instant::now(), face: None }
    }

    pub(super) fn done(&self) -> bool {
        self.started.elapsed().as_secs_f32() >= start_of(self.kind, 9)
    }

    /// The scene over the cart drawn at `rect` (its old face under it on
    /// the carousel; drawn here in Cart Studio), at `alpha`.
    pub(super) fn draw(&self, rect: [f32; 4], alpha: f32, base: bool, out: &mut Vec<Draw>) {
        let k = self.kind;
        let s = stages(k);
        let t = self.started.elapsed().as_secs_f32();
        let [x, y, w, h] = rect;
        let [u, v, du, dv] = self.uv;
        let label = [x + u * w, y + v * h, du * w, dv * h];
        let stage = |i: usize| ((t - start_of(k, i)) / s[i].max(1e-3)).clamp(0.0, 1.0);
        let pressed = t >= start_of(k, REST);
        if pressed {
            // Pressed on: the new face, whole.
            out.push(Draw::Tex { x, y, w, h, tex: self.new, alpha });
            return;
        }
        if base { out.push(Draw::Tex { x, y, w, h, tex: self.old, alpha }); }
        let peeling = t >= start_of(k, PEEL);
        if peeling {
            // The plastic under the old label.
            let [lx, ly, lw, lh] = label;
            out.push(Draw::Rect { x: lx, y: ly, w: lw, h: lh, colour: [self.body[0], self.body[1], self.body[2], alpha] });
        }
        // The old label: lifted from its bottom edge, then tossed away.
        if peeling && t < start_of(k, LIFT) {
            let peel = ease_in_out(stage(PEEL));
            let toss = stage(TOSS);
            let [lx, ly, lw, lh] = label;
            let sh = lh * (1.0 - 0.3 * peel);
            out.push(Draw::Part {
                x: lx + toss * w * 1.6, y: ly + (lh - sh) - peel * lh * 0.25 - toss * toss * h * 1.2,
                w: lw, h: sh, tex: self.old, alpha: alpha * (1.0 - toss), turn: -0.5 * peel - 1.5 * toss, uv: self.uv,
            });
        }
        // The new label: arriving from the top (downloaded) or lifted
        // beside the cart (Cart Studio), then flown on and pressed flat.
        let [lx, ly, lw, lh] = label;
        let (wait_x, wait_y, shown) = match k {
            SceneKind::Downloaded => {
                let a = slot_ui::ease((stage(ARRIVE) * s[ARRIVE] + (t - start_of(k, 1)).clamp(0.0, s[1])) / (s[ARRIVE] + s[1]));
                (lx, -lh - 8.0 + (ly - 0.55 * h + lh + 8.0) * a, a)
            }
            SceneKind::Studio => {
                let l = slot_ui::ease(stage(LIFT));
                (x + w + 0.12 * w, ly - 0.12 * h - 10.0 * l, l)
            }
        };
        if shown > 0.0 || t >= start_of(k, FLY) {
            let fly = ease_in_out(stage(FLY));
            let roll = slot_ui::ease(stage(ROLL));
            let grow = if t >= start_of(k, ROLL) { 1.12 - 0.12 * roll } else { 1.12 };
            let (cx, cy) = (wait_x + (lx - wait_x) * fly + lw / 2.0, wait_y + (ly - wait_y) * fly + lh / 2.0);
            let (nw, nh) = (lw * grow, lh * grow);
            out.push(Draw::Part {
                x: cx - nw / 2.0, y: cy - nh / 2.0, w: nw, h: nh, tex: self.new,
                alpha: alpha * if t >= start_of(k, FLY) { 1.0 } else { shown },
                turn: (1.0 - fly) * 0.12, uv: self.uv,
            });
        }
    }
}

impl Engine {
    /// The carousel is still and shown: a downloaded label can play there.
    pub(super) fn label_scene_room(&self) -> bool {
        self.game.is_none() && !self.inserted && self.progress == 0.0 && !self.awaiting_game
            && self.pending_game.is_none() && matches!(self.overlay, ShelfOverlay::None)
            && self.collection_edit.is_none() && self.collection_picker.is_none()
            && !self.shelves[self.active].is_scrolling()
    }

    /// The new face for the cart in the middle, its label just downloaded:
    /// played as a scene, or put on at once (false).
    pub(super) fn start_label_scene(&mut self, rack: usize, index: usize, tex: slot_gfx::TexId, face: slot_ui::CartFace) -> Result<(), slot_ui::CartFace> {
        let Some(cart) = self.shelves.get(rack).and_then(|s| s.carts.get(index)).cloned() else { return Err(face) };
        if self.label_scene.is_some() || rack != self.active || index != self.shelves[rack].index
            || !self.label_scene_room() || !self.label_arrivals.contains(&cart.rom) {
            return Err(face);
        }
        self.label_arrivals.retain(|r| *r != cart.rom);
        let new = match self.label_scene_spare.take() {
            Some(t) => { self.gpu.update_face(t, &face); t }
            None => self.gpu.create_face(&face),
        };
        let mut scene = LabelScene::new(SceneKind::Downloaded, cart.rom.clone(), &cart, tex, new, &face);
        scene.face = Some(face);
        self.label_scene = Some(scene);
        Ok(())
    }

    /// Per frame: the downloaded label's scene ends, or ends at once when
    /// the carousel moves or something opens over it; its new face is then
    /// the cart's own.
    pub(super) fn tick_label_scene(&mut self) {
        let Some(scene) = self.label_scene.as_ref() else { return };
        let over = scene.done() || match scene.kind {
            SceneKind::Downloaded => !self.label_scene_room()
                || !self.shelves.get(self.active).and_then(|s| s.carts.get(s.index)).is_some_and(|c| c.rom == scene.rom),
            SceneKind::Studio => !matches!(self.overlay, ShelfOverlay::CartStudio) || self.studio.is_none(),
        };
        if over { self.end_label_scene(); }
    }

    /// The scene ends where it would: the new face is the cart's own.
    pub(super) fn end_label_scene(&mut self) {
        let Some(scene) = self.label_scene.take() else { return };
        match scene.kind {
            SceneKind::Downloaded => {
                if let Some(face) = scene.face.as_ref() { self.gpu.update_face(scene.old, face); }
                self.label_scene_spare = Some(scene.new);
            }
            SceneKind::Studio => {
                if let Some(studio) = self.studio.as_mut() { studio.give_back(scene.old); }
            }
        }
    }

    /// Over the carousel: the downloaded label's scene on the middle cart.
    pub(super) fn draw_label_scene(&self, out: &mut Vec<Draw>) {
        let Some(scene) = self.label_scene.as_ref().filter(|s| s.kind == SceneKind::Downloaded) else { return };
        let Some((x, y, w, h)) = self.shelves.get(self.active).and_then(|s| s.selected_rect()) else { return };
        out.push(Draw::Ink(None));
        scene.draw([x, y, w, h], 1.0, false, out);
    }

    /// Its textures stay theirs while it plays.
    pub(super) fn label_scene_holds(&self, tex: slot_gfx::TexId) -> bool {
        self.label_scene.as_ref().is_some_and(|s| s.old == tex || s.new == tex)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_scenes_last_as_the_original() {
        assert!((start_of(SceneKind::Downloaded, 9) - 2.3).abs() < 1e-4);
        assert!((start_of(SceneKind::Studio, 9) - 1.01).abs() < 1e-4);
        assert!(start_of(SceneKind::Studio, REST) <= start_of(SceneKind::Studio, 9));
    }
}
