//! The player's own overlays (3.2.3, Siham 2026-12-05): RetroArch-style
//! .png and .cfg files in the slot. folder's Overlays/<system>/, copied into
//! slot.'s own files by the folder's sync.
//!
//! As RetroArch, the picture covers the whole screen. Unlike RetroArch,
//! the game is placed in it by slot.: where the .cfg's custom viewport says,
//! or else in the PNG's largest transparent hole, as a share of the screen,
//! so it fits any panel of the same shape. A PNG of another shape than the
//! screen is not offered (never stretched out of shape).

use std::{collections::HashMap, fs, path::{Path, PathBuf}, sync::Mutex, time::SystemTime};
use slot_store::Platform;

/// The top folder in slot.'s files and in the slot. folder.
pub const DIR: &str = "Overlays";
/// How far a PNG's shape may be from the screen's (2%).
const SHAPE_TOLERANCE: f32 = 0.02;
/// A hole smaller than this share of the picture is not a game's window.
const SMALLEST_HOLE: f32 = 0.05;
/// A pixel this transparent or more is part of the hole.
const CLEAR_ALPHA: u8 = 128;
/// Largest side of the grid the hole is first looked for on.
const GRID: u32 = 512;

/// One overlay offered for a system on this screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Its name as saved: the .cfg's file name, or the .png's for a PNG alone.
    pub name: String,
    /// Shown in the menus: the name without its extension.
    pub label: String,
    pub png: PathBuf,
    /// Where the game goes, as a share of the screen: x, y, w, h.
    pub hole: [f32; 4],
}

impl Entry {
    pub fn id(&self) -> u32 { id(&self.name) }
}

/// A saved choice's number (per game settings keep numbers): FNV-1a of the
/// name, case ignored; never 0, which means "one of slot.'s own".
pub fn id(name: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in name.to_lowercase().bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h.max(1)
}

struct Registry {
    panel: Option<(u32, u32)>,
    lists: Vec<(Platform, Vec<Entry>)>,
    /// Each system's list.txt: the names in the player's order.
    orders: Vec<(Platform, Vec<String>)>,
}

impl Registry {
    fn list(&self, platform: Platform) -> Option<&Vec<Entry>> {
        self.lists.iter().find(|(p, _)| *p == platform).map(|(_, l)| l)
    }
    fn order(&self, platform: Platform) -> Option<&Vec<String>> {
        self.orders.iter().find(|(p, _)| *p == platform).map(|(_, l)| l)
    }
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry { panel: None, lists: Vec::new(), orders: Vec::new() });
type Key = (PathBuf, u64, Option<SystemTime>);
/// Each PNG's hole, worked out once per file version (decoding is slow).
static HOLES: Mutex<Option<HashMap<Key, Option<[f32; 4]>>>> = Mutex::new(None);

/// Look again at every system's folder under `root` (slot.'s files) for
/// the `panel`'s shape. Cheap when nothing changed.
pub fn refresh(root: &Path, panel: (u32, u32)) {
    let lists = Platform::ALL.into_iter()
        .map(|p| (p, scan(&root.join(DIR).join(p.dir_name()), panel)))
        .filter(|(_, list)| !list.is_empty())
        .collect();
    // The lists only once the slot. folder brought Overlays/ in.
    let orders = if root.join(DIR).is_dir() {
        Platform::ALL.into_iter().filter_map(|p| {
            let dir = root.join(DIR).join(p.dir_name());
            let theirs: Vec<String> = candidates(&dir).into_iter().map(|(name, _, _)| name).collect();
            Some((p, sync_list(&dir, ours_names(p), &theirs)?))
        }).collect()
    } else { Vec::new() };
    let mut registry = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    registry.panel = Some(panel);
    registry.lists = lists;
    registry.orders = orders;
}

/// One choice of a system's Overlay row.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice { Ours(crate::settings::Bezel), Theirs(Entry) }

/// The list's name of slot.'s overlays for `platform`, OFF left out (it
/// is always first).
fn ours_names(platform: Platform) -> Vec<&'static str> {
    crate::settings::Bezel::list(platform).iter()
        .filter(|b| **b != crate::settings::Bezel::None)
        .map(|b| b.list_name()).collect()
}

