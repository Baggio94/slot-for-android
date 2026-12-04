//! slot. original's label scenes in the app (beta21): a label chosen in
//! Cart Studio peeled off and put on, the title written there by hand with
//! the marker, and a label downloaded for the cart in the middle of the
//! carousel. The geometry is slot_ui::label_scenes'; here are the faces
//! (old, new, bare, the writing, the marker) as textures and the scene's
//! life: prepared on a worker (the bare cart, the writing's steps, the
//! marker), played over the cart, and ended on the new face.
use super::*;
use slot_ui::label_scenes::{self, Tex};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Place {
    /// Cart Studio's cart.
    Studio,
    /// The cart in the middle of the carousel (`rom`).
    Carousel(PathBuf),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Work {
    /// Put on as in Cart Studio; `inked`: the old one is writing.
    Apply { inked: bool },
    /// Downloaded (fetch_art.rs' scene, the printer left out).
    Fetch { inked: bool },
    /// The title written by hand; `old`: a label to peel first.
    Write { old: bool },
}

/// What a worker makes ahead of a scene: the cart bare, and to write by
/// hand, the writing and the marker (barrel, cap) in its ink.
pub(super) struct Prep {
    pub(super) bare: slot_ui::CartFace,
    pub(super) hand: Option<(Ink, Vec<u8>, Vec<u8>)>,
}

/// The writing as it grows: its size (well texels) and, step by step, only
/// what each step adds (beta21.1: a whole step uploaded each time cost the
/// writing its smoothness, 43 to 48 frames a second on the KPA).
pub(super) struct Ink {
    w: u32,
    h: u32,
    patches: Vec<Patch>,
    pens: Vec<[f32; 2]>,
}

/// A step's change: `w` x `h` texels at `x`, `y` (none: nothing new).
struct Patch { x: u32, y: u32, w: u32, h: u32, rgba: Vec<u8> }

impl Ink {
    fn of(hand: slot_ui::HandReveal) -> Ink {
        let (w, h) = (hand.w, hand.h);
        let blank = vec![0u8; (w * h * 4) as usize];
        let mut before: &[u8] = &blank;
        let mut patches = Vec::with_capacity(hand.frames.len());
        for (rgba, _) in &hand.frames {
            patches.push(Self::patch(before, rgba, w, h));
            if rgba.len() == blank.len() { before = rgba; }
        }
        let pens = hand.frames.iter().map(|(_, pen)| *pen).collect();
        Ink { w, h, patches, pens }
    }

    /// Where `after` differs from `before`, cut out of `after`.
    fn patch(before: &[u8], after: &[u8], w: u32, h: u32) -> Patch {
        let none = Patch { x: 0, y: 0, w: 0, h: 0, rgba: Vec::new() };
        if after.len() != (w * h * 4) as usize || before.len() != after.len() { return none; }
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for y in 0..h {
            let row = (y * w * 4) as usize..((y + 1) * w * 4) as usize;
            if before[row.clone()] == after[row.clone()] { continue; }
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                if before[i..i + 4] != after[i..i + 4] {
                    x0 = x0.min(x); x1 = x1.max(x + 1); y0 = y0.min(y); y1 = y1.max(y + 1);
                }
            }
        }
        if x1 <= x0 || y1 <= y0 { return none; }
        let (pw, ph) = (x1 - x0, y1 - y0);
        let mut rgba = Vec::with_capacity((pw * ph * 4) as usize);
        for y in y0..y1 {
            let from = ((y * w + x0) * 4) as usize;
            rgba.extend_from_slice(&after[from..from + (pw * 4) as usize]);
        }
        Patch { x: x0, y: y0, w: pw, h: ph, rgba }
    }
}

