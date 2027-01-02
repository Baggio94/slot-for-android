use slot_gfx::{Draw, TexId, OUT_H, out_w};
use slot_store::{Cart, Platform};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::cartridge_shadow::{CastShadow, ShadowKind};
use crate::cart::{body_of, label_rect, shelf_box, shelf_box_for, shelf_grow, Body, CART_H, CART_W};
use crate::home::HomeMould;
use crate::hud::Millis;
use crate::silhouette::GbShell;
use crate::slot_chrome::{draw_empty_slot, MOUTH_H};

const SIDE_SCALE: f32 = 0.78;
// slot. v1.7 keeps the adjacent cart opaque while browsing.
const SIDE_ALPHA: f32 = 1.0;
const STAR_INSET: f32 = 5.0;

// Interface > Cart Shadow: the shadow is the cart's own outline, blurred,
// drawn a little lower and wider than the cart. How far it drops, as a share
// of the cart's height; how strong it is comes from the setting.
pub const DROP_DY: f32 = 0.025;
/// How much further it falls, as a share of the cart's height, once the cart
/// has left the shelf altogether (see `draw_selected_shadow`).
const LIFT_DROP: f32 = 0.08;

static SLACK: AtomicU32 = AtomicU32::new(0);

pub fn set_shelf_slack(px: f32) {
    SLACK.store(px.max(0.0).to_bits(), Ordering::Relaxed);
}

fn raise() -> f32 {
    f32::from_bits(SLACK.load(Ordering::Relaxed)) / 2.0
}

pub fn panel_middle_y() -> f32 {
    OUT_H as f32 / 2.0 + raise()
}

/// Where a cart of this height starts: in the middle of the room above the
/// bar, and never standing higher than a GBA cart does. The Arcade's, hardly
/// taller than one, stood 6% of the screen above it (Siham 2027-01-01).
pub fn rest_y(h: f32) -> f32 {
    let middle = (OUT_H as f32 - MOUTH_H - h) / 2.0;
    let on_the_gba_foot = (OUT_H + CART_H) as f32 / 2.0 - h;
    middle.max(on_the_gba_foot) - raise()
}

/// The foot of a cart of this height on a shelf with no slack.
pub(crate) fn level_foot(h: f32) -> f32 {
    foot_y(h) + raise()
}

pub fn foot_y(h: f32) -> f32 {
    rest_y(h) + h
}

/// Where a cart of this body stands. A NES / Super Nintendo / Mega Drive cart
/// stands on its system's own baseline, the foot of that system's usual
/// shell, so a US SNES, a Famicom or an EA cart lines up at the bottom with
/// the rest of its shelf instead of being centred on its own height.
pub fn body_foot_y(body: Body) -> f32 {
    let h = match body {
        Body::Home(m) => shelf_box(Body::Home(HomeMould::default_of(m.system()))).1,
        // A bigger cart stands on its shelf's own foot too.
        _ => shelf_box(body.base()).1,
    };
    foot_y(h)
}
const OMEGA: f32 = 16.0;
const PART: f32 = 130.0;
/// Least room between a side cart and the open core picker.
const CLEAR_GAP: f32 = 6.0;

const SLOTS: i32 = 3;

const REPEAT_DELAY_MS: Millis = 400;
const REPEAT_MS: [Millis; 4] = [110, 85, 65, 50];

/// Touch (Siham 2026-11-16): a fling's speed is lost at this rate a second.
/// 2.3 at first felt slow on a quick swipe (Siham, same night).
const COAST_FRICTION: f32 = 1.6;
/// A fling goes this much faster than the finger, as on a phone's lists.
const FLING_GAIN: f32 = 1.8;
/// Below this speed, in carts a second, a fling hands over to the spring
/// that settles the shelf on a cart, as the D-pad does.
const COAST_END: f32 = 3.0;
/// The fastest fling, in carts a second.
const COAST_MAX: f32 = 90.0;
/// A one-cart shelf only gives a little under the finger.
const LONE_GIVE: f32 = 0.25;

/// The carousel's feel, for a page that scrolls as it does (the shelves
/// page sideways, 3.0.1-beta13): the same spring, held-key pace and fling.
pub mod feel {
    pub const OMEGA: f32 = super::OMEGA;
    pub const REPEAT_DELAY_MS: super::Millis = super::REPEAT_DELAY_MS;
    pub const REPEAT_MS: [super::Millis; 4] = super::REPEAT_MS;
    pub const COAST_FRICTION: f32 = super::COAST_FRICTION;
    pub const FLING_GAIN: f32 = super::FLING_GAIN;
    /// In carts (here, columns) a second.
    pub const COAST_END: f32 = super::COAST_END;
    pub const COAST_MAX: f32 = super::COAST_MAX;
}

/// What moves the shelf: the spring (D-pad, and after touch), the finger,
/// or a fling coasting on.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Motion {
    Spring,
    Finger,
    Coast,
}

// A library update animates only the few on-screen copies, not the ROM list.
const ARRIVAL_S: f32 = 0.36;
const ARRIVAL_STAGGER_S: f32 = 0.03;
const ARRIVAL_MAX_S: f32 = 0.45;
/// How long a leaving cart fades before the others close in (slot.
/// original's 200 ms).
pub const REMOVE_FADE_S: f32 = 0.2;

struct ArrivalMotion {
    slot: i32,
    index: usize,
    dx: f32,
    dy: f32,
    opacity: f32,
    delay: f32,
}

struct ArrivalBatch {
    created: std::time::Instant,
    started: Option<std::time::Instant>,
    focus: usize,
    /// Its last motion's delay: the batch lasts that much longer.
    lag: f32,
    motions: Vec<ArrivalMotion>,
}

pub struct Shelf {
    pub carts: Vec<Cart>,
    pub index: usize,
    pub scroll: f32,
    letters_by_title: bool,
    faces: Vec<Option<TexId>>,
    // Two shared texture handles per cart at most; no per-cart shadow pixels.
    cast_shadows: Vec<[Option<CastShadow>; 2]>,
    shadow: Option<TexId>,
    gb_shadow: Option<TexId>,
    gbc_shadow: Option<TexId>,
    home_shadows: [Option<TexId>; HomeMould::ALL.len()],
    /// Active algorithm and compact-shadow intensity; handles share one cache.
    drop_shadow: f32,
    soft_cast: bool,
    shells: Vec<Body>,
    starred: Vec<bool>,
    star: Option<(TexId, f32, f32)>,
    /// Laid over the arcade carts whose marquee is off (`marquee::veil`).
    marquee_off: Option<TexId>,
    star_pulse: Option<(std::path::PathBuf,std::time::Instant)>,
    /// A cart's short move in place (beta19): its hop as it becomes a
    /// favourite, its fading into a ghost or back.
    effects: Vec<(std::path::PathBuf, CartFx, std::time::Instant)>,
    arrivals: Option<ArrivalBatch>,
    ride: f32,
    vel: f32,
    held: Option<(i32, Millis, usize)>,
    /// Up/Down repeat letter jumps like upstream Slot v1.7. Android drops
    /// framework key repeats; the native shelf clock owns this schedule.
    held_letter: Option<(i32, Millis, usize)>,
    /// A cart was taken out of the middle: the carts on its right start one
    /// place further right and slide into the gap (1 down to 0).
    closing: f32,
    motion: Motion,
    /// The coasting speed a finger caught: a new fling the same way adds
    /// to it, so swipe after swipe goes faster.
    carried: f32,
    /// Carts a library update changed (another title, label, code or
    /// colour) in the same plastic: their old face stays on screen until
    /// the new one is drawn, instead of a blank cart (no flash, beta19).
    restyled: Vec<usize>,
}

/// Seconds the carts on the right take to close a deleted cart's gap.
const CLOSE_S: f32 = 0.45;

impl Shelf {
    pub fn new(carts: Vec<Cart>) -> Self {
        Shelf {
            starred: vec![false; carts.len()],
            restyled: Vec::new(),
            star: None,
            marquee_off: None,
            star_pulse:None,
            effects: Vec::new(),
            arrivals:None,
            shells: carts.iter().map(body_of).collect(),
            home_shadows: [None; HomeMould::ALL.len()],
            drop_shadow: 0.0,
            soft_cast: true,
            faces: vec![None; carts.len()],
            cast_shadows: vec![[None; 2]; carts.len()],
            carts,
            index: 0,
            scroll: 0.0,
            letters_by_title: false,
            shadow: None,
            gb_shadow: None,
            gbc_shadow: None,
            ride: 0.0,
            vel: 0.0,
            held: None,
            held_letter: None,
            closing: 0.0,
            motion: Motion::Spring,
            carried: 0.0,
        }
    }

    /// Use the same alphabetic keys as Android's title-sorted library.
    /// Keep the original desktop/filename navigation for ordinary shelves.
    pub fn new_by_title(carts: Vec<Cart>) -> Self {
        let mut shelf = Self::new(carts);
        shelf.letters_by_title = true;
        shelf
    }

    fn letter_of(&self, cart: &Cart) -> char {
        slot_store::initial(if self.letters_by_title {
            cart.navigation_title()
        } else { &cart.stem })
    }

    pub fn selected_letter(&self) -> Option<char> {
        self.carts.get(self.index).map(|cart| self.letter_of(cart))
    }

    /// Takes cart `i` out: the cart on its right becomes the selected one
    /// and, with the others on that side, slides left into the gap. Returns
    /// the old and new index of every cart kept (for face caches).
    pub fn remove_closing(&mut self, i: usize) -> Vec<(usize, usize)> {
        if i >= self.carts.len() { return (0..self.carts.len()).map(|k| (k, k)).collect(); }
        self.arrivals=None;
        self.carts.remove(i);
        self.faces.remove(i);
        self.cast_shadows.remove(i);
        self.shells.remove(i);
        if i < self.starred.len() { self.starred.remove(i); }
        let n = self.carts.len();
        let moves = (0..=n).filter(|&old| old != i)
            .map(|old| (old, if old > i { old - 1 } else { old })).collect();
        self.select(if n == 0 || i < n { i.min(n.saturating_sub(1)) } else { 0 });
        self.release_hold();
        self.closing = if n > 1 { 1.0 } else { 0.0 };
        moves
    }

