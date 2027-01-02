//! The shelves page (3.0.1-beta12, Siham 2026-11-25): rounded tiles over the
//! whole screen, each system's chosen cart in its own colours fanned with
//! the one before and after it, Recents and Favorites with their own
//! selection and their sign, apart at the start; the game count top left. Tiles
//! grow to fill the screen when there are few; past that, Interface >
//! Shelves scrolls them sideways (Scroll, faded at the edges) or down by
//! whole rows (Grid). One native page, no ROM I/O.
use super::*;

type Face = (slot_gfx::TexId, u32, u32);
const MARGIN: f32 = 22.0;
/// The tiles take the whole screen but a margin and, since beta17, the
/// buttons' band at the bottom (Siham 2026-12-03): no heading or status bar.
const TOP: f32 = 18.0;
const BOTTOM: f32 = 416.0;
/// The buttons, on the page itself as in the menus (no band), a little
/// lower than the menus' to leave the tiles more room (beta17.1).
pub(super) const LEGEND_Y: f32 = 436.0;
const ANIM_MS: f32 = 180.0;
const MORPH_MS: f32 = 280.0;

#[derive(Clone, Copy)]
struct FlightCard { slot:i32, tex:slot_gfx::TexId, tile:[f32;4], carousel:[f32;4], turn:f32,
    shadow:Option<slot_ui::cartridge_shadow::CastShadow>, tile_alpha:f32 }

fn morph_pose(from:[f32;4],to:[f32;4],t:f32)->[f32;4] {
    std::array::from_fn(|i|from[i]+(to[i]-from[i])*t)
}

fn morph_blend(from:f32,to:f32,elapsed:f32)->f32 {
    let distance=(to-from).abs();
    if distance<0.0001 {return to;}
    from+(to-from)*slot_ui::ease((elapsed/(MORPH_MS*distance)).clamp(0.0,1.0))
}
/// A tile's width to its height.
const TILE_ASPECT: f32 = 1.0;
/// The corner pills' radius: the game count (top left) and Recents' and
/// Favorites' sign (top right).
const PILL_R: f32 = 13.0;

#[derive(Clone, Copy, PartialEq, Default, Debug)]
enum Motion { #[default] Spring, Finger, Coast }

/// A finger on the page scrolling sideways.
struct Finger {
    x0: f32,
    y0: f32,
    ms0: i64,
    scroll0: f32,
    moved: bool,
    /// It stopped a moving page: lifting it is not a tap.
    caught: bool,
    samples: std::collections::VecDeque<(i64, f32)>,
}

/// SCROLL moves as the carousel does (3.0.1-beta13, Siham 2026-11-25): a
/// spring towards the chosen column, a held direction that steps faster
/// and faster, the page under the finger, a fling that coasts and settles
/// on a column. Canvas pixels.
#[derive(Default)]
struct Glider {
    x: f32,
    v: f32,
    motion: Motion,
    placed: bool,
    tick: Option<Instant>,
    /// A held direction: its key, the next step (ms since start), steps so far.
    held: Option<(i32, u64, usize)>,
    finger: Option<Finger>,
}

/// The Shelves page's ground as it was when a tile chose another system:
/// closing fades it out over the new shelf, instead of the new system's
/// colour and wallpaper showing at once on the first frame (3.3.0-rc2).
#[derive(Clone, Copy)]
pub(super) struct Backdrop {
    ground: [f32; 4],
    wallpaper: Option<(slot_gfx::TexId, f32, Option<f32>)>,
    /// The theme's veil over the wallpaper: Original's follows the console.
    veil: [f32; 4],
    light: bool,
}

#[derive(Default)]
pub(super) struct GridState {
    /// White quarter discs (top-left, top-right, bottom-left, bottom-right)
    /// for rounded panels.
    corners: Option<[slot_gfx::TexId; 4]>,
    /// White quarter rings, the same corners as a RING-wide outline round a
    /// tile's 16px corners: the chosen tile's ring on a light page.
    ring_corners: Option<[slot_gfx::TexId; 4]>,
    /// "128", by rack, and the count it says.
    counts: Vec<Option<(usize, Face)>>,
    labels: Vec<Face>,
    marks: Option<[Face; 2]>,
    /// "+", NEW COLLECTION and EMPTY, for the new collection's tile and an
    /// empty collection's (beta17).
    extra: Option<[Face; 3]>,
    /// The buttons for the chosen tile, made in prepare_shelves_grid.
    legend: Vec<(slot_gfx::TexId, u32)>,
    /// The edit mode (beta17): since when; tiles sway, hidden ones show.
    pub(super) edit: Option<Instant>,
    /// Opened by L2 / R2 from a system's carousel with no collection to go
    /// to: L2 / R2 again goes back to that carousel, not to the systems'
    /// page (Siham 2026-12-05).
    pub(super) from_carousel: bool,
    /// A collection or a system being moved live: the order now, the order
    /// before, its id or key, whether it is a system.
    moving: Option<(Vec<String>, Vec<String>, String, bool)>,
    /// SELECT down on Shelves, to open the edit mode once held.
    select_at: Option<Instant>,
    /// A finger down and still on a tile, to open the edit mode once held.
    finger_at: Option<(Instant, f32, f32)>,
    /// Editing, a finger on a tile that moves: which, where it went down,
    /// whether it carries it yet.
    drag: Option<(usize, f32, f32, bool)>,
    opened: Option<Instant>,
    closing: Option<(usize, Instant)>,
    blend_start: f32,
    // Input can arrive before face uploads and GPU preparation. Start the
    // 280ms morph when its first frame is prepared, not during that work.
    first_frame: bool,
    // Advance only after a frame was actually drawn. Texture uploads or
    // a library revision must not consume the entire visible morph.
    presented_at: Option<Instant>,
    presented_ms: f32,
    logged_morph: std::cell::Cell<bool>,
    closing_highlight: Option<usize>,
    closing_scroll: Option<f32>,
    closing_backdrop: Option<Backdrop>,
    pending_close: Option<(usize,bool)>,
    /// The page's scroll when the choice last moved, and when: it glides
    /// from there to the new choice's.
    glide: Option<(f32, Instant)>,
    touch: Option<(f32, f32, i64)>,
    glider: Glider,
    /// The order last drawn: when it changes, each tile slides from where
    /// it was (`relayout`), new ones fade in (beta20).
    seen_order: Vec<usize>,
    relayout: Option<(Vec<(usize, [f32; 4])>, Instant, bool)>,
    /// A tile fading into a ghost (true) or back, since when.
    tile_fx: Vec<(usize, bool, Instant)>,
    /// B in the edit mode: hidden tiles fade out first, then it ends.
    leaving_edit: Option<Instant>,
}

/// A tile's slide to its new place, and its fades (slot. original's 200 ms
/// fade, then 300 ms to close in).
const RELAYOUT_S: f32 = 0.3;
const TILE_FADE_S: f32 = 0.2;

impl GridState {
    fn blend(&self, to: f32, _at: Instant) -> f32 {
        if self.first_frame { self.blend_start }
        else { morph_blend(self.blend_start, to, self.presented_ms) }
    }

    pub(super) fn animating(&self) -> bool {
        self.first_frame || self.closing.is_some_and(|(_, at)| self.blend(0.0, at) > 0.0)
            || self.opened.is_some_and(|at| self.closing.is_none() && self.blend(1.0, at) < 1.0)
    }

    pub(super) fn presented(&mut self) {
        self.presented_at(Instant::now());
    }

    fn presented_at(&mut self, now: Instant) {
        if std::mem::take(&mut self.first_frame) {
            self.presented_ms=0.0;
            self.presented_at=Some(now);
            if let Some((rack, _)) = self.closing { self.closing = Some((rack, now)); }
            else if self.opened.is_some() { self.opened = Some(now); }
            return;
        }
        if !self.animating() {return;}
        let elapsed=self.presented_at.replace(now).map_or(0.0,|at|
            now.saturating_duration_since(at).as_secs_f32()*1000.0);
        // Preserve the usual timing at 60/120Hz, but never jump straight
        // through a transition on a single late frame (e.g. a new collection).
        self.presented_ms=(self.presented_ms+elapsed.min(48.0)).min(MORPH_MS);
    }

    /// On its way shut, or about to be.
    pub(super) fn closing(&self) -> bool { self.closing.is_some() || self.pending_close.is_some() }

    /// Shelves shut from outside (the Rotate's lid): no edit mode left.
    pub(super) fn end_edit(&mut self) {
        self.edit = None;
        self.leaving_edit = None;
        self.moving = None;
        self.seen_order.clear();
        self.relayout = None;
    }

    pub(super) fn reset(&mut self) {
        self.drag = None;
        self.select_at = None;
        self.finger_at = None;
        self.opened = None;
        self.closing = None;
        self.blend_start = 0.0;
        self.first_frame = false;
        self.presented_at=None;
        self.presented_ms=0.0;
        self.logged_morph.set(false);
        self.closing_highlight = None;
        self.closing_scroll = None;
        self.closing_backdrop = None;
        self.pending_close = None;
        self.glide = None;
        self.touch = None;
        self.glider = Glider::default();
    }
}

/// Sideways: the column the page at scroll `x` is nearest to resting on.
fn column_at(layout: &Showcase, x: f32, width: f32) -> usize {
    let room = width - 2.0 * MARGIN;
    let max = (layout.extent - room).max(0.0);
    let rest = |start: f32| (start - MARGIN - (room - layout.w) / 2.0).clamp(0.0, max);
    let near = |a: &(usize, &f32), b: &(usize, &f32)| (rest(*a.1) - x).abs().total_cmp(&(rest(*b.1) - x).abs());
    // Columns that all rest at the page's end: the last of them (beta17's
    // smaller tiles leave more than one there); at its start, the first.
    if max > 0.0 && x >= max - 0.5 {
        layout.starts.iter().enumerate().rev().min_by(near).map_or(0, |(c, _)| c)
    } else {
        layout.starts.iter().enumerate().min_by(near).map_or(0, |(c, _)| c)
    }
}

/// Tile `current`'s row, in column `col` (its last tile when shorter).
fn tile_in_column(layout: &Showcase, current: usize, col: usize) -> Option<usize> {
    let line = *layout.line.get(current)?;
    let row = (0..current).filter(|&i| layout.line[i] == line).count();
    let tiles: Vec<usize> = (0..layout.line.len()).filter(|&i| layout.line[i] == col).collect();
    tiles.get(row).or(tiles.last()).copied()
}

/// Recents and Favorites first, always; then the systems in `systems`'
/// order (the player's, beta17.1), GBA Video after the GBA.
fn shelf_order(nonempty: impl Fn(usize) -> bool, show_recents: bool, systems: &[usize]) -> Vec<usize> {
    let mut order = Vec::with_capacity(Platform::ALL.len() + 3);
    if show_recents && nonempty(RECENTS_RACK) { order.push(RECENTS_RACK); }
    if nonempty(FAVORITES_RACK) { order.push(FAVORITES_RACK); }
    for &rack in systems {
        if nonempty(rack) { order.push(rack); }
        if Platform::ALL.get(rack) == Some(&Platform::Gba) && nonempty(VIDEO_RACK) { order.push(VIDEO_RACK); }
    }
    order
}

/// slot.'s own order of the systems' racks (organizer::DEFAULT_SYSTEMS).
fn default_systems() -> Vec<usize> {
    crate::organizer::DEFAULT_SYSTEMS.iter().map(|p| *p as usize).collect()
}

/// The tile a tile goes with: GBA Video's is the GBA's (hidden, shown,
/// moved and set up with it, Siham 2026-12-04); every other its own.
fn tile_unit(id: usize) -> usize {
    if id == VIDEO_RACK { Platform::Gba as usize } else { id }
}

fn system_key(rack: usize) -> Option<String> {
    Platform::ALL.get(rack).map(|p| p.dir_name().to_ascii_lowercase())
}

fn system_rack(key: &str) -> Option<usize> {
    let platform = Platform::parse(key)?;
    Platform::ALL.iter().position(|p| *p == platform)
}

/// The tile the D-pad goes to from `index`: the nearest one that way, by
/// the tiles' places (rows centred, Recents and Favorites apart); L1 and
/// R1 (102, 103) the one before and after.
fn move_tile(cells: &[[f32; 4]], index: usize, key: i32) -> usize {
    let n = cells.len();
    if n == 0 { return 0; }
    let i = index.min(n - 1);
    match key {
        102 => return i.saturating_sub(1),
        103 => return (i + 1).min(n - 1),
        _ => {}
    }
    let centre = |c: [f32; 4]| (c[0] + c[2] / 2.0, c[1] + c[3] / 2.0);
    let (x, y) = centre(cells[i]);
    let (dx, dy) = match key { 19 => (0.0, -1.0), 20 => (0.0, 1.0), 21 => (-1.0, 0.0), 22 => (1.0, 0.0), _ => return i };
    let mut best: Option<(f32, usize)> = None;
    for (j, &c) in cells.iter().enumerate() {
        if j == i { continue; }
        let (cx, cy) = centre(c);
        let along = (cx - x) * dx + (cy - y) * dy;
        if along < 1.0 { continue; }
        // Sideways stays on its row (a column's lone last tile, centred,
        // still counts).
        if dx != 0.0 && (cy - y).abs() > (cells[i][3] + GAP) / 2.0 + 1.0 { continue; }
        let across = ((cx - x) * dy).abs() + ((cy - y) * dx).abs();
        let score = along + 2.0 * across;
        if best.is_none_or(|(b, _)| score < b) { best = Some((score, j)); }
    }
    best.map_or(i, |(_, j)| j)
}

pub(super) fn fit(face: Face, cx: f32, cy: f32, max_w: f32, max_h: f32, alpha: f32, out: &mut Vec<Draw>) {
    let (tex, w, h) = face;
    let scale = (max_w / w.max(1) as f32).min(max_h / h.max(1) as f32);
    let (w, h) = (w as f32 * scale, h as f32 * scale);
    out.push(Draw::Tex { x: cx - w / 2.0, y: cy - h / 2.0, w, h, tex, alpha });
}

/// A cart's outline in dashes, its foot on `base`, `h` tall (beta20,
/// Siham's choice A): the "+" tile's, an empty collection's and the
/// picker's new collection, in place of a square.
pub(super) fn dashed_cart(out: &mut Vec<Draw>, cx: f32, base: f32, h: f32, colour: [f32; 4]) {
    let w = (h * 0.86).round();
    let (x0, y0) = ((cx - w / 2.0).round(), (base - h).round());
    let (t, dash, gap, r) = (2.0, 7.0, 5.0, 6.0);
    // Each edge between the rounded-off corners, dashes centred on it.
    let mut edge = |ax: f32, ay: f32, len: f32, across: bool| {
        let n = ((len + gap) / (dash + gap)).floor().max(1.0);
        let lead = (len - (n * dash + (n - 1.0) * gap)) / 2.0;
        for k in 0..n as usize {
            let d = lead + k as f32 * (dash + gap);
            out.push(if across { Draw::Rect { x: ax + d, y: ay, w: dash, h: t, colour } }
                else { Draw::Rect { x: ax, y: ay + d, w: t, h: dash, colour } });
        }
    };
    edge(x0 + r, y0, w - 2.0 * r, true);
    edge(x0 + r, y0 + h - t, w - 2.0 * r, true);
    edge(x0, y0 + r, h - 2.0 * r, false);
    edge(x0 + w - t, y0 + r, h - 2.0 * r, false);
    // The corners, a short diagonal step of two dots each.
    for (cxr, cyr, sx, sy) in [(x0, y0, 1.0, 1.0), (x0 + w - t, y0, -1.0, 1.0),
        (x0, y0 + h - t, 1.0, -1.0), (x0 + w - t, y0 + h - t, -1.0, -1.0)] {
        out.push(Draw::Rect { x: cxr + sx * 2.0, y: cyr + sy * 3.5, w: t, h: t, colour });
        out.push(Draw::Rect { x: cxr + sx * 3.5, y: cyr + sy * 2.0, w: t, h: t, colour });
    }
}

fn rect(out: &mut Vec<Draw>, [x,y,w,h]: [f32;4], colour: [f32;4]) {
    out.push(Draw::Rect { x,y,w,h,colour });
}

impl Engine {
    pub(super) fn system_shelf_order(&self) -> Vec<usize> {
        shelf_order(|rack| self.shelves.get(rack).is_some_and(|s| !s.carts.is_empty()),self.settings.show_recents,
            &self.system_sequence())
    }