pub(super) fn prep(cart: &slot_store::Cart, write: bool) -> Prep {
    let hand = write.then(|| slot_ui::hand_reveal(cart, label_scenes::HAND_FRAMES)).flatten().map(|hand| {
        let (body, cap) = (slot_ui::hand::marker_sprite(false, hand.ink), slot_ui::hand::marker_sprite(true, hand.ink));
        (Ink::of(hand), body, cap)
    });
    Prep { bare: slot_ui::bare_face(cart), hand }
}

pub(super) struct LabelScene {
    pub(super) place: Place,
    work: Work,
    /// The face with the old label (the cart's own texture), and the new.
    pub(super) old: slot_gfx::TexId,
    pub(super) new: slot_gfx::TexId,
    face: (u32, u32),
    well: [u32; 4],
    /// The writing's steps and nibs, and the step on the ink texture now.
    ink: Option<Ink>,
    pens: Vec<[f32; 2]>,
    shown: Option<usize>,
    /// Cart Studio's: the gap beside the cart where the marker stands
    /// (left, right) and the page's height for it (top, bottom).
    pub(super) marker_room: Option<[f32; 4]>,
    started: Instant,
    /// The carousel's: the new face, put on the cart's texture at the end.
    pub(super) end_face: Option<slot_ui::CartFace>,
}

/// The scene's own textures, kept from one scene to the next.
#[derive(Default)]
pub(super) struct SceneTextures {
    bare: Option<slot_gfx::TexId>,
    back: Option<slot_gfx::TexId>,
    ink: Option<slot_gfx::TexId>,
    marker: Option<(slot_gfx::TexId, slot_gfx::TexId)>,
    /// A face texture for a carousel scene's new face.
    pub(super) spare: Option<slot_gfx::TexId>,
}

impl LabelScene {
    fn length_ms(&self) -> f64 {
        match self.work {
            Work::Apply { .. } => label_scenes::apply_ms(label_scenes::Origin::Above),
            Work::Fetch { .. } => label_scenes::FETCH_MS,
            Work::Write { .. } => label_scenes::write_ms(),
        }
    }

    pub(super) fn done(&self) -> bool { self.ms() >= self.length_ms() }

    fn ms(&self) -> f64 { self.started.elapsed().as_secs_f64() * 1000.0 }

    fn stage(&self, cart: [f32; 4]) -> label_scenes::Stage {
        let w = out_w() as f32;
        label_scenes::Stage { cart, face: self.face, well: self.well, tilt: 0.0, focus: [w / 2.0, 240.0], screen: (w, 480.0) }
    }

    fn quads(&self, cart: [f32; 4]) -> Vec<label_scenes::Quad> {
        let stage = self.stage(cart);
        let ms = self.ms();
        match self.work {
            // The new label drops from above the screen onto the cart
            // (Siham 2026-12-04, of the previews: from above, over the page).
            Work::Apply { inked } => label_scenes::apply(&stage, label_scenes::Origin::Above, inked, ms),
            Work::Fetch { inked } => label_scenes::fetch(&stage, inked, ms),
            Work::Write { old } => {
                let [left, right, top, bottom] = self.marker_room
                    .unwrap_or([cart[0] + cart[2], cart[0] + cart[2] + 40.0, 60.0, 414.0]);
                let marker = label_scenes::Marker::upright(&stage, left, right, top, bottom);
                label_scenes::write(&stage, &marker, &self.pens, old, ms)
            }
        }
    }

    /// The scene over the cart at `cart`, faded by `alpha`.
    pub(super) fn draw(&self, cart: [f32; 4], alpha: f32, textures: &SceneTextures, out: &mut Vec<Draw>) {
        for q in self.quads(cart) {
            let tex = match q.tex {
                Tex::Old => Some(self.old),
                Tex::New => Some(self.new),
                Tex::Bare => textures.bare,
                Tex::Back => textures.back,
                Tex::Ink(_) => textures.ink.filter(|_| self.shown.is_some()),
                Tex::Marker => textures.marker.map(|(body, _)| body),
                Tex::Cap => textures.marker.map(|(_, cap)| cap),
            };
            if let Some(tex) = tex {
                out.push(Draw::Quad { corners: q.corners, tex, uv: q.uv, alpha: q.alpha * alpha });
            }
        }
    }
}