    /// The selected cart left in an update (hidden, taken out of its
    /// collection): the cart that took its place `i` is selected, it and
    /// those on its right sliding into the gap, as [remove_closing] (beta19).
    pub fn close_in_at(&mut self, i: usize) {
        let n = self.carts.len();
        if n == 0 { return; }
        self.select(if i < n { i } else { 0 });
        self.closing = if n > 1 { 1.0 } else { 0.0 };
    }

    /// Reorder the Recents rack without discarding reusable GPU faces or
    /// shadow handles. The returned old/new indices re-key Engine's bounded
    /// texture pool; removed ROM faces remain recyclable there.
    pub fn replace_carts_preserving_visuals(&mut self, carts: Vec<Cart>) -> Vec<(usize, usize)> {
        self.arrivals=None;
        let before = std::mem::replace(&mut self.carts, carts);
        let faces = std::mem::take(&mut self.faces);
        let casts = std::mem::take(&mut self.cast_shadows);
        let previously_selected = before.get(self.index).map(|c| c.rom.clone());
        self.faces = vec![None; self.carts.len()];
        self.cast_shadows = vec![[None; 2]; self.carts.len()];
        self.shells = self.carts.iter().map(body_of).collect();
        self.starred = vec![false; self.carts.len()];
        let mut moves = Vec::new();
        // Each cart's new place found at once (the first, if two share a
        // ROM): looking it up along the shelf cost 270 ms for 2000 carts.
        let places: std::collections::HashMap<&std::path::Path, usize> = self.carts.iter()
            .enumerate().rev().map(|(i, item)| (item.rom.as_path(), i)).collect();
        for (old, cart) in before.iter().enumerate() {
            if let Some(&new) = places.get(cart.rom.as_path()) {
                self.faces[new] = faces[old];
                self.cast_shadows[new] = casts[old];
                moves.push((old, new));
            }
        }
        // The selected cart gone (hidden, taken out): its right neighbour
        // takes its place, or the one on its left at the end (beta20).
        let old_index = self.index.min(before.len());
        let next = previously_selected
            .and_then(|rom| places.get(rom.as_path()).copied())
            .or_else(|| before.iter().skip(old_index + 1).chain(before[..old_index].iter().rev())
                .find_map(|c| places.get(c.rom.as_path()).copied()))
            .unwrap_or(0);
        self.select(next);
        self.release_hold();
        moves
    }

    /// A library update: the carts at their new places. A cart keeps its
    /// face when it is unchanged (same ROM, title, code, shell...), or
    /// changed in the same plastic ([take_restyled]: drawn again over it);
    /// the moves returned are those kept faces' old and new places.
    pub fn update_carts(&mut self, carts: Vec<Cart>) -> Vec<(usize, usize)> {
        self.update_carts_impl(carts,false)
    }

    /// A visible library scan/download: keep the selected ROM fixed, and
    /// animate only the on-screen new identities and their displaced neighbours.
    /// No deferred animation for off-screen carts or inactive shelves.
    pub fn update_carts_animated(&mut self,carts:Vec<Cart>)->Vec<(usize,usize)> {
        self.update_carts_impl(carts,true)
    }

    fn update_carts_impl(&mut self,carts:Vec<Cart>,animate:bool)->Vec<(usize,usize)> {
        let before = self.carts.clone();
        // Capture at most seven old positions, including any interrupted
        // arrival. Never allocate animation state proportional to library size.
        let old_focus = self.index;
        let old_poses: Vec<_> = if animate && !self.is_scrolling() {
            self.transition_poses().into_iter().filter_map(|(slot, i, mut rect)| {
                let (dx, dy, opacity) = self.arrival_visual(slot, i);
                rect[0] += dx;
                rect[1] += dy;
                visible_rect(rect).then_some((slot, i, rect, opacity))
            }).collect()
        } else { Vec::new() };
        let moves = self.replace_carts_preserving_visuals(carts);
        // Carts gone (ghosts leaving with the edit mode, games hidden): the
        // others slide into the gaps once the leaving ones have faded
        // (beta20, slot. original's fade then close). Reorders and metadata
        // refreshes stay instant. Avoid fighting an active drag or fling.
        let removed = moves.len() < before.len();
        let focus_gone = !moves.iter().any(|&(old, _)| old == old_focus);
        let close_delay = if removed && moves.len() >= self.carts.len() { REMOVE_FADE_S } else { 0.0 };
        if animate && !old_poses.is_empty() && (moves.len() < self.carts.len() || removed)
            && moves.iter().any(|&(old, new)| new == self.index && (old == old_focus || focus_gone)) {
            let mut motions = Vec::new();
            let mut arrivals = 0usize;
            let mut poses = self.transition_poses();
            poses.sort_by_key(|(slot, _, _)| (slot.abs(), *slot));
            for (slot, i, rect) in poses.into_iter().filter(|(_, _, rect)| visible_rect(*rect)) {
                // The middle cart stays, unless it is the neighbour taking
                // the place of one gone: it slides in too.
                if slot == 0 && !focus_gone { continue; }
                let old = moves.iter().find(|&&(_, new)| new == i).map(|&(old, _)| old);
                if let Some(old) = old {
                    // A tiny wrapping shelf may display several copies of
                    // the same ROM. Match the closest copy on the same side.
                    if let Some((_, _, from, opacity)) = old_poses.iter()
                        .filter(|(off, id, _, _)| *id == old
                            // The middle place is taken by a neighbour
                            // coming from either side.
                            && (slot == 0 || off.signum() == slot.signum()))
                        .min_by_key(|(off, _, _, _)| (*off - slot).abs()) {
                        let dx = from[0] + from[2] * 0.5 - rect[0] - rect[2] * 0.5;
                        let dy = from[1] - rect[1];
                        if dx.abs() > 0.5 || dy.abs() > 0.5 || *opacity < 0.99 {
                            motions.push(ArrivalMotion { slot, index: i, dx, dy,
                                opacity: *opacity, delay: close_delay });
                        }
                    }
                } else {
                    let delay = arrivals.min(3) as f32 * ARRIVAL_STAGGER_S;
                    arrivals += 1;
                    motions.push(ArrivalMotion { slot, index: i, dx: 0.0,
                        dy: (rect[3] * 0.05).min(10.0), opacity: 0.0, delay });
                }
            }
            if !motions.is_empty() {
                let lag = motions.iter().map(|m| m.delay).fold(0.0, f32::max);
                self.arrivals = Some(ArrivalBatch { created: std::time::Instant::now(),
                    started: None, focus: self.index, motions, lag });
            }
        }
        self.restyled.clear();
        let restyled = &mut self.restyled;
        let (faces, casts, carts) = (&mut self.faces, &mut self.cast_shadows, &self.carts);
        moves.into_iter().filter(|&(old, new)| {
            let (was, is) = (before.get(old), carts.get(new));
            if was == is { return true; }
            // The same plastic: its old face is kept, to be drawn again.
            if was.map(body_of) == is.map(body_of) && faces[new].is_some() {
                restyled.push(new);
                return true;
            }
            faces[new] = None;
            casts[new] = [None; 2];
            false
        }).collect()
    }

    /// The carts the last update changed whose old faces it kept: the
    /// caller draws each again over its old face.
    pub fn take_restyled(&mut self) -> Vec<usize> { std::mem::take(&mut self.restyled) }

    pub fn select(&mut self, i: usize) {
        self.index = i;
        self.scroll = i as f32;
        self.ride = i as f32;
        self.vel = 0.0;
    }

    /// What goes over the arcade carts that are not the chosen one.
    pub fn set_marquee_off(&mut self, tex: TexId) { self.marquee_off = Some(tex); }

    pub fn set_star(&mut self, tex: TexId, w: u32, h: u32) {
        self.star = Some((tex, w as f32, h as f32));
    }
    /// Whether the cart at `i` wears its favourite star.
    pub fn starred(&self, i: usize) -> bool {
        self.starred.get(i).copied().unwrap_or(false)
    }

    pub fn mark_starred(&mut self, mut is_favorite: impl FnMut(&Cart) -> bool) {
        self.starred = self.carts.iter().map(&mut is_favorite).collect();
    }

    pub fn pulse_favorite(&mut self,uri:&str) {
        self.star_pulse=Some((std::path::PathBuf::from(uri),std::time::Instant::now()));
    }

    /// `fx` on the cart at `rom`, from now (a new one replaces its last).
    pub fn play(&mut self, rom: &std::path::Path, fx: CartFx) {
        self.effects.retain(|(r, _, _)| r != rom);
        self.effects.push((rom.to_path_buf(), fx, std::time::Instant::now()));
    }

    /// Whether carts are sliding to new places (arrivals, gaps closing).
    pub fn has_motion(&self) -> bool { self.arrivals.is_some() }

    /// Whether some cart is still moving in place.
    pub fn playing(&self) -> bool {
        self.effects.iter().any(|(_, fx, at)| at.elapsed().as_secs_f32() < fx.seconds())
    }

    /// The cart at `i`: how far down it is drawn and how opaque, as a
    /// ghost (`ghost`) or not, with its effect if any.
    /// The effect playing on the cart at `i`, and for how long, if any.
    fn effect_of(&self, i: usize) -> Option<(CartFx, f32)> {
        let cart = self.carts.get(i)?;
        self.effects.iter().find(|(r, _, _)| *r == cart.rom).map(|(_, fx, at)| (*fx, at.elapsed().as_secs_f32()))
    }

    fn effect_at(&self, i: usize, ghost: bool) -> (f32, f32) {
        let rest = if ghost { GHOST_ALPHA } else { 1.0 };
        let Some(cart) = self.carts.get(i) else { return (0.0, rest) };
        let Some((_, fx, at)) = self.effects.iter().find(|(r, _, _)| *r == cart.rom) else { return (0.0, rest) };
        cart_fx(*fx, at.elapsed().as_secs_f32(), ghost)
    }