    /// Every system's rack in the player's order (a system being moved
    /// on Shelves where it is now).
    fn system_sequence(&self) -> Vec<usize> {
        let moving: &[String] = match &self.shelves_grid.moving {
            Some((ids, _, _, true)) => ids,
            _ => &[],
        };
        if self.organization.system_order.is_empty() && moving.is_empty() { return default_systems(); }
        crate::organizer::reorder_systems(&self.organization.system_order, moving).iter()
            .filter_map(|key| system_rack(key)).collect()
    }

    pub(super) fn group_order(&self,collections:bool)->Vec<usize> {
        if collections {self.collection_order()} else {self.system_shelf_order()}
    }

    pub(super) fn group_target(&self,collections:bool)->Option<usize> {
        let order=self.group_order(collections);
        let last=if collections {self.last_collection_rack} else {Some(self.collection_return)};
        last.filter(|r|order.contains(r)).or_else(||order.first().copied())
    }

    pub(super) fn remember_shelf_group(&mut self) {
        if self.active>=COLLECTION_BASE {self.last_collection_rack=Some(self.active);}
        else {self.collection_return=self.active;}
    }

    /// Shelves' own order (beta17): the systems, or every collection shown,
    /// empty ones too, then "+" while there is room for another.
    pub(super) fn shelves_group_order(&self,collections:bool)->Vec<usize> {
        let editing=self.shelves_grid.edit.is_some();
        if !collections {
            if !editing {return self.system_shelf_order();}
            // Editing: hidden systems too, where they belong.
            return shelf_order(|rack| self.shelves.get(rack).is_some_and(|s| !s.carts.is_empty())
                || self.hidden_system_rack(rack), self.settings.show_recents, &self.system_sequence());
        }
        let mut order:Vec<usize>=if let Some((ids,_,_,false))=&self.shelves_grid.moving {
            ids.iter().filter_map(|id|self.organization.collections.iter().find(|c|&c.id==id))
                .map(|c|COLLECTION_BASE+c.slot).collect()
        } else if editing {
            self.organization.collections.iter().map(|c|COLLECTION_BASE+c.slot).collect()
        } else {
            self.organization.visible_collections().map(|c|COLLECTION_BASE+c.slot).collect()
        };
        order.retain(|&rack|rack<self.shelves.len());
        if self.organization.collections.len()<crate::organizer::MAX_COLLECTIONS {order.push(NEW_TILE);}
        order
    }

    fn shelves_group_target(&self,collections:bool)->Option<usize> {
        let order=self.shelves_group_order(collections);
        let last=if collections {self.last_collection_rack} else {Some(self.collection_return)};
        last.filter(|r|order.contains(r)).or_else(||order.first().copied())
    }

    fn hidden_system_rack(&self,rack:usize)->bool {
        Platform::ALL.get(rack).is_some_and(|p|self.organization.hidden_systems.contains(&p.dir_name().to_ascii_lowercase()))
    }

    /// A hidden system's or collection's tile, shown while editing.
    fn hidden_tile(&self,id:usize)->bool {
        if id==NEW_TILE {return false;}
        let id=tile_unit(id);
        if id>=COLLECTION_BASE {
            return self.organization.collection(id-COLLECTION_BASE)
                .is_some_and(|c|self.organization.hidden_collections.contains(&c.id));
        }
        self.hidden_system_rack(id)
    }

    /// Y in the edit mode: the tile hidden, or shown again, at once.
    fn shelves_edit_hide(&mut self,id:usize) {
        let hidden=self.hidden_tile(id);
        // It fades into a ghost or back (beta20).
        self.shelves_grid.tile_fx.retain(|(t,_,_)|*t!=id);
        self.shelves_grid.tile_fx.push((id,!hidden,Instant::now()));
        let (command,notice)=if id>=COLLECTION_BASE {
            let Some(c)=self.organization.collection(id-COLLECTION_BASE) else {return};
            (serde_json::json!({"action":"hide_collection","id":c.id,"enabled":!hidden}),
                if hidden {format!("{} shown",c.name)} else {format!("{} hidden",c.name)})
        } else {
            let Some(p)=Platform::ALL.get(id) else {return};
            (serde_json::json!({"action":"hide_system","key":p.dir_name().to_ascii_lowercase(),"enabled":!hidden}),
                if hidden {format!("{} shown",p.name())} else {format!("{} hidden",p.name())})
        };
        self.open_organizer(serde_json::json!({"page":"native_edit","command":command,"notice":notice}));
    }

    /// The edit mode's keys (beta17): B done, Y hide or show, A moves a
    /// collection live (B puts it back, A drops it). False: the usual key.
    fn shelves_edit_key(&mut self,key:i32,order:&[usize],current:usize)->bool {
        // GBA Video is the GBA's: hidden, shown and moved with it (beta21).
        let id=tile_unit(order[current]);
        if let Some((mut ids,original,moving,systems))=self.shelves_grid.moving.take() {
            match key {
                21|19|22|20|102|103 => {
                    if let Some(at)=ids.iter().position(|c|*c==moving) {
                        let to=if matches!(key,21|19|102) {at.checked_sub(1)} else {(at+1<ids.len()).then_some(at+1)};
                        if let Some(to)=to {
                            let layout=self.shelves_layout(order);
                            let from=self.shelves_scroll(&layout,current);
                            ids.swap(at,to);
                            self.shelves_grid.glide=Some((from,Instant::now()));
                        }
                    }
                    self.shelves_grid.moving=Some((ids,original,moving,systems));
                }
                96 => {
                    if ids!=original && systems {
                        // Saved before the move ends, so the order stays put.
                        self.organization.system_order=crate::organizer::reorder_systems(&self.organization.system_order,&ids);
                        self.open_organizer(serde_json::json!({"page":"native_edit","notice":"System order saved",
                            "command":{"action":"order_systems","keys":ids}}));
                    } else if ids!=original {
                        self.open_organizer(serde_json::json!({"page":"native_edit","notice":"Collection order saved",
                            "command":{"action":"order_collections","id":moving,"keys":ids}}));
                    }
                }
                97 | 110 => {}
                _ => self.shelves_grid.moving=Some((ids,original,moving,systems)),
            }
            return true;
        }
        match key {
            97 | 110 => {
                // Hidden tiles fade out first; then the edit mode ends and
                // the others close in (tick_shelves_edit).
                let hidden=order.iter().any(|&t|self.hidden_tile(t));
                if hidden { self.shelves_grid.leaving_edit.get_or_insert_with(Instant::now); }
                else { self.end_shelves_edit(); }
                true
            }
            100 if id!=NEW_TILE && id!=RECENTS_RACK && id!=FAVORITES_RACK => { self.shelves_edit_hide(id); true }
            96 if id>=COLLECTION_BASE && id!=NEW_TILE => {
                let ids:Vec<String>=order.iter().filter_map(|&r|r.checked_sub(COLLECTION_BASE)
                    .and_then(|slot|self.organization.collection(slot)).map(|c|c.id.clone())).collect();
                if let Some(c)=self.organization.collection(id-COLLECTION_BASE) {
                    if ids.len()>1 {self.shelves_grid.moving=Some((ids.clone(),ids,c.id.clone(),false));}
                }
                true
            }
            // A system moves the same way (beta17.1); Recents, Favorites and
            // GBA Video stay where they are.
            96 if id<COLLECTION_BASE => {
                let ids:Vec<String>=order.iter().filter_map(|&r|system_key(r)).collect();
                if let Some(key)=system_key(id) {
                    if ids.len()>1 {self.shelves_grid.moving=Some((ids.clone(),ids,key,true));}
                }
                true
            }
            109 => true,
            _ => false,
        }
    }

    fn end_shelves_edit(&mut self) {
        let id=match self.overlay { ShelfOverlay::Shelves{rack}=>rack, _=>return };
        self.shelves_grid.leaving_edit=None;
        self.shelves_grid.edit=None;
        // A hidden tile chosen goes with the edit mode: the first one.
        let order=self.shelf_grid_order();
        if !order.contains(&id) {
            if let Some(&first)=order.first() { self.overlay=ShelfOverlay::Shelves{rack:first}; }
            self.shelves_grid.glide=None;
        }
    }

    /// A tile's opacity: a ghost while editing if hidden, fading into one
    /// or back, fading out as the edit mode ends (beta20).
    fn tile_see(&self,id:usize,editing:bool)->f32 {
        let hidden=self.hidden_tile(id);
        let mut see=if editing && hidden {slot_ui::GHOST_ALPHA} else {1.0};
        if let Some((_,to_ghost,at))=self.shelves_grid.tile_fx.iter().find(|(t,_,_)|*t==tile_unit(id)) {
            let u=slot_ui::ease((at.elapsed().as_secs_f32()/TILE_FADE_S).clamp(0.0,1.0));
            let g=slot_ui::GHOST_ALPHA;
            see=if *to_ghost {1.0+(g-1.0)*u} else {g+(1.0-g)*u};
        }
        if let (Some(at),true)=(self.shelves_grid.leaving_edit,hidden) {
            see*=1.0-slot_ui::ease((at.elapsed().as_secs_f32()/TILE_FADE_S).clamp(0.0,1.0));
        }
        see
    }

    /// Where each tile of `order` is on screen, `rack` chosen.
    fn shelves_tile_rects(&self,order:&[usize],rack:usize)->Vec<(usize,[f32;4])> {
        let layout=self.shelves_layout(order);
        let selected=order.iter().position(|&r|r==rack).unwrap_or(0);
        let scroll=self.shelves_scroll(&layout,selected);
        order.iter().zip(layout.cells.iter()).map(|(&id,&[x,y,w,h])| (id,match layout.scroll {
            Scroll::Across=>[x-scroll,y,w,h], Scroll::Down=>[x,y-scroll,w,h], Scroll::Still=>[x,y,w,h],
        })).collect()
    }

    /// Per frame: the order changed (edit mode in or out, a tile hidden,
    /// shown, moved, the other group): the tiles slide there (beta20).
    fn follow_shelves_order(&mut self,rack:usize) {
        let now=Instant::now();
        let edit_over=self.shelves_grid.leaving_edit.is_some_and(|at|at.elapsed().as_secs_f32()>=TILE_FADE_S);
        if edit_over {self.end_shelves_edit();}
        let tile_fx=std::mem::take(&mut self.shelves_grid.tile_fx);
        self.shelves_grid.tile_fx=tile_fx.into_iter().filter(|(t,to_ghost,at)|
            at.elapsed().as_secs_f32()<TILE_FADE_S || self.hidden_tile(*t)!=*to_ghost).collect();
        let order=self.shelf_grid_order();
        if order==self.shelves_grid.seen_order {return;}
        let old=std::mem::replace(&mut self.shelves_grid.seen_order,order.clone());
        if old.is_empty() || self.shelves_grid.closing.is_some() {return;}
        // The other group: nothing in common, the new tiles come in sliding.
        let other_group=!order.iter().any(|t|old.contains(t));
        let old_rack=if old.contains(&rack) {rack} else {old[0]};
        self.shelves_grid.relayout=Some((self.shelves_tile_rects(&old,old_rack),now,other_group));
    }

    /// Per frame on Shelves: SELECT or a finger held opens the edit mode.
    fn tick_shelves_edit(&mut self) {
        if self.shelves_grid.edit.is_some() {return;}
        let held=self.shelves_grid.select_at.is_some_and(|at|at.elapsed()>=Duration::from_millis(600))
            || self.shelves_grid.finger_at.is_some_and(|(at,_,_)|at.elapsed()>=Duration::from_millis(500));
        if !held {return;}
        self.shelves_grid.select_at=None;
        self.shelves_grid.finger_at=None;
        // The finger's lifting is not a tap.
        self.shelves_grid.touch=None;
        self.shelves_grid.glider.finger=None;
        self.shelves_grid.edit=Some(Instant::now());
    }