pub const LIST: &str = "list.txt";
/// The line over the hidden ones (Siham 2026-12-05).
const HIDDEN: &str = "HIDDEN:";
const LIST_HELP: &str = "# slot.: this system's overlays, in the order the menus show them (OFF always first).\n\
# Move a line to move it. Move it under HIDDEN: to hide it, back up to show it again.\n\
# New overlays are added at the end of the shown ones.\n\n";

fn hidden_mark(line: &str) -> bool {
    let line = line.trim().trim_matches(|c| c == '[' || c == ']').trim_end_matches(':');
    line.eq_ignore_ascii_case("hidden")
}

/// A system's list.txt, made or brought up to date (new overlays at the
/// end of the shown ones): the shown names in their order, or None when it
/// can't be written.
pub fn sync_list(dir: &Path, ours: Vec<&str>, theirs: &[String]) -> Option<Vec<String>> {
    sync_list_with(dir, LIST_HELP, ours, theirs)
}

/// The same for any list.txt, with its own help lines (the shaders').
pub fn sync_list_with(dir: &Path, help: &str, ours: Vec<&str>, theirs: &[String]) -> Option<Vec<String>> {
    let path = dir.join(LIST);
    let all: Vec<String> = ours.iter().map(|n| n.to_string()).chain(theirs.iter().cloned()).collect();
    let text = fs::read_to_string(&path).ok();
    let (mut shown, mut hidden) = (Vec::<String>::new(), Vec::<String>::new());
    let mut under = false;
    for line in text.as_deref().unwrap_or("").lines().map(str::trim) {
        if hidden_mark(line) { under = true; continue; }
        if line.is_empty() || line.starts_with('#') { continue; }
        if under { hidden.push(line.to_owned()) } else { shown.push(line.to_owned()) }
    }
    let is_in = |list: &[String], name: &str| list.iter().any(|n| n.eq_ignore_ascii_case(name));
    let new: Vec<String> = all.iter()
        .filter(|n| !is_in(&shown, n) && !is_in(&hidden, n)).cloned().collect();
    if text.is_some() && new.is_empty() { return Some(shown); }
    shown.extend(new);
    let mut out = String::from(help);
    for name in &shown { out.push_str(name); out.push('\n'); }
    out.push('\n');
    out.push_str(HIDDEN);
    out.push('\n');
    for name in &hidden { out.push_str(name); out.push('\n'); }
    fs::create_dir_all(dir).ok()?;
    slot_store::atomic_write(&path, out.as_bytes()).ok()?;
    Some(shown)
}

/// The Overlay row's choices after OFF: slot.'s (where they can show on
/// this screen) and the player's (of this screen's shape), in the order of
/// the system's list.txt; without one, slot.'s then the player's by name.
pub fn ordered(platform: Platform) -> Vec<Choice> {
    use crate::settings::Bezel;
    let registry = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    let ours_shown = registry.panel
        .is_none_or(|panel| crate::video_mode::builtin_bezel_offered(platform, panel));
    let ours: Vec<Bezel> = if ours_shown {
        Bezel::list(platform).iter().copied().filter(|b| *b != Bezel::None).collect()
    } else { Vec::new() };
    let theirs = registry.list(platform).cloned().unwrap_or_default();
    let Some(order) = registry.order(platform) else {
        return ours.into_iter().map(Choice::Ours)
            .chain(theirs.into_iter().map(Choice::Theirs)).collect();
    };
    let mut out: Vec<Choice> = Vec::new();
    for line in order {
        let found = ours.iter().find(|b| b.list_name().eq_ignore_ascii_case(line)).map(|b| Choice::Ours(*b))
            .or_else(|| theirs.iter().find(|e| e.name.eq_ignore_ascii_case(line)).map(|e| Choice::Theirs(e.clone())));
        if let Some(choice) = found {
            if !out.contains(&choice) { out.push(choice); }
        }
    }
    out
}