    fn favorite_scale(&self,i:usize)->f32 {
        self.star_pulse.as_ref().filter(|(uri,_)|self.carts.get(i).is_some_and(|c|&c.rom==uri))
            .map_or(1.0,|(_,at)|favorite_pulse(at.elapsed().as_secs_f32()/0.26))
    }

    /// Start on the first actually visible carousel frame. A stale batch
    /// is discarded rather than replayed when returning to an old shelf.
    pub fn begin_visible_arrivals(&mut self, visible: bool) {
        let invalid = self.arrivals.as_ref().is_some_and(|batch| {
            batch.focus != self.index || self.is_scrolling()
                || batch.started.is_none() && batch.created.elapsed().as_secs_f32() > 1.0
                || batch.started.is_some_and(|at| at.elapsed().as_secs_f32() >= ARRIVAL_MAX_S + batch.lag)
                || !visible && batch.started.is_some()
        });
        if invalid { self.arrivals = None; }
        if visible {
            if let Some(batch) = self.arrivals.as_mut() {
                batch.started.get_or_insert_with(std::time::Instant::now);
            }
        }
    }

    fn arrival_visual(&self, slot: i32, index: usize) -> (f32, f32, f32) {
        let Some(batch) = self.arrivals.as_ref().filter(|b| b.focus == self.index) else {
            return (0.0, 0.0, 1.0);
        };
        let Some(at) = batch.started else { return (0.0, 0.0, 1.0); };
        let Some(motion) = batch.motions.iter().find(|m| m.slot == slot && m.index == index) else {
            return (0.0, 0.0, 1.0);
        };
        let t = arrival_opacity((at.elapsed().as_secs_f32() - motion.delay) / ARRIVAL_S);
        (motion.dx * (1.0 - t), motion.dy * (1.0 - t),
            motion.opacity + (1.0 - motion.opacity) * t)
    }

    pub fn set_shadow(&mut self, face: TexId) {
        self.shadow = Some(face);
    }

    /// Interface > Cart Shadow's strength: 0.0 is off, 1.0 the strongest.
    pub fn set_drop_shadow(&mut self, strength: f32) {
        self.soft_cast = false;
        self.drop_shadow = strength.clamp(0.0, 1.0);
    }

    /// The public setting has one active algorithm: OFF, V6.5 (SOFT),
    /// or the contributor's original MEDIUM/STRONG drop shadows.
    pub fn set_cart_shadow_level(&mut self, level: u8) {
        self.set_drop_shadow(match level { 2 => 0.75, 3.. => 1.0, _ => 0.0 });
        self.soft_cast = level == 1;
    }

    pub fn shadow_kind(&self) -> Option<ShadowKind> {
        if self.soft_cast { Some(ShadowKind::Soft) }
        else if self.drop_shadow > 0.0 { Some(ShadowKind::Drop) }
        else { None }
    }

    /// The selected cart's shadow while the cart is away from its place on
    /// the shelf: lifted by a long press, or flying to or from Cart Studio.
    /// `shown` is 1.0 for the shelf's own shadow down to 0.0 for none, and the
    /// shadow falls further the less of it shows, as the cart rises.
    pub fn draw_selected_shadow(&self, rect: [f32; 4], shown: f32, alpha: f32, out: &mut Vec<Draw>) {
        let shown = shown.clamp(0.0, 1.0);
        let Some(shadow) = self.cast_shadow(self.index).filter(|_| shown > 0.0) else { return };
        out.push(shadow.shifted(LIFT_DROP * (1.0 - shown)).draw(
            rect[0], rect[1], rect[2], rect[3], alpha * shown));
    }

    pub fn set_gb_shadow(&mut self, shell: GbShell, face: TexId) {
        match shell {
            GbShell::Notched => self.gb_shadow = Some(face),
            GbShell::Rounded => self.gbc_shadow = Some(face),
        }
    }

    pub fn set_home_shadow(&mut self, mould: HomeMould, face: TexId) {
        self.home_shadows[mould.index()] = Some(face);
    }

    pub fn set_faces(&mut self, faces: Vec<TexId>) {
        self.cast_shadows.fill([None; 2]);
        let mut faces = faces.into_iter();
        for face in &mut self.faces {
            *face = faces.next();
        }
    }

    pub fn face(&self, i: usize) -> Option<TexId> {
        self.faces.get(i).copied().flatten()
    }

    /// Cart `i` as it is drawn now: its face, its silhouette until then.
    pub fn shown(&self, i: usize) -> Option<TexId> {
        self.face(i).or_else(|| self.silhouette(i))
    }

    /// Cart `i`'s silhouette, drawn while its face isn't ready.
    pub fn silhouette(&self, i: usize) -> Option<TexId> {
        let cart = self.carts.get(i)?;
        self.outline_of(self.shells.get(i).copied().unwrap_or_else(|| body_of(cart)))
    }

    /// A body's silhouette. A special cart's is its system's usual one, at
    /// its size: it only shows until the face is ready.
    fn outline_of(&self, body: Body) -> Option<TexId> {
        match body.base() {
            Body::Gb(GbShell::Notched) => self.gb_shadow,
            Body::Gb(GbShell::Rounded) => self.gbc_shadow,
            Body::Home(m) => self.home_shadows[m.index()],
            Body::Gba | Body::Special(_) => self.shadow,
        }
    }

    /// A shell edit updates both cached geometry and both shadow variants.
    /// Keep the face handle: Cart Studio updates that texture in place.
    pub fn refresh_cart_geometry(&mut self, i: usize) {
        if let Some(cart) = self.carts.get(i) {
            if let Some(body) = self.shells.get_mut(i) { *body = body_of(cart); }
            if let Some(shadow) = self.cast_shadows.get_mut(i) { *shadow = [None; 2]; }
        }
    }

    pub fn set_face(&mut self, i: usize, tex: TexId) -> Option<TexId> {
        if let Some(shadow) = self.cast_shadows.get_mut(i) { *shadow = [None; 2]; }
        self.faces.get_mut(i).and_then(|f| f.replace(tex))
    }

    pub fn take_face(&mut self, i: usize) -> Option<TexId> {
        if let Some(shadow) = self.cast_shadows.get_mut(i) { *shadow = [None; 2]; }
        self.faces.get_mut(i).and_then(Option::take)
    }

    pub fn set_render_shadow(&mut self, i: usize, kind: ShadowKind, shadow: CastShadow) {
        if let Some(at) = self.cast_shadows.get_mut(i) {
            at[kind.index()] = Some(shadow);
        }
    }

    pub fn set_cast_shadow(&mut self, i: usize, shadow: CastShadow) {
        self.set_render_shadow(i, ShadowKind::Soft, shadow);
    }

    pub fn cast_shadow(&self, i: usize) -> Option<CastShadow> {
        let kind = self.shadow_kind()?;
        // The precise V6.5 clear-shell contour is tied to the face.
        if kind == ShadowKind::Soft { self.face(i)?; }
        let shadow = self.cast_shadows.get(i)?[kind.index()]?;
        Some(shadow.scaled_alpha(match kind {
            ShadowKind::Soft => 1.0,
            ShadowKind::Drop => self.drop_shadow,
        }))
    }

    fn draw_cast(&self, i: usize, x: f32, y: f32, w: f32, h: f32, alpha: f32, out: &mut Vec<Draw>) {
        if let Some(shadow) = self.cast_shadow(i) {
            if alpha > 0.0 { out.push(shadow.draw(x, y, w, h, alpha)); }
        }
    }

    pub fn on_screen(&self) -> Vec<usize> {
        self.around(SLOTS)
    }

    /// The same front/left/right identities for every shelf, including the
    /// dynamic shelves. Shared by the tiles and their texture prefetch.
    pub fn showcase_indices(&self) -> Vec<usize> {
        let len = self.carts.len();
        if len == 0 { return Vec::new(); }
        let at = self.index.min(len - 1);
        match len {
            1 => vec![at],
            2 => vec![at, (at + 1) % 2],
            _ => vec![at, (at + len - 1) % len, (at + 1) % len],
        }
    }

    pub fn around(&self, radius: i32) -> Vec<usize> {
        let mut out = Vec::new();
        for step in 0..=radius {
            for off in [step, -step] {
                if let Some(i) = self.cart_at_offset(off) {
                    if !out.contains(&i) {
                        out.push(i);
                    }
                }
            }
        }
        out
    }

    pub fn find(&self, stem: &str) -> Option<(&Cart, Option<TexId>)> {
        let i = self.carts.iter().position(|c| c.stem == stem)?;
        Some((&self.carts[i], self.face(i)))
    }

    pub fn left(&mut self) {
        self.step(-1);
    }

    pub fn right(&mut self) {
        self.step(1);
    }

    pub fn jump_next_letter(&mut self) {
        self.jump(1);
    }

    pub fn jump_prev_letter(&mut self) {
        self.jump(-1);
    }

    fn start_of_letter(&self, from: usize) -> usize {
        let n = self.carts.len();
        let letter = self.letter_of(&self.carts[from]);
        let mut at = from;
        for _ in 0..n {
            let before = (at as i32 - 1).rem_euclid(n as i32) as usize;
            if self.letter_of(&self.carts[before]) != letter {
                break;
            }
            at = before;
        }
        at
    }

    fn jump(&mut self, dir: i32) {
        let n = self.carts.len();
        if n < 2 {
            return;
        }
        let wrap = |i: i32| i.rem_euclid(n as i32) as usize;
        let here = self.letter_of(&self.carts[self.index]);
        if self
            .carts
            .iter()
            .all(|c| self.letter_of(c) == here)
        {
            return;
        }
        let target = match dir > 0 {
            true => {
                let mut at = self.index;
                for _ in 0..n {
                    at = wrap(at as i32 + 1);
                    if self.letter_of(&self.carts[at]) != here {
                        break;
                    }
                }
                at
            }
            false => {
                let start = self.start_of_letter(self.index);
                match start == self.index {
                    true => self.start_of_letter(wrap(start as i32 - 1)),
                    false => start,
                }
            }
        };
        let ahead = (target as i32 - self.index as i32).rem_euclid(n as i32);
        let delta = match dir > 0 {
            true => ahead,
            false => ahead - n as i32,
        };
        self.index = target;
        self.ride += delta as f32;
        let to = self.scroll_target();
        self.scroll = to - (to - self.scroll).clamp(-1.0, 1.0);
    }