    /// A collection's tile with no game in it: nothing to show on the carousel.
    fn empty_collection_tile(&self,id:usize)->bool {
        id>=COLLECTION_BASE && id!=NEW_TILE && self.shelves.get(id).is_none_or(|s|s.carts.is_empty())
    }

    pub(super) fn shelf_grid_order(&self) -> Vec<usize> {
        let rack=match self.overlay {
            ShelfOverlay::Shelves{rack}=>rack,
            _=>self.shelves_grid.closing_highlight.filter(|_|self.shelves_grid.animating()).unwrap_or(self.active),
        };
        self.shelves_group_order(rack>=COLLECTION_BASE)
    }

    pub(super) fn shelves_back_button(&mut self,code:i32,pressed:bool)->bool {
        if code!=97 {
            if pressed {self.shelves_back_hold=None;}
            return false;
        }
        if !pressed {
            if self.shelves_back_fired {self.shelves_back_fired=false;return true;}
            if let Some(at)=self.shelves_back_hold.take() {
                if self.game.is_none() && !self.inserted && self.progress==0.0 && self.overlay==ShelfOverlay::None
                    && !self.lid_covered && !self.external_pending {
                    self.open_shelves(at.elapsed()>=Duration::from_millis(450));
                }
                return true;
            }
            return false;
        }
        if self.game.is_none() && !self.inserted && self.progress==0.0 && self.overlay==ShelfOverlay::None
            && !self.settings.shelves_off && self.triggers.hold.is_none() && self.triggers.ejecting.is_none()
            && !self.lid_covered && self.lid_t<=0.0 && !self.external_pending {
            self.shelves_back_fired=false;
            if self.shelves_back_hold.is_none(){self.shelves_back_hold=Some(Instant::now());}
            return true;
        }
        false
    }

    /// B held 450 ms opens the other Shelves page then, still held.
    pub(super) fn tick_shelves_back_hold(&mut self) {
        let Some(at)=self.shelves_back_hold else{return;};
        if at.elapsed()<Duration::from_millis(450){return;}
        self.shelves_back_hold=None;
        if self.game.is_none() && !self.inserted && self.progress==0.0 && self.overlay==ShelfOverlay::None
            && !self.lid_covered && !self.external_pending {
            self.shelves_back_fired=true;
            self.open_shelves(true);
        }
    }

    pub(super) fn switch_shelves_group(&mut self) {
        let ShelfOverlay::Shelves{rack}=self.overlay else{return;};
        if self.shelves_grid.from_carousel && rack >= COLLECTION_BASE && self.shelves_grid.edit.is_none() {
            self.close_shelves(self.active, false);
            return;
        }
        let Some(next)=self.shelves_group_target(rack<COLLECTION_BASE) else{return;};
        self.shelves_grid.reset();
        self.overlay=ShelfOverlay::Shelves{rack:next};
        crate::game::log_launch_timing(&format!("SHELVES group switch {rack} -> {next}"));
    }

    /// The page's tiles for `order`, as Interface > Shelves lays them.
    fn shelves_layout(&self, order: &[usize]) -> Showcase {
        let lead = order.iter().take_while(|&&r| r == RECENTS_RACK || r == FAVORITES_RACK).count();
        showcase(lead, order.len(), out_w() as f32, TILE_ASPECT, self.settings.shelves_grid)
    }

    /// How far the page has scrolled for tile `selected` now, gliding there.
    fn shelves_scroll(&self, layout: &Showcase, selected: usize) -> f32 {
        let target = layout.scroll_for(selected, out_w() as f32);
        if layout.scroll == Scroll::Across && self.shelves_grid.glider.placed {
            return self.shelves_grid.glider.x;
        }
        match self.shelves_grid.glide {
            Some((from, at)) => {
                let t = (at.elapsed().as_secs_f32() * 1000.0 / ANIM_MS).clamp(0.0, 1.0);
                from + (target - from) * slot_ui::ease(t)
            }
            None => target,
        }
    }

    pub(super) fn open_shelves(&mut self,other:bool) {
        self.shelves_grid.from_carousel = false;
        self.remember_shelf_group();
        let collections=(self.active>=COLLECTION_BASE)^other;
        let order=self.shelves_group_order(collections);
        let Some(rack)=self.shelves_group_target(collections) else {
            if other {set_message(if collections {"No collections yet"}else{"No systems available"}.into());}
            return;
        };
        crate::game::log_launch_timing(&format!("SHELVES open active={} target={} other={other}",self.active,rack));
        self.shelves[self.active].release_hold();
        // An intentional page transition supersedes a transient shake.
        self.refusal=None;
        self.cancel_shelves_triggers();
        self.touch = None;
        self.studio_when_settled = false;
        self.menu_held = None;
        let reverse = self.shelves_grid.closing
            .filter(|(target,_)|*target==self.active && self.shelves_grid.closing_highlight.is_some_and(|r|(r>=COLLECTION_BASE)==collections))
            .map(|(_,at)|self.shelves_grid.blend(0.0,at))
            .filter(|&t|t>0.0);
        let highlight=if reverse.is_some(){self.shelves_grid.closing_highlight.unwrap_or(rack)}else{rack};
        let scroll=self.shelves_grid.closing_scroll;
        if let Some(t)=reverse {
            self.shelves_grid.blend_start=t;
            self.shelves_grid.closing=None;
            self.shelves_grid.closing_highlight=None;
            self.shelves_grid.closing_scroll=None;
            self.shelves_grid.closing_backdrop=None;
            if let Some(x)=scroll {
                let layout=self.shelves_layout(&order);
                if layout.scroll==Scroll::Across {
                    self.shelves_grid.glider.x=x;
                    self.shelves_grid.glider.placed=true;
                    self.shelves_grid.glider.v=0.0;
                } else {self.shelves_grid.glide=Some((x,Instant::now()));}
            }
        } else {self.shelves_grid.reset();}
        self.shelves_grid.opened = Some(Instant::now());
        self.shelves_grid.first_frame = true;
        self.shelves_grid.logged_morph.set(false);
        self.last_cart_navigation = Instant::now();
        self.overlay = ShelfOverlay::Shelves { rack:highlight };
    }

    fn close_shelves(&mut self, rack: usize, select: bool) {
        self.shelves_grid.from_carousel = false;
        // Editing, a tap chooses the tile; leaving ends the edit mode.
        if select && rack != NEW_TILE && self.shelves_grid.edit.is_some() {
            if self.shelf_grid_order().contains(&rack) { self.overlay = ShelfOverlay::Shelves { rack }; }
            return;
        }
        self.shelves_grid.edit = None;
        self.shelves_grid.leaving_edit = None;
        self.shelves_grid.moving = None;
        self.shelves_grid.seen_order.clear();
        self.shelves_grid.relayout = None;
        // "+" names a new collection; an empty one opens its page, to add
        // games: neither has a shelf to go to (beta17).
        if select && rack == NEW_TILE {
            self.open_organizer(serde_json::json!({"page":"native_new","keys":[]}));
            return;
        }
        if select && self.empty_collection_tile(rack) {
            self.organizer_tile(rack);
            return;
        }
        let order = self.shelf_grid_order();
        let target=if select&&order.contains(&rack){rack}else{self.active};
        crate::game::log_launch_timing(&format!("SHELVES close active={} target={target} select={select}",self.active));
        let alpha=self.shelves_grid.opened.map_or(1.0,|at|
            self.shelves_grid.blend(1.0,at));
        // Switching to another system mid-opening would replace the flying
        // identities. Finish the short opening first, then close to it.
        if target!=self.active && alpha<0.999 {
            self.shelves_grid.pending_close=Some((rack,select));
            return;
        }
        let highlight=match self.overlay {ShelfOverlay::Shelves{rack}=>rack,_=>rack};
        let layout=self.shelves_layout(&order);
        let chosen=order.iter().position(|&r|r==highlight).unwrap_or(0);
        self.shelves_grid.closing_scroll=Some(self.shelves_scroll(&layout,chosen));
        self.shelves_grid.closing_highlight=Some(highlight);
        self.shelves_grid.blend_start=alpha;
        self.shelves_grid.pending_close=None;
        self.shelves_grid.touch = None;
        self.shelves_grid.closing = Some((target, Instant::now()));
        // The page keeps the ground it opened on while it fades: the
        // system chosen shows through it, never at once.
        self.shelves_grid.closing_backdrop = (target != self.active).then(|| self.page_backdrop());
        self.shelves_grid.first_frame = true;
        self.shelves_grid.logged_morph.set(false);
        self.last_cart_navigation = Instant::now();
        self.menu_held = None;
        self.overlay = ShelfOverlay::None;
        if select && order.contains(&rack) && (rack == VIDEO_RACK || rack == 0) {
            self.gba_video = rack == VIDEO_RACK;
        }
        if select && order.contains(&rack) && rack != self.active {
            self.shelves[self.active].release_hold();
            if rack >= COLLECTION_BASE && self.active < COLLECTION_BASE { self.collection_return = self.active; }
            self.active = rack;
            self.remember_shelf_group();
            self.progress = 0.0;
            self.letter_shown_at = None;
            self.platform_shown_at = Some(Instant::now());
            self.last_cart_navigation = Instant::now();
        }
    }

    /// Choose tile `next`, the page gliding from where it is.
    fn choose_shelf_tile(&mut self, order: &[usize], current: usize, next: usize) {
        if next == current { return; }
        self.shelves_grid.pending_close=None;
        let layout = self.shelves_layout(order);
        let from = self.shelves_scroll(&layout, current);
        self.shelves_grid.glide = Some((from, Instant::now()));
        if let Some(&rack) = order.get(next) { self.overlay = ShelfOverlay::Shelves { rack }; }
    }

    pub(super) fn shelves_key(&mut self, key: i32) {
        let ShelfOverlay::Shelves { rack } = self.overlay else { return; };
        let order = self.shelf_grid_order();
        if order.is_empty() {
            self.shelves_grid.reset();
            self.overlay = ShelfOverlay::None;
            return;
        }
        let current = order.iter().position(|&r| r == rack).unwrap_or(0);
        if self.shelves_grid.edit.is_some() && self.shelves_edit_key(key, &order, current) { return; }
        if key == 109 && self.shelves_grid.select_at.is_none() { self.shelves_grid.select_at = Some(Instant::now()); }
        match key {
            96 => self.close_shelves(order[current], true),
            97 | 108 => self.close_shelves(rack, false),
            99 if order[current] != NEW_TILE => self.organizer_tile(order[current]),
            100 if order[current] != NEW_TILE => self.confirm_hide_shelf(order[current]),
            19..=22 | 102 | 103 => {
                let layout = self.shelves_layout(&order);
                let next = move_tile(&layout.cells, current, key);
                self.choose_shelf_tile(&order, current, next);
                // Sideways, a held direction keeps going, as on the carousel.
                if layout.scroll == Scroll::Across && matches!(key, 21 | 22) {
                    let glider = &mut self.shelves_grid.glider;
                    glider.motion = Motion::Spring;
                    glider.finger = None;
                    let now = self.born.elapsed().as_millis() as u64;
                    glider.held = Some((key, now + slot_ui::shelf_feel::REPEAT_DELAY_MS, 0));
                }
            }
            _ => {}
        }
    }

    /// A direction let go: a held one stops.
    pub(super) fn shelves_release(&mut self, key: i32) {
        if key == 109 { self.shelves_grid.select_at = None; }
        let glider = &mut self.shelves_grid.glider;
        if glider.held.is_some_and(|(held, _, _)| held == key) { glider.held = None; }
    }

    /// Per frame, sideways: the held direction's steps, the spring, the
    /// fling.
    pub(super) fn shelves_glide(&mut self) {
        let ShelfOverlay::Shelves { rack } = self.overlay else { return };
        let order = self.shelf_grid_order();
        let layout = self.shelves_layout(&order);
        if layout.scroll != Scroll::Across {
            self.shelves_grid.glider = Glider::default();
            return;
        }
        let width = out_w() as f32;
        let now = Instant::now();
        let ms = self.born.elapsed().as_millis() as u64;
        let mut current = order.iter().position(|&r| r == rack).unwrap_or(0);
        let dt = self.shelves_grid.glider.tick.map_or(0.0, |t| (now - t).as_secs_f32().min(0.05));
        self.shelves_grid.glider.tick = Some(now);
        if let Some((key, due, fired)) = self.shelves_grid.glider.held {
            if ms >= due {
                current = move_tile(&layout.cells, current, key);
                let gap = slot_ui::shelf_feel::REPEAT_MS[fired.min(slot_ui::shelf_feel::REPEAT_MS.len() - 1)];
                self.shelves_grid.glider.held = Some((key, ms + gap, fired + 1));
            }
        }
        let max = (layout.extent - (width - 2.0 * MARGIN)).max(0.0);
        let pitch = layout.w + GAP;
        let target = layout.scroll_for(current, width);
        let omega = slot_ui::shelf_feel::OMEGA;
        let glider = &mut self.shelves_grid.glider;
        if !glider.placed {
            glider.x = target;
            glider.v = 0.0;
            glider.placed = true;
        }
        match glider.motion {
            Motion::Finger => {}
            Motion::Coast => {
                glider.v *= (-slot_ui::shelf_feel::COAST_FRICTION * dt).exp();
                glider.x += glider.v * dt;
                let edge = glider.x <= 0.0 || glider.x >= max;
                glider.x = glider.x.clamp(0.0, max);
                if let Some(next) = tile_in_column(&layout, current, column_at(&layout, glider.x, width)) {
                    current = next;
                }
                if edge || glider.v.abs() <= slot_ui::shelf_feel::COAST_END * pitch {
                    let land = (glider.x + glider.v / omega).clamp(0.0, max);
                    if let Some(next) = tile_in_column(&layout, current, column_at(&layout, land, width)) {
                        current = next;
                    }
                    glider.motion = Motion::Spring;
                    if edge { glider.v = 0.0; }
                }
            }
            Motion::Spring => {
                let target = layout.scroll_for(current, width);
                let accel = -2.0 * omega * glider.v - omega * omega * (glider.x - target);
                glider.v += accel * dt;
                glider.x += glider.v * dt;
            }
        }
        if let Some(&next) = order.get(current) {
            if next != rack { self.overlay = ShelfOverlay::Shelves { rack: next }; }
        }
    }