/// A system's choice hidden from its list.txt gives way to the list's first
/// (OFF when the list is empty). A player's overlay merely absent here (gone,
/// or another screen's shape) is left: slot.'s choice shows meanwhile.
pub fn fix_hidden(settings: &mut crate::settings::Settings, platform: Platform) {
    use crate::settings::Bezel;
    let (listed, ours_shown) = {
        let registry = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
        (registry.order(platform).is_some(), registry.panel
            .is_none_or(|panel| crate::video_mode::builtin_bezel_offered(platform, panel)))
    };
    if !listed { return; }
    let choices = ordered(platform);
    if let Some(name) = settings.custom_overlay_for(platform).map(str::to_owned) {
        let present = find(platform, &name).is_some();
        let kept = choices.iter().any(|c| matches!(c, Choice::Theirs(e) if e.name.eq_ignore_ascii_case(&name)));
        if !present || kept { return; }
        settings.set_custom_overlay_for(platform, None);
    } else {
        let bezel = settings.bezel_for(platform);
        // slot.'s own can't show on this screen anyway: nothing to hide.
        if bezel == Bezel::None || !ours_shown || choices.contains(&Choice::Ours(bezel)) { return; }
    }
    match choices.first() {
        Some(Choice::Ours(bezel)) => settings.set_bezel_for(platform, *bezel),
        Some(Choice::Theirs(entry)) => settings.set_custom_overlay_for(platform, Some(entry.name.clone())),
        None => settings.set_bezel_for(platform, Bezel::None),
    }
}

/// The overlays offered for `platform` on this screen, by name.
pub fn entries(platform: Platform) -> Vec<Entry> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).list(platform).cloned().unwrap_or_default()
}

pub fn has_any(platform: Platform) -> bool {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).list(platform).is_some_and(|l| !l.is_empty())
}

/// The screen the overlays were last looked at for.
pub fn panel() -> Option<(u32, u32)> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).panel
}

pub fn find(platform: Platform, name: &str) -> Option<Entry> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).list(platform)?
        .iter().find(|e| e.name.eq_ignore_ascii_case(name)).cloned()
}

pub fn find_id(platform: Platform, wanted: u32) -> Option<Entry> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).list(platform)?
        .iter().find(|e| e.id() == wanted).cloned()
}

/// For tests: what a scan would have found.
#[cfg(test)]
pub fn set_for_tests(panel: (u32, u32), platform: Platform, list: Vec<Entry>) {
    let mut registry = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    registry.panel = Some(panel);
    registry.lists.retain(|(p, _)| *p != platform);
    if !list.is_empty() { registry.lists.push((platform, list)); }
}

/// RetroArch's `key = "value"` lines.
fn cfg_values(text: &str) -> HashMap<String, String> {
    text.lines().filter_map(|line| {
        let line = line.trim();
        if line.starts_with('#') { return None; }
        let (key, value) = line.split_once('=')?;
        let value = value.trim();
        let value = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(value);
        Some((key.trim().to_ascii_lowercase(), value.to_owned()))
    }).collect()
}

/// A file a .cfg names, looked for in the same folder only (RetroArch
/// writes absolute paths or ":/overlays/...": only the name is kept, and
/// nothing outside the folder can be reached).
fn beside(dir: &Path, value: &str) -> Option<PathBuf> {
    let name = value.replace('\\', "/");
    let name = name.rsplit('/').next()?.trim();
    if name.is_empty() || name == "." || name == ".." { return None; }
    let found = fs::read_dir(dir).ok()?.flatten()
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))?;
    found.file_type().ok()?.is_file().then(|| found.path())
}

fn ext_is(path: &Path, ext: &str) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// A .cfg's picture and the game's place in it, if it has them: an
/// overlay .cfg (overlay0_overlay) or a game/core override naming one
/// (input_overlay), with RetroArch's custom viewport in either.
fn read_cfg(dir: &Path, cfg: &Path) -> Option<(PathBuf, Option<[f32; 4]>)> {
    let values = cfg_values(&fs::read_to_string(cfg).ok()?);
    let viewport = |v: &HashMap<String, String>| -> Option<[f32; 4]> {
        let n = |k: &str| v.get(k)?.trim().parse::<f32>().ok();
        Some([n("custom_viewport_x")?, n("custom_viewport_y")?,
              n("custom_viewport_width")?, n("custom_viewport_height")?])
    };
    if let Some(png) = values.get("overlay0_overlay").and_then(|v| beside(dir, v)) {
        return Some((png, viewport(&values)));
    }
    let inner = values.get("input_overlay").and_then(|v| beside(dir, v))?;
    if ext_is(&inner, "png") { return Some((inner, viewport(&values))); }
    if !ext_is(&inner, "cfg") || inner == cfg { return None; }
    let inner_values = cfg_values(&fs::read_to_string(&inner).ok()?);
    let png = inner_values.get("overlay0_overlay").and_then(|v| beside(dir, v))?;
    Some((png, viewport(&values).or_else(|| viewport(&inner_values))))
}