    pub fn hold_left(&mut self, now: Millis) {
        self.hold(-1, now);
    }

    pub fn hold_right(&mut self, now: Millis) {
        self.hold(1, now);
    }

    fn hold(&mut self, by: i32, now: Millis) {
        self.motion = Motion::Spring;
        self.held_letter = None;
        self.step(by);
        self.held = Some((by, now + REPEAT_DELAY_MS, 0));
    }

    pub fn hold_up(&mut self, now: Millis) {
        self.hold_letter(-1, now);
    }

    pub fn hold_down(&mut self, now: Millis) {
        self.hold_letter(1, now);
    }

    fn hold_letter(&mut self, by: i32, now: Millis) {
        self.motion = Motion::Spring;
        self.held = None;
        self.jump(by);
        self.held_letter = Some((by, now + REPEAT_DELAY_MS, 0));
    }

    pub fn release_up(&mut self) {
        self.release_letter(-1);
    }

    pub fn release_down(&mut self) {
        self.release_letter(1);
    }

    fn release_letter(&mut self, by: i32) {
        if matches!(self.held_letter, Some((held, _, _)) if held == by) {
            self.held_letter = None;
        }
    }

    pub fn release_left(&mut self) {
        self.release(-1);
    }

    pub fn release_right(&mut self) {
        self.release(1);
    }

    fn release(&mut self, by: i32) {
        if matches!(self.held, Some((held, _, _)) if held == by) {
            self.held = None;
        }
    }

    pub fn release_hold(&mut self) {
        self.held = None;
        self.held_letter = None;
    }

    /// Returns true only if a repeated UP/DOWN changed the selected letter.
    /// Horizontal repeats continue independently with their existing speed.
    pub fn tick(&mut self, now: Millis) -> bool {
        if let Some((by, due, fired)) = self.held_letter {
            if now >= due {
                let before = self.index;
                self.jump(by);
                let gap = REPEAT_MS[fired.min(REPEAT_MS.len() - 1)];
                self.held_letter = Some((by, now + gap, fired + 1));
                return self.index != before;
            }
            return false;
        }
        if let Some((by, due, fired)) = self.held {
            if now >= due {
                self.step(by);
                let gap = REPEAT_MS[fired.min(REPEAT_MS.len() - 1)];
                self.held = Some((by, now + gap, fired + 1));
            }
        }
        false
    }

    /// Glides `by` carts along, as a press would (beta20: the middle of a
    /// dropped group comes to the centre).
    pub fn glide(&mut self, by: i32) {
        self.release_hold();
        self.step(by);
    }

    fn step(&mut self, by: i32) {
        let n = self.carts.len();
        if n < 2 {
            return;
        }
        self.index = (self.index as i32 + by).rem_euclid(n as i32) as usize;
        self.ride += by as f32;
    }

    pub fn scroll_target(&self) -> f32 {
        let n = self.carts.len();
        if n == 0 {
            return 0.0;
        }
        let from = self.ride;
        let n = n as f32;
        from + (self.index as f32 - from + n / 2.0).rem_euclid(n) - n / 2.0
    }

    pub fn cart_at_offset(&self, off: i32) -> Option<usize> {
        let n = self.carts.len() as i32;
        if n == 0 {
            return None;
        }
        if n == 1 {
            return (off == 0).then_some(self.index);
        }
        Some((self.index as i32 + off).rem_euclid(n) as usize)
    }

    // Upstream slot. v1.7 positions a mixed GBA/GB/GBC rack by pairwise
    // widths. In particular, the GB/GBC shells are not as wide as GBA carts.
    fn slot_width(&self, slot: i32) -> (f32, bool) {
        match self.cart_at_offset(slot).map(|i| &self.carts[i]) {
            Some(cart) if cart.platform != Platform::Gba => (shelf_box_for(cart).0, false),
            _ => (CART_W as f32, true),
        }
    }

    fn pitch(&self, a: i32, u: f32) -> f32 {
        let ((wa, gba_a), (wb, gba_b)) =
            (self.slot_width(a), self.slot_width(a + 1));
        let (sa, sb) = (shrink(a as f32 - u), shrink((a + 1) as f32 - u));
        // Keep the original resting centre-to-neighbour gap, but use it
        // for every pair. The old gap doubled between two side carts.
        // Average the native widths for mixed collections, so swapping a
        // narrow and a wide cart cannot change their shared gap.
        let reference = if gba_a || gba_b { CART_W as f32 } else { (wa + wb) / 2.0 };
        let gap = reference * (1.0 - SIDE_SCALE) / 2.0;
        fit() * (wa * sa / 2.0 + gap + wb * sb / 2.0)
    }

    fn centre(&self, slot: i32) -> f32 {
        let u = self.scroll - self.scroll_target();
        let a = u.floor() as i32;
        let mut centre = out_w() as f32 / 2.0 - (u - a as f32) * self.pitch(a, u);
        if slot >= a {
            for s in a..slot { centre += self.pitch(s, u); }
        } else {
            for s in (slot..a).rev() { centre -= self.pitch(s, u); }
        }
        centre
    }

    /// Where the selected cart starts to move from: its left edge and its
    /// scale. Its own width, not its place's in the row (slot_width): a cart
    /// too tall for the shelf is drawn narrower than the usual one.
    pub fn selected_at(&self) -> (f32, f32) {
        let w = self.carts.get(self.index).map_or(CART_W as f32, |cart| shelf_box_for(cart).0);
        let scale = fit() * shrink(self.scroll_target() - self.scroll);
        (self.centre(0) - w * scale / 2.0, scale)
    }

    /// The top of this shelf's tallest cart at rest: a line that does not
    /// move while the shelf scrolls (the selection title sits above it).
    pub fn rest_top(&self) -> Option<f32> {
        self.carts.iter().enumerate().map(|(i, cart)| {
            let body = self.shells.get(i).copied().unwrap_or_else(|| body_of(cart));
            body_foot_y(body) - shelf_box_for(cart).1 * fit()
        }).reduce(f32::min)
    }

    /// Where the selected cart is drawn now: x, y, w, h.
    /// Where `cart` would rest in the middle of this shelf, at the size the
    /// shelf gives its kind of cart: a cart coming in from elsewhere (cart
    /// share) is sized as it will be drawn.
    pub fn resting_rect_for(&self, cart: &Cart) -> (f32, f32, f32, f32) {
        let (cw, ch) = shelf_box_for(cart);
        let (w, h) = (cw * fit(), ch * fit());
        (self.centre(0) - w / 2.0, body_foot_y(body_of(cart)) - h, w, h)
    }

    pub fn selected_rect(&self) -> Option<(f32, f32, f32, f32)> {
        let cart = self.carts.get(self.index)?;
        let offset = self.scroll_target() - self.scroll + self.shift(0);
        let scale = fit() * shrink(offset);
        let (cw, ch) = shelf_box_for(cart);
        let (w, h) = (cw * scale, ch * scale);
        let body = self.shells.get(self.index).copied().unwrap_or_else(|| body_of(cart));
        Some((self.centre(0) - w / 2.0, body_foot_y(body) - h, w, h))
    }

    /// Which way the shelf is going: +1 towards the next carts, -1 towards
    /// the previous ones, 0 at rest. The held D-pad's way first.
    pub fn heading(&self) -> i32 {
        if let Some((by, _, _)) = self.held { return by.signum(); }
        let ahead = self.scroll_target() - self.scroll;
        if ahead.abs() > 0.03 { ahead.signum() as i32 }
        else if self.vel.abs() > 0.05 { self.vel.signum() as i32 }
        else { 0 }
    }

    /// The carts about to come on screen, the way the shelf is going
    /// (nearest first): [count] past the last one on screen.
    pub fn coming(&self, count: i32) -> Vec<usize> {
        let way = self.heading();
        if way == 0 || self.carts.len() <= (2 * SLOTS + 1) as usize { return Vec::new(); }
        let on = self.on_screen();
        (SLOTS + 1..=SLOTS + count).filter_map(|k| self.cart_at_offset(way * k))
            .filter(|i| !on.contains(i)).collect()
    }

    /// True while spring-driven shelf scrolling is visibly in flight.
    pub fn is_scrolling(&self) -> bool {
        (self.scroll_target()-self.scroll).abs()>0.03 || self.vel.abs()>0.05 || self.closing > 0.0
            || self.motion != Motion::Spring
    }

    /// Screen pixels from one cart to the next, where the shelf is now.
    fn pixels_per_cart(&self) -> f32 {
        let u = self.scroll - self.scroll_target();
        self.pitch(u.floor() as i32, u).max(1.0)
    }

    /// A finger is on the shelf: it stops any motion and holds the carts.
    pub fn grab(&mut self) {
        self.held = None;
        self.held_letter = None;
        self.carried = if self.motion == Motion::Coast { self.vel } else { 0.0 };
        self.motion = Motion::Finger;
        self.vel = 0.0;
    }

    /// The finger moved `dx` screen pixels: the carts follow it exactly, and
    /// the cart nearest the centre becomes the selected one as it passes.
    pub fn drag_by(&mut self, dx: f32) {
        if self.motion != Motion::Finger { self.grab(); }
        let by = dx / self.pixels_per_cart();
        if self.carts.len() < 2 {
            let target = self.scroll_target();
            self.scroll = target + (self.scroll - target - by * LONE_GIVE).clamp(-0.3, 0.3);
            return;
        }
        self.scroll -= by;
        self.follow();
    }