    /// Sideways, the page under the finger, as the carousel.
    fn shelves_finger(&mut self, action: u8, x: f32, y: f32, ms: i64, layout: &Showcase, order: &[usize]) {
        let width = out_w() as f32;
        let max = (layout.extent - (width - 2.0 * MARGIN)).max(0.0);
        let ShelfOverlay::Shelves { rack } = self.overlay else { return };
        let current = order.iter().position(|&r| r == rack).unwrap_or(0);
        let glider = &mut self.shelves_grid.glider;
        match action {
            0 => {
                // The row under the finger becomes the chosen one's as the
                // page goes (Siham 2026-11-25).
                let under = (0..layout.cells.len()).find(|&i| {
                    let [_, top, _, h] = layout.cells[i];
                    y >= top && y <= top + h
                });
                if let Some(row) = under.map(|i| (0..i).filter(|&j| layout.line[j] == layout.line[i]).count()) {
                    let col = layout.line[current];
                    let tiles: Vec<usize> = (0..layout.line.len()).filter(|&i| layout.line[i] == col).collect();
                    if let Some(&tile) = tiles.get(row) {
                        if let Some(&r) = order.get(tile) { self.overlay = ShelfOverlay::Shelves { rack: r }; }
                    }
                }
                let glider = &mut self.shelves_grid.glider;
                let caught = glider.motion == Motion::Coast || glider.v.abs() > 60.0;
                glider.held = None;
                glider.motion = Motion::Finger;
                glider.v = 0.0;
                let mut samples = std::collections::VecDeque::with_capacity(16);
                samples.push_back((ms, x));
                glider.finger = Some(Finger { x0: x, y0: y, ms0: ms, scroll0: glider.x, moved: false, caught, samples });
            }
            1 => {
                let Some(finger) = glider.finger.as_mut() else { return };
                if finger.samples.len() == 16 { finger.samples.pop_front(); }
                finger.samples.push_back((ms, x));
                if (x - finger.x0).abs() > 10.0 { finger.moved = true; }
                if !finger.moved { return; }
                let want = finger.scroll0 - (x - finger.x0);
                // Past an end the page gives a little, as a list does.
                glider.x = if want < 0.0 { want * 0.3 } else if want > max { max + (want - max) * 0.3 } else { want };
                if let Some(next) = tile_in_column(layout, current, column_at(layout, glider.x.clamp(0.0, max), width)) {
                    if let Some(&r) = order.get(next) { self.overlay = ShelfOverlay::Shelves { rack: r }; }
                }
            }
            _ => {
                let Some(finger) = glider.finger.take() else { return };
                let tap = action == 2 && !finger.moved && !finger.caught && ms - finger.ms0 <= 600
                    && (y - finger.y0).abs() <= 18.0;
                let pitch = layout.w + GAP;
                let speed = super::touch::speed_of(&finger.samples, ms);
                let v = (-speed * slot_ui::shelf_feel::FLING_GAIN)
                    .clamp(-slot_ui::shelf_feel::COAST_MAX * pitch, slot_ui::shelf_feel::COAST_MAX * pitch);
                glider.x = glider.x.clamp(0.0, max);
                if action == 2 && finger.moved && v.abs() > slot_ui::shelf_feel::COAST_END * pitch {
                    glider.v = v;
                    glider.motion = Motion::Coast;
                } else {
                    glider.v = 0.0;
                    glider.motion = Motion::Spring;
                    if finger.moved {
                        if let Some(next) = tile_in_column(layout, current, column_at(layout, glider.x, width)) {
                            if let Some(&r) = order.get(next) { self.overlay = ShelfOverlay::Shelves { rack: r }; }
                        }
                    }
                }
                if tap {
                    let scroll = glider.x;
                    for (index, &r) in order.iter().enumerate() {
                        let [left, top, w, h] = layout.cells[index];
                        let left = left - scroll;
                        if x >= left && x <= left + w && y >= top && y <= top + h {
                            self.close_shelves(r, true);
                            return;
                        }
                    }
                }
            }
        }
    }

    /// The tile under a finger, in the page as drawn.
    fn shelves_tile_under(&self, x: f32, y: f32) -> Option<usize> {
        let ShelfOverlay::Shelves { rack } = self.overlay else { return None };
        let order = self.shelf_grid_order();
        let layout = self.shelves_layout(&order);
        let current = order.iter().position(|&r| r == rack).unwrap_or(0);
        let scroll = self.shelves_scroll(&layout, current);
        order.iter().enumerate().find(|&(index, _)| {
            let [mut left, mut top, w, h] = layout.cells[index];
            match layout.scroll {
                Scroll::Across => left -= scroll,
                Scroll::Down => top -= scroll,
                Scroll::Still => {}
            }
            x >= left && x <= left + w && y >= top && y <= top + h
        }).map(|(_, &rack)| rack)
    }

    /// Editing, a finger on a tile that moves (a system or a collection)
    /// carries it: the others make room as it passes; lifting it drops it
    /// there (beta17.1). False: the finger is the page's.
    fn shelves_edit_drag(&mut self, action: u8, x: f32, y: f32) -> bool {
        if self.shelves_grid.edit.is_none() { return false; }
        match action {
            0 => {
                let tile = self.shelves_tile_under(x, y).filter(|&id| id != NEW_TILE
                    && (id >= COLLECTION_BASE || system_key(id).is_some()));
                self.shelves_grid.drag = tile.map(|id| (id, x, y, false));
                false
            }
            1 => {
                let Some((id, sx, sy, mut carrying)) = self.shelves_grid.drag else { return false };
                if !carrying && (x - sx).hypot(y - sy) > 18.0 {
                    // Start carrying: as A on it.
                    self.overlay = ShelfOverlay::Shelves { rack: id };
                    self.shelves_grid.moving = None;
                    self.shelves_grid.glider.finger = None;
                    self.shelves_grid.touch = None;
                    let order = self.shelf_grid_order();
                    if let Some(current) = order.iter().position(|&r| r == id) {
                        self.shelves_edit_key(96, &order, current);
                    }
                    carrying = self.shelves_grid.moving.is_some();
                    if !carrying { self.shelves_grid.drag = None; return false; }
                }
                self.shelves_grid.drag = Some((id, sx, sy, carrying));
                // Over another tile of its group: it takes that place.
                if let (Some(over), Some((ids, _, moving, systems))) = (self.shelves_tile_under(x, y), self.shelves_grid.moving.as_mut()) {
                    let key = if *systems { system_key(over) } else {
                        over.checked_sub(COLLECTION_BASE).and_then(|slot| self.organization.collection(slot)).map(|c| c.id.clone())
                    };
                    if let (Some(key), Some(from)) = (key, ids.iter().position(|k| *k == *moving)) {
                        if let Some(to) = ids.iter().position(|k| *k == key).filter(|&to| to != from) {
                            let item = ids.remove(from);
                            ids.insert(to, item);
                        }
                    }
                }
                true
            }
            _ => {
                let Some((_, _, _, carrying)) = self.shelves_grid.drag.take() else { return false };
                if carrying && action == 2 {
                    let order = self.shelf_grid_order();
                    if let ShelfOverlay::Shelves { rack } = self.overlay {
                        let current = order.iter().position(|&r| r == rack).unwrap_or(0);
                        self.shelves_edit_key(96, &order, current);
                    }
                } else if carrying {
                    let order = self.shelf_grid_order();
                    self.shelves_edit_key(97, &order, 0);
                }
                carrying
            }
        }
    }

    pub(super) fn shelves_touch(&mut self, action: u8, x: f32, y: f32, ms: i64) {
        if self.shelves_edit_drag(action, x, y) { return; }
        // A finger held still on a tile: the edit mode (beta17).
        match action {
            0 => self.shelves_grid.finger_at = Some((Instant::now(), x, y)),
            1 => if self.shelves_grid.finger_at.is_some_and(|(_, fx, fy)| (x - fx).hypot(y - fy) > 18.0) {
                self.shelves_grid.finger_at = None;
            },
            _ => self.shelves_grid.finger_at = None,
        }
        {
            let order = self.shelf_grid_order();
            let layout = self.shelves_layout(&order);
            if layout.scroll == Scroll::Across {
                self.shelves_finger(action, x, y, ms, &layout, &order);
                return;
            }
        }
        // Android: DOWN=0, MOVE=1, UP=2, CANCEL=3.
        if action == 0 {
            self.shelves_grid.touch = Some((x,y,ms));
            return;
        }
        if action == 1 { return; }
        let Some((sx,sy,at)) = self.shelves_grid.touch.take() else { return; };
        if action != 2 { return; }
        let ShelfOverlay::Shelves { rack } = self.overlay else { return; };
        let order = self.shelf_grid_order();
        let layout = self.shelves_layout(&order);
        let current = order.iter().position(|&r| r == rack).unwrap_or(0);
        let (dx, dy) = (x - sx, y - sy);
        // A swipe the way the page scrolls moves by as many tiles as it
        // went past, at least one.
        let swipe = match layout.scroll {
            Scroll::Across if dx.abs() > 34.0 && dx.abs() > dy.abs() =>
                Some((if dx < 0.0 { 22 } else { 21 }, dx.abs() / (layout.w + GAP))),
            Scroll::Down | Scroll::Still if dy.abs() > 34.0 && dy.abs() > dx.abs() =>
                Some((if dy < 0.0 { 20 } else { 19 }, dy.abs() / (layout.h + GAP))),
            _ => None,
        };
        if let Some((key, tiles)) = swipe {
            let mut next = current;
            for _ in 0..(tiles.round() as usize).clamp(1, 8) { next = move_tile(&layout.cells, next, key); }
            self.choose_shelf_tile(&order, current, next);
            return;
        }
        if dx.hypot(dy) > 18.0 || ms - at > 600 { return; }
        let scroll = self.shelves_scroll(&layout, current);
        for (index, &rack) in order.iter().enumerate() {
            let [mut left, mut top, w, h] = layout.cells[index];
            match layout.scroll {
                Scroll::Across => left -= scroll,
                Scroll::Down => top -= scroll,
                Scroll::Still => {}
            }
            if x >= left && x <= left + w && y >= top && y <= top + h {
                self.close_shelves(rack, true);
                return;
            }
        }
    }

    pub(super) fn prepare_shelves_grid(&mut self) {
        if self.game.is_some() || self.inserted || self.progress > 0.0 {
            if self.shelves_grid.animating() { self.shelves_grid.reset(); }
            return;
        }
        let open = matches!(self.overlay, ShelfOverlay::Shelves { .. });
        if !open {
            if self.shelves_grid.closing.is_some() && self.shelves_grid.animating() {
                self.prepare_showcase();
            }
            return;
        }
        if let Some((rack,select))=self.shelves_grid.pending_close {
            let done=self.shelves_grid.opened.is_none_or(|at|
                self.shelves_grid.blend(1.0,at)>=0.999);
            if done { self.close_shelves(rack,select); return; }
        }
        if self.shelf_grid_order().is_empty() {
            self.overlay = ShelfOverlay::None;
            self.shelves_grid.reset();
            return;
        }
        while self.make_shelves_face() {}
        self.tick_shelves_edit();
        if let ShelfOverlay::Shelves{rack}=self.overlay { self.follow_shelves_order(rack); }
        self.prepare_shelves_legend();
        self.prepare_showcase();
    }

    /// Shelves' words and marks made a few at a time while the shelf rests:
    /// all at its first opening held one frame for 53 ms (RG Rotate,
    /// 2027-01-01).
    pub(super) fn warm_shelves_faces(&mut self, budget: Duration) {
        let started = Instant::now();
        while started.elapsed() < budget && self.make_shelves_face() {}
    }

    /// One more of the faces every Shelves page shows; false once all are made.
    fn make_shelves_face(&mut self) -> bool {
        let names = Platform::ALL.iter().map(|p| p.name()).chain(["RECENTS", "FAVORITES", "GBA Video"]);
        if let Some(name) = names.into_iter().nth(self.shelves_grid.labels.len()) {
            let face = quick_value_face(name, true);
            self.shelves_grid.labels.push((self.gpu.create_face(&face), face.w, face.h));
            return true;
        }
        if self.shelves_grid.marks.is_none() {
            let clock = slot_ui::analog_clock_face(24, 10, 10, [250, 250, 250]);
            let star = slot_ui::star_face(2, [246, 195, 44]);
            self.shelves_grid.marks = Some([(self.gpu.create_face(&clock), clock.w, clock.h),
                (self.gpu.create_face(&star), star.w, star.h)]);
            return true;
        }
        if self.shelves_grid.extra.is_none() {
            let mut make = |text: &str| {
                let f = quick_value_face(text, true);
                (self.gpu.create_face(&f), f.w, f.h)
            };
            self.shelves_grid.extra = Some([make("+"), make("NEW COLLECTION"), make("EMPTY")]);
            return true;
        }
        if self.shelves_grid.corners.is_none() {
            self.shelves_grid.corners = Some(quarter_discs(&mut self.gpu));
            return true;
        }
        if self.shelves_grid.ring_corners.is_none() {
            self.shelves_grid.ring_corners = Some(quarter_rings(&mut self.gpu, TILE_R / (TILE_R + RING)));
            return true;
        }
        if let Some((key, word)) = [("L2 R2", "COLLECTIONS"), ("L2 R2", "SYSTEMS"), ("Y", "HIDE"), ("X", "OPTIONS")]
            .into_iter().find(|hint| !self.controls_hint_faces.contains_key(hint)) {
            self.controls_hint(key, word);
            return true;
        }
        let racks = self.shelves.len();
        if self.shelves_grid.counts.len() < racks { self.shelves_grid.counts.resize(racks, None); }
        for rack in 0..racks {
            let n = self.shelves[rack].carts.len();
            if n == 0 || self.shelves_grid.counts[rack].is_some_and(|(said, _)| said == n) { continue; }
            let face = quick_value_face(&n.to_string(), true);
            self.shelves_grid.counts[rack] = Some((n, (self.gpu.create_face(&face), face.w, face.h)));
            return true;
        }
        false
    }