impl Engine {
    /// A scene ready to play: its faces uploaded to the scene's textures.
    pub(super) fn start_label_scene(&mut self, place: Place, work: Work, cart: &slot_store::Cart, old: slot_gfx::TexId,
        new: slot_gfx::TexId, face: (u32, u32), prep: Prep, end_face: Option<slot_ui::CartFace>) {
        self.end_label_scene();
        let t = &mut self.scene_textures;
        t.bare = Some(match t.bare {
            Some(tex) => { self.gpu.update_face(tex, &prep.bare); tex }
            None => self.gpu.create_face(&prep.bare),
        });
        if t.back.is_none() { t.back = Some(self.gpu.create_texture(1, 1, &[236, 232, 222, 255])); }
        let (mut ink, mut pens) = (None, Vec::new());
        if let Some((hand, body, cap)) = prep.hand {
            let (mw, mh) = slot_ui::hand::marker_size();
            t.marker = Some(match t.marker {
                Some((b, c)) => {
                    self.gpu.update_texture(b, mw, mh, &body);
                    self.gpu.update_texture(c, mw, mh, &cap);
                    (b, c)
                }
                None => (self.gpu.create_texture(mw, mh, &body), self.gpu.create_texture(mw, mh, &cap)),
            });
            // The writing's texture, blank, at its size once: each step
            // then puts in only what it adds.
            let blank = vec![0u8; (hand.w * hand.h * 4) as usize];
            t.ink = Some(match t.ink {
                Some(tex) => { self.gpu.update_texture(tex, hand.w, hand.h, &blank); tex }
                None => self.gpu.create_texture(hand.w, hand.h, &blank),
            });
            pens = hand.pens.clone();
            ink = Some(hand);
        }
        self.label_scene = Some(LabelScene {
            place, work, old, new, face, well: slot_ui::label_well(cart), ink, pens,
            shown: None, started: Instant::now(), end_face, marker_room: None,
        });
    }

    /// Per frame: the writing's step on its texture; the scene's end, or
    /// its end at once when its cart moves or something opens over it.
    pub(super) fn tick_label_scene(&mut self) {
        let Some(scene) = self.label_scene.as_ref() else { return };
        let over = scene.done() || match &scene.place {
            Place::Studio => !matches!(self.overlay, ShelfOverlay::CartStudio) || self.studio.is_none(),
            Place::Carousel(rom) => !self.label_scene_room()
                || !self.shelves.get(self.active).and_then(|s| s.carts.get(s.index)).is_some_and(|c| c.rom == *rom),
        };
        if over { self.end_label_scene(); return; }
        // The writing so far: what each step since the last one adds.
        let (Some(ink), Some(tex)) = (scene.ink.as_ref(), self.scene_textures.ink) else { return };
        let Some(step) = label_scenes::ink_step(scene.pens.len(), scene.ms()).filter(|n| Some(*n) != scene.shown) else { return };
        let from = scene.shown.map_or(0, |n| n + 1);
        for patch in ink.patches.get(from..=step).into_iter().flatten().filter(|p| p.w > 0) {
            self.gpu.update_texture_region(tex, patch.x, patch.y, patch.w, patch.h, &patch.rgba);
        }
        if let Some(scene) = self.label_scene.as_mut() { scene.shown = Some(step); }
    }

    /// The scene ends where it would: the new face is the cart's own.
    pub(super) fn end_label_scene(&mut self) {
        let Some(scene) = self.label_scene.take() else { return };
        match scene.place {
            Place::Studio => if let Some(studio) = self.studio.as_mut() { studio.give_back(scene.old); },
            Place::Carousel(_) => {
                if let Some(face) = scene.end_face.as_ref() { self.gpu.update_face(scene.old, face); }
                self.scene_textures.spare = Some(scene.new);
            }
        }
    }