    /// The finger left at `speed` screen pixels a second: a quick one coasts
    /// on and slows down, then the spring settles on a cart in the same way
    /// as after the D-pad.
    pub fn let_go(&mut self, speed: f32) {
        if self.motion != Motion::Finger { return; }
        let mut speed = if self.carts.len() < 2 { 0.0 }
            else { -speed * FLING_GAIN / self.pixels_per_cart() };
        if speed.abs() > COAST_END && speed * self.carried > 0.0 { speed += self.carried; }
        self.carried = 0.0;
        let speed = speed.clamp(-COAST_MAX, COAST_MAX);
        self.vel = speed;
        if speed.abs() > COAST_END {
            self.motion = Motion::Coast;
        } else {
            self.settle();
        }
    }

    /// Takes the cart `by` places away to the centre, as the D-pad would.
    pub fn go_by(&mut self, by: i32) {
        self.motion = Motion::Spring;
        self.step(by);
    }

    /// Hands over to the spring, on the cart it would come to rest on.
    fn settle(&mut self) {
        self.motion = Motion::Spring;
        if self.carts.len() < 2 { return; }
        let land = self.scroll - self.scroll_target() + self.vel / OMEGA;
        let by = land.round() as i32;
        if by != 0 { self.step(by); }
    }

    /// The selected cart is the one nearest the centre.
    fn follow(&mut self) {
        if self.carts.len() < 2 { return; }
        while self.scroll - self.scroll_target() > 0.5 { self.step(1); }
        while self.scroll - self.scroll_target() < -0.5 { self.step(-1); }
    }

    /// Which cart is under (`x`, `y`), as places from the selected one.
    /// How far apart two carts' places are, for a finger's steps.
    pub fn slot_spacing(&self) -> f32 {
        (self.centre(1) - self.centre(0)).abs()
    }

    pub fn cart_under(&self, x: f32, y: f32) -> Option<i32> {
        let target = self.scroll_target();
        let order: [i32; 7] = [0, -1, 1, -2, 2, -3, 3];
        order.into_iter().filter(|s: &i32| s.abs() <= SLOTS).find(|&slot| {
            let Some(i) = self.cart_at_offset(slot) else { return false };
            if slot != 0 && self.carts.len() < 2 { return false; }
            let cart = &self.carts[i];
            let shift = self.shift(slot);
            let offset = target + slot as f32 - self.scroll + shift;
            let scale = fit() * shrink(offset);
            let (cw, ch) = shelf_box_for(cart);
            let (w, h) = (cw * scale, ch * scale);
            let centre = if shift > 0.0 {
                let (here, next) = (self.centre(slot), self.centre(slot + 1));
                here + (next - here) * shift
            } else { self.centre(slot) };
            let body = self.shells.get(i).copied().unwrap_or_else(|| body_of(cart));
            let foot = body_foot_y(body);
            // A little room around each cart, so a tap on its edge counts.
            const ROOM: f32 = 12.0;
            (centre - w / 2.0 - ROOM..=centre + w / 2.0 + ROOM).contains(&x)
                && (foot - h - ROOM..=foot + ROOM).contains(&y)
        })
    }

    /// How far right of their place the carts at and after the selected one
    /// are drawn, in places, while a gap closes.
    fn shift(&self, slot: i32) -> f32 {
        if slot < 0 || self.closing <= 0.0 { return 0.0; }
        let t = 1.0 - self.closing;
        1.0 - t * t * (3.0 - 2.0 * t)
    }

    pub fn update(&mut self, dt: f32) {
        self.closing = (self.closing - dt / CLOSE_S).max(0.0);
        if self.star_pulse.as_ref().is_some_and(|(_,at)|at.elapsed().as_secs_f32()>=0.26){self.star_pulse=None;}
        self.effects.retain(|(_, fx, at)| at.elapsed().as_secs_f32() < fx.seconds());
        if self.arrivals.as_ref().is_some_and(|b| b.started.is_some_and(|at|
            at.elapsed().as_secs_f32() >= ARRIVAL_MAX_S + b.lag)) { self.arrivals = None; }
        match self.motion {
            Motion::Finger => { self.vel = 0.0; return; }
            Motion::Coast => {
                self.vel *= (-COAST_FRICTION * dt).exp();
                self.scroll += self.vel * dt;
                self.follow();
                if self.vel.abs() <= COAST_END { self.settle(); }
                return;
            }
            Motion::Spring => {}
        }
        let accel = -2.0 * OMEGA * self.vel - OMEGA * OMEGA * (self.scroll - self.scroll_target());
        self.vel += accel * dt;
        self.scroll += self.vel * dt;
    }

    pub fn draw(&self, shake: f32, out: &mut Vec<Draw>) {
        self.draw_row(None, shake, 0.0, 1.0, out);
        draw_empty_slot(out);
    }

    /// The selected cart alone, whole, within `width` x `height` and centred on
    /// (`cx`, `cy`): the closed RG Rotate's cover (Siham 2026-11-14).
    /// `lift` 0 leaves it where the shelf draws it, 1 has it centred.
    /// Where draw_selected_centred puts the selected cart once lifted:
    /// (x, y, w, h).
    pub fn selected_centred_box(&self, cx: f32, cy: f32, width: f32, height: f32)
        -> Option<(f32, f32, f32, f32)> {
        let cart = self.carts.get(self.index)?;
        let (cw, ch) = shelf_box_for(cart);
        let k = (height / ch.max(1.0)).min(width / cw.max(1.0));
        let (w, h) = (cw * k, ch * k);
        Some((cx - w / 2.0, cy - h / 2.0, w, h))
    }

    pub fn draw_selected_centred(&self, cx: f32, cy: f32, width: f32, height: f32,
                                 lift: f32, alpha: f32, out: &mut Vec<Draw>) {
        let Some(cart) = self.carts.get(self.index) else { return };
        let (cw, ch) = shelf_box_for(cart);
        let k = (height / ch.max(1.0)).min(width / cw.max(1.0));
        let (w, h) = (cw * k, ch * k);
        let (x, y) = (cx - w / 2.0, cy - h / 2.0);
        let lift = lift.clamp(0.0, 1.0);
        let lift = lift * lift * (3.0 - 2.0 * lift);
        let (x, y, w, h) = match self.selected_rect() {
            Some((x0, y0, w0, h0)) if lift < 1.0 => {
                let mix = |a: f32, b: f32| a + (b - a) * lift;
                (mix(x0, x), mix(y0, y), mix(w0, w), mix(h0, h))
            }
            _ => (x, y, w, h),
        };
        let body = self.shells.get(self.index).copied().unwrap_or_else(|| body_of(cart));
        let backing = self.outline_of(body);
        self.draw_cast(self.index, x, y, w, h, alpha, out);
        out.push(match self.face(self.index).or(backing) {
            Some(tex) => Draw::Tex { x, y, w, h, tex, alpha },
            None => Draw::Rect { x, y, w, h, colour: [0.14, 0.14, 0.16, alpha] },
        });
    }

    /// The selected cart alone at (x, y, w, h): lifted by a long press, or
    /// on its way to or from Cart Studio (Siham 2026-11-17).
    pub fn draw_selected_at(&self, x: f32, y: f32, w: f32, h: f32, alpha: f32, out: &mut Vec<Draw>) {
        let Some(cart) = self.carts.get(self.index) else { return };
        let body = self.shells.get(self.index).copied().unwrap_or_else(|| body_of(cart));
        let backing = self.outline_of(body);
        // The caller supplies the fading shadow for the lifted cart.
        out.push(match self.face(self.index).or(backing) {
            Some(tex) => Draw::Tex { x, y, w, h, tex, alpha },
            None => Draw::Rect { x, y, w, h, colour: [0.14, 0.14, 0.16, alpha] },
        });
    }

    pub fn draw_row(
        &self,
        hidden: Option<&str>,
        shake: f32,
        recede: f32,
        dim: f32,
        out: &mut Vec<Draw>,
    ) {
        self.draw_row_clear_of(hidden, shake, recede, dim, None, out);
    }

    /// `draw_row`, with the side carts kept out of the screen columns
    /// `clear` (the core picker's span). On the KONKR they already are; on
    /// a narrower screen they are pushed out further as the picker opens.
    pub fn draw_row_clear_of(
        &self,
        hidden: Option<&str>,
        shake: f32,
        recede: f32,
        dim: f32,
        clear: Option<[f32; 2]>,
        out: &mut Vec<Draw>,
    ) {
        self.draw_row_filtered(hidden,shake,recede,dim,clear,&[],None,&[],&[],&[],None,0,0.0,out);
    }

    /// Exact resting row geometry, by offset and cart identity. A two-cart
    /// carousel may show the same cart on both sides; keep the offset.
    pub fn transition_poses(&self) -> Vec<(i32,usize,[f32;4])> {
        let target=self.scroll_target();
        (-SLOTS..=SLOTS).filter_map(|slot| {
            let i=self.cart_at_offset(slot)?;
            let shift=self.shift(slot);
            let scale=fit()*shrink(target+slot as f32-self.scroll+shift);
            let (cw,ch)=shelf_box_for(&self.carts[i]);
            let (w,h)=(cw*scale,ch*scale);
            let centre=if shift>0.0 {
                let (a,b)=(self.centre(slot),self.centre(slot+1));
                a+(b-a)*shift
            } else {self.centre(slot)};
            let body=self.shells.get(i).copied().unwrap_or_else(||body_of(&self.carts[i]));
            Some((slot,i,[centre-w/2.0,body_foot_y(body)-h,w,h]))
        }).collect()
    }

    /// A tile does not display a favorite star. Fade the original star
    /// into its real carousel position during the handoff.
    pub fn draw_transition_star(&self,slot:i32,[x,y,w,_]:[f32;4],alpha:f32,out:&mut Vec<Draw>) {
        if alpha<=0.0 {return;}
        let Some(i)=self.cart_at_offset(slot) else {return;};
        let Some((tex,sw,sh))=self.star else {return;};
        if self.starred.get(i)!=Some(&true) {return;}
        let cart=&self.carts[i];
        let (lx,ly,lw,_)=label_rect(cart);
        let scale=w/crate::cart::body_box(body_of(cart)).0 as f32;
        let pulse=self.favorite_scale(i);
        let (sw,sh)=(sw*pulse,sh*pulse);
        out.push(Draw::Tex {
            x:(x+(lx+lw) as f32*scale-sw-STAR_INSET).round(),
            y:(y+ly as f32*scale+STAR_INSET).round(),
            w:sw,h:sh,tex,alpha,
        });
    }