    /// Only the buttons that do something on the chosen tile, in short
    /// words; a narrow screen drops the obvious A, then B, never the gaps
    /// (beta17, Siham 2026-12-03).
    fn prepare_shelves_legend(&mut self) {
        let ShelfOverlay::Shelves { rack } = self.overlay else { return; };
        let other = if rack >= COLLECTION_BASE { "SYSTEMS" } else { "COLLECTIONS" };
        let special = rack == RECENTS_RACK || rack == FAVORITES_RACK;
        let editing = self.shelves_grid.edit.is_some();
        let hide = if self.hidden_tile(rack) { "SHOW" } else { "HIDE" };
        let mut keys: Vec<(&'static str, &'static str)> = if self.shelves_grid.moving.is_some() {
            vec![("B", "CANCEL"), ("SWAP", "MOVE"), ("A", "DROP")]
        } else if editing && rack == NEW_TILE {
            vec![("B", "DONE"), ("L2 R2", other), ("A", "CREATE")]
        } else if editing && special {
            vec![("B", "DONE"), ("L2 R2", other)]
        } else if editing && rack >= COLLECTION_BASE {
            vec![("B", "DONE"), ("L2 R2", other), ("Y", hide), ("X", "OPTIONS"), ("A", "MOVE")]
        } else if editing {
            vec![("B", "DONE"), ("L2 R2", other), ("Y", hide), ("X", "OPTIONS"), ("A", "MOVE")]
        } else if rack == NEW_TILE {
            // B and A go without saying here (Siham, beta18.1): only what
            // the chosen tile adds.
            vec![("L2 R2", other), ("A", "CREATE")]
        } else if special {
            vec![("L2 R2", other)]
        } else {
            vec![("L2 R2", other), ("Y", "HIDE"), ("X", "OPTIONS")]
        };
        let mut hints: Vec<(slot_gfx::TexId, u32)> = keys.iter().map(|&(k, l)| self.controls_hint(k, l)).collect();
        for dropped in ["A", "B"] {
            if !legend_too_wide(&hints) { break; }
            if let Some(at) = keys.iter().position(|(k, _)| *k == dropped) { keys.remove(at); hints.remove(at); }
        }
        self.shelves_grid.legend = hints;
    }

    /// The buttons, faded while a message takes their place.
    fn draw_shelves_legend(&self, alpha: f32, out: &mut Vec<Draw>) {
        if !matches!(self.overlay, ShelfOverlay::Shelves { .. }) { return; }
        let start = out.len();
        out.push(Draw::Ink(self.menu_ink()));
        let fade = alpha * self.menu_feedback_alpha();
        for (tex, w, x) in centred_hints(&self.shelves_grid.legend, LEGEND_GAP) {
            out.push(Draw::Tex { x, y: self.legend_y(), w: w as f32, h: HINT_H as f32, tex, alpha: fade });
        }
        // Light and Original: keycaps as in Dark, words in the page's ink,
        // as on every other page (this page returns before theme_hints).
        self.theme_hints(start, out);
        out.push(Draw::Ink(None));
    }

    pub(super) fn draw_shelves_overlay(&self, out: &mut Vec<Draw>,row:Option<std::ops::Range<usize>>) -> bool {
        let (rack,target,alpha,scroll) = if let ShelfOverlay::Shelves { rack } = self.overlay {
            let a=self.shelves_grid.opened.map_or(1.0, |at|self.shelves_grid.blend(1.0,at));
            (rack,self.active,a,None)
        } else if matches!(self.overlay, ShelfOverlay::None) && !self.inserted && self.progress==0.0 {
            let Some((target,at)) = self.shelves_grid.closing else { return false; };
            let a=self.shelves_grid.blend(0.0,at);
            if a<=0.0 { return false; }
            (self.shelves_grid.closing_highlight.unwrap_or(target),target,a,self.shelves_grid.closing_scroll)
        } else { return false; };
        if alpha<=0.0 {return false;}
        let width = out_w();
        if self.shelf_grid_order().is_empty() { return true; }
        // Extract the real tile transforms, and let one flying copy own
        // each matched carousel slot. No duplicate face or cast shadow.
        let mut tiles=Vec::new();
        let mut flight=Vec::new();
        let morph=row.is_some() && target==self.active && alpha<0.999 && self.cart_ink().is_none();
        if morph {
            self.draw_showcase_inner(rack,alpha,scroll,Some((target,&mut flight)),&mut tiles);
        } else {
            self.draw_showcase_inner(rack,alpha,scroll,None,&mut tiles);
        }
        if alpha>0.0 && alpha<0.999 && !self.shelves_grid.logged_morph.replace(true) {
            crate::game::log_launch_timing(&format!("SHELVES morph active={} target={target} highlight={rack} row={} ink={} alpha={alpha:.3} flying={} tiles={}",self.active,row.is_some(),self.cart_ink().is_some(),flight.len(),tiles.len()));
        }
        if let Some(range)=row.filter(|_|!flight.is_empty()) {
            let skip:Vec<i32>=flight.iter().map(|f|f.slot).collect();
            let mut remainder=Vec::new();
            self.shelves[self.active].draw_row_except(&skip,1.0,&mut remainder);
            out.splice(range,remainder);
        }
        // The current wallpaper remains underneath, with the theme's veil.
        // Redraw the ground over the carousel so no slot or old carts show.
        let screen = [0.0,0.0,width as f32,OUT_H as f32];
        let backdrop = self.shown_backdrop();
        let mut ground = backdrop.ground;
        ground[3] = alpha;
        rect(out,screen,ground);
        if let Some((tex,tint,_)) = backdrop.wallpaper {
            out.push(Draw::Tex { x:0.0,y:0.0,w:width as f32,h:OUT_H as f32,tex,alpha });
            if tint > 0.0 { rect(out,screen,[0.0,0.0,0.0,tint*alpha]); }
            let mut veil = backdrop.veil;
            veil[3] *= alpha;
            rect(out,screen,veil);
        }
        out.extend(tiles);
        out.push(Draw::Ink(None));
        for f in flight {
            let [x,y,w,h]=morph_pose(f.carousel,f.tile,alpha);
            let turn=f.turn*alpha;
            let a=1.0+(f.tile_alpha-1.0)*alpha;
            if let Some(shadow)=f.shadow {
                out.push(shadow.draw_turned(x,y,w,h,a,turn));
            }
            out.push(if turn.abs()<0.0001 {Draw::Tex{x,y,w,h,tex:f.tex,alpha:a}}
                else {Draw::Turned{x,y,w,h,tex:f.tex,alpha:a,turn}});
            self.shelves[self.active].draw_transition_star(f.slot,[x,y,w,h],(1.0-alpha).powi(3),out);
        }
        self.draw_shelves_legend(alpha, out);
        true
    }
}

/// The words on a light Shelves page (the menus' dark ink, 28 28 32).
const SHOWCASE_DARK_INK: [f32; 3] = [28.0 / 255.0, 28.0 / 255.0, 32.0 / 255.0];
/// The chosen tile's outline on a light page, canvas pixels.
const RING: f32 = 2.5;
/// A tile's corner radius.
const TILE_R: f32 = 16.0;

/// A deep tone of a light ground's own colour, for the chosen tile's ring:
/// darker and a little richer (the Game Boy's green, the GBA's lavender, the
/// NES's rose, Light's cream each give their own).
fn deep_tone(ground: [f32; 4]) -> [f32; 3] {
    let luma = 0.299 * ground[0] + 0.587 * ground[1] + 0.114 * ground[2];
    [0, 1, 2].map(|i| ((ground[i] - luma) * 1.8 + luma * 0.5).clamp(0.0, 1.0))
}

impl Engine {
    /// The Shelves page's ground: the shelf on screen's, or while the page
    /// closes onto another system, the one it was showing.
    fn shown_backdrop(&self) -> Backdrop {
        let closing = self.shelves_grid.closing.is_some_and(|(_, at)| self.shelves_grid.blend(0.0, at) > 0.0);
        if closing && matches!(self.overlay, ShelfOverlay::None) {
            if let Some(backdrop) = self.shelves_grid.closing_backdrop { return backdrop; }
        }
        self.page_backdrop()
    }

    fn page_backdrop(&self) -> Backdrop {
        Backdrop { ground: menu_style::shelf_ground(), wallpaper: self.active_wallpaper(),
            veil: menu_style::scrim(0.62), light: self.showcase_on_light() }
    }

    /// Whether the Shelves page's ground is light: the shelf's colour, or
    /// the wallpaper (its top's brightness, darkened by its tint) under the
    /// theme's veil, as draw_shelves_overlay lays them.
    fn showcase_on_light(&self) -> bool {
        let luma = |c: [f32; 4]| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
        let mut light = luma(menu_style::shelf_ground());
        if let Some((_, tint, top)) = self.active_wallpaper() {
            let veil = menu_style::scrim(0.62);
            light = top.unwrap_or(0.5) * (1.0 - tint) * (1.0 - veil[3]) + luma(veil) * veil[3];
        }
        light > 0.5
    }
}

/// A rounded panel: three bands and four quarter discs, none overlapping.
pub(super) fn panel(out: &mut Vec<Draw>, corners: [slot_gfx::TexId; 4], [x, y, w, h]: [f32; 4], r: f32, c: [f32; 4],
         ink: Option<slot_gfx::InkMap>) {
    let r = r.min(w / 2.0).min(h / 2.0);
    rect(out, [x + r, y, w - 2.0 * r, h], c);
    rect(out, [x, y + r, r, h - 2.0 * r], c);
    rect(out, [x + w - r, y + r, r, h - 2.0 * r], c);
    let rgb = [c[0], c[1], c[2]];
    out.push(Draw::Ink(Some(slot_gfx::InkMap { paper: rgb, ink: rgb })));
    for (tex, cx, cy) in [(corners[0], x, y), (corners[1], x + w - r, y),
        (corners[2], x, y + h - r), (corners[3], x + w - r, y + h - r)] {
        out.push(Draw::Tex { x: cx, y: cy, w: r, h: r, tex, alpha: c[3] });
    }
    out.push(Draw::Ink(ink));
}

/// A rounded outline `t` wide whose outside is [x, y, w, h] with corner
/// radius `r`: four sides and four quarter rings (`quarter_rings` made for
/// (r - t) / r).
fn ring(out: &mut Vec<Draw>, rings: [slot_gfx::TexId; 4], [x, y, w, h]: [f32; 4], r: f32, t: f32, c: [f32; 4],
        ink: Option<slot_gfx::InkMap>) {
    let r = r.min(w / 2.0).min(h / 2.0);
    rect(out, [x + r, y, w - 2.0 * r, t], c);
    rect(out, [x + r, y + h - t, w - 2.0 * r, t], c);
    rect(out, [x, y + r, t, h - 2.0 * r], c);
    rect(out, [x + w - t, y + r, t, h - 2.0 * r], c);
    let rgb = [c[0], c[1], c[2]];
    out.push(Draw::Ink(Some(slot_gfx::InkMap { paper: rgb, ink: rgb })));
    for (tex, cx, cy) in [(rings[0], x, y), (rings[1], x + w - r, y),
        (rings[2], x, y + h - r), (rings[3], x + w - r, y + h - r)] {
        out.push(Draw::Tex { x: cx, y: cy, w: r, h: r, tex, alpha: c[3] });
    }
    out.push(Draw::Ink(ink));
}

/// White quarter rings, as quarter_discs with the middle `inner` (a share
/// of the radius) left clear.
fn quarter_rings(gpu: &mut Compositor, inner: f32) -> [slot_gfx::TexId; 4] {
    const N: u32 = 48;
    let hole = N as f32 * inner;
    let mut quarter = |fx: bool, fy: bool| {
        let mut rgba = vec![255u8; (N * N * 4) as usize];
        for y in 0..N {
            for x in 0..N {
                let (px, py) = (if fx { x as f32 + 0.5 } else { N as f32 - x as f32 - 0.5 },
                                if fy { y as f32 + 0.5 } else { N as f32 - y as f32 - 0.5 });
                let d = (px * px + py * py).sqrt();
                let a = (N as f32 - d + 0.5).clamp(0.0, 1.0) * (d - hole + 0.5).clamp(0.0, 1.0);
                rgba[((y * N + x) * 4 + 3) as usize] = (a * 255.0).round() as u8;
            }
        }
        gpu.create_texture(N, N, &rgba)
    };
    [quarter(false, false), quarter(true, false), quarter(false, true), quarter(true, true)]
}

fn quarter_discs(gpu: &mut Compositor) -> [slot_gfx::TexId; 4] {
    const N: u32 = 48;
    let mut disc = |fx: bool, fy: bool| {
        let mut rgba = vec![255u8; (N * N * 4) as usize];
        for y in 0..N {
            for x in 0..N {
                // The disc's centre at the panel's inner corner.
                let (px, py) = (if fx { x as f32 + 0.5 } else { N as f32 - x as f32 - 0.5 },
                                if fy { y as f32 + 0.5 } else { N as f32 - y as f32 - 0.5 });
                let d = (px * px + py * py).sqrt();
                let a = (N as f32 - d + 0.5).clamp(0.0, 1.0);
                rgba[((y * N + x) * 4 + 3) as usize] = (a * 255.0).round() as u8;
            }
        }
        gpu.create_texture(N, N, &rgba)
    };
    [disc(false, false), disc(true, false), disc(false, true), disc(true, true)]
}

/// How the page moves when the tiles don't all fit.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(super) enum Scroll { Still, Across, Down }

const GAP: f32 = 14.0;
/// The extra room between Recents and Favorites and the systems.
const SPLIT: f32 = 16.0;

/// Where the tiles go: as big as the screen allows for this many shelves,
/// in one to three still rows; past that, two rows that scroll sideways
/// (`down` false) or two visible rows that scroll down. Recents and
/// Favorites (the first `lead`) keep a row or a column of their own.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Showcase {
    pub w: f32,
    pub h: f32,
    pub scroll: Scroll,
    /// Each tile's place before scrolling, in the page's order.
    pub cells: Vec<[f32; 4]>,
    /// Each tile's row (or column, scrolling sideways), and where each starts.
    pub line: Vec<usize>,
    pub starts: Vec<f32>,
    /// How far the tiles reach sideways, from the margin.
    pub extent: f32,
}