/// A PNG's size, from its header alone.
fn png_size(path: &Path) -> Option<(u32, u32)> {
    let file = fs::File::open(path).ok()?;
    let reader = png::Decoder::new(std::io::BufReader::new(file)).read_info().ok()?;
    let info = reader.info();
    Some((info.width, info.height))
}

pub fn same_shape(size: (u32, u32), panel: (u32, u32)) -> bool {
    let a = size.0.max(1) as f32 / size.1.max(1) as f32;
    let b = panel.0.max(1) as f32 / panel.1.max(1) as f32;
    (a / b - 1.0).abs() <= SHAPE_TOLERANCE
}

/// The overlays in one system's folder that fit `panel`, sorted by name.
pub fn scan(dir: &Path, panel: (u32, u32)) -> Vec<Entry> {
    let mut entries: Vec<Entry> = candidates(dir).into_iter().filter_map(|(name, png, viewport)| {
        let size = png_size(&png)?;
        if !same_shape(size, panel) { return None; }
        let hole = viewport.and_then(|vp| viewport_share(vp, size)).or_else(|| hole_of(&png))?;
        let label = Path::new(&name).file_stem().map_or(name.clone(), |s| s.to_string_lossy().into_owned());
        Some(Entry { name, label, png, hole })
    }).collect();
    entries.sort_by_key(|e| e.label.to_lowercase());
    entries
}

/// Every overlay in a system's folder, whatever its shape: name, picture
/// and viewport, by name.
fn candidates(dir: &Path) -> Vec<(String, PathBuf, Option<[f32; 4]>)> {
    let Ok(read) = fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<PathBuf> = read.flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
        .collect();
    files.sort();
    let mut found: Vec<(String, PathBuf, Option<[f32; 4]>)> = Vec::new();
    let mut used: Vec<PathBuf> = Vec::new();
    // Overrides with a viewport first, so an overlay .cfg they name is
    // the same overlay, not a second one.
    let mut cfgs: Vec<(PathBuf, PathBuf, Option<[f32; 4]>)> = files.iter()
        .filter(|p| ext_is(p, "cfg"))
        .filter_map(|cfg| read_cfg(dir, cfg).map(|(png, vp)| (cfg.clone(), png, vp)))
        .collect();
    cfgs.sort_by_key(|(_, _, vp)| vp.is_none());
    for (cfg, png, viewport) in cfgs {
        if used.contains(&png) { continue; }
        used.push(png.clone());
        found.push((file_name(&cfg), png, viewport));
    }
    for png in files.iter().filter(|p| ext_is(p, "png")) {
        if used.contains(png) { continue; }
        found.push((file_name(png), png.clone(), None));
    }
    found.sort_by_key(|(name, _, _)| name.to_lowercase());
    found
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// RetroArch's viewport (pixels of the screen the overlay was drawn for,
/// taken as the PNG's own size) as a share of the screen.
fn viewport_share(vp: [f32; 4], size: (u32, u32)) -> Option<[f32; 4]> {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let [x, y, vw, vh] = vp;
    let ok = x >= 0.0 && y >= 0.0 && vw >= 8.0 && vh >= 8.0 && x + vw <= w + 1.0 && y + vh <= h + 1.0;
    ok.then(|| [x / w, y / h, (vw / w).min(1.0 - x / w), (vh / h).min(1.0 - y / h)])
}

/// The PNG's hole, worked out once per version of the file.
fn hole_of(png: &Path) -> Option<[f32; 4]> {
    let meta = fs::metadata(png).ok()?;
    let key = (png.to_path_buf(), meta.len(), meta.modified().ok());
    if let Some(hole) = HOLES.lock().unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new).get(&key) {
        return *hole;
    }
    let hole = fs::read(png).ok().and_then(|bytes| slot_ui::decode_png(&bytes))
        .and_then(|(rgba, w, h)| {
            let [x, y, hw, hh] = find_hole(&rgba, w, h)?;
            let (w, h) = (w as f32, h as f32);
            Some([x as f32 / w, y as f32 / h, hw as f32 / w, hh as f32 / h])
        });
    HOLES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(key, hole);
    hole
}