    /// The carousel is still and shown: a downloaded label can play there.
    pub(super) fn label_scene_room(&self) -> bool {
        self.game.is_none() && !self.inserted && self.progress == 0.0 && !self.awaiting_game
            && self.pending_game.is_none() && matches!(self.overlay, ShelfOverlay::None)
            && self.collection_edit.is_none() && self.collection_picker.is_none()
            && !self.shelves[self.active].is_scrolling()
    }

    /// The new face for the cart in the middle, its label just downloaded:
    /// kept while a worker bares the cart, then played as the scene; or
    /// put on at once (Err).
    pub(super) fn begin_label_fetch(&mut self, rack: usize, index: usize, tex: slot_gfx::TexId, face: slot_ui::CartFace)
        -> Result<(), slot_ui::CartFace> {
        let Some(cart) = self.shelves.get(rack).and_then(|s| s.carts.get(index)).cloned() else { return Err(face) };
        if self.label_scene.is_some() || self.label_fetch.is_some() || rack != self.active
            || index != self.shelves[rack].index || !self.label_scene_room() || !self.label_arrivals.contains(&cart.rom) {
            return Err(face);
        }
        self.label_arrivals.retain(|r| *r != cart.rom);
        let (tx, rx) = std::sync::mpsc::channel();
        let worked = cart.clone();
        if std::thread::Builder::new().name("slot-label-scene".into())
            .spawn(move || { let _ = tx.send(prep(&worked, false)); }).is_err() { return Err(face); }
        self.label_fetch = Some((cart, tex, face, rx));
        Ok(())
    }

    /// Per frame: the bared cart back from its worker starts the scene;
    /// the carousel gone elsewhere meanwhile, the new face goes on at once.
    pub(super) fn tick_label_fetch(&mut self) {
        let Some((cart, _, _, rx)) = self.label_fetch.as_ref() else { return };
        let here = self.shelves.get(self.active).and_then(|s| s.carts.get(s.index)).is_some_and(|c| c.rom == cart.rom);
        let ready = match rx.try_recv() {
            Ok(prep) => Some(prep),
            Err(std::sync::mpsc::TryRecvError::Empty) if here && self.label_scene_room() => return,
            Err(_) => None,
        };
        let Some((cart, tex, face, _)) = self.label_fetch.take() else { return };
        match ready.filter(|_| here && self.label_scene_room()) {
            Some(prep) => {
                let new = match self.scene_textures.spare.take() {
                    Some(t) => { self.gpu.update_face(t, &face); t }
                    None => self.gpu.create_face(&face),
                };
                let size = slot_ui::Face::texels(&face);
                // A cart with no label of its own wore its title by hand:
                // nothing to peel (fetch_art.rs' inked).
                self.start_label_scene(Place::Carousel(cart.rom.clone()), Work::Fetch { inked: true }, &cart, tex, new,
                    size, prep, Some(face));
            }
            None => self.gpu.update_face(tex, &face),
        }
    }

    /// Over the carousel: the downloaded label's scene on the middle cart.
    pub(super) fn draw_label_scene(&self, out: &mut Vec<Draw>) {
        let Some(scene) = self.label_scene.as_ref().filter(|s| matches!(s.place, Place::Carousel(_))) else { return };
        let Some((x, y, w, h)) = self.shelves.get(self.active).and_then(|s| s.selected_rect()) else { return };
        out.push(Draw::Ink(None));
        scene.draw([x, y, w, h], 1.0, &self.scene_textures, out);
    }

    /// Its textures stay theirs while it plays.
    pub(super) fn label_scene_holds(&self, tex: slot_gfx::TexId) -> bool {
        self.label_scene.as_ref().is_some_and(|s| s.old == tex || s.new == tex)
            || self.label_fetch.as_ref().is_some_and(|(_, t, _, _)| *t == tex)
    }
}