fn lines(lead: usize, n: usize, len: usize) -> Vec<Vec<usize>> {
    let lead = lead.min(n);
    let mut out = Vec::new();
    for range in [0..lead, lead..n] {
        let items: Vec<usize> = range.collect();
        for chunk in items.chunks(len.max(1)) { out.push(chunk.to_vec()); }
    }
    out
}

pub(super) fn showcase(lead: usize, n: usize, width: f32, aspect: f32, down: bool) -> Showcase {
    if n == 0 {
        return Showcase { w: 0.0, h: 0.0, scroll: Scroll::Still, cells: Vec::new(), line: Vec::new(),
            starts: Vec::new(), extent: 0.0 };
    }
    let (top, bottom, margin) = (TOP - 2.0, BOTTOM + 6.0, MARGIN);
    let (aw, ah) = (width - 2.0 * margin, bottom - top);
    let split = if lead > 0 && lead < n { SPLIT } else { 0.0 };
    let lead_lines = |len: usize| lead.min(n).div_ceil(len.max(1));
    // Rows, each centred across the page; `y0` the first row's top.
    let by_rows = |len: usize, w: f32, h: f32, y0: f32, scroll: Scroll| {
        let ls = lines(lead, n, len);
        let mut sh = Showcase { w, h, scroll, cells: vec![[0.0; 4]; n], line: vec![0; n],
            starts: Vec::new(), extent: aw };
        let mut y = y0;
        for (r, row) in ls.iter().enumerate() {
            if r > 0 { y += h + GAP + if r == lead_lines(len) { split } else { 0.0 }; }
            sh.starts.push(y);
            let used = row.len() as f32 * w + (row.len() as f32 - 1.0) * GAP;
            for (j, &i) in row.iter().enumerate() {
                sh.cells[i] = [margin + (aw - used) / 2.0 + j as f32 * (w + GAP), y, w, h];
                sh.line[i] = r;
            }
        }
        sh
    };
    let least = 150.0;
    let mut best: Option<Showcase> = None;
    // Fewest rows first: more rows only for clearly bigger tiles.
    for len in (1..=n.max(1)).rev() {
        let rows = lines(lead, n, len).len();
        if rows > 3 { continue; }
        let cols = (n - lead.min(n)).min(len).max(lead.min(n).min(len));
        let mut h = (ah - (rows - 1) as f32 * GAP - split) / rows as f32;
        let mut w = h * aspect;
        if cols as f32 * w + (cols as f32 - 1.0) * GAP > aw {
            w = (aw - (cols as f32 - 1.0) * GAP) / cols as f32;
            h = h.min(w / aspect);
        }
        if h < least { continue; }
        if best.as_ref().is_none_or(|b| w * h > b.w * b.h * 1.1) {
            let used = rows as f32 * h + (rows - 1) as f32 * GAP + split;
            best = Some(by_rows(len, w, h, top + (ah - used) / 2.0, Scroll::Still));
        }
    }
    if let Some(still) = best { return still; }
    if down {
        let h = (ah - GAP - split) / 2.0;
        let mut w = h * aspect;
        let cols = (((aw + GAP) / (w + GAP)).floor() as usize).max(2);
        if cols as f32 * (w + GAP) - GAP > aw { w = (aw - (cols as f32 - 1.0) * GAP) / cols as f32; }
        return by_rows(cols, w, h, top, Scroll::Down);
    }
    // Two rows, column by column, sideways.
    let h = (ah - GAP) / 2.0;
    let w = h * aspect;
    let ls = lines(lead, n, 2);
    let mut sh = Showcase { w, h, scroll: Scroll::Across, cells: vec![[0.0; 4]; n], line: vec![0; n],
        starts: Vec::new(), extent: 0.0 };
    let mut x = margin;
    for (c, column) in ls.iter().enumerate() {
        if c > 0 { x += w + GAP + if c == lead_lines(2) { split } else { 0.0 }; }
        sh.starts.push(x);
        let used = column.len() as f32 * h + (column.len() as f32 - 1.0) * GAP;
        for (j, &i) in column.iter().enumerate() {
            sh.cells[i] = [x, top + (ah - used) / 2.0 + j as f32 * (h + GAP), w, h];
            sh.line[i] = c;
        }
    }
    sh.extent = x + w - margin;
    sh
}

impl Showcase {
    /// How far the page has moved for tile `i` chosen: sideways, its column
    /// in the middle; down, whole rows, its row last of the two in view.
    pub fn scroll_for(&self, i: usize, width: f32) -> f32 {
        let Some(&line) = self.line.get(i) else { return 0.0 };
        match self.scroll {
            Scroll::Still => 0.0,
            Scroll::Across => {
                let room = width - 2.0 * MARGIN;
                (self.starts[line] - MARGIN - (room - self.w) / 2.0).clamp(0.0, (self.extent - room).max(0.0))
            }
            Scroll::Down => self.starts[line.saturating_sub(1)] - self.starts[0],
        }
    }
}

impl Engine {
    /// A shelf's carts as the page shows them, the front one first: a
    /// shelf its chosen one, then the one before and after it, as the
    /// carousel shows them (face, or silhouette while it is drawn).
    pub(super) fn showcase_carts(&self, rack: usize) -> Vec<(slot_gfx::TexId, f32, Option<slot_ui::cartridge_shadow::CastShadow>,usize)> {
        let Some(shelf) = self.shelves.get(rack) else { return Vec::new() };
        let picks = shelf.showcase_indices();
        picks.into_iter().filter_map(|i| {
            let tex = shelf.face(i).or_else(|| shelf.silhouette(i))?;
            let (w, h) = slot_ui::shelf_box_for(&shelf.carts[i]);
            let shadow = shelf.face(i).and_then(|_| self.cached_cart_shadow(&shelf.carts[i]));
            Some((tex, w / h, shadow,i))
        }).collect()
    }

    pub(super) fn shelves_grid_corners(&self) -> Option<[slot_gfx::TexId; 4]> { self.shelves_grid.corners }

    /// The quarter discs and rings Shelves' tiles are made of, made if not
    /// yet (APPS draws its tiles as Shelves does, 3.5.0).
    pub(super) fn tile_corners(&mut self) -> ([slot_gfx::TexId; 4], [slot_gfx::TexId; 4]) {
        let corners = *self.shelves_grid.corners.get_or_insert_with(|| quarter_discs(&mut self.gpu));
        let rings = *self.shelves_grid.ring_corners
            .get_or_insert_with(|| quarter_rings(&mut self.gpu, TILE_R / (TILE_R + RING)));
        (corners, rings)
    }

    /// A tile as Shelves draws its own: see-through, lighter when chosen;
    /// on a light ground the chosen one outlined in a deep tone of it.
    pub(super) fn draw_tile(&self, out: &mut Vec<Draw>, rect: [f32; 4], chosen: bool, light: bool,
                            ground: [f32; 4], alpha: f32, ink: Option<slot_gfx::InkMap>) {
        let Some(corners) = self.shelves_grid.corners else { return };
        let [x, y, w, h] = rect;
        let fill = match (light, chosen) {
            (false, false) => 0.065, (false, true) => 0.15, (true, false) => 0.38, (true, true) => 0.62,
        };
        panel(out, corners, rect, TILE_R, [1.0, 1.0, 1.0, fill * alpha], ink);
        if light && chosen {
            if let Some(rings) = self.shelves_grid.ring_corners {
                let [r, g, b] = deep_tone(ground);
                ring(out, rings, [x - RING, y - RING, w + 2.0 * RING, h + 2.0 * RING], TILE_R + RING,
                    RING, [r, g, b, alpha], ink);
            }
        }
    }

    pub(super) fn prepare_showcase(&mut self) {
        while self.make_shelves_face() {}
    }