    /// A morph owns the skipped copies and their cast shadows. Draw every
    /// other cart normally, including stars and loading silhouettes.
    pub fn draw_row_except(&self,skip:&[i32],dim:f32,out:&mut Vec<Draw>) {
        self.draw_row_filtered(None,0.0,0.0,dim,None,skip,None,&[],&[],&[],None,0,0.0,out);
    }

    /// Same geometry, cache and materials as the resting carousel. Only
    /// the selected cart turns; its label star and cast shadow follow it.
    pub fn draw_row_editing(&self, turn: f32, neighbor_dim: f32, dim: f32, out: &mut Vec<Draw>) {
        self.draw_row_filtered(None,0.0,0.0,dim,None,&[],Some((turn,neighbor_dim)),&[],&[],&[],None,0,0.0,out);
    }

    /// The edit mode (beta17): each cart's sway, the marked ones raised,
    /// hidden ones (ghosts) see-through. `fan`: the carts after the middle
    /// one moved with it, fanned behind it, the row closing up after them
    /// (beta17.1).
    /// `around`: how far the carts around the middle one (and its fan) sit
    /// off their places, a finger moving them (beta18).
    pub fn draw_row_edit(&self,turns:&[(usize,f32)],raised:&[usize],ghosts:&[usize],badge:Option<(TexId,f32,f32)>,
        fan:usize,around:f32,dim:f32,out:&mut Vec<Draw>) {
        self.draw_row_filtered(None,0.0,0.0,dim,None,&[],None,turns,raised,ghosts,badge,fan,around,out);
    }

    fn draw_row_filtered(&self,hidden:Option<&str>,shake:f32,recede:f32,dim:f32,
        clear:Option<[f32;2]>,skip:&[i32],editing:Option<(f32,f32)>,turns:&[(usize,f32)],
        raised:&[usize],ghosts:&[usize],badge:Option<(TexId,f32,f32)>,fan:usize,around:f32,out:&mut Vec<Draw>) {
        let recede = recede.clamp(0.0, 1.0);
        let dim = dim.clamp(0.0, 1.0);
        let target = self.scroll_target();
        // The hidden cart is the one in the middle: its twin with the same
        // name beside it (Game.zip and Game.sfc) stays on the shelf. Only a
        // hidden cart not in the middle is looked for by its name.
        let middle = self.cart_at_offset(0)
            .is_some_and(|i| hidden == Some(self.carts[i].stem.as_str()));
        // Shadows go under every cart: gathered here (no allocation), then
        // put in front of the row's draws.
        let row_start = out.len();
        let mut shadows = [Draw::Game; (2 * SLOTS + 1) as usize + MAX_FAN];
        let mut shadow_count = 0;
        // A fan: the followers drawn first (behind the middle cart, the far
        // ones first), then the middle one, then the row after them.
        let fan = fan.min(MAX_FAN) as i32;
        let mut slots = [0i32; (2 * SLOTS + 1) as usize + MAX_FAN];
        let mut count = 0;
        for slot in (-SLOTS..0).chain((1..=fan).rev()).chain(std::iter::once(0)).chain(fan + 1..=SLOTS + fan) {
            slots[count] = slot;
            count += 1;
        }
        for &slot in &slots[..count] {
            if skip.contains(&slot) {continue;}
            let Some(i) = self.cart_at_offset(slot) else {
                continue;
            };
            let follower = fan > 0 && (1..=fan).contains(&slot);
            let real_slot = slot;
            // Where it is drawn: followers on the middle cart, the rest
            // closed up after them.
            let slot = if follower { 0 } else if fan > 0 && slot > fan { slot - fan } else { slot };
            let cart = &self.carts[i];
            if hidden == Some(cart.stem.as_str()) && (!middle || slot == 0) {
                continue;
            }
            let shift = self.shift(slot);
            let offset = target + slot as f32 - self.scroll + shift;
            let t = offset.abs().min(1.0);
            let scale = fit() * shrink(offset);
            let alpha = (1.0 + (SIDE_ALPHA - 1.0) * t) * (1.0 - recede);
            let (cw, ch) = shelf_box_for(cart);
            // Followers fan on both sides of the middle one, one to the
            // right, one to the left, and so on (beta20, as slot. original).
            let (side, rank) = if follower { (if real_slot % 2 == 1 { 1.0 } else { -1.0 }, ((real_slot + 1) / 2) as f32) } else { (0.0, 0.0) };
            let fanned = if follower { 1.0 - 0.05 * rank } else { 1.0 };
            let (w, h) = (cw * scale * fanned, ch * scale * fanned);
            let away = offset.signum() * (1.0 + offset.abs());
            let centre = if shift > 0.0 {
                let (here, next) = (self.centre(slot), self.centre(slot + 1));
                here + (next - here) * shift
            } else { self.centre(slot) };
            let mut x = centre - w / 2.0 + away * PART * recede
                + if follower { side * rank * w * 0.16 } else { 0.0 }
                + if slot != 0 { around } else { 0.0 };
            if let Some([left, right]) = clear {
                if offset < 0.0 {
                    x -= (x + w - (left - CLEAR_GAP)).max(0.0);
                } else if offset > 0.0 {
                    x += (right + CLEAR_GAP - x).max(0.0);
                }
            }
            let (dx, dy, arrival) = if hidden.is_none() && recede == 0.0 && clear.is_none() {
                self.arrival_visual(slot, i)
            } else { (0.0, 0.0, 1.0) };
            x += dx;
            if x + w <= 0.0 || x >= out_w() as f32 || alpha <= 0.0 {
                continue;
            }
            let x = x + shake;
            let body = self.shells.get(i).copied().unwrap_or_else(|| body_of(cart));
            let lift = (h * 0.07).min(EDIT_RAISE) * raise_mix(self.effect_of(i), raised.contains(&i));
            let y = body_foot_y(body) - h + dy - lift;
            let ghost = ghosts.contains(&i);
            let (fx_dy, see) = self.effect_at(i, ghost);
            let y = y + fx_dy;
            // A cart fading into a ghost or back is see-through as one.
            let ghost = ghost || see < 1.0;
            // Its crossed-eye mark comes and goes with the fade, opaque.
            let marked = ((1.0 - see) / (1.0 - GHOST_ALPHA)).clamp(0.0, 1.0);
            let solid = alpha;
            let alpha = alpha * see;
            let (turn, neighbor) = editing.unwrap_or((0.0,1.0));
            let turn = turns.iter().find(|(index,_)|*index==i).map(|(_,turn)|*turn)
                .unwrap_or(if slot==0{turn}else{0.0})
                + if follower { side * 0.11 * rank } else { 0.0 };
            let dim = if slot == 0 { dim } else { dim * neighbor };
            let centre = (x+w/2.0,y+h/2.0);
            let cart_draw_start = out.len();
            if self.shadow_kind().is_some() {
                if let Some(shadow) = self.cast_shadow(i).filter(|_| shadow_count < shadows.len()) {
                    shadows[shadow_count] = edit_turn(shadow.draw(x, y, w, h, alpha * dim * arrival), centre, turn);
                    shadow_count += 1;
                }
            }
            let backing = self.outline_of(body);
            // The old silhouette backing is a loading placeholder, not a
            // second GB/GBC shell. During picker recession its slightly
            // different contour showed as a black outline. Clear plastic
            // must also fade as one composed face, never over a black mask.
            if alpha < 1.0 && !ghost && self.face(i).is_some()
                && !matches!(body, Body::Gb(_) | Body::Special(_)) && !crate::is_clear(cart) {
                if let Some(tex) = backing {
                    out.push(Draw::Tex {
                        x, y, w, h, tex, alpha: recede_alpha(alpha)*arrival,
                    });
                }
            }
            // Never show the old bright solid-colour placeholder. A cartridge
            // awaiting its PNG uses the original GBA/GB/GBC silhouette instead.
            out.push(match self.face(i) {
                Some(tex) => Draw::Tex {
                    x, y, w, h, tex, alpha: alpha * dim * arrival,
                },
                None => match backing {
                    Some(tex) => Draw::Tex {
                        x, y, w, h, tex, alpha: alpha * dim * arrival,
                    },
                    None => Draw::Rect {
                        x, y, w, h, colour: [0.14, 0.14, 0.16, alpha * dim * arrival],
                    },
                },
            });
            // The chosen arcade cart's marquee is lit, the others' are off:
            // it comes on as its cart comes to the middle.
            if let (Body::Home(HomeMould::Arcade), Some(tex), true, true) =
                (body, self.marquee_off, cart.label.is_some(), self.face(i).is_some()) {
                let off = alpha * dim * arrival * t;
                if off > 0.0 { out.push(Draw::Tex { x, y, w, h, tex, alpha: off }); }
            }
            // Faithful original v1.7 pixel-star with label-relative geometry.
            // A star going away shrinks out (beta20).
            let unstar = match self.effect_of(i) { Some((CartFx::Unstar, t)) => unstar_scale(t), _ => None };
            let star_on = self.starred.get(i) == Some(&true) || unstar.is_some();
            if let (true, Some((tex, sw, sh))) = (star_on, self.star) {
                let (lx, ly, lw, _) = label_rect(cart);
                let k = shelf_grow(body);
                let (lx, ly, lw) = (lx as f32 * k, ly as f32 * k, lw as f32 * k);
                let pulse=unstar.unwrap_or_else(||self.favorite_scale(i));
                let (sw,sh)=(sw*pulse,sh*pulse);
                out.push(Draw::Tex {
                    x: (x + (lx + lw) * scale - sw - STAR_INSET).round(),
                    y: (y + ly * scale + STAR_INSET).round(),
                    w: sw, h: sh, tex, alpha: alpha * dim * arrival,
                });
            }
            if let (true, Some((tex, bw, bh))) = (marked > 0.0, badge) {
                out.push(Draw::Tex {
                    x: (x + w - bw * 0.6).round(), y: (y - bh * 0.4).round(),
                    w: bw, h: bh, tex, alpha: solid * marked * dim * arrival,
                });
            }
            if turn != 0.0 {
                for draw in &mut out[cart_draw_start..] { *draw = edit_turn(*draw,centre,turn); }
            }
        }
        if shadow_count > 0 {
            out.splice(row_start..row_start, shadows[..shadow_count].iter().copied());
        }
    }
}