fn clear(rgba: &[u8], w: u32, x: u32, y: u32) -> bool {
    rgba[((y * w + x) * 4 + 3) as usize] < CLEAR_ALPHA
}

/// The largest transparent rectangle-like region of an RGBA picture, in
/// its pixels (x, y, w, h): found on a coarse grid, then its edges taken
/// to the exact pixel along its middle lines.
pub fn find_hole(rgba: &[u8], w: u32, h: u32) -> Option<[u32; 4]> {
    if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize { return None; }
    let step = w.max(h).div_ceil(GRID).max(1);
    let (gw, gh) = (w.div_ceil(step), h.div_ceil(step));
    let cell = |gx: u32, gy: u32| clear(rgba, w, (gx * step + step / 2).min(w - 1), (gy * step + step / 2).min(h - 1));
    let mut seen = vec![false; (gw * gh) as usize];
    let mut best: Option<(u32, [u32; 4])> = None;
    let mut stack = Vec::new();
    for start in 0..gw * gh {
        if seen[start as usize] || !cell(start % gw, start / gw) { continue; }
        seen[start as usize] = true;
        stack.push(start);
        let (mut count, mut b) = (0u32, [u32::MAX, u32::MAX, 0, 0]);
        while let Some(at) = stack.pop() {
            let (x, y) = (at % gw, at / gw);
            count += 1;
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            let mut near = |nx: u32, ny: u32| {
                let n = (ny * gw + nx) as usize;
                if !seen[n] && cell(nx, ny) { seen[n] = true; stack.push(ny * gw + nx); }
            };
            if x > 0 { near(x - 1, y); }
            if x + 1 < gw { near(x + 1, y); }
            if y > 0 { near(x, y - 1); }
            if y + 1 < gh { near(x, y + 1); }
        }
        if best.is_none_or(|(c, _)| count > c) { best = Some((count, b)); }
    }
    let (count, [x0, y0, x1, y1]) = best?;
    let box_cells = (x1 - x0 + 1) * (y1 - y0 + 1);
    // A window, not scattered see-through bits nor a ring round the art.
    if (count as f32) < 0.85 * box_cells as f32 { return None; }
    if (box_cells as f32) < SMALLEST_HOLE * (gw * gh) as f32 { return None; }
    // Exact edges along the middle row and column of the box.
    let (mx, my) = (((x0 + x1) * step + step) / 2, ((y0 + y1) * step + step) / 2);
    let (mx, my) = (mx.min(w - 1), my.min(h - 1));
    if !clear(rgba, w, mx, my) { return None; }
    let mut left = mx;
    while left > 0 && clear(rgba, w, left - 1, my) { left -= 1; }
    let mut right = mx;
    while right + 1 < w && clear(rgba, w, right + 1, my) { right += 1; }
    let mut top = my;
    while top > 0 && clear(rgba, w, mx, top - 1) { top -= 1; }
    let mut bottom = my;
    while bottom + 1 < h && clear(rgba, w, mx, bottom + 1) { bottom += 1; }
    Some([left, top, right - left + 1, bottom - top + 1])
}

/// Where the picture sits up and down in a hole: against the top when the
/// hole touches the top of the screen (the art then below it), against the
/// bottom when it touches the bottom, else in the middle.
pub fn align(hole: [f32; 4]) -> slot_gfx::Align {
    const EDGE: f32 = 0.005;
    let touches_top = hole[1] <= EDGE;
    let touches_bottom = hole[1] + hole[3] >= 1.0 - EDGE;
    match (touches_top, touches_bottom) {
        (true, false) => slot_gfx::Align::Top,
        (false, true) => slot_gfx::Align::Bottom,
        _ => slot_gfx::Align::Middle,
    }
}

/// The overlay at the screen's size, straight RGBA.
pub fn load_scaled(entry: &Entry, panel: (u32, u32)) -> Option<Vec<u8>> {
    let bytes = fs::read(&entry.png).ok()?;
    let (rgba, w, h) = slot_ui::decode_png(&bytes)?;
    Some(resize(&rgba, (w, h), panel))
}