    fn draw_showcase_inner(&self,rack:usize,alpha:f32,scroll_override:Option<f32>,
        mut flight:Option<(usize,&mut Vec<FlightCard>)>,out:&mut Vec<Draw>) {
        let width = out_w() as f32;
        let order = self.shelf_grid_order();
        let Some(corners) = self.shelves_grid.corners else { return };
        // The words' colour follows the page's own ground, not the menus':
        // Original's shelves are light even under a dark bar (the GBA's
        // lavender under its indigo), and the veil over a wallpaper is
        // black or the light ground.
        let Backdrop { light, ground, .. } = self.shown_backdrop();
        let ink = light.then_some(slot_gfx::InkMap {
            paper: [ground[0], ground[1], ground[2]],
            ink: SHOWCASE_DARK_INK,
        });
        let layout = self.shelves_layout(&order);
        let selected = order.iter().position(|&r| r == rack).unwrap_or(0);
        let scroll = scroll_override.unwrap_or_else(||self.shelves_scroll(&layout, selected));
        let (top, bottom) = (TOP - 3.0, BOTTOM + 7.0);
        if layout.scroll == Scroll::Across {
            // Each edge fades while there is more page beyond it, and the
            // fade goes as the page comes to that end, never at once.
            let feather = layout.w * 0.45;
            let max = (layout.extent - (width - 2.0 * MARGIN)).max(0.0);
            let ease = |room: f32| feather * (room / (layout.w * 0.5)).clamp(0.0, 1.0);
            out.push(Draw::Span(Some(slot_gfx::Span { left: 8.0, right: width - 8.0,
                feather_left: ease(scroll).max(0.01), feather_right: ease(max - scroll).max(0.01) })));
        }
        // Text on the theme: white on Dark and OLED, the palette's ink on
        // Light and Original's light plastics.
        let ink_rgb = ink.map_or([1.0, 1.0, 1.0], |m| m.ink);
        let pill_text = if light { [1.0, 1.0, 1.0] } else { [0.11, 0.11, 0.125] };
        let editing = self.shelves_grid.edit.is_some();
        let time = self.born.elapsed().as_millis() as u64;
        let moving_rack = self.shelves_grid.moving.as_ref().and_then(|(_, _, id, systems)| if *systems {
            system_rack(id)
        } else {
            self.organization.collections.iter().find(|c| &c.id == id).map(|c| COLLECTION_BASE + c.slot)
        });
        // The order just changed: each tile slides from where it was, new
        // ones fade in; the other group comes in from the side (beta20).
        let relayout = self.shelves_grid.relayout.as_ref().map(|(old, at, other)|
            (old, slot_ui::ease((at.elapsed().as_secs_f32() / RELAYOUT_S).clamp(0.0, 1.0)), *other))
            .filter(|(_, e, _)| *e < 1.0);
        for (index, &id) in order.iter().enumerate() {
            let [mut x, mut y, mut w, mut h] = layout.cells[index];
            match layout.scroll {
                Scroll::Across => x -= scroll,
                Scroll::Down => y -= scroll,
                Scroll::Still => {}
            }
            let mut appear = 1.0;
            if let Some((old, e, other)) = relayout {
                if let Some((_, from)) = old.iter().find(|(o, _)| *o == id) {
                    [x, y, w, h] = morph_pose(*from, [x, y, w, h], e);
                } else {
                    appear = e;
                    if other { x += 80.0 * (1.0 - e); }
                }
            }
            // B may cancel from another column/row. Even a completely
            // off-screen destination tile supplies its actual flight origin.
            let owns_flight=flight.as_ref().is_some_and(|(target,_)|*target==id);
            if (x + w < 0.0 || x > width) && !owns_flight { continue; }
            // Scrolling down, a row on its way in or out fades at the edge.
            let outside = (top - y).max(0.0) + (y + h - bottom).max(0.0);
            if outside > h * 0.4 && !owns_flight { continue; }
            let alpha = alpha * (1.0 - outside / (h * 0.4)).clamp(0.0,1.0) * appear;
            // Editing: hidden tiles see-through, the moved one lifted, the
            // carts swaying (beta17); fading in or out of it (beta20).
            let alpha = alpha * self.tile_see(id, editing);
            if moving_rack == Some(id) { y -= 8.0; }
            // Recents and Favorites never move: they keep still.
            let fixed = id == RECENTS_RACK || id == FAVORITES_RACK;
            let sway = if editing && !fixed { crate::collection_editing::soft_jiggle(time, index as f32 * 0.21).to_radians() } else { 0.0 };
            let chosen = index == selected;
            let special = id == RECENTS_RACK || id == FAVORITES_RACK;
            let a = alpha * if chosen { 1.0 } else { 0.86 };
            let label_h = (h * 0.085).clamp(14.0, 20.0);
            // The name's pill keeps a margin under it, as at the sides.
            let pill_h = label_h + 6.0;
            let name_y = y + h - 10.0 - pill_h / 2.0;
            let foot = name_y - pill_h / 2.0 - 4.0;
            let fill = match (light, chosen) {
                (false, false) => [1.0, 1.0, 1.0, 0.065], (false, true) => [1.0, 1.0, 1.0, 0.15],
                (true, false) => [1.0, 1.0, 1.0, 0.38], (true, true) => [1.0, 1.0, 1.0, 0.92],
            };
            // "+" and an empty collection have no carts to show: their card
            // stays see-through whatever the theme, its cart's place filled
            // instead (Siham 2026-12-05).
            let empty_tile = id == NEW_TILE || self.empty_collection_tile(id);
            if light && chosen && empty_tile {
                // See-through, a little lighter than when not chosen (as
                // in Dark); its name's dark pill says it is the one.
                panel(out, corners, [x, y, w, h], 16.0, [1.0, 1.0, 1.0, 0.35 * alpha], ink);
            } else if light && chosen {
                // On a light ground the chosen tile is see-through, lighter
                // than the others, and outlined in a deep tone of the
                // theme's own colour (Siham 2026-12-09: an opaque white one
                // clashed with Original's and Light's colours).
                panel(out, corners, [x, y, w, h], TILE_R, [1.0, 1.0, 1.0, 0.62 * alpha], ink);
                if let Some(rings) = self.shelves_grid.ring_corners {
                    let [r, g, b] = deep_tone(ground);
                    ring(out, rings, [x - RING, y - RING, w + 2.0 * RING, h + 2.0 * RING], TILE_R + RING,
                        RING, [r, g, b, alpha], ink);
                }
            } else {
                panel(out, corners, [x, y, w, h], 16.0, [fill[0], fill[1], fill[2], fill[3] * alpha], ink);
            }
            // The carts, lightly fanned, inside their tile even lifted:
            // under the corner pills, over the name's pill, never touching.
            let mut carts = if id == VIDEO_RACK || id < self.shelves.len() { self.showcase_carts(id) } else { Vec::new() };
            // GRID: a system's chosen cart alone, large; Recents and
            // Favorites keep their fan (Siham 2026-11-25).
            if self.settings.shelves_grid && !special && id < COLLECTION_BASE { carts.truncate(1); }
            let inner = w - 2.0 * 14.0;
            let lift_px = if chosen { 5.0 } else { 0.0 };
            let top_clear = y + 8.0 + 2.0 * PILL_R + 4.0;
            let base = foot - 6.0 - lift_px;
            // The room a lifted cart has; one at rest is a little smaller.
            let room_h = foot - 11.0 - top_clear;
            let rest = if chosen { 1.0 } else { 1.0 / 1.04 };
            let cx = x + w / 2.0;
            let widest = carts.iter().map(|c| c.1).fold(0.1f32, f32::max);
            // The chosen tile opens its fan a little wider.
            let (turn, spread, back) = if chosen { (0.15f32, 0.30f32, 0.88f32) } else { (0.12, 0.24, 0.9) };
            let front_h = if carts.len() > 1 {
                let half = spread * widest + back * 0.5 * (widest * turn.cos() + turn.sin());
                room_h.min(inner / (2.0 * half)) * rest
            } else {
                room_h.min(inner / widest) * rest
            };
            let draw_order: &[(usize, f32)] = match carts.len() {
                3 => &[(1, -1.0), (2, 1.0), (0, 0.0)],
                2 => &[(1, 1.0), (0, 0.0)],
                1 => &[(0, 0.0)],
                _ => &[],
            };
            // "+" and an empty collection: a square outline and its sign,
            // as the collection picker draws them.
            if id == NEW_TILE || self.empty_collection_tile(id) {
                if let Some(extra) = self.shelves_grid.extra {
                    // A cart's dashed outline, its sign inside (beta20).
                    let ch = (room_h * 0.72).min(inner * 0.72 / 0.86);
                    let line = [ink_rgb[0], ink_rgb[1], ink_rgb[2], a * 0.65];
                    // Its place filled, lighter than the card around it.
                    let cw = (ch * 0.86).round();
                    let place = [(cx - cw / 2.0).round(), (base - ch).round(), cw, ch.round()];
                    let filled = if light { [1.0, 1.0, 1.0, 0.55 * a] } else { [1.0, 1.0, 1.0, 0.16 * a] };
                    panel(out, corners, place, 6.0, filled, ink);
                    dashed_cart(out, cx, base, ch, line);
                    out.push(Draw::Ink(ink));
                    let sign = if id == NEW_TILE { extra[0] } else { extra[2] };
                    fit(sign, cx, base - ch * 0.55, ch * 0.86 - 12.0, if id == NEW_TILE { 26.0 } else { 18.0 }, a, out);
                }
            }
            // The carts in their own colours, whatever the theme.
            out.push(Draw::Ink(None));
            for &(slot, side) in draw_order {
                let (tex, aspect, shadow,cart_index) = carts[slot];
                let ch = if side == 0.0 { front_h } else { front_h * back };
                let cw = ch * aspect;
                let dx = side * front_h * widest * spread;
                let dy = if side == 0.0 { 0.0 } else { 0.5 * cw * turn.sin() };
                let (left, y0) = (cx + dx - cw / 2.0, base - ch - dy);
                if let Some((target,flights))=flight.as_mut() {
                    if *target==id {
                        let shelf=&self.shelves[id];
                        let preferred=side as i32;
                        let pose=shelf.transition_poses().into_iter()
                            .filter(|(offset,i,_)|*i==cart_index && !flights.iter().any(|f|f.slot==*offset))
                            .min_by_key(|(offset,_,_)|(*offset-preferred).abs());
                        if let Some((slot,_,carousel))=pose {
                            // A silhouette can safely fly too; no extra
                            // textures are allocated during the animation.
                            flights.push(FlightCard{slot,tex,tile:[left,y0,cw,ch],carousel,
                                turn:side*turn,shadow,tile_alpha:(1.0-outside/(h*0.4)).clamp(0.0,1.0)});
                            continue;
                        }
                    }
                }
                // The old fan-wide ellipse is replaced by each cartridge's
                // real shadow. Match the face transform and page fade exactly.
                if let Some(shadow) = shadow {
                    out.push(if side == 0.0 {
                        shadow.draw(left, y0, cw, ch, alpha)
                    } else {
                        shadow.draw_turned(left, y0, cw, ch, alpha, side * turn)
                    });
                }
                // Opaque, chosen or not: a see-through cart muddies its label.
                if side == 0.0 && sway == 0.0 {
                    out.push(Draw::Tex { x: left, y: y0, w: cw, h: ch, tex, alpha });
                } else {
                    out.push(Draw::Turned { x: left, y: y0, w: cw, h: ch, tex, alpha, turn: side * turn + sway });
                }
            }
            out.push(Draw::Ink(ink));
            // Recents and Favorites: their sign in the corner.
            if special {
                if let Some(marks) = self.shelves_grid.marks {
                    let mark = marks[usize::from(id == FAVORITES_RACK)];
                    let r = PILL_R;
                    let (mx, my) = (x + w - r * 2.0 - 8.0, y + 8.0);
                    let disc = if light { [0.10, 0.10, 0.11] } else { [0.32, 0.32, 0.34] };
                    panel(out, corners, [mx, my, r * 2.0, r * 2.0], r, [disc[0], disc[1], disc[2], 0.95 * alpha], ink);
                    out.push(Draw::Ink(None));
                    fit(mark, mx + r, my + r, r * 1.3, r * 1.3, alpha, out);
                    out.push(Draw::Ink(ink));
                }
            }
            // The name, in a pill when chosen.
            let label = if id == NEW_TILE {
                self.shelves_grid.extra.map(|extra| extra[1])
            } else if id >= COLLECTION_BASE {
                self.collection_faces.get(id - COLLECTION_BASE).and_then(|f| f.as_ref()).map(|(_, _, tile)| *tile)
            } else { self.shelves_grid.labels.get(id).copied() };
            if let Some(face) = label {
                if chosen {
                    let scale = (label_h / face.2.max(1) as f32).min((w - 28.0) / face.1.max(1) as f32);
                    let (fw, fh) = (face.1 as f32 * scale, face.2 as f32 * scale);
                    let pill = [cx - fw / 2.0 - 12.0, name_y - fh / 2.0 - 3.0, fw + 24.0, fh + 6.0];
                    let pc = [ink_rgb[0], ink_rgb[1], ink_rgb[2], alpha];
                    panel(out, corners, pill, (fh + 6.0) / 2.0, pc, ink);
                    out.push(Draw::Ink(Some(slot_gfx::InkMap { paper: pill_text, ink: pill_text })));
                    fit(face, cx, name_y, w - 28.0, label_h, alpha, out);
                } else {
                    out.push(Draw::Ink(ink));
                    fit(face, cx, name_y, w - 28.0, label_h, a * 0.92, out);
                }
                out.push(Draw::Ink(ink));
            }
            // How many games: the number alone, large, in a round pill in
            // the top-left corner, as the badge opposite; wider past 99.
            if let Some(Some((_, face))) = self.shelves_grid.counts.get(id) {
                let r = PILL_R;
                let th = r * 1.55;
                let tw = face.1 as f32 * th / face.2.max(1) as f32;
                let pw = (tw + 10.0).max(r * 2.0);
                let (px, py) = (x + 8.0, y + 8.0);
                let disc = if light { [0.10, 0.10, 0.11] } else { [0.32, 0.32, 0.34] };
                panel(out, corners, [px, py, pw, r * 2.0], r, [disc[0], disc[1], disc[2], 0.95 * alpha], ink);
                out.push(Draw::Ink(None));
                fit(*face, px + pw / 2.0, py + r, pw - 6.0, th, alpha, out);
                out.push(Draw::Ink(ink));
            }
        }
        if layout.scroll == Scroll::Across {
            out.push(Draw::Span(None));
        }
        // Scrolling down: a thin bar on the right says where the page is.
        if layout.scroll == Scroll::Down {
            let last = layout.cells.iter().map(|c| c[1] + c[3]).fold(0.0f32, f32::max);
            let (track_top, view) = (TOP - 2.0, BOTTOM + 6.0 - (TOP - 2.0));
            let total = (last - (TOP - 2.0)).max(view);
            let tone = if light { 0.0 } else { 1.0 };
            let bx = width - MARGIN / 2.0 - 1.5;
            rect(out, [bx, track_top, 3.0, view], [tone, tone, tone, 0.12 * alpha]);
            rect(out, [bx, track_top + view * scroll / total, 3.0, view * view / total], [tone, tone, tone, 0.6 * alpha]);
        }
        out.push(Draw::Ink(None));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// $SCRATCH_SHELVES (design check): the shelves page in Scroll and Grid,
    /// with every system, six, three and two, in Dark and Light, on the
    /// panel in $SCRATCH_PANEL. Labels from $SCRATCH_LABELS:
    /// <SYSTEM>__<title>.png.
    #[test]
    fn render_shelves() {
        let Ok(dir) = std::env::var("SCRATCH_SHELVES") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some((w, h)) = std::env::var("SCRATCH_PANEL").ok().as_deref()
            .and_then(|size| size.split_once('x'))
            .and_then(|(w, h)| Some((w.parse::<u64>().ok()?, h.parse::<u64>().ok()?))) {
            PANEL_SIZE.store(w << 32 | h, Ordering::Release);
        }
        let ext = |p: &str| match p {
            "GBA" => "gba", "GB" => "gb", "GBC" => "gbc", "NES" => "nes", "SNES" => "sfc", "MD" => "md",
            "SMS" => "sms", "GG" => "gg", "NGP" => "ngc", "WS" => "wsc", "LYNX" => "lnx", _ => "min",
        };
        let mut games: Vec<(String, String, Option<std::path::PathBuf>)> = Vec::new();
        if let Ok(labels) = std::env::var("SCRATCH_LABELS") {
            let mut files: Vec<_> = std::fs::read_dir(labels).unwrap().flatten().map(|f| f.path()).collect();
            files.sort();
            for file in files {
                let name = file.file_stem().unwrap().to_string_lossy().to_string();
                if let Some((system, title)) = name.split_once("__") {
                    games.push((system.to_owned(), title.to_owned(), Some(file.clone())));
                }
            }
        }
        for (system, title) in [("GBA", "Pokemon Emerald"), ("GB", "Tetris"), ("GBC", "Pokemon Crystal"),
            ("NES", "Super Mario Bros. 3"), ("SNES", "Super Metroid"), ("MD", "Sonic The Hedgehog"),
            ("SMS", "Alex Kidd in Miracle World"), ("GG", "Columns"), ("NGP", "Metal Slug - 1st Mission"),
            ("WS", "Gunpey"), ("LYNX", "California Games"), ("POKEMINI", "Pokemon Pinball Mini")] {
            if games.iter().filter(|g| g.0 == system).count() < 3 {
                for n in 0..3 { games.push((system.into(), format!("{title} {}", n + 1), None)); }
            }
        }
        let entries = |systems: &[&str]| -> Vec<RomEntry> {
            let json: Vec<String> = games.iter().enumerate().filter(|(_, g)| systems.contains(&g.0.as_str()))
                .map(|(i, (system, title, _))| format!(
                    r#"{{"title":{t},"filename":{f},"platform":"{system}","uri":"content://roms/{i}.{e}"}}"#,
                    t = serde_json::to_string(title).unwrap(),
                    f = serde_json::to_string(&format!("{title}.{}", ext(system))).unwrap(), e = ext(system)))
                .collect();
            serde_json::from_str(&format!("[{}]", json.join(","))).unwrap()
        };
        let all = ["GBA", "GB", "GBC", "NES", "SNES", "MD", "SMS", "GG", "NGP", "WS", "LYNX", "POKEMINI"];
        let sets: [(&str, &[&str], Platform, bool); 4] = [
            ("all", &all, Platform::Snes, true),
            ("six", &["GBA", "GB", "GBC", "NES", "SNES", "MD"], Platform::Gbc, true),
            ("three", &["GBA", "SNES", "MD"], Platform::Md, false),
            ("two", &["GBA", "SNES"], Platform::Snes, false),
        ];
        let _surface = slot_gfx::TestEgl::new();
        for (set, systems, selected, specials) in sets {
            menu_style::set_palette(None);
            menu_style::set_oled(false);
            let mut engine = Engine::new(1, Some(&entries(systems))).unwrap();
            engine.settings.appearance = crate::settings::Appearance::DARK;
            engine.settings.wallpaper = crate::settings::WallpaperPick::Default;
            engine.settings.show_recents = specials;
            // Each cart's own label.
            for sid in 0..engine.shelves.len() {
                for i in 0..engine.shelves[sid].carts.len() {
                    let title = engine.shelves[sid].carts[i].title.clone();
                    let system = engine.shelves[sid].carts[i].platform.system().dir;
                    if let Some((_, _, Some(file))) = games.iter().find(|g| g.1 == title && g.0 == system) {
                        engine.shelves[sid].carts[i].label = Some(file.clone());
                        engine.cart_render.invalidate((sid, i));
                    }
                }
            }
            if specials {
                let pick = |engine: &Engine, from: &[Platform]| -> Vec<slot_store::Cart> {
                    from.iter().filter_map(|p| engine.shelves[*p as usize].carts.first().cloned()).collect()
                };
                let recents = pick(&engine, &[Platform::Snes, Platform::Gba, Platform::Md, Platform::Gb]);
                let favorites = pick(&engine, &[Platform::Gbc, Platform::Nes, Platform::Md]);
                engine.shelves[RECENTS_RACK].update_carts(recents);
                engine.shelves[FAVORITES_RACK].update_carts(favorites);
            }
            // Every theme on the full set, the Original ones on consoles whose
            // bar is dark over a light shelf, on the theme's colour and on
            // the Theme wallpaper.
            if set != "all" { continue; }
            use crate::settings::{Appearance, WallpaperPick};
            let themes: [(&str, Appearance, Platform); 6] = [
                ("dark", Appearance::DARK, selected), ("light", Appearance::LIGHT, selected),
                ("original-gba", Appearance::ORIGINAL, Platform::Gba),
                ("original-pokemini", Appearance::ORIGINAL, Platform::Pokemini),
                ("original-gg", Appearance::ORIGINAL, Platform::Gg),
                ("original-gb", Appearance::ORIGINAL, Platform::Gb),
            ];
            for (theme, appearance, on) in themes {
                for (paper, pick) in [("none", WallpaperPick::None), ("theme", WallpaperPick::Default)] {
                    engine.settings.appearance = appearance;
                    engine.settings.wallpaper = pick;
                    engine.active = on as usize;
                    engine.reload_wallpaper(None);
                    for (style, grid) in [("scroll", false), ("grid", true)] {
                        engine.settings.shelves_grid = grid;
                        engine.active = on as usize;
                        engine.overlay = ShelfOverlay::Shelves { rack: on as usize };
                        engine.shelves_grid.opened = None;
                        for _ in 0..140 {
                            engine.draw(0, || {});
                            std::thread::sleep(std::time::Duration::from_millis(12));
                        }
                        let rgba = engine.gpu.read_frame();
                        let (w, h) = panel_size();
                        let file = std::io::BufWriter::new(std::fs::File::create(
                            dir.join(format!("{theme}_{paper}_{style}.png"))).unwrap());
                        let mut enc = png::Encoder::new(file, w, h);
                        enc.set_color(png::ColorType::Rgba);
                        enc.set_depth(png::BitDepth::Eight);
                        enc.write_header().unwrap().write_image_data(&rgba).unwrap();
                    }
                }
            }
        }
    }

    #[test]
    fn closing_onto_another_system_fades_instead_of_flashing() {
        // RPC, 3.3.0-rc1/rc2: B in Shelves, then a system with other colours:
        // the page's ground turned into the new system's on one frame
        // (rc2 still in Original with its wallpapers).
        use crate::settings::{Appearance, WallpaperPick};
        let json = |system: &str, ext: &str| format!(
            r#"{{"title":"{system} game","filename":"{system} game.{ext}","platform":"{system}","uri":"content://roms/{system}.{ext}"}}"#);
        let entries: Vec<RomEntry> = serde_json::from_str(&format!("[{},{}]", json("GB", "gb"), json("MD", "md"))).unwrap();
        let _surface = slot_gfx::TestEgl::new();
        let (gb, md) = (Platform::Gb as usize, Platform::Md as usize);
        for (appearance, pick) in [(Appearance::ORIGINAL, WallpaperPick::None), (Appearance::ORIGINAL, WallpaperPick::Default),
            (Appearance::LIGHT, WallpaperPick::Default), (Appearance::DARK, WallpaperPick::Default)] {
            menu_style::set_palette(None);
            menu_style::set_oled(false);
            let mut engine = Engine::new(1, Some(&entries)).unwrap();
            engine.settings.appearance = appearance;
            engine.settings.wallpaper = pick.clone();
            engine.settings.show_recents = false;
            engine.active = gb;
            engine.reload_wallpaper(None);
            engine.overlay = ShelfOverlay::Shelves { rack: md };
            engine.shelves_grid.opened = None;
            let luma = |engine: &mut Engine| {
                let rgba = engine.gpu.read_frame();
                let sum: f64 = rgba.chunks(4).map(|p| 0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64).sum();
                sum / (rgba.len() / 4) as f64
            };
            // Every shelf's own mosaic made, as long after start-up.
            let made = Instant::now();
            while engine.shelf_wallpaper_rx.is_some() && made.elapsed() < Duration::from_secs(60) {
                engine.draw(0, || {});
            }
            for _ in 0..20 { engine.draw(0, || {}); }
            let mut seen = vec![luma(&mut engine)];
            engine.close_shelves(md, true);
            assert_eq!(engine.active, md);
            for _ in 0..40 {
                engine.draw(0, || {});
                seen.push(luma(&mut engine));
                std::thread::sleep(std::time::Duration::from_millis(16));
            }
            let case = format!("{appearance:?} {pick:?}");
            eprintln!("SEEN {case} {seen:.0?}");
            let (first, last) = (seen[0], *seen.last().unwrap());
            let jump = seen.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
            assert!(jump < 20.0f64.max((first - last).abs() * 0.5), "{case}: one frame jumped {jump:.0}: {seen:.0?}");
        }
    }

    #[test]
    fn showcase_tiles_grow_when_few_and_scroll_when_many() {
        let few = showcase(0, 3, 720.0, 1.0, false);
        assert_eq!(few.scroll, Scroll::Still);
        assert!(few.cells.iter().all(|c| c[1] == few.cells[0][1]), "three systems share one row");
        let two = showcase(0, 2, 720.0, 1.0, false);
        assert!(two.w > few.w);
        // Recents and Favorites keep their own row, a little apart.
        let mixed = showcase(2, 5, 960.0, 1.0, false);
        assert_eq!(mixed.line[..], [0, 0, 1, 1, 1]);
        assert!(mixed.cells[2][1] - mixed.cells[0][1] >= mixed.h + GAP + SPLIT - 0.01);
        let across = showcase(2, 14, 720.0, 1.0, false);
        assert_eq!(across.scroll, Scroll::Across);
        assert_eq!(across.line[..3], [0, 0, 1]);
        assert_eq!(across.scroll_for(0, 720.0), 0.0);
        let down = showcase(2, 14, 720.0, 1.0, true);
        assert_eq!(down.scroll, Scroll::Down);
        assert_eq!(down.scroll_for(0, 720.0), 0.0);
        assert!(down.scroll_for(13, 720.0) > 0.0);
        for (sh, width) in [(&few, 720.0), (&two, 720.0), (&mixed, 960.0), (&down, 720.0)] {
            for c in &sh.cells { assert!(c[0] >= MARGIN - 0.01 && c[0] + c[2] <= width - MARGIN + 0.01, "{c:?}"); }
        }
    }
    #[test]
    fn shelves_only_nonempty_and_specials_first() {
        let gba=Platform::ALL.iter().position(|p|*p==Platform::Gba).unwrap();
        let gb=Platform::ALL.iter().position(|p|*p==Platform::Gb).unwrap();
        let present=|r| [gba,gb,RECENTS_RACK,FAVORITES_RACK,VIDEO_RACK].contains(&r);
        let order=shelf_order(present,true,&default_systems());
        assert_eq!(&order[..2], &[RECENTS_RACK,FAVORITES_RACK]);
        assert_eq!(order[order.iter().position(|&r|r==gba).unwrap()+1],VIDEO_RACK);
        assert!(!shelf_order(present,false,&default_systems()).contains(&RECENTS_RACK));
        assert!(shelf_order(|_|false,true,&default_systems()).is_empty());
        // The player's order: GB before GBA, the specials still first, GBA
        // Video still after the GBA.
        let mut systems=default_systems();
        systems.retain(|&r|r!=gb);
        systems.insert(0,gb);
        let order=shelf_order(present,true,&systems);
        assert_eq!(&order[..4], &[RECENTS_RACK,FAVORITES_RACK,gb,gba]);
        assert_eq!(order[4],VIDEO_RACK);
    }

    #[test]
    fn slots_own_order_holds_every_system_once() {
        let mut order = crate::organizer::DEFAULT_SYSTEMS.to_vec();
        assert_eq!(order[..6], [Platform::Gba, Platform::Gbc, Platform::Gb, Platform::N64, Platform::Snes, Platform::Nes]);
        assert_eq!(order.last(), Some(&Platform::Android));
        order.sort_by_key(|p| *p as usize);
        assert_eq!(order, Platform::ALL);
        // A player who never moved a system sees it; one who did keeps
        // theirs, a system they never saw coming after it.
        let all = crate::organizer::reorder_systems(&["md".into(), "gba".into()], &[]);
        assert_eq!(&all[..4], ["md", "gba", "gbc", "gb"]);
    }

    #[test]
    fn a_new_system_order_keeps_the_others_in_place() {
        let shown=vec!["gba".to_owned(),"gb".to_owned()];
        let all=crate::organizer::reorder_systems(&[],&shown);
        assert_eq!(all.len(),Platform::ALL.len());
        let at=|k:&str|all.iter().position(|x|x==k).unwrap();
        assert!(at("gba")<at("gb"));
    }
    #[test]
    fn the_page_under_the_finger_chooses_its_column() {
        let across = showcase(2, 14, 720.0, 1.0, false);
        assert_eq!(column_at(&across, 0.0, 720.0), 0);
        // Resting on a column chooses it; past the end, the last one.
        let tile = tile_in_column(&across, 0, 3).unwrap();
        assert_eq!(column_at(&across, across.scroll_for(tile, 720.0), 720.0), 3);
        assert_eq!(column_at(&across, 1.0e6, 720.0), across.starts.len() - 1);
        // The same row in the next column; a short column gives its last.
        assert_eq!(tile_in_column(&across, 1, 1), Some(3));
        assert_eq!(tile_in_column(&across, 0, 0), Some(0));
    }

    #[test]
    fn the_dpad_goes_to_the_nearest_tile_that_way() {
        // Recents and Favorites on a row of their own over three systems.
        let still = showcase(2, 5, 960.0, 1.0, false).cells;
        assert_eq!(move_tile(&still, 0, 22), 1);
        assert_eq!(move_tile(&still, 1, 22), 1, "nothing further right");
        assert_eq!(move_tile(&still, 0, 20), 2);
        assert_eq!(move_tile(&still, 1, 20), 3);
        assert_eq!(move_tile(&still, 3, 19), 0);
        assert_eq!(move_tile(&still, 4, 19), 1);
        assert_eq!(move_tile(&still, 2, 19), 0);
        assert_eq!(move_tile(&still, 2, 102), 1);
        assert_eq!(move_tile(&still, 4, 103), 4);
        // Sideways: column by column, the specials' column first.
        let across = showcase(2, 14, 720.0, 1.0, false);
        assert_eq!(across.scroll, Scroll::Across);
        assert_eq!(move_tile(&across.cells, 0, 20), 1);
        assert_eq!(move_tile(&across.cells, 0, 22), 2);
        assert_eq!(move_tile(&across.cells, 2, 21), 0);
        assert_eq!(move_tile(&across.cells, 2, 20), 3);
        // Down: rows of three under the specials' row.
        let down = showcase(2, 14, 720.0, 1.0, true);
        assert_eq!(move_tile(&down.cells, 0, 20), 2);
        assert_eq!(move_tile(&down.cells, 2, 22), 3);
        assert_eq!(move_tile(&down.cells, 13, 20), 13);
    }
}

#[cfg(test)]
mod morph_tests {
    use super::*;
    #[test]
    fn delayed_first_frame_does_not_consume_a_morph() {
        let old = Instant::now() - Duration::from_secs(2);
        let mut state = GridState { opened: Some(old), first_frame: true, ..Default::default() };
        assert_eq!(state.blend(1.0, old), 0.0);
        assert!(state.animating());
        state.presented();
        assert!(!state.first_frame);
        assert!(state.opened.unwrap() > old);
        state.blend_start = 1.0;
        state.closing = Some((0, old));
        state.first_frame = true;
        assert_eq!(state.blend(0.0, old), 1.0);
        state.presented();
        assert!(state.closing.unwrap().1 > old);
        assert!(state.animating());
    }

    /// Made at the first opening, they held it for 53 ms on the RG Rotate.
    #[test]
    fn shelves_first_opening_finds_its_words_already_made() {
        let _surface = slot_gfx::TestEgl::new();
        let entries: Vec<crate::library::RomEntry> = serde_json::from_str(
            r#"[{"title":"Game","platform":"GBA","uri":"content://shelves-test/Game.gba","code":"AFRE"}]"#).unwrap();
        let mut engine = Engine::new(1, Some(&entries)).unwrap();
        engine.warm_shelves_faces(Duration::ZERO);
        assert!(engine.shelves_grid.labels.is_empty(), "never past its time");
        engine.warm_shelves_faces(Duration::from_secs(60));
        assert_eq!(engine.shelves_grid.labels.len(), Platform::ALL.len() + 3);
        assert!(!engine.make_shelves_face(), "nothing left for the opening");
    }

    #[test]
    fn expensive_frames_cannot_skip_a_morph() {
        let start=Instant::now();
        let mut state=GridState { opened:Some(start),first_frame:true,..Default::default() };
        state.presented_at(start);
        state.presented_at(start+Duration::from_secs(2));
        let mid=state.blend(1.0,start);
        assert!(mid>0.0 && mid<0.5);
        for i in 1..=16 {
            state.presented_at(start+Duration::from_secs(2)+Duration::from_millis(i*20));
        }
        assert_eq!(state.blend(1.0,start),1.0);
        state.blend_start=1.0;
        state.closing=Some((0,start));
        state.first_frame=true;
        state.presented_at(start+Duration::from_secs(3));
        state.presented_at(start+Duration::from_secs(5));
        assert!(state.blend(0.0,start)>0.5);
    }

    #[test]
    fn morph_hits_both_real_rectangles_and_reverses_without_resetting() {
        let a=[20.0,70.0,300.0,160.0];let b=[410.0,220.0,90.0,48.0];
        assert_eq!(morph_pose(a,b,0.0),a);assert_eq!(morph_pose(a,b,1.0),b);
        let mid=morph_blend(0.0,1.0,MORPH_MS*0.5);
        assert_eq!(mid,0.5);assert_eq!(morph_blend(mid,0.0,0.0),mid);
        assert_eq!(morph_blend(mid,0.0,MORPH_MS*0.5),0.0);
        assert_eq!(morph_blend(mid,1.0,MORPH_MS*0.5),1.0);
    }
}