/// A cart's short move in place (beta19), in slot. original's manner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CartFx {
    /// Made a favourite: a 5 px hop while its star pops.
    Hop,
    /// Hidden while editing: it sinks 6 px and back, fading to a ghost.
    ToGhost,
    /// Shown again: it rises 8 px and settles, opaque again.
    FromGhost,
    /// Marked in the edit mode: it rises to its raised place in 120 ms.
    Raise,
    /// Unmarked: it comes back down in 120 ms.
    Lower,
    /// No longer a favourite: its star shrinks away (200 ms).
    Unstar,
}

impl CartFx {
    pub fn seconds(self) -> f32 {
        match self {
            CartFx::Hop => 0.22, CartFx::ToGhost => 0.2, CartFx::FromGhost => 0.26,
            CartFx::Raise | CartFx::Lower => 0.12, CartFx::Unstar => 0.2,
        }
    }
}

/// Where `fx` puts a cart `t` seconds in (down in pixels, opacity): back
/// at its rest (ghost or not) at the end.
pub fn cart_fx(fx: CartFx, t: f32, ghost: bool) -> (f32, f32) {
    let u = (t / fx.seconds()).clamp(0.0, 1.0);
    let out = 1.0 - (1.0 - u).powi(3);
    let arc = (u * std::f32::consts::PI).sin();
    let rest = if ghost { GHOST_ALPHA } else { 1.0 };
    match fx {
        CartFx::Hop => {
            let hop = ((t - 0.04) / 0.18).clamp(0.0, 1.0);
            (-5.0 * (hop * std::f32::consts::PI).sin(), rest)
        }
        CartFx::ToGhost => (6.0 * arc, 1.0 + (GHOST_ALPHA - 1.0) * out),
        CartFx::FromGhost => (-8.0 * arc, GHOST_ALPHA + (1.0 - GHOST_ALPHA) * out),
        // Their motion is the raise's and the star's own (raise_at, star_at).
        CartFx::Raise | CartFx::Lower | CartFx::Unstar => (0.0, rest),
    }
}

/// How far up a cart is between its rest and its raised place (0 to 1),
/// marked (`raised`) or not, `fx` `t` seconds in if any.
pub fn raise_mix(fx: Option<(CartFx, f32)>, raised: bool) -> f32 {
    let ease = |t: f32| { let u = (t / 0.12).clamp(0.0, 1.0); 1.0 - (1.0 - u).powi(3) };
    match fx {
        Some((CartFx::Raise, t)) => ease(t),
        Some((CartFx::Lower, t)) => 1.0 - ease(t),
        _ => if raised { 1.0 } else { 0.0 },
    }
}

/// The star of a cart no longer a favourite, `t` seconds in: a slight
/// swell, then gone (None once it is).
pub fn unstar_scale(t: f32) -> Option<f32> {
    let u = (t / 0.2).clamp(0.0, 1.0);
    if u >= 1.0 { return None; }
    Some(if u < 0.3 { 1.0 + 0.15 * u / 0.3 } else { 1.15 * (1.0 - (1.0 - (1.0 - (u - 0.3) / 0.7).powi(3))) })
}

/// The most carts fanned behind a moved one; more stay out of sight.
pub const MAX_FAN: usize = 6;
/// A hidden game shown while editing: see-through (beta17).
pub const GHOST_ALPHA: f32 = 0.38;
/// How far a marked cart rises in the edit mode, at most (beta17.1: the
/// title above stays clear of it).
pub const EDIT_RAISE: f32 = 10.0;

// Draw::Turned rotates around each sprite's centre. Move its centre about
// the cartridge's pivot first, so the favorite star and shadow do not drift.
fn edit_turn(draw: Draw, (cx,cy):(f32,f32), turn:f32) -> Draw {
    if turn == 0.0 { return draw; }
    match draw {
        Draw::Tex { x,y,w,h,tex,alpha } => {
            let dx=x+w/2.0-cx;
            let dy=y+h/2.0-cy;
            let (sin,cos)=turn.sin_cos();
            Draw::Turned { x:cx+dx*cos-dy*sin-w/2.0,
                y:cy+dx*sin+dy*cos-h/2.0,w,h,tex,alpha,turn }
        }
        _ => draw,
    }
}

/// Narrower screens than the KONKR's 3:2 (4:3, the Retroid Pocket Classic)
/// show the rack a little smaller, so the side carts keep their room.
pub(crate) fn fit() -> f32 {
    (out_w() as f32 / slot_gfx::BASE_W as f32).clamp(0.85, 1.0)
}

fn shrink(offset: f32) -> f32 {
    1.0 + (SIDE_SCALE - 1.0) * offset.abs().min(1.0)
}

fn favorite_pulse(t:f32)->f32 {
    1.0+0.25*(std::f32::consts::PI*t.clamp(0.0,1.0)).sin()
}

fn visible_rect([x, y, w, h]: [f32; 4]) -> bool {
    x + w > 0.0 && x < out_w() as f32 && y + h > 0.0 && y < OUT_H as f32
}

fn arrival_opacity(t:f32)->f32 {
    let t=t.clamp(0.0,1.0);
    1.0 - (1.0 - t).powi(3)
}

#[cfg(test)]
#[test]
fn each_cart_effect_ends_where_the_cart_rests() {
    for fx in [CartFx::Hop, CartFx::ToGhost, CartFx::FromGhost] {
        let (dy, _) = cart_fx(fx, fx.seconds(), false);
        assert!(dy.abs() < 0.01, "{fx:?} lands back in place");
    }
    assert_eq!(cart_fx(CartFx::ToGhost, 0.0, true), (0.0, 1.0));
    assert!((cart_fx(CartFx::ToGhost, 1.0, true).1 - GHOST_ALPHA).abs() < 0.001);
    assert!((cart_fx(CartFx::FromGhost, 0.0, false).1 - GHOST_ALPHA).abs() < 0.001);
    assert_eq!(cart_fx(CartFx::FromGhost, 1.0, false).1, 1.0);
    assert!(cart_fx(CartFx::Hop, 0.13, false).0 < -4.0, "the hop goes up");
    assert_eq!(raise_mix(Some((CartFx::Raise, 0.0)), true), 0.0);
    assert_eq!(raise_mix(Some((CartFx::Raise, 0.2)), true), 1.0);
    assert_eq!(raise_mix(Some((CartFx::Lower, 0.2)), false), 0.0);
    assert_eq!(raise_mix(None, true), 1.0);
    assert!(unstar_scale(0.05).unwrap() > 1.0);
    assert!(unstar_scale(0.199).unwrap() < 0.01);
    assert!(unstar_scale(0.2).is_none());
}

#[cfg(test)]
#[test]
fn shelf_visual_feedback_is_bounded_and_restores_the_original_appearance() {
    assert_eq!(favorite_pulse(0.0),1.0);
    assert_eq!(favorite_pulse(0.5),1.25);
    assert!((favorite_pulse(1.0)-1.0).abs()<0.0001);
    assert_eq!(arrival_opacity(0.0),0.0);
    assert_eq!(arrival_opacity(1.0),1.0);
}

fn recede_alpha(face_alpha: f32) -> f32 {
    (face_alpha / SIDE_ALPHA).clamp(0.0, 1.0)
}

#[cfg(test)]
mod konkr_navigation_tests {
    use super::*;

    /// The Arcade's cart stood 6% of the screen above a GBA's, the N64's 3%.
    #[test]
    fn no_cart_stands_higher_on_its_shelf_than_a_gba_cart() {
        let gba = body_foot_y(Body::Gba);
        for mould in HomeMould::ALL {
            let foot = body_foot_y(Body::Home(mould));
            assert!(foot >= gba - 0.01, "{mould:?}: {foot}, a GBA's {gba}");
            assert!(foot <= OUT_H as f32 - MOUTH_H, "{mould:?} clear of the bar");
        }
        assert!((body_foot_y(Body::Home(HomeMould::Arcade)) - gba).abs() < 0.01);
        // A taller one keeps the middle of the room above the bar.
        let tall = body_foot_y(Body::Gb(GbShell::Notched));
        assert!(tall > gba);
    }

    #[test]
    fn resting_and_moving_gaps_are_uniform_for_equal_width_carts() {
        for platform in [Platform::Gba, Platform::Pce, Platform::Gb, Platform::Nes] {
            let shelf = Shelf::new((0..7).map(|i| {
                let mut cart = cart(&format!("game{i}"));
                cart.platform = platform;
                cart
            }).collect());
            let native = shelf.slot_width(0).0;
            let reference = fit() * native * (1.0 - SIDE_SCALE) / 2.0;
            for u in [-0.75f32, 0.0, 0.4, 1.0] {
                for a in -3..3 {
                    let left = fit() * native * shrink(a as f32-u) / 2.0;
                    let right = fit() * native * shrink((a+1) as f32-u) / 2.0;
                    assert!((shelf.pitch(a,u) - left - right - reference).abs() < 0.001);
                }
            }
        }
    }