/// A resample with a tent filter as wide as the reduction (a box blur's
/// smoothness without its blocks), in premultiplied alpha so transparent
/// pixels' colours never bleed into the frame's edge.
pub fn resize(rgba: &[u8], from: (u32, u32), to: (u32, u32)) -> Vec<u8> {
    let (sw, sh) = (from.0 as usize, from.1 as usize);
    let (dw, dh) = (to.0.max(1) as usize, to.1.max(1) as usize);
    if (sw, sh) == (dw, dh) { return rgba.to_vec(); }
    let mut pre: Vec<f32> = Vec::with_capacity(sw * sh * 4);
    for px in rgba.chunks_exact(4) {
        let a = f32::from(px[3]) / 255.0;
        pre.extend_from_slice(&[f32::from(px[0]) * a, f32::from(px[1]) * a, f32::from(px[2]) * a, f32::from(px[3])]);
    }
    // Weights for one axis: for each output, (first source, weights).
    fn weights(src: usize, dst: usize) -> Vec<(usize, Vec<f32>)> {
        let scale = src as f32 / dst as f32;
        let support = scale.max(1.0);
        (0..dst).map(|i| {
            let centre = (i as f32 + 0.5) * scale - 0.5;
            let first = (centre - support).floor().max(0.0) as usize;
            let last = ((centre + support).ceil() as usize).min(src - 1);
            let mut w: Vec<f32> = (first..=last)
                .map(|j| (1.0 - (j as f32 - centre).abs() / support).max(0.0)).collect();
            let sum: f32 = w.iter().sum();
            if sum > 0.0 { for v in &mut w { *v /= sum; } } else { w = vec![1.0]; }
            (first, w)
        }).collect()
    }
    let wx = weights(sw, dw);
    let wy = weights(sh, dh);
    let mut across = vec![0f32; dw * sh * 4];
    for y in 0..sh {
        for (x, (first, w)) in wx.iter().enumerate() {
            let mut acc = [0f32; 4];
            for (k, wv) in w.iter().enumerate() {
                let s = (y * sw + first + k) * 4;
                for c in 0..4 { acc[c] += pre[s + c] * wv; }
            }
            across[(y * dw + x) * 4..][..4].copy_from_slice(&acc);
        }
    }
    let mut out = vec![0u8; dw * dh * 4];
    for (y, (first, w)) in wy.iter().enumerate() {
        for x in 0..dw {
            let mut acc = [0f32; 4];
            for (k, wv) in w.iter().enumerate() {
                let s = ((first + k) * dw + x) * 4;
                for c in 0..4 { acc[c] += across[s + c] * wv; }
            }
            let a = acc[3].clamp(0.0, 255.0);
            let o = (y * dw + x) * 4;
            if a > 0.0 {
                let k = 255.0 / a;
                for c in 0..3 { out[o + c] = (acc[c] * k).round().clamp(0.0, 255.0) as u8; }
            }
            out[o + 3] = a.round() as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A w x h opaque picture with a clear rectangle cut in it.
    fn frame(w: u32, h: u32, hole: [u32; 4]) -> Vec<u8> {
        let mut rgba = vec![255u8; (w * h * 4) as usize];
        for y in hole[1]..hole[1] + hole[3] {
            for x in hole[0]..hole[0] + hole[2] { rgba[((y * w + x) * 4 + 3) as usize] = 0; }
        }
        rgba
    }

    #[test]
    fn the_hole_is_found_to_the_pixel() {
        let hole = [213, 0, 1494, 1067];
        assert_eq!(find_hole(&frame(1920, 1280, hole), 1920, 1280), Some(hole));
        let hole = [120, 37, 721, 401];
        assert_eq!(find_hole(&frame(960, 640, hole), 960, 640), Some(hole));
    }

    #[test]
    fn no_hole_no_overlay() {
        assert_eq!(find_hole(&frame(960, 640, [0, 0, 0, 0]), 960, 640), None);
        // A pinhole is not a window.
        assert_eq!(find_hole(&frame(960, 640, [10, 10, 20, 20]), 960, 640), None);
    }

    #[test]
    fn the_picture_follows_the_hole_up_and_down() {
        assert_eq!(align([0.1, 0.0, 0.8, 0.8]), slot_gfx::Align::Top);
        assert_eq!(align([0.1, 0.2, 0.8, 0.8]), slot_gfx::Align::Bottom);
        assert_eq!(align([0.1, 0.1, 0.8, 0.8]), slot_gfx::Align::Middle);
        assert_eq!(align([0.1, 0.0, 0.8, 1.0]), slot_gfx::Align::Middle);
    }

    #[test]
    fn only_the_screens_shape_is_offered() {
        assert!(same_shape((1920, 1280), (960, 640)));
        assert!(same_shape((1334, 750), (1920, 1080)));
        assert!(!same_shape((1920, 1080), (960, 640)));
        assert!(!same_shape((1080, 1080), (1240, 1080)));
    }

    #[test]
    fn retroarch_cfgs_are_read() {
        let dir = std::env::temp_dir().join(format!("slot-overlays-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let write_png = |name: &str, w: u32, h: u32, hole: [u32; 4]| {
            let file = fs::File::create(dir.join(name)).unwrap();
            let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&frame(w, h, hole)).unwrap();
        };
        // An overlay .cfg and a game override naming it with a viewport.
        write_png("Frame.png", 960, 640, [120, 0, 720, 540]);
        fs::write(dir.join("Frame.cfg"), "overlays = 1\noverlay0_overlay = \"C:\\RetroArch\\overlays\\Frame.png\"\noverlay0_full_screen = true\n").unwrap();
        fs::write(dir.join("Super Game.cfg"), "input_overlay = \":/overlays/Frame.cfg\"\ncustom_viewport_x = \"96\"\ncustom_viewport_y = \"0\"\ncustom_viewport_width = \"768\"\ncustom_viewport_height = \"576\"\n").unwrap();
        // A PNG alone, and one of another shape.
        write_png("Plain.png", 480, 320, [60, 40, 360, 240]);
        write_png("Wide.png", 640, 360, [80, 0, 480, 360]);
        // A cfg trying to leave the folder reads only a file beside it.
        fs::write(dir.join("Escape.cfg"), "overlay0_overlay = \"../../secret.png\"\n").unwrap();
        let list = scan(&dir, (960, 640));
        let names: Vec<&str> = list.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Plain.png", "Super Game.cfg"]);
        let game = &list[1];
        assert_eq!(game.label, "Super Game");
        assert_eq!(game.hole, [0.1, 0.0, 0.8, 0.9]);
        assert_eq!(list[0].hole, [0.125, 0.125, 0.75, 0.75]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resizing_keeps_clear_pixels_clear() {
        let rgba = frame(40, 20, [10, 0, 20, 20]);
        let out = resize(&rgba, (40, 20), (20, 10));
        assert_eq!(out.len(), 20 * 10 * 4);
        assert_eq!(out[(5 * 20 + 10) * 4 + 3], 0);
        assert_eq!(out[(5 * 20 + 1) * 4 + 3], 255);
        assert_eq!(&out[(5 * 20 + 1) * 4..][..3], &[255, 255, 255]);
    }

    #[test]
    fn ids_ignore_case_and_never_mean_ours() {
        assert_eq!(id("Frame.cfg"), id("frame.CFG"));
        assert_ne!(id("a.png"), 0);
    }

    #[test]
    fn the_bezel_row_goes_through_ours_then_the_players() {
        use crate::settings::{Bezel, Settings};
        let entry = |name: &str| Entry { name: name.into(), label: name.into(),
            png: PathBuf::from(name), hole: [0.125, 0.0, 0.75, 1.0] };
        set_for_tests((1920, 1080), Platform::Nes, vec![entry("A.png"), entry("B.cfg")]);
        let mut s = Settings::default();
        s.bezel_nes = Bezel::NesGrayLogo;
        s.change(44, true);
        assert_eq!(s.custom_overlay_for(Platform::Nes), Some("A.png"));
        // slot.'s choice is kept under the player's.
        assert_eq!(s.bezel_nes, Bezel::NesGrayLogo);
        s.change(44, true);
        assert_eq!(s.custom_overlay_for(Platform::Nes), Some("B.cfg"));
        s.change(44, true);
        assert_eq!((s.custom_overlay_for(Platform::Nes), s.bezel_nes), (None, Bezel::None));
        s.change(44, false);
        assert_eq!(s.custom_overlay_for(Platform::Nes), Some("B.cfg"));
        // In game: the game's own, by number; a number gone leaves the system's.
        let mut profile = crate::emulation::EmulationProfile::from_settings(&s);
        let mut global = s.clone();
        global.set_custom_overlay_for(Platform::Nes, None);
        assert!(profile.change_visual_and_gameplay(&global, Platform::Nes, 44, true));
        assert_eq!(profile.screen_overlay, Some(0));
        assert!(profile.change_visual_and_gameplay(&global, Platform::Nes, 44, false));
        assert!(profile.change_visual_and_gameplay(&global, Platform::Nes, 44, false));
        assert_eq!(profile.screen_overlay, Some(id("B.cfg")));
        let mut view = global.clone();
        profile.apply_visual_and_gameplay(&mut view, Platform::Nes);
        assert_eq!(view.custom_overlay_for(Platform::Nes), Some("B.cfg"));
        set_for_tests((1920, 1080), Platform::Nes, vec![]);
        let mut view = s.clone();
        profile.apply_visual_and_gameplay(&mut view, Platform::Nes);
        assert_eq!(view.custom_overlay_for(Platform::Nes), Some("B.cfg"), "the system's choice stays");
    }

    #[test]
    fn list_txt_orders_hides_and_grows() {
        let dir = std::env::temp_dir().join(format!("slot-overlay-list-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let theirs = vec!["Frame.cfg".to_string()];
        // Made whole the first time: slot.'s, then the player's.
        let order = sync_list(&dir, vec!["NES", "NES SILVER"], &theirs).unwrap();
        assert_eq!(order, ["NES", "NES SILVER", "Frame.cfg"]);
        let text = fs::read_to_string(dir.join(LIST)).unwrap();
        assert!(text.starts_with("# slot.:") && text.ends_with("NES\nNES SILVER\nFrame.cfg\n\nHIDDEN:\n"), "{text}");
        // The player moves one up and hides another.
        fs::write(dir.join(LIST), "Frame.cfg\nNES\n\n[Hidden]\nNES SILVER\n").unwrap();
        assert_eq!(sync_list(&dir, vec!["NES", "NES SILVER"], &theirs).unwrap(), ["Frame.cfg", "NES"]);
        // A new file comes at the end of the shown ones; the hidden one stays hidden.
        let theirs = vec!["Frame.cfg".to_string(), "Zoom.png".to_string()];
        assert_eq!(sync_list(&dir, vec!["NES", "NES SILVER"], &theirs).unwrap(), ["Frame.cfg", "NES", "Zoom.png"]);
        assert!(fs::read_to_string(dir.join(LIST)).unwrap().ends_with("Zoom.png\n\nHIDDEN:\nNES SILVER\n"));
        // A line deleted altogether comes back at the end.
        fs::write(dir.join(LIST), "NES\nHIDDEN:\nNES SILVER\n").unwrap();
        assert_eq!(sync_list(&dir, vec!["NES", "NES SILVER"], &theirs).unwrap(), ["NES", "Frame.cfg", "Zoom.png"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_hidden_choice_gives_way_to_the_lists_first() {
        use crate::settings::{Bezel, Settings};
        let entry = Entry { name: "Frame.cfg".into(), label: "Frame".into(),
            png: PathBuf::from("Frame.png"), hole: [0.1, 0.0, 0.8, 1.0] };
        {
            let mut registry = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
            registry.panel = Some((1920, 1080));
            registry.lists.retain(|(p, _)| *p != Platform::Snes);
            registry.lists.push((Platform::Snes, vec![entry]));
            registry.orders.retain(|(p, _)| *p != Platform::Snes);
            registry.orders.push((Platform::Snes, vec!["Frame.cfg".into(), "SNES ALT".into()]));
        }
        let names: Vec<String> = ordered(Platform::Snes).iter().map(|c| match c {
            Choice::Ours(b) => b.list_name().to_owned(), Choice::Theirs(e) => e.name.clone() }).collect();
        assert_eq!(names, ["Frame.cfg", "SNES ALT"]);
        let mut s = Settings::default();
        s.bezel_snes = Bezel::Snes;
        fix_hidden(&mut s, Platform::Snes);
        assert_eq!(s.custom_overlay_for(Platform::Snes), Some("Frame.cfg"));
        // Stepping goes OFF, Frame, SNES ALT, round.
        s.change(45, true);
        assert_eq!((s.custom_overlay_for(Platform::Snes), s.bezel_snes), (None, Bezel::SnesAlt));
        s.change(45, true);
        assert_eq!(s.bezel_snes, Bezel::None);
        let mut registry = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
        registry.lists.retain(|(p, _)| *p != Platform::Snes);
        registry.orders.retain(|(p, _)| *p != Platform::Snes);
    }
}