    #[test]
    fn the_core_picker_opens_and_closes_on_the_cart_the_shelf_draws() {
        // The picker's board grows out of shelf_cart_body(selected_at) and
        // shrinks back into it; the shelf then draws selected_rect. Equal,
        // or the cart jumps as the picker closes (Siham, 3.2.3-beta14).
        for platform in [Platform::Gba, Platform::Gb, Platform::Gbc, Platform::Nes, Platform::Snes,
            Platform::Md, Platform::NeoGeo, Platform::Pce, Platform::Pico8] {
            let shelf = Shelf::new((0..5).map(|i| {
                let mut cart = cart(&format!("game{i}"));
                cart.platform = platform;
                cart
            }).collect());
            let (x, scale) = shelf.selected_at();
            let picker = crate::board::shelf_cart_body(body_of(&shelf.carts[shelf.index]), x, scale);
            let (sx, sy, sw, sh) = shelf.selected_rect().unwrap();
            for (a, b) in [(picker.x, sx), (picker.y, sy), (picker.w, sw), (picker.h, sh)] {
                assert!((a - b).abs() < 0.01, "{platform:?}: picker {picker:?} vs shelf {:?}", (sx, sy, sw, sh));
            }
        }
    }

    fn cart(name: &str) -> Cart {
        Cart {
            platform: slot_store::Platform::Gba,
            stem: name.to_string(),
            title: String::new(), code: String::new(),
            rom: std::path::PathBuf::from(format!("{name}.gba")),
            label: None, shell: None, battery: false,
        }
    }

    #[test]
    fn title_sorted_neo_geo_jumps_ignore_short_set_names() {
        let named = |stem: &str, title: &str| {
            let mut c = cart(stem);
            c.platform = slot_store::Platform::NeoGeo;
            c.title = title.into();
            c
        };
        let mut shelf = Shelf::new_by_title(vec![
            named("aof", "Art of Fighting"),
            named("crsword", "Crossed Swords"),
            named("kof97", "King of Fighters '97"),
            named("mslug", "Metal Slug"),
            named("mslug2", "Metal Slug 2"),
            named("ssideki4", "The Ultimate 11"),
            named("twinspri", "Twinkle Star Sprites"),
            named("wh1", "World Heroes"),
        ]);
        assert_eq!(shelf.selected_letter(), Some('A'));
        for letter in ['C', 'K', 'M', 'T', 'W', 'A'] {
            shelf.jump_next_letter();
            assert_eq!(shelf.selected_letter(), Some(letter));
        }
        for letter in ['W', 'T', 'M', 'K', 'C', 'A'] {
            shelf.jump_prev_letter();
            assert_eq!(shelf.selected_letter(), Some(letter));
        }
        let mut fallback = Shelf::new_by_title(vec![cart("Apple"), cart("Zelda")]);
        fallback.jump_next_letter();
        assert_eq!(fallback.selected_letter(), Some('Z'));
    }

    #[test]
    fn vertical_letter_jump_repeats_on_native_clock_and_stops_on_release() {
        let mut shelf = Shelf::new(vec![
            cart("Apple"), cart("Apricot"), cart("Banana"), cart("Cherry"),
        ]);
        shelf.hold_down(0);
        assert_eq!(shelf.carts[shelf.index].stem, "Banana");
        assert!(!shelf.tick(399));
        assert_eq!(shelf.carts[shelf.index].stem, "Banana");
        assert!(shelf.tick(400));
        assert_eq!(shelf.carts[shelf.index].stem, "Cherry");
        shelf.release_down();
        assert!(!shelf.tick(10_000));
        assert_eq!(shelf.carts[shelf.index].stem, "Cherry");

        shelf.hold_up(10_000);
        assert_eq!(shelf.carts[shelf.index].stem, "Banana");
        shelf.release_hold();
        assert!(!shelf.tick(20_000));
        assert_eq!(shelf.carts[shelf.index].stem, "Banana");
    }

    #[test]
    fn a_deleted_cart_leaves_its_right_neighbour_selected_and_closing_in() {
        let mut shelf = Shelf::new(vec![cart("Apple"), cart("Banana"), cart("Cherry")]);
        shelf.select(1);
        let moves = shelf.remove_closing(1);
        assert_eq!(moves, vec![(0, 0), (2, 1)]);
        assert_eq!(shelf.carts[shelf.index].stem, "Cherry");
        assert!(shelf.is_scrolling());
        assert_eq!(shelf.shift(0), 1.0);
        assert_eq!(shelf.shift(-1), 0.0);
        for _ in 0..60 { shelf.update(1.0 / 60.0); }
        assert_eq!(shelf.shift(0), 0.0);
        // The last cart: the first one is next, round the shelf.
        let moves = shelf.remove_closing(1);
        assert_eq!(moves, vec![(0, 0)]);
        assert_eq!(shelf.carts[shelf.index].stem, "Apple");
        shelf.remove_closing(0);
        assert!(shelf.carts.is_empty());
    }

    #[test]
    fn held_letter_switch_cancels_old_horizontal_hold() {
        let mut shelf = Shelf::new(vec![
            cart("Apple"), cart("Banana"), cart("Cherry"),
        ]);
        shelf.hold_right(0);
        assert_eq!(shelf.carts[shelf.index].stem, "Banana");
        shelf.hold_down(50);
        assert_eq!(shelf.carts[shelf.index].stem, "Cherry");
        assert!(!shelf.tick(449));
        assert!(shelf.tick(450));
        assert_eq!(shelf.carts[shelf.index].stem, "Apple");
    }

    #[test]
    fn showcase_follows_selected_identity_and_wraps() {
        let mut shelf = Shelf::new((0..6).map(|i| cart(&format!("game{i}"))).collect());
        shelf.select(4);
        assert_eq!(shelf.showcase_indices(), vec![4, 3, 5]);
        shelf.select(0);
        assert_eq!(shelf.showcase_indices(), vec![0, 5, 1]);
        shelf.update_carts(vec![cart("game3"), cart("game0")]);
        assert_eq!(shelf.showcase_indices(), vec![1, 0]);
        shelf.update_carts(vec![]);
        assert!(shelf.showcase_indices().is_empty());
    }

    #[test]
    fn carts_gone_leave_their_neighbours_closing_in_after_the_fade() {
        let mut shelf = Shelf::new((0..7).map(|i| cart(&format!("game{i}"))).collect());
        shelf.select(3);
        // The middle one and another hidden: the right neighbour takes the
        // middle, the others slide in once the hidden ones have faded.
        let kept: Vec<Cart> = [0, 1, 2, 4, 6].iter().map(|i| cart(&format!("game{i}"))).collect();
        shelf.update_carts_animated(kept);
        assert_eq!(shelf.carts[shelf.index].stem, "game4");
        let batch = shelf.arrivals.as_ref().expect("the row closes in");
        assert!(batch.motions.iter().any(|m| m.slot == 0 && m.dx > 0.0), "the neighbour slides to the middle");
        assert!(batch.motions.iter().all(|m| (m.delay - REMOVE_FADE_S).abs() < 1e-6));
        assert!((batch.lag - REMOVE_FADE_S).abs() < 1e-6);
        // Not animated (another shelf): nothing moves.
        let mut still = Shelf::new((0..4).map(|i| cart(&format!("game{i}"))).collect());
        still.update_carts(vec![cart("game0"), cart("game2")]);
        assert!(still.arrivals.is_none());
    }

    #[test]
    fn large_library_arrival_is_bounded_and_keeps_focus() {
        let mut shelf = Shelf::new(vec![cart("a"), cart("b"), cart("c"), cart("d")]);
        shelf.select(1);
        let mut updated = vec![cart("a"), cart("b")];
        updated.extend((0..500).map(|i| cart(&format!("new{i}"))));
        updated.extend([cart("c"), cart("d")]);
        shelf.update_carts_animated(updated);
        assert_eq!(shelf.carts[shelf.index].rom, cart("b").rom);
        let batch = shelf.arrivals.as_ref().expect("visible new neighbours");
        assert!(batch.motions.len() <= (2 * SLOTS + 1) as usize);
        assert!(batch.started.is_none());
        assert!(batch.motions.iter().any(|m| m.opacity == 0.0));
        assert!(batch.motions.iter().all(|m| m.slot != 0 && m.delay <= 0.09 + f32::EPSILON));
        shelf.begin_visible_arrivals(true);
        assert!(shelf.arrivals.as_ref().unwrap().started.is_some());
        shelf.select(100);
        shelf.begin_visible_arrivals(true);
        assert!(shelf.arrivals.is_none());
    }
}

#[cfg(test)]
mod home_fit_tests {
    use super::*;
    use crate::home::HomeMould;

    /// The centre cart, at full size, keeps its top on screen: EA's tall
    /// Mega Drive carts once ran off it (Siham 2026-11-04).
    #[test]
    fn every_home_cart_stands_inside_the_screen() {
        for m in HomeMould::ALL {
            let body = Body::Home(m);
            let (_, h) = shelf_box(body);
            let top = body_foot_y(body) - h;
            assert!(top >= 0.0, "{m:?} top at {top}");
        }
    }

    #[test]
    fn a_library_update_keeps_every_face_and_redraws_the_changed_carts() {
        let cart = |stem: &str, code: &str| Cart { platform: slot_store::Platform::Gba,
            stem: stem.into(), rom: format!("/r/{stem}.gba").into(), label: None,
            title: stem.into(), code: code.into(), shell: None, battery: false };
        let mut shelf = Shelf::new(vec![cart("a", "AAAE"), cart("b", "BBBE"), cart("c", "CCCE")]);
        shelf.faces = vec![Some(TexId::from_raw(1)), Some(TexId::from_raw(2)), Some(TexId::from_raw(3))];
        shelf.select(2);
        let moves = shelf.update_carts(vec![cart("0", "ZZZE"), cart("a", "AAAE"),
            cart("b", "BBBJ"), cart("c", "CCCE")]);
        assert_eq!(moves, vec![(0, 1), (1, 2), (2, 3)]);
        // b changed (another code) in the same plastic: its old face stays
        // until it is drawn again, no blank cart (beta19).
        assert_eq!(shelf.faces, vec![None, Some(TexId::from_raw(1)), Some(TexId::from_raw(2)), Some(TexId::from_raw(3))]);
        assert_eq!(shelf.take_restyled(), vec![2]);
        assert!(shelf.take_restyled().is_empty());
        assert_eq!(shelf.index, 3, "the selected cart stays selected");
    }
}
